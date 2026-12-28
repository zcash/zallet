//! Implementation of the `z_shieldcoinbase` RPC method.

use std::convert::Infallible;
use std::future::Future;

use documented::Documented;
use jsonrpsee::core::{JsonValue, RpcResult};
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use schemars::JsonSchema;
use secrecy::ExposeSecret;
use serde::Serialize;
use transparent::address::TransparentAddress;
use uuid::Uuid;
use zcash_address::ZcashAddress;
use zcash_client_backend::{
    data_api::{
        Account as _, CoinbaseFilter, InputSource, WalletRead,
        wallet::{
            ConfirmationsPolicy, SpendPurpose, SpendingKeys, TargetHeight,
            create_proposed_transactions,
            input_selection::{GreedyInputSelector, LockFilter, LockedInputPolicy},
            propose_shielding_coinbase,
        },
    },
    fees::StandardFeeRule,
    proposal::{MaxTransactionSize, Proposal},
    wallet::OvkPolicy,
};
use zcash_client_sqlite::{AccountUuid, util::SystemClock};
use zcash_keys::{
    address::{Address, TransparentReceiver},
    keys::{UnifiedFullViewingKey, UnifiedSpendingKey},
};
use zcash_proofs::prover::LocalTxProver;
use zcash_protocol::{PoolType, TxId, value::Zatoshis};

use super::pczt_common::PROVING_SLOTS;
use crate::components::json_rpc::payments::{
    check_sapling_pool_deposit, check_shielded_action_limits, enforce_privacy_policy,
};
use crate::{
    components::{
        chain::Chain,
        database::{Database, DbConnection},
        json_rpc::{
            asyncop::{ContextInfo, OperationId},
            payments::{
                PrivacyPolicy, SendResult, broadcast_transactions, expiry_height_override,
                parse_memo, verify_transactions,
            },
            server::LegacyCode,
            utils::{JsonZec, ensure_account_level_derivation, value_from_zatoshis, wallet_handle},
        },
        keystore::KeyStore,
    },
    config::TxExpiryDelta,
    fl,
    prelude::*,
};

#[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
use crate::components::json_rpc::utils::{
    decrypt_standalone_transparent_keys, standalone_transparent_receivers,
};

/// The result of a `z_shieldcoinbase` pre-flight call.
///
/// Mirrors the JSON object returned by `zcashd`'s `z_shieldcoinbase`:
/// `{ remainingUTXOs, remainingValue, shieldingUTXOs, shieldingValue, opid }`.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct ShieldCoinbaseResult {
    /// Number of coinbase UTXOs that were eligible for shielding but were not
    /// selected by this operation. Non-zero when the caller supplied a `limit`
    /// that was smaller than the count of eligible coinbase UTXOs.
    #[serde(rename = "remainingUTXOs")]
    remaining_utxos: u64,

    /// Total value (in ZEC) of coinbase UTXOs that were eligible for
    /// shielding but were not selected by this operation. See `remainingUTXOs`.
    #[serde(rename = "remainingValue")]
    remaining_value: JsonZec,

    /// Number of coinbase UTXOs being shielded by this operation.
    #[serde(rename = "shieldingUTXOs")]
    shielding_utxos: u64,

    /// Total value (in ZEC) of coinbase UTXOs being shielded by this
    /// operation.
    #[serde(rename = "shieldingValue")]
    shielding_value: JsonZec,

    /// Operation id to pass to `z_getoperationstatus` /
    /// `z_getoperationresult` to retrieve the final result.
    opid: OperationId,
}

impl ShieldCoinbaseResult {
    /// Combines the synchronously-computed [`Preflight`] numerics with the
    /// [`OperationId`] returned by [`crate::components::json_rpc::asyncop`]
    /// once the async portion is registered.
    pub(super) fn new(preflight: Preflight, opid: OperationId) -> Self {
        Self {
            remaining_utxos: preflight.remaining_utxos,
            remaining_value: preflight.remaining_value,
            shielding_utxos: preflight.shielding_utxos,
            shielding_value: preflight.shielding_value,
            opid,
        }
    }
}

pub(crate) type ResultType = ShieldCoinbaseResult;
pub(crate) type Response = RpcResult<ResultType>;

/// Pre-flight numeric fields, computed before the async portion runs.
///
/// Held as a separate type so that the [`OperationId`] (only available after
/// the async operation is registered) can be joined with these values to
/// produce the final [`ShieldCoinbaseResult`].
pub(crate) struct Preflight {
    pub(super) remaining_utxos: u64,
    pub(super) remaining_value: JsonZec,
    pub(super) shielding_utxos: u64,
    pub(super) shielding_value: JsonZec,
}

pub(super) const PARAM_FROMADDRESS_DESC: &str = "Source of coinbase UTXOs to shield. Either a single transparent address owned by this \
     wallet, or an account UUID to sweep every coinbase UTXO across that account's transparent \
     receivers. Unlike `zcashd`, the wildcard `\"*\"` (sweep all wallet t-addrs) is rejected: \
     scope the sweep to a single account by passing its UUID.";
pub(super) const PARAM_TOADDRESS_DESC: &str = "Any Zcash shielded address (Sapling, Orchard, or Unified with a shielded receiver) that \
     will receive the shielded funds. Need not belong to this wallet. Transparent or TEX \
     destinations are rejected. From NU8 activation the Sapling pool accepts no new value \
     (ZIP 219), so an address that can only be paid in Sapling is rejected.";
pub(super) const PARAM_FEE_DESC: &str =
    "If provided, must be null. Zallet always calculates and applies the ZIP-317 fee internally.";
pub(super) const PARAM_LIMIT_DESC: &str = "If supplied, caps the number of selected coinbase UTXOs to the highest-value `n` of those \
     eligible. Recommended for wallets with many eligible coinbase UTXOs: without it, a single \
     transaction is built containing all eligible UTXOs, which can exceed transaction-size \
     limits at broadcast time.";
pub(super) const PARAM_MEMO_DESC: &str = "If supplied, stored in the memo field of the resulting shielded payment. Must be a \
     hex-encoded string (up to 1024 hex characters = 512 bytes).";
pub(super) const PARAM_PRIVACY_POLICY_DESC: &str = "Policy for what information leakage is acceptable. May be omitted or set to null to use a \
     default chosen from `fromaddress`: `AllowRevealedSenders` when `fromaddress` is a single \
     transparent address, `AllowLinkingAccountAddresses` when it is an account UUID. \
     If provided explicitly, must be one of `AllowRevealedSenders` or \
     `AllowLinkingAccountAddresses`; any other value is rejected. Coinbase shielding always \
     reveals the source transparent address(es), so policies stricter than `AllowRevealedSenders` \
     cannot be satisfied.";

/// Soft threshold above which [`call`] emits a `warn!` log about potential
/// transaction-size issues at broadcast time.
///
/// Not enforced as a hard limit: callers may legitimately want to drain a long
/// tail of small coinbase UTXOs in a single call. The escape hatch for callers
/// who hit broadcast-size issues is the `limit` RPC parameter, which shields
/// the highest-value `n` UTXOs and leaves the rest for a subsequent call.
pub(super) const COINBASE_INPUTS_WARN_THRESHOLD: u64 = 400;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn call<C: Chain>(
    wallet: Database,
    keystore: KeyStore,
    chain: C,
    fromaddress: String,
    toaddress: String,
    fee: Option<JsonValue>,
    limit: Option<u32>,
    memo: Option<String>,
    privacy_policy: Option<String>,
) -> RpcResult<(
    Preflight,
    Option<ContextInfo>,
    impl Future<Output = RpcResult<SendResult>>,
)> {
    // `fee` exists for positional compatibility with `zcashd`'s
    // `z_shieldcoinbase` only — Zallet always computes the fee internally.
    // Accept both omission and explicit JSON null; reject any other value
    // so callers can't silently believe they're configuring it.
    if fee.as_ref().is_some_and(|v| !v.is_null()) {
        return Err(LegacyCode::InvalidParameter
            .with_static("Zallet always calculates fees internally; the fee field must be null."));
    }

    // Parse the destination address.
    let to_zcash_address: ZcashAddress = toaddress.parse().map_err(|_| {
        LegacyCode::InvalidParameter.with_message(format!(
            "Invalid parameter, unknown address format: {toaddress}"
        ))
    })?;

    // Parse the memo parameter (hex-encoded).
    let memo = memo.as_deref().map(parse_memo).transpose()?;
    let limit_usize = limit.map(|n| n as usize);

    let params = *wallet.params();

    // Classify `fromaddress` before touching the DB, so we can use its shape
    // (single t-addr vs account UUID) to pick the default privacy policy.
    let from_input = parse_fromaddress(&params, &fromaddress)?;
    let privacy_policy = parse_privacy_policy(privacy_policy.as_deref(), &from_input)?;

    // Stage the account resolution, the proposal, and the pre-flight numerics on a
    // connection scoped to this block, so it is provably released before the keystore
    // decryptions below, which acquire their own connection (see `Database::handle`).
    // The block contains no await point, which is what lets
    // `clippy::await_holding_invalid_type` check the staging.
    let staged = {
        let mut handle = wallet_handle(&wallet).await?;

        // Resolve `fromaddress` to the source account + its source transparent
        // addresses (one address for a t-addr input, all account receivers for a
        // UUID input).
        let (account_id, from_addrs) = resolve_fromaddress_input(handle.as_ref(), &from_input)?;

        if from_addrs.is_empty() {
            return Err(LegacyCode::InvalidParameter
                .with_static("No source transparent addresses resolved from `fromaddress`."));
        }

        let account = handle
            .as_ref()
            .get_account(account_id)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            .ok_or_else(|| {
                LegacyCode::Database
                    .with_message(format!("Account vanished mid-call: {account_id:?}"))
            })?;

        if let Some(derivation) = account.source().key_derivation() {
            ensure_account_level_derivation(derivation)?;
        }

        let input_selector = GreedyInputSelector::new();

        // Create the shielding proposal. Uses Zatoshis::ZERO as the shielding
        // threshold to shield all available coinbase UTXOs (or all up to `limit`
        // when supplied). `propose_shielding_coinbase` hard-codes
        // `CoinbaseFilter::CoinbaseOnly`, attaches the supplied memo to
        // the resulting shielded payment, and produces no transparent or shielded
        // change (preserving the privacy invariant that a shielded change output
        // would let `toaddress` learn the sender's total selected-coinbase value).
        let proposal = propose_shielding_coinbase::<_, _, _, _, Infallible>(
            handle.as_mut(),
            &params,
            &input_selector,
            &StandardFeeRule::Zip317,
            Zatoshis::ZERO,
            &from_addrs,
            to_zcash_address,
            memo,
            limit_usize,
            // A larger transaction can be valid in a block, but nodes following ZIP 273
            // refuse to relay it.
            MaxTransactionSize::ZIP_273_DEFAULT,
            // Inputs are not locked: the proposal is built, signed and stored within this
            // operation, and Zallet exposes no RPC by which a caller could release a lock
            // left behind by an operation that failed partway through.
            None,
        )
        .map_err(|e| {
            LegacyCode::Wallet.with_message(format!("Failed to propose shielding transaction: {e}"))
        })?;

        // From NU8 the Sapling pool takes no new value, so a destination that can only be
        // paid in Sapling is refused here rather than when the transaction is built.
        check_sapling_pool_deposit(&params, &proposal)?;

        // Coinbase shielding always reveals the transparent sender(s); when the proposal selects
        // from multiple source addresses (an account UUID expanded to >1 receivers that all hold
        // eligible coinbase UTXOs) it also links those addresses on-chain. The privacy policy
        // parsed above bounds which of these leakages the caller is willing to accept;
        // `enforce_privacy_policy` rejects the proposal if it requires more than the caller permitted.
        enforce_privacy_policy(&proposal, privacy_policy)?;

        // Bound the transaction the same way `z_sendmany` does. Shielding a large coinbase
        // UTXO set is exactly the case that produces an oversized transaction: without
        // `limit`, the proposal takes every eligible UTXO, and this method's own
        // documentation warns that the result can exceed transaction-size limits. Rejecting
        // it here costs one proposal, versus proving a transaction that cannot be built.
        let actions_limit = APP.config().builder.limits.orchard_actions().into();
        check_shielded_action_limits(&proposal, actions_limit).map_err(|e| {
            LegacyCode::Misc.with_message(fl!(
                "err-excess-shielded-actions",
                pool = PoolType::Shielded(e.pool).to_string(),
                count = e.count,
                kind = e.kind,
                limit = actions_limit,
                config = "-orchardactionlimit=N",
                bound = "N >= %u".to_string(),
            ))
        })?;

        // Pre-flight numerics. We compute `remaining_*` by enumerating all eligible coinbase UTXOs
        // (`total_*`) and subtracting the ones the proposal selected (`shielding_*`). The
        // enumeration is fragile (chain races; see the `checked_sub` errors below) and only exists
        // because the wallet backend does not yet expose "give me only the unlocked outputs".
        //
        // TODO: once note/utxo locking lands upstream (blocked on
        // https://github.com/zcash/librustzcash/issues/2161), drop the enumeration + subtraction
        // and read `remaining_utxos`/`remaining_value` directly by querying the wallet for the
        // outputs that the proposal left unlocked.
        let (shielding_utxos, shielding_value_zats) = sum_selected_inputs(&proposal)?;
        let target_height = proposal.min_target_height();
        let (total_utxos, total_value_zats) =
            enumerate_eligible(handle.as_mut(), &from_addrs, target_height)?;

        let remaining_utxos = total_utxos.checked_sub(shielding_utxos).ok_or_else(|| {
            LegacyCode::Wallet.with_static(
                "Internal accounting error: proposal selected more UTXOs than \
             enumeration found (likely a chain race during shielding setup).",
            )
        })?;
        let remaining_value_zats = (total_value_zats - shielding_value_zats).ok_or_else(|| {
            LegacyCode::Wallet.with_static(
                "Internal accounting error: proposal value exceeds enumerated total \
             (likely a chain race during shielding setup).",
            )
        })?;

        // Only warn when the caller did not constrain the batch themselves; if
        // `limit` was supplied, the caller has already opted into a specific batch
        // size and the warning is noise.
        if limit.is_none() && shielding_utxos > COINBASE_INPUTS_WARN_THRESHOLD {
            warn!(
                "z_shieldcoinbase: proposal selected {} coinbase UTXOs, which exceeds the \
             soft warning threshold of {}. The resulting transaction may exceed \
             network/mempool size limits at broadcast time. If broadcast fails, retry \
             with a `limit` parameter to shield in smaller batches.",
                shielding_utxos, COINBASE_INPUTS_WARN_THRESHOLD,
            );
        }

        let preflight = Preflight {
            remaining_utxos,
            remaining_value: value_from_zatoshis(remaining_value_zats),
            shielding_utxos,
            shielding_value: value_from_zatoshis(shielding_value_zats),
        };

        // Read which of the account's receivers are standalone imports while the staged
        // connection is still held; the matching keys are decrypted below, after it is
        // released.
        #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
        let standalone_pubkeys = standalone_transparent_receivers(handle.as_ref(), account_id)?;

        (
            account_id,
            account,
            proposal,
            preflight,
            #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
            standalone_pubkeys,
        )
    };
    #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
    let (account_id, account, proposal, preflight, standalone_pubkeys) = staged;
    #[cfg(not(all(zallet_build = "wallet", feature = "transparent-key-import")))]
    let (account_id, account, proposal, preflight) = staged;

    // Derive the spending key for the source account.
    let derivation = account.source().key_derivation().ok_or_else(|| {
        LegacyCode::InvalidAddressOrKey.with_message(format!(
            "No payment source found for account {}.",
            account_id.expose_uuid(),
        ))
    })?;
    let seed = keystore
        .decrypt_seed(derivation.seed_fingerprint())
        .await
        .map_err(|e| match e.kind() {
            crate::error::ErrorKind::Generic if e.to_string() == "Wallet is locked" => {
                LegacyCode::WalletUnlockNeeded.with_message(e.to_string())
            }
            _ => LegacyCode::Database.with_message(e.to_string()),
        })?;
    let usk =
        UnifiedSpendingKey::from_seed(&params, seed.expose_secret(), derivation.account_index())
            .map_err(|e| LegacyCode::InvalidAddressOrKey.with_message(e.to_string()))?;

    #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
    let standalone_keys =
        decrypt_standalone_transparent_keys(&keystore, &standalone_pubkeys, &proposal).await?;

    Ok((
        preflight,
        Some(ContextInfo::new(
            "z_shieldcoinbase",
            serde_json::json!({
                "fromaddress": fromaddress,
                "toaddress": toaddress,
                "limit": limit,
            }),
        )),
        run(
            wallet,
            chain,
            account_id,
            usk.to_unified_full_viewing_key(),
            proposal,
            #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
            SpendingKeys::new(usk, standalone_keys),
            #[cfg(not(all(zallet_build = "wallet", feature = "transparent-key-import")))]
            SpendingKeys::from_unified_spending_key(usk),
            APP.config().builder.tx_expiry_delta(),
        ),
    ))
}

/// Classified form of the `fromaddress` parameter. Pure-function output of
/// [`parse_fromaddress`], split out from the DB-touching
/// [`resolve_fromaddress_input`] so the parsing rules can be unit-tested.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum FromAddressInput {
    /// An account UUID: sweep every transparent receiver in this account.
    AccountUuid(Uuid),
    /// A wallet-owned transparent address: shield coinbase UTXOs at exactly
    /// this address.
    TransparentAddress(TransparentAddress),
}

/// Classify the string form of `fromaddress` as either an account UUID or a
/// transparent address, without touching the wallet database.
///
/// UUIDs and Zcash transparent addresses use disjoint string forms (UUIDs are
/// hex with dashes at fixed positions; transparent addresses are base58check
/// with a leading `t1` / `t2` / `t3` / `tm`), so the parse order is safe.
pub(super) fn parse_fromaddress(
    params: &crate::network::Network,
    fromaddress: &str,
) -> RpcResult<FromAddressInput> {
    // `zcashd`'s `z_shieldcoinbase` accepts `"*"` as a wildcard meaning "sweep
    // coinbase UTXOs from every transparent address in the wallet". Zallet
    // does not support that shape: sweeping across accounts would correlate
    // them on-chain (see PR #402 review). Callers must scope the sweep to a
    // single account UUID or a single transparent address.
    if fromaddress == "*" {
        return Err(LegacyCode::InvalidParameter.with_static(
            "Invalid `fromaddress`: the `\"*\"` wildcard (sweep all wallet t-addrs) is not \
             supported by Zallet. Pass either a wallet-owned transparent address or an \
             account UUID to scope the sweep.",
        ));
    }
    if let Ok(uuid) = Uuid::parse_str(fromaddress) {
        return Ok(FromAddressInput::AccountUuid(uuid));
    }
    match Address::decode(params, fromaddress) {
        Some(Address::Transparent(addr)) => Ok(FromAddressInput::TransparentAddress(addr)),
        Some(_) => Err(LegacyCode::InvalidAddressOrKey.with_message(format!(
            "Invalid `fromaddress`: only transparent addresses are accepted (got a \
             non-transparent Zcash address): {fromaddress}",
        ))),
        None => Err(LegacyCode::InvalidParameter.with_message(format!(
            "Invalid `fromaddress`: expected a wallet-owned transparent address or an \
             account UUID, got {fromaddress:?}",
        ))),
    }
}

/// Resolve a classified `fromaddress` to a source account and the transparent
/// addresses to draw coinbase UTXOs from.
fn resolve_fromaddress_input(
    wallet: &DbConnection,
    from_input: &FromAddressInput,
) -> RpcResult<(AccountUuid, Vec<TransparentAddress>)> {
    match from_input {
        FromAddressInput::AccountUuid(uuid) => {
            let account_id = AccountUuid::from_uuid(*uuid);
            if wallet
                .get_account(account_id)
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                .is_none()
            {
                return Err(LegacyCode::InvalidParameter
                    .with_message(format!("Unknown account UUID: {uuid}")));
            }
            let from_addrs = wallet
                .get_transparent_receivers(account_id, true, true)
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                .into_keys()
                .filter_map(|receiver| receiver.legacy().copied())
                .collect();
            Ok((account_id, from_addrs))
        }
        FromAddressInput::TransparentAddress(addr) => {
            let owner = wallet
                .find_account_for_address(wallet.params(), &Address::Transparent(*addr))
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                .ok_or_else(|| {
                    LegacyCode::InvalidAddressOrKey.with_message(format!(
                        "Transparent address is not owned by any account in this wallet: {addr:?}",
                    ))
                })?;
            Ok((owner, vec![*addr]))
        }
    }
}

/// Parse the `privacy_policy` argument, choosing a default from the
/// `fromaddress` shape when omitted.
///
/// Coinbase shielding always reveals the transparent sender(s), so the set of
/// policies that can ever be satisfied is small. We restrict the user-supplied
/// values accordingly:
///
/// * `AllowRevealedSenders` — strictest policy that allows revealing source
///   transparent addresses. Suffices when sweeping from a single t-addr.
/// * `AllowLinkingAccountAddresses` — additionally allows linking multiple
///   source t-addrs on-chain. Required when sweeping from an account UUID that
///   expands to >1 transparent receiver with eligible coinbase UTXOs.
///
/// Any other policy name (including stricter ones like `FullPrivacy` and
/// looser ones like `NoPrivacy`) is rejected to avoid misleading the caller
/// about what coinbase shielding can offer.
///
/// When omitted, the default is chosen by the *shape* of `fromaddress`:
/// single t-addr → `AllowRevealedSenders`, account UUID → `AllowLinkingAccountAddresses`.
pub(super) fn parse_privacy_policy(
    privacy_policy: Option<&str>,
    from_input: &FromAddressInput,
) -> RpcResult<PrivacyPolicy> {
    match privacy_policy {
        None => Ok(match from_input {
            FromAddressInput::TransparentAddress(_) => PrivacyPolicy::AllowRevealedSenders,
            FromAddressInput::AccountUuid(_) => PrivacyPolicy::AllowLinkingAccountAddresses,
        }),
        Some("AllowRevealedSenders") => Ok(PrivacyPolicy::AllowRevealedSenders),
        Some("AllowLinkingAccountAddresses") => Ok(PrivacyPolicy::AllowLinkingAccountAddresses),
        Some(other) => Err(LegacyCode::InvalidParameter.with_message(format!(
            "Invalid privacy_policy {other:?} for z_shieldcoinbase: only \
             \"AllowRevealedSenders\" and \"AllowLinkingAccountAddresses\" are accepted, \
             because coinbase shielding always reveals the source transparent address(es).",
        ))),
    }
}

fn sum_selected_inputs(
    proposal: &Proposal<StandardFeeRule, Infallible>,
) -> RpcResult<(u64, Zatoshis)> {
    let mut count: u64 = 0;
    let mut sum = Zatoshis::ZERO;
    for step in proposal.steps() {
        for utxo in step.transparent_inputs() {
            count = count.saturating_add(1);
            sum = (sum + utxo.value()).ok_or_else(|| {
                LegacyCode::Wallet
                    .with_static("Internal error: shielding value sum overflowed Zatoshis bounds.")
            })?;
        }
    }
    Ok((count, sum))
}

fn enumerate_eligible(
    wallet: &mut DbConnection,
    from_addrs: &[TransparentAddress],
    target_height: TargetHeight,
) -> RpcResult<(u64, Zatoshis)> {
    let mut total_utxos: u64 = 0;
    let mut total_value_zats = Zatoshis::ZERO;
    for addr in from_addrs {
        let utxos = wallet
            .get_spendable_transparent_outputs(
                &TransparentReceiver::Legacy(*addr),
                target_height,
                ConfirmationsPolicy::MIN,
                SpendPurpose::Shielding,
                CoinbaseFilter::CoinbaseOnly,
                // This enumeration is subtracted from the proposal's selected inputs to
                // report what remains shieldable, so it must mirror the candidate set the
                // shielding selector drew from: `GreedyInputSelector`'s default
                // `LockedInputPolicy`, which excludes locked outputs.
                LockFilter::Policy(&LockedInputPolicy::Exclude),
            )
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
        total_utxos = total_utxos.saturating_add(utxos.len() as u64);
        for utxo in utxos {
            total_value_zats = (total_value_zats + utxo.value()).ok_or_else(|| {
                LegacyCode::Wallet.with_static(
                    "Internal error: total transparent value overflowed Zatoshis bounds.",
                )
            })?;
        }
    }
    Ok((total_utxos, total_value_zats))
}

/// Construct and broadcast the shielding transaction.
///
/// `ufvk` must be derived from the wallet seed: the built transactions' transparent
/// outputs are verified against it before broadcast, because their addresses come from
/// wallet database records that are not integrity-protected.
///
/// `tx_expiry_delta` is the caller's `builder.tx_expiry_delta` setting.
#[expect(
    clippy::await_holding_invalid_type,
    reason = "transaction construction writes through this connection inside the blocking \
              task, so the hold across that one await is inherent; it is bounded by the \
              proving permit, and the connection is dropped before the broadcast await"
)]
async fn run<C: Chain>(
    wallet: Database,
    chain: C,
    account_id: AccountUuid,
    ufvk: UnifiedFullViewingKey,
    proposal: Proposal<StandardFeeRule, Infallible>,
    spending_keys: SpendingKeys,
    tx_expiry_delta: Option<TxExpiryDelta>,
) -> RpcResult<SendResult> {
    // Transaction construction is CPU-bound proving, so it runs under a proving slot.
    // The permit is taken BEFORE the connection, for the same reasons as `pczt_extract`:
    // it keeps the semaphore-then-pool acquisition order consistent, and it bounds how
    // many of the pool's foreground connections send operations can hold during proving
    // (`AsyncOperation::new` spawns the operation immediately, so every accepted
    // operation runs concurrently rather than waiting in a queue).
    let permit = PROVING_SLOTS
        .acquire()
        .await
        .expect("the proving semaphore is never closed");
    let mut wallet = wallet_handle(&wallet).await?;
    let prover = LocalTxProver::bundled();
    let (wallet, proposal, txids) = crate::spawn_blocking!("z_shieldcoinbase runner", move || {
        let params = *wallet.params();
        let expiry_height = expiry_height_override(wallet.as_ref(), &proposal, tx_expiry_delta);
        create_proposed_transactions::<_, _, Infallible, _, Infallible, _>(
            wallet.as_mut(),
            &params,
            &SystemClock,
            &mut UnwrapErr(SysRng),
            &prover,
            &prover,
            &spending_keys,
            OvkPolicy::Sender,
            &proposal,
            expiry_height,
        )
        .map(|txids| (wallet, proposal, txids))
    })
    .await
    .map_err(|e| {
        LegacyCode::Wallet.with_message(format!("Failed to build shielding transaction: {e}"))
    })?
    .map_err(|e| {
        LegacyCode::Wallet.with_message(format!("Failed to build shielding transaction: {e}"))
    })?;

    // Proving is done; release the slot.
    drop(permit);

    // Verify the built transactions synchronously, then release the connection before
    // the broadcast: a slow or unresponsive node must not pin a pooled connection per
    // in-flight send (see `Database::handle`).
    let txids: Vec<TxId> = txids.into();
    let transactions = verify_transactions(wallet.as_ref(), account_id, &ufvk, &proposal, &txids)?;
    drop(wallet);

    broadcast_transactions(chain, txids, transactions).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::json_rpc::server::LegacyCode;
    use crate::network::Network;
    use zcash_protocol::consensus;

    fn mainnet() -> Network {
        Network::Consensus(consensus::Network::MainNetwork)
    }

    fn testnet() -> Network {
        Network::Consensus(consensus::Network::TestNetwork)
    }

    // Reused from validate_address.rs tests.
    const MAINNET_P2PKH: &str = "t1VydNnkjBzfL1iAMyUbwGKJAF7PgvuCfMY";
    const MAINNET_P2SH: &str = "t3Vz22vK5z2LcKEdg16Yv4FFneEL1zg9ojd";
    const TESTNET_P2PKH: &str = "tmGqwWtL7RsbxikDSN26gsbicxVr2xJNe86";
    // Reused from validate_address.rs:160.
    const MAINNET_SAPLING: &str =
        "zs1z7rejlpsa98s2rrrfkwmaxu53e4ue0ulcrw0h4x5g8jl04tak0d3mm47vdtahatqrlkngh9slya";

    const VALID_UUID: &str = "123e4567-e89b-12d3-a456-426614174000";

    #[test]
    fn uuid_classified_as_account_uuid() {
        let parsed = parse_fromaddress(&mainnet(), VALID_UUID).unwrap();
        let expected_uuid = Uuid::parse_str(VALID_UUID).unwrap();
        assert_eq!(parsed, FromAddressInput::AccountUuid(expected_uuid));
    }

    #[test]
    fn p2pkh_taddr_classified_as_transparent_address() {
        let parsed = parse_fromaddress(&mainnet(), MAINNET_P2PKH).unwrap();
        match parsed {
            FromAddressInput::TransparentAddress(TransparentAddress::PublicKeyHash(_)) => {}
            other => panic!("Expected P2PKH TransparentAddress, got {other:?}"),
        }
    }

    #[test]
    fn p2sh_taddr_classified_as_transparent_address() {
        let parsed = parse_fromaddress(&mainnet(), MAINNET_P2SH).unwrap();
        match parsed {
            FromAddressInput::TransparentAddress(TransparentAddress::ScriptHash(_)) => {}
            other => panic!("Expected P2SH TransparentAddress, got {other:?}"),
        }
    }

    #[test]
    fn testnet_taddr_classified_on_testnet() {
        let parsed = parse_fromaddress(&testnet(), TESTNET_P2PKH).unwrap();
        match parsed {
            FromAddressInput::TransparentAddress(TransparentAddress::PublicKeyHash(_)) => {}
            other => panic!("Expected testnet P2PKH TransparentAddress, got {other:?}"),
        }
    }

    #[test]
    fn mainnet_taddr_on_testnet_rejected() {
        // Wrong network: mainnet t1 address parsed under testnet params is
        // not a valid transparent address, so it should fail the parser with
        // an InvalidParameter rather than an InvalidAddressOrKey.
        let err = parse_fromaddress(&testnet(), MAINNET_P2PKH).unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }

    #[test]
    fn sapling_shielded_address_rejected_as_non_transparent() {
        let err = parse_fromaddress(&mainnet(), MAINNET_SAPLING).unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidAddressOrKey as i32);
    }

    #[test]
    fn garbage_string_rejected() {
        let err = parse_fromaddress(&mainnet(), "not-a-thing").unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }

    #[test]
    fn empty_string_rejected() {
        let err = parse_fromaddress(&mainnet(), "").unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }

    #[test]
    fn star_wildcard_rejected_with_informative_error() {
        let err = parse_fromaddress(&mainnet(), "*").unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
        let msg = err.message();
        assert!(
            msg.contains("\"*\"") && msg.contains("wildcard"),
            "error message should mention the `*` wildcard explicitly, got: {msg}",
        );
        assert!(
            msg.contains("account UUID"),
            "error message should direct the caller to use an account UUID, got: {msg}",
        );
    }

    fn taddr_input() -> FromAddressInput {
        match parse_fromaddress(&mainnet(), MAINNET_P2PKH).unwrap() {
            input @ FromAddressInput::TransparentAddress(_) => input,
            other => panic!("Expected TransparentAddress input, got {other:?}"),
        }
    }

    fn uuid_input() -> FromAddressInput {
        FromAddressInput::AccountUuid(Uuid::parse_str(VALID_UUID).unwrap())
    }

    #[test]
    fn privacy_policy_default_for_taddr_input_is_revealed_senders() {
        let p = parse_privacy_policy(None, &taddr_input()).unwrap();
        assert_eq!(p, PrivacyPolicy::AllowRevealedSenders);
    }

    #[test]
    fn privacy_policy_default_for_uuid_input_is_linking_account_addresses() {
        let p = parse_privacy_policy(None, &uuid_input()).unwrap();
        assert_eq!(p, PrivacyPolicy::AllowLinkingAccountAddresses);
    }

    #[test]
    fn privacy_policy_accepts_revealed_senders_for_either_input() {
        for input in [taddr_input(), uuid_input()] {
            let p = parse_privacy_policy(Some("AllowRevealedSenders"), &input).unwrap();
            assert_eq!(p, PrivacyPolicy::AllowRevealedSenders);
        }
    }

    #[test]
    fn privacy_policy_accepts_linking_account_addresses_for_either_input() {
        for input in [taddr_input(), uuid_input()] {
            let p = parse_privacy_policy(Some("AllowLinkingAccountAddresses"), &input).unwrap();
            assert_eq!(p, PrivacyPolicy::AllowLinkingAccountAddresses);
        }
    }

    #[test]
    fn privacy_policy_rejects_full_privacy() {
        let err = parse_privacy_policy(Some("FullPrivacy"), &taddr_input()).unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }

    #[test]
    fn privacy_policy_rejects_no_privacy() {
        let err = parse_privacy_policy(Some("NoPrivacy"), &taddr_input()).unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }

    #[test]
    fn privacy_policy_rejects_unknown_string() {
        let err = parse_privacy_policy(Some("not-a-policy"), &taddr_input()).unwrap_err();
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
    }
}
