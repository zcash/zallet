//! `z_sendfromaccount` — send funds from an account in one shot.
//!
//! Unlike `z_sendmany`, the source of funds is an account UUID together with an
//! explicit, isolating `fund_source`, rather than an address. The transaction
//! is assembled by driving a PCZT through the same pipeline the `pczt_*`
//! methods expose — create, prove, sign, extract — so this method differs from
//! that flow only in doing it in one call and broadcasting the result.

use abscissa_core::Application;
use jsonrpsee::core::{JsonValue, RpcResult};
use secrecy::ExposeSecret;
use zcash_client_backend::data_api::{Account, WalletRead};
use zcash_encoding::ReverseHex;
use zcash_keys::keys::UnifiedSpendingKey;
use zcash_protocol::TxId;

use super::pczt_common::encode_pczt_base64;
use super::{pczt_create, pczt_extract, pczt_prove, pczt_sign};
use crate::{
    components::{
        chain::Chain,
        database::Database,
        json_rpc::{
            fund_source::FundSource,
            payments::{
                AmountParameter, SendResult, broadcast_transactions, build_request,
                confirmations_policy_for_minconf, parse_privacy_policy, verify_transactions,
            },
            server::LegacyCode,
            utils::{parse_account_parameter, wallet_handle},
        },
        keystore::KeyStore,
    },
    fl,
    prelude::APP,
};

/// Response to a `z_sendfromaccount` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// The result of a `z_sendfromaccount` request: the resulting transaction ID(s).
pub(crate) type ResultType = SendResult;

pub(super) const PARAM_ACCOUNT_DESC: &str = "The UUID of the account to send the funds from.";
pub(super) const PARAM_FUND_SOURCE_DESC: &str = "Where funds may be drawn from: \"orchard\", \"sapling\", \"any_transparent\", or an array \
     of transparent addresses.";
pub(super) const PARAM_RECIPIENTS_DESC: &str =
    "An array of JSON objects representing the amounts to send.";
pub(super) const PARAM_RECIPIENTS_REQUIRED: bool = true;
pub(super) const PARAM_MINCONF_DESC: &str = "Only use funds confirmed at least this many times.";
pub(super) const PARAM_PRIVACY_POLICY_DESC: &str =
    "Policy for what information leakage is acceptable.";

#[allow(clippy::too_many_arguments)]
pub(crate) async fn call<C: Chain>(
    wallet: Database,
    keystore: KeyStore,
    chain: C,
    account: JsonValue,
    fund_source: JsonValue,
    recipients: Vec<AmountParameter>,
    minconf: Option<u32>,
    privacy_policy: String,
) -> Response {
    let request = build_request(&recipients)?;

    // `parse_account_parameter` queries the keystore and acquires its own wallet
    // connection, so it must run before this task takes one (see `Database::handle`).
    let account_id = parse_account_parameter(&wallet, &keystore, &account).await?;

    // Stage the account lookup and the proposal on a connection scoped to this block,
    // so it is provably released before the remaining steps, which decrypt key material
    // via the keystore or acquire their own wallet connections (see `Database::handle`).
    // The block contains no await point, which is what lets
    // `clippy::await_holding_invalid_type` check the staging.
    let (account, privacy_policy, pczt, proposal) = {
        let mut handle = wallet_handle(&wallet).await?;

        // Fetch the account up front: it both validates that the account exists and
        // provides the key derivation needed to sign the transaction.
        let account = handle
            .as_ref()
            .get_account(account_id)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            .ok_or_else(|| {
                LegacyCode::InvalidParameter.with_message(fl!("err-account-not-found"))
            })?;

        let fund_source = FundSource::parse(&fund_source, handle.params())?;

        // This method sends in one shot, so the caller must acknowledge the privacy
        // implications up front: the policy is required, not optional. It is
        // enforced at proposal time here, and acknowledged again at the signing
        // step below.
        let privacy_policy = parse_privacy_policy(Some(&privacy_policy))?;

        let confirmations_policy = confirmations_policy_for_minconf(minconf)?;

        let (pczt, _required_policy, proposal) = pczt_create::build_pczt(
            &mut handle,
            &account,
            &fund_source.spend_policy(),
            request,
            privacy_policy,
            confirmations_policy,
            APP.config().builder.tx_expiry_delta(),
        )?;

        (account, privacy_policy, pczt, proposal)
    };

    // Derive the full viewing key from the wallet seed while we still hold the
    // account. The built transaction's transparent outputs are verified against
    // it before broadcast, because their addresses come from wallet database
    // records that are not integrity-protected.
    let derivation = account.source().key_derivation().ok_or_else(|| {
        LegacyCode::InvalidAddressOrKey.with_message(fl!("err-account-no-payment-source"))
    })?;

    let seed = keystore
        .decrypt_seed(derivation.seed_fingerprint())
        .await
        .map_err(|e| match e.kind() {
            // TODO: Improve internal error types.
            //       https://github.com/zcash/zallet/issues/256
            crate::error::ErrorKind::Generic if e.to_string() == "Wallet is locked" => {
                LegacyCode::WalletUnlockNeeded.with_message(e.to_string())
            }
            _ => LegacyCode::Database.with_message(e.to_string()),
        })?;
    let ufvk = UnifiedSpendingKey::from_seed(
        wallet.params(),
        seed.expose_secret(),
        derivation.account_index(),
    )
    .map_err(|e| LegacyCode::InvalidAddressOrKey.with_message(e.to_string()))?
    .to_unified_full_viewing_key();

    // Drive the PCZT through the same pipeline the `pczt_*` methods expose.
    let proved = pczt_prove::call(&encode_pczt_base64(pczt)?).await?;

    // `strict` guarantees that every input was signed: this wallet created the
    // PCZT from its own account, so an unsigned input is a failure, not a
    // multi-party hand-off. The caller's policy doubles as the acknowledgement
    // that signing requires.
    let signed = pczt_sign::call(
        wallet.params(),
        keystore.clone(),
        &proved.pczt,
        Some(privacy_policy.to_string()),
        Some(true),
    )
    .await?;

    // Extraction verifies the proofs and signatures, and records the
    // transaction in the wallet so its inputs are marked pending-spent before
    // broadcast.
    let extracted = pczt_extract::call(wallet.clone(), &signed.pczt).await?;

    // The user-facing txid string is byte-reversed hex, per Bitcoin convention.
    let txid = ReverseHex::decode(&extracted.txid)
        .map(TxId::from_bytes)
        .ok_or_else(|| LegacyCode::Misc.with_static("Failed to decode txid"))?;

    // Verify the built transaction on a connection scoped to this block, released
    // before the broadcast: a slow or unresponsive node must not pin a pooled
    // connection (see `Database::handle`).
    let txids = vec![txid];
    let transactions = {
        let handle = wallet_handle(&wallet).await?;
        verify_transactions(handle.as_ref(), account_id, &ufvk, &proposal, &txids)?
    };

    broadcast_transactions(chain, txids, transactions).await
}
