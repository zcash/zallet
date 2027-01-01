//! A small direct JSON-RPC client for zebrad, used by the zebra backend for mempool
//! access, transaction submission, and the node's network-upgrade table.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use jsonrpsee::core::{
    client::{ClientT, Error as ClientError},
    params::ArrayParams,
};
use jsonrpsee::types::ErrorObjectOwned;
use jsonrpsee_http_client::{HeaderMap, HeaderValue, HttpClient, HttpClientBuilder};
use serde::Deserialize;

use zallet_core::components::chain::{ChainError, UpgradeStatus};
use zallet_core::error::{Error, ErrorKind};

/// The subset of `getblockchaininfo` we consume: the network-upgrade table, keyed by
/// consensus branch ID (as an eight-digit hex string).
#[derive(Deserialize)]
pub(crate) struct BlockchainInfo {
    pub(crate) upgrades: HashMap<String, NetworkUpgradeInfo>,
}

/// A single entry of the `getblockchaininfo` `upgrades` table.
#[derive(Deserialize)]
pub(crate) struct NetworkUpgradeInfo {
    /// The node’s name for the upgrade, used for diagnostics only.
    pub(crate) name: String,
    /// The activation height the node reports for the upgrade.
    #[serde(rename = "activationheight")]
    pub(crate) activation_height: u32,
    /// Whether the node treats the upgrade as active, pending, or disabled. Deserialized
    /// straight into the backend-neutral [`UpgradeStatus`].
    pub(crate) status: UpgradeStatus,
}

enum Auth {
    /// Static Basic auth credentials (pre-encoded, never change).
    Basic(String),
    /// Cookie file path — re-read on every request so a zebrad restart is handled transparently.
    Cookie(PathBuf),
}

/// A JSON-RPC client for the backing validator.
#[derive(Clone)]
pub(crate) struct ValidatorRpcClient {
    url: String,
    auth: std::sync::Arc<Auth>,
}

impl ValidatorRpcClient {
    /// Builds an authenticated client. Uses cookie auth when `cookie_path` is set,
    /// otherwise HTTP Basic auth with `user`/`password`.
    pub(crate) fn new(
        address: &str,
        user: &str,
        password: &str,
        cookie_path: Option<&Path>,
    ) -> Result<Self, Error> {
        let auth = match cookie_path {
            Some(path) => Auth::Cookie(path.to_path_buf()),
            None => Auth::Basic(STANDARD.encode(format!("{user}:{password}"))),
        };

        Ok(Self {
            url: format!("http://{address}"),
            auth: std::sync::Arc::new(auth),
        })
    }

    /// Builds a fresh `HttpClient` with current credentials.
    ///
    /// For cookie auth this re-reads the cookie file, so a zebrad restart that
    /// rotates the cookie is handled transparently on the next request.
    fn build_client(&self) -> Result<HttpClient, Error> {
        let credentials = match self.auth.as_ref() {
            Auth::Basic(encoded) => encoded.clone(),
            Auth::Cookie(path) => {
                let content = std::fs::read_to_string(path)
                    .map_err(|e| ErrorKind::Generic.context(format!("reading RPC cookie: {e}")))?;
                let token = content
                    .trim()
                    .strip_prefix("__cookie__:")
                    .unwrap_or(content.trim());
                STANDARD.encode(format!("__cookie__:{token}"))
            }
        };

        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Basic {credentials}"))
                .map_err(|e| ErrorKind::Generic.context(format!("invalid RPC auth header: {e}")))?,
        );

        HttpClientBuilder::default()
            .set_headers(headers)
            .build(&self.url)
            .map_err(|e| {
                ErrorKind::Generic
                    .context(format!("building RPC client: {e}"))
                    .into()
            })
    }

    /// `sendrawtransaction(hex)` — returns the txid hex string.
    ///
    /// Returns [`ChainError::Rejected`] if the node explicitly refused the transaction.
    pub(crate) async fn send_raw_transaction(&self, tx_hex: String) -> Result<String, ChainError> {
        let mut params = ArrayParams::new();
        params.insert(tx_hex).map_err(ChainError::backend)?;
        self.build_client()
            .map_err(ChainError::backend)?
            .request("sendrawtransaction", params)
            .await
            .map_err(|e| {
                let refused = matches!(&e, ClientError::Call(e) if is_explicit_refusal(e));
                let e = Error::from(ErrorKind::Generic.context(e));
                if refused {
                    ChainError::rejected(e)
                } else {
                    ChainError::backend(e)
                }
            })
    }

    /// `getblockchaininfo()` — returns the network upgrades the backing node follows.
    pub(crate) async fn get_blockchain_info(&self) -> Result<BlockchainInfo, Error> {
        self.build_client()?
            .request("getblockchaininfo", ArrayParams::new())
            .await
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    /// `getrawmempool()` — returns the mempool txid hex strings.
    pub(crate) async fn get_raw_mempool(&self) -> Result<Vec<String>, Error> {
        self.build_client()?
            .request("getrawmempool", ArrayParams::new())
            .await
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    /// `getrawtransaction(txid, 0)` — returns the raw transaction hex string.
    pub(crate) async fn get_raw_transaction(&self, txid_hex: String) -> Result<String, Error> {
        let mut params = ArrayParams::new();
        params
            .insert(txid_hex)
            .map_err(|e| ErrorKind::Generic.context(e))?;
        params
            .insert(0u8)
            .map_err(|e| ErrorKind::Generic.context(e))?;
        self.build_client()?
            .request("getrawtransaction", params)
            .await
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }
}

/// The JSON-RPC error code with which zebrad answers `sendrawtransaction` once it has tried
/// to verify the transaction (`RPC_VERIFY_ERROR`).
const RPC_VERIFY_ERROR: i32 = -25;

/// Returns whether zebrad's answer to `sendrawtransaction` is an explicit refusal of the
/// transaction, rather than an ambiguous failure.
///
/// The code alone does not tell: zebrad also uses it for a verification that timed out or
/// was cancelled, and for a transaction that is already mined. Only the message
/// distinguishes them, so this recognizes the whole form of the refusals it knows. A message
/// that a newer zebrad words differently counts as ambiguous.
///
/// zebrad resubmits every transaction it received over RPC to its own mempool for about five
/// blocks, whatever it answered. Refusals that the next blocks can lift, such as a conflict
/// with a transaction in the mempool, are therefore ambiguous too.
fn is_explicit_refusal(error: &ErrorObjectOwned) -> bool {
    if error.code() != RPC_VERIFY_ERROR {
        return false;
    }

    let message = error.message();
    let reason = message
        .strip_prefix("failed to validate tx: ")
        .and_then(|rest| rest.split_once(", error: "))
        .map_or(message, |(_, reason)| reason);

    is_non_standard(reason) || is_frozen_pool(reason)
}

/// Matches a refusal under the node's relay policy, such as the dust rule or the limit on the
/// size of a transaction.
///
/// zebrad applies the policy in two places, which word it differently:
/// - its mempool answers `transaction is non-standard[: <detail>]`;
/// - its verifier answers with one of the `NonStandard*` messages of `TransactionError` in
///   `zebra-consensus`.
fn is_non_standard(reason: &str) -> bool {
    if let Some(detail) = reason.strip_prefix("transaction is non-standard") {
        return detail.is_empty() || detail.starts_with(": ");
    }

    reason
        .strip_prefix("transaction did not pass consensus validation: mempool transaction ")
        .is_some_and(|rule| {
            rule == "has non-standard transparent inputs"
                || rule.ends_with(" has a non-push-only scriptSig")
                || rule.ends_with(" standardness limit")
        })
}

/// Matches a refusal of a transaction that uses a shielded pool which the node has frozen:
/// `[..] transaction has <pool> components, but the <pool> pool is frozen from height <n>`.
fn is_frozen_pool(reason: &str) -> bool {
    let Some((pool, rest)) = reason
        .strip_prefix("transaction did not pass consensus validation: transaction has ")
        .and_then(|rest| rest.split_once(" components, but the "))
    else {
        return false;
    };

    rest.strip_prefix(pool)
        .and_then(|rest| rest.strip_prefix(" pool is frozen from height "))
        .is_some_and(|height| height.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    /// Reads a whole request, which is complete once its JSON body closes.
    async fn read_request(stream: &mut TcpStream) {
        let mut request = vec![];
        while !request.ends_with(b"}") {
            assert_ne!(stream.read_buf(&mut request).await.expect("can read"), 0);
        }
    }

    /// Submits a transaction to a node that answers `sendrawtransaction` with the given
    /// error, and returns what the client reports.
    async fn refused_with(code: i32, message: &str) -> ChainError {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("can bind");
        let address = listener.local_addr().expect("is bound").to_string();
        // Debug formatting quotes and escapes an ASCII message the way JSON does.
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":0,"error":{{"code":{code},"message":{message:?}}}}}"#
        );

        let node = async move {
            let (mut stream, _) = listener.accept().await.expect("client connects");
            read_request(&mut stream).await;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len(),
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("can write");
        };

        let client = ValidatorRpcClient::new(&address, "", "", None).expect("valid address");
        let (result, ()) = tokio::join!(client.send_raw_transaction("00".into()), node);
        let error = result.expect_err("the node refused the transaction");
        // The reason must reach the user however the refusal is classified. The error shows
        // the node's message in its debug form.
        assert!(
            error.to_string().contains(&format!("{message:?}")),
            "{error}"
        );
        error
    }

    #[tokio::test]
    async fn explicit_refusals_are_rejections() {
        for message in [
            "transaction is non-standard",
            "failed to validate tx: WtxId(\"private\"), error: transaction is non-standard: \
             transaction is dust",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: mempool transaction is 340174 bytes, above the \
             320000 byte standardness limit",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: mempool transaction input 0 has a 1799 byte \
             scriptSig, above the 1650 byte standardness limit",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: mempool transaction input 0 has a non-push-only \
             scriptSig",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: mempool transaction has non-standard transparent \
             inputs",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: mempool transaction has 4100 signature \
             operations, above the 4000 standardness limit",
            "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
             consensus validation: transaction has sapling components, but the sapling pool \
             is frozen from height 60",
        ] {
            let error = refused_with(-25, message).await;
            assert!(matches!(error, ChainError::Rejected(_)), "{message}");
        }
    }

    #[tokio::test]
    async fn ambiguous_failures_are_not_rejections() {
        for (code, message) in [
            // The node gave no verdict.
            (-25, "timeout waiting for verification result"),
            (-25, "verification cancelled"),
            (-1, "transaction dropped because the queue is full"),
            (
                -1,
                "mempool is disabled since synchronization is behind the chain tip",
            ),
            // The node already has the transaction.
            (-1, "transaction already exists in mempool"),
            (
                -1,
                "transaction dropped because it is already queued for download",
            ),
            (
                -25,
                "failed to validate tx: WtxId(\"private\"), error: transaction is already in state",
            ),
            // The next blocks can change the outcome, and Zebra retries for a few blocks.
            (
                -25,
                "any transaction with the same effects will be rejected from the mempool until \
                 the next chain tip block: transaction rejected because another transaction in \
                 the mempool has already spent some of its inputs",
            ),
            (
                -25,
                "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
                 consensus validation: could not find transparent input UTXO in the best chain \
                 or mempool",
            ),
            // A limit that depends on the height of the next block.
            (
                -25,
                "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
                 consensus validation: mempool transaction has 400 Orchard actions, exceeding \
                 the next block's ZIP 218 limit of 300",
            ),
            // A known reason, but not from the verification of the transaction.
            (-1, "transaction is non-standard"),
            // Reasons that only resemble a known one.
            (-25, "transaction is non-standardized"),
            (
                -25,
                "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
                 consensus validation: transaction has sapling components, but the orchard pool \
                 is frozen from height 60",
            ),
            (
                -25,
                "failed to validate tx: WtxId(\"private\"), error: transaction did not pass \
                 consensus validation: transaction has sapling components, but the sapling pool \
                 is frozen from height 60 unless reorged",
            ),
            (-25, "some new reason"),
            (-25, "some new reason: transaction is non-standard"),
        ] {
            let error = refused_with(code, message).await;
            assert!(matches!(error, ChainError::Backend(_)), "{message}");
        }
    }

    #[tokio::test]
    async fn a_lost_answer_is_not_a_rejection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("can bind");
        let address = listener.local_addr().expect("is bound").to_string();
        // The node receives the transaction, so it may accept it, but the connection closes
        // before it answers.
        let node = async move {
            let (mut stream, _) = listener.accept().await.expect("client connects");
            read_request(&mut stream).await;
        };

        let client = ValidatorRpcClient::new(&address, "", "", None).expect("valid address");
        let (result, ()) = tokio::join!(client.send_raw_transaction("00".into()), node);
        let error = result.expect_err("the answer was lost");
        assert!(matches!(error, ChainError::Backend(_)), "{error}");
    }

    #[tokio::test]
    async fn an_unreachable_node_is_not_a_rejection() {
        // Bind and drop a listener to get a port that nothing listens on.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("can bind");
        let address = listener.local_addr().expect("is bound").to_string();
        drop(listener);

        let error = ValidatorRpcClient::new(&address, "", "", None)
            .expect("valid address")
            .send_raw_transaction("00".into())
            .await
            .expect_err("nothing answers");
        assert!(matches!(error, ChainError::Backend(_)));
    }
}
