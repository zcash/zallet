use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;

use crate::components::{json_rpc::server::LegacyCode, keystore::KeyStore};

/// Response to a `walletlock` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// Empty result indicating success.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
#[serde(transparent)]
pub(crate) struct ResultType(());

pub(crate) async fn call(keystore: &KeyStore) -> Response {
    if !keystore.uses_encrypted_identities() {
        return Err(LegacyCode::WalletWrongEncState
            .with_static("Error: running with an unencrypted wallet, but walletlock was called."));
    }

    keystore.lock().await;

    Ok(ResultType(()))
}

#[cfg(test)]
mod tests {
    use age::secrecy::SecretString;
    use tempfile::tempdir;

    use super::super::unlock_wallet;
    use crate::components::{
        json_rpc::server::LegacyCode,
        keystore::testing::{keystore, locked_keystore_and_database, run_async},
    };

    const PASSPHRASE: &str = "correct horse battery staple";
    const TIMEOUT: u64 = 3600;

    fn passphrase(passphrase: &str) -> SecretString {
        SecretString::from(passphrase.to_owned())
    }

    /// `walletpassphrase` unlocks the wallet only with the correct passphrase, and
    /// `walletlock` locks it again.
    #[test]
    fn walletlock_reverses_walletpassphrase() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, _) = locked_keystore_and_database(&datadir, PASSPHRASE).await;

            for (attempt, timeout, code) in [
                ("wrong", TIMEOUT, LegacyCode::WalletPassphraseIncorrect),
                (PASSPHRASE, u64::MAX, LegacyCode::InvalidParameter),
            ] {
                let refused = unlock_wallet::call(&keystore, passphrase(attempt), timeout).await;
                assert_eq!(refused.unwrap_err().code(), code as i32);
                assert!(keystore.is_locked().await);
            }

            unlock_wallet::call(&keystore, passphrase(PASSPHRASE), TIMEOUT)
                .await
                .unwrap();
            assert!(!keystore.is_locked().await);

            super::call(&keystore).await.unwrap();
            assert!(keystore.is_locked().await);
        });
    }

    /// Both methods are refused for a wallet that has no passphrase, and the wallet stays
    /// usable.
    #[test]
    fn a_wallet_without_passphrase_is_refused() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let keystore = keystore(&datadir).await;
            let wrong_state = LegacyCode::WalletWrongEncState as i32;

            let locked = super::call(&keystore).await;
            assert_eq!(locked.unwrap_err().code(), wrong_state);
            let unlocked = unlock_wallet::call(&keystore, passphrase(PASSPHRASE), TIMEOUT).await;
            assert_eq!(unlocked.unwrap_err().code(), wrong_state);
            assert!(!keystore.is_locked().await);
        });
    }
}
