use std::{collections::HashSet, convert::Infallible, fmt, num::NonZeroU32};

use abscissa_core::Application;
use jsonrpsee::core::JsonValue;
use jsonrpsee::{core::RpcResult, types::ErrorObjectOwned};
use sapling::zip32::DiversifiableFullViewingKey;
use schemars::JsonSchema;
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use transparent::{
    address::TransparentAddress,
    bundle::{Authorization, Bundle},
};
use zcash_address::{
    ZcashAddress,
    unified::{self, PqP2shReceiver},
};
use zcash_client_backend::{
    data_api::{
        Account as _, AccountPurpose, AccountSource, WalletRead, Zip32Derivation,
        wallet::{
            ConfirmationsPolicy,
            input_selection::{GreedyInputSelector, SpendPolicy, TransparentSpendPolicy},
            propose_transfer,
        },
    },
    fees::{
        DustOutputPolicy, StandardFeeRule, TransparentChangePolicy,
        standard::MultiOutputChangeStrategy,
    },
    proposal::{MaxTransactionSize, Proposal, Step},
    wallet::TransparentAddressSource,
    zip321::{Payment, TransactionRequest},
};
use zcash_client_sqlite::{AccountUuid, ReceivedNoteId, wallet::Account};
use zcash_keys::keys::transparent::{AccountPubKey, pq::output_receiver};
use zcash_keys::{
    address::{Address, TransparentReceiver, UnifiedAddress},
    keys::{UnifiedFullViewingKey, UnifiedSpendingKey},
};
use zcash_primitives::transaction::Transaction;
use zcash_protocol::{
    PoolType, ShieldedPool, TxId,
    consensus::{self, NetworkUpgrade},
    memo::MemoBytes,
    value::{MAX_MONEY, Zatoshis},
};
use zip32::fingerprint::SeedFingerprint;

use crate::{
    components::{chain::Chain, database::DbConnection, keystore::KeyStore},
    fl,
    network::Network,
    prelude::APP,
};

use super::{
    server::LegacyCode,
    utils::{
        ZCASH_LEGACY_ACCOUNT, ensure_account_level_derivation, ensure_wallet_is_unlocked,
        zatoshis_from_value,
    },
};

mod action_limit;
mod dust;
mod privacy;
mod step_pools;
mod steps;
mod transparent_outputs;

use dust::{PQ_DUST_THRESHOLD, TRANSPARENT_DUST_THRESHOLD};
use privacy::StepFlows;
pub(super) use privacy::{IncompatiblePrivacyPolicy, PrivacyPolicy, all_shielded_pools};
use step_pools::{StepPools, breaks_sapling_deposit_rule};
use steps::{PaymentError, StepError, transparent_payments, verify_each_step};
use transparent_outputs::{RecordedSource, TransparentOutputError, account_for_outputs};

// `deny_unknown_fields` matches `zcashd`, which rejects unknown keys in the
// amounts objects. Silently ignoring them is dangerous for a payment API: a
// misspelled `memo` key would send the payment without its memo.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AmountParameter {
    /// A taddr, zaddr, or Unified Address.
    address: String,

    /// The numeric amount in ZEC.
    amount: JsonValue,

    /// If the address is a zaddr, raw data represented in hexadecimal string format. If
    /// the output is being sent to a transparent address, it’s an error to include this
    /// field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memo: Option<String>,
}

impl AmountParameter {
    pub fn address(&self) -> &String {
        &self.address
    }

    pub fn amount(&self) -> &JsonValue {
        &self.amount
    }

    pub fn memo(&self) -> &Option<String> {
        &self.memo
    }
}

/// Parses an array of output amounts into a ZIP 321 transaction request.
///
/// Rejects an empty array, duplicate recipient addresses, malformed addresses, dust
/// outputs to transparent recipients, and total output value overflow.
pub(super) fn build_request(amounts: &[AmountParameter]) -> RpcResult<TransactionRequest> {
    if amounts.is_empty() {
        return Err(
            LegacyCode::InvalidParameter.with_static("Invalid parameter, amounts array is empty.")
        );
    }

    let mut recipient_addrs = HashSet::new();
    let mut payments = vec![];
    let mut total_out = Zatoshis::ZERO;

    for amount in amounts {
        let addr: ZcashAddress = amount.address().parse().map_err(|_| {
            LegacyCode::InvalidParameter.with_message(format!(
                "Invalid parameter, unknown address format: {}",
                amount.address(),
            ))
        })?;

        if !recipient_addrs.insert(addr.clone()) {
            return Err(LegacyCode::InvalidParameter.with_message(format!(
                "Invalid parameter, duplicated recipient address: {}",
                amount.address(),
            )));
        }

        let memo = amount.memo().as_deref().map(parse_memo).transpose()?;
        let value = zatoshis_from_value(amount.amount())?;

        if let Some(threshold) = dust_threshold(&addr)?
            && value < threshold
        {
            return Err(LegacyCode::InvalidParameter.with_message(format!(
                "Invalid parameter, amount {} zatoshis to transparent recipient {} is below the dust threshold of {} zatoshis",
                u64::from(value),
                amount.address(),
                u64::from(threshold),
            )));
        }

        let payment = Payment::new(addr, Some(value), memo, None, None, vec![]).map_err(|e| {
            LegacyCode::InvalidParameter.with_static(match e {
                zcash_client_backend::zip321::PaymentError::TransparentMemo => {
                    "Cannot send memo to transparent recipient"
                }
                zcash_client_backend::zip321::PaymentError::ZeroValuedTransparentOutput => {
                    "Cannot send zero-valued output to transparent recipient"
                }
                zcash_client_backend::zip321::PaymentError::SproutAddress => {
                    "Sending funds into the Sprout pool is no longer supported."
                }
            })
        })?;

        payments.push(payment);
        total_out = (total_out + value)
            .ok_or_else(|| LegacyCode::InvalidParameter.with_static("Value too large"))?;
    }

    TransactionRequest::new(payments).map_err(|e| {
        // TODO: Map errors to `zcashd` shape.
        LegacyCode::InvalidParameter.with_message(format!("Invalid payment request: {e}"))
    })
}

/// Returns the value below which the node calls the output that pays `addr` dust.
///
/// Returns `None` if the payment makes a shielded output, which has no dust rule.
fn dust_threshold(addr: &ZcashAddress) -> RpcResult<Option<Zatoshis>> {
    if !addr.is_transparent_only() {
        return Ok(None);
    }
    let addr = addr
        .clone()
        .convert::<Address>()
        .map_err(|e| LegacyCode::InvalidParameter.with_message(e.to_string()))?;
    Ok(Some(match addr {
        Address::Unified(ua) if only_pq_receiver_payable(&ua) => PQ_DUST_THRESHOLD,
        _ => TRANSPARENT_DUST_THRESHOLD,
    }))
}

/// Maps the optional `minconf` JSON-RPC argument onto a [`ConfirmationsPolicy`],
/// falling back to the wallet's configured policy when absent.
///
/// `minconf = 0` permits spending unconfirmed (trusted) funds; any other value
/// requires that many confirmations for trusted and untrusted TXOs alike.
pub(super) fn confirmations_policy_for_minconf(
    minconf: Option<u32>,
) -> RpcResult<ConfirmationsPolicy> {
    match minconf {
        Some(minconf) => Ok(NonZeroU32::new(minconf).map_or(
            ConfirmationsPolicy::new_symmetrical(NonZeroU32::MIN, true),
            |c| ConfirmationsPolicy::new_symmetrical(c, false),
        )),
        None => {
            APP.config().builder.confirmations_policy().map_err(|_| {
                LegacyCode::Wallet.with_message(fl!("err-confirmations-policy-invalid"))
            })
        }
    }
}

/// The sources of funds a transfer from `source` may draw upon.
///
/// Spending from a bare transparent address draws only on that address's UTXOs: the funds are
/// already public, and confining selection to the named address avoids linking it to the
/// account's other transparent receivers. Every other source stays shielded-only, so a
/// shielded send can never silently reach into transparent funds.
///
/// A shielded source selects inputs only from the value pools its receivers name, as the
/// `z_sendmany` documentation promises: a bare Sapling address or a Sapling-only unified
/// address does not reach into the account's Orchard notes, and an Orchard-only unified
/// address does not reach into its Sapling notes. An Orchard receiver corresponds to both
/// the Orchard pool and the Ironwood pool: once Ironwood is active, payments to Orchard
/// receivers are accounted to the Ironwood bundle, so an Orchard-receiver source must be
/// able to draw on both. A unified address's transparent receiver deliberately does *not*
/// permit transparent spending (see above).
///
/// Coinbase UTXOs are excluded: `TransparentSpendPolicy` defaults to
/// `CoinbasePolicy::NonCoinbase`, and consensus requires coinbase to be spent to a single
/// shielded output, which is `z_shieldcoinbase`'s job.
///
/// The privacy policy deliberately does not narrow this: the selector returns its best
/// proposal, and [`enforce_privacy_policy`] rejects it afterwards if it leaks more than the
/// caller permitted.
pub(super) fn spend_policy_for(source: &Address) -> SpendPolicy {
    /// The pools an Orchard receiver's funds can live in.
    const ORCHARD_RECEIVER_POOLS: [ShieldedPool; 2] =
        [ShieldedPool::Orchard, ShieldedPool::Ironwood];

    match source {
        Address::Transparent(taddr) => SpendPolicy::shielded_pools([])
            .with_transparent(TransparentSpendPolicy::from_one_address(*taddr)),
        Address::Sapling(_) => SpendPolicy::shielded_pools([ShieldedPool::Sapling]),
        Address::Unified(ua) => SpendPolicy::shielded_pools(
            ua.sapling()
                .is_some()
                .then_some(ShieldedPool::Sapling)
                .into_iter()
                .chain(
                    ua.orchard()
                        .is_some()
                        .then_some(ORCHARD_RECEIVER_POOLS)
                        .into_iter()
                        .flatten(),
                ),
        ),
        // A TEX address (ZIP 320) names transparent funds held by a counterparty and
        // cannot correspond to a wallet account, so no spend policy applies; account
        // resolution rejects it before this is consulted. Named explicitly (rather
        // than `_`) so that a future `Address` variant is a compile error here
        // instead of silently receiving an empty spend policy.
        Address::Tex(_) => SpendPolicy::shielded_pools([]),
    }
}

/// Whether change may be returned to the transparent pool.
///
/// Permitted exactly when `spend_policy` can spend transparent funds in the first place, which
/// keeps a fully transparent send transparent end to end rather than sweeping its change into a
/// shielded pool. A shielded send therefore cannot acquire a transparent change output by this
/// route.
///
/// The change strategy independently enforces the same thing (it emits transparent change only
/// when the transaction's net flows are fully transparent, i.e. it has no shielded input or
/// output at all), but that is its invariant, not ours.
pub(super) fn transparent_change_policy_for(spend_policy: &SpendPolicy) -> TransparentChangePolicy {
    match spend_policy.transparent() {
        Some(_) => TransparentChangePolicy::TransparentChangeAllowed,
        None => TransparentChangePolicy::ShieldChange,
    }
}

/// Validates the recipients against the privacy policy, proposes a transfer, and
/// enforces both the privacy policy and the configured Orchard action limit on the
/// resulting proposal.
///
/// Shared by the JSON-RPC methods that build a transaction from a
/// [`TransactionRequest`] (`z_sendmany`, `pczt_create`).
pub(super) fn propose_and_check(
    wallet: &mut DbConnection,
    params: &Network,
    account_id: AccountUuid,
    request: TransactionRequest,
    privacy_policy: PrivacyPolicy,
    confirmations_policy: ConfirmationsPolicy,
    spend_policy: &SpendPolicy,
) -> RpcResult<Proposal<StandardFeeRule, ReceivedNoteId>> {
    // TODO: Fetch the real maximums within the account so we can detect correctly.
    //       https://github.com/zcash/zallet/issues/257
    let mut max_sapling_available = Zatoshis::const_from_u64(MAX_MONEY);
    let mut max_orchard_available = Zatoshis::const_from_u64(MAX_MONEY);

    for payment in request.payments().values() {
        let value = payment
            .amount()
            .expect("Every payment built by `build_request` has an amount");

        match Address::try_from_zcash_address(params, payment.recipient_address().clone()) {
            Err(e) => return Err(LegacyCode::InvalidParameter.with_message(e.to_string())),
            Ok(Address::Transparent(_) | Address::Tex(_)) => {
                if !privacy_policy.allow_revealed_recipients() {
                    return Err(IncompatiblePrivacyPolicy::TransparentRecipient.into());
                }
            }
            Ok(Address::Sapling(_)) => {
                match (
                    privacy_policy.allow_revealed_amounts(),
                    max_sapling_available - value,
                ) {
                    (false, None) => {
                        return Err(IncompatiblePrivacyPolicy::RevealingShieldedAmount(
                            ShieldedPool::Sapling,
                        )
                        .into());
                    }
                    (false, Some(rest)) => max_sapling_available = rest,
                    (true, _) => (),
                }
            }
            Ok(Address::Unified(ua)) => {
                // Input selection refuses this too, but with an error that does not name
                // the recipient or the reason.
                if only_pq_receiver_payable(&ua) && !pq_receivers_payable(wallet, params)? {
                    return Err(LegacyCode::InvalidParameter.with_message(fl!(
                        "err-pq-receiver-before-nu8",
                        address = payment.recipient_address().encode(),
                    )));
                }
                match (
                    privacy_policy.allow_revealed_amounts(),
                    (
                        ua.receiver_types().contains(&unified::Typecode::ORCHARD),
                        max_orchard_available - value,
                    ),
                    (
                        ua.receiver_types().contains(&unified::Typecode::SAPLING),
                        max_sapling_available - value,
                    ),
                ) {
                    // The preferred receiver is Orchard, and we either allow revealed
                    // amounts or have sufficient Orchard funds available to avoid it.
                    (true, (true, _), _) => (),
                    (false, (true, Some(rest)), _) => max_orchard_available = rest,

                    // The preferred receiver is Sapling, and we either allow revealed
                    // amounts or have sufficient Sapling funds available to avoid it.
                    (true, _, (true, _)) => (),
                    (false, _, (true, Some(rest))) => max_sapling_available = rest,

                    // We need to reveal something in order to make progress.
                    _ => {
                        if privacy_policy.allow_revealed_recipients() {
                            // Nothing to do here.
                        } else if privacy_policy.allow_revealed_amounts() {
                            return Err(IncompatiblePrivacyPolicy::TransparentReceiver.into());
                        } else {
                            return Err(IncompatiblePrivacyPolicy::RevealingReceiverAmounts.into());
                        }
                    }
                }
            }
        }
    }

    let transparent_change_policy = transparent_change_policy_for(spend_policy);

    // Where shielded change goes when the transaction has no shielded flows to infer a pool
    // from. A transaction that does have shielded flows ignores this and keeps its change in
    // the pool it is already using.
    //
    // This stays Orchard rather than Ironwood: the change strategy promotes it to Ironwood
    // itself once NU6.3 is active (the turnstile forbids value from entering the Orchard
    // pool, so change out of a purely transparent transaction has to land in Ironwood), and
    // it does so against the transaction's target height, which is not known here. Naming
    // Ironwood outright would instead send change to a pool that does not exist yet on a
    // chain where NU6.3 has not activated.
    let fallback_change_pool = ShieldedPool::Orchard;

    // Shielded change is split across several notes, per the wallet's note-management
    // configuration, so the account keeps a usable set of denominations.
    let split_policy = APP.config().note_management.split_policy();

    // Change too small to be worth its own output is added to the fee instead.
    let dust_output_policy = DustOutputPolicy::default();

    // No memo is attached to change. A change memo would force the change into a shielded
    // pool, since a transparent output cannot carry one.
    let change_memo = None;

    let change_strategy = MultiOutputChangeStrategy::new(
        StandardFeeRule::Zip317,
        change_memo,
        fallback_change_pool,
        dust_output_policy,
        split_policy,
    )
    .with_transparent_change_policy(transparent_change_policy);

    let input_selector = GreedyInputSelector::new();

    let proposal = propose_transfer::<_, _, _, _, Infallible>(
        wallet,
        params,
        account_id,
        &input_selector,
        &change_strategy,
        request,
        confirmations_policy,
        spend_policy,
        // A larger transaction can be valid in a block, but nodes following ZIP 273 refuse
        // to relay it.
        MaxTransactionSize::ZIP_273_DEFAULT,
        // Inputs are not locked: the proposal is built, signed and stored within this
        // operation, and Zallet exposes no RPC by which a caller could release a lock
        // left behind by an operation that failed partway through.
        //
        // A PCZT breaks that assumption — `pczt_create` returns the proposal's inputs to
        // the caller and the transaction is finished later, or never — but there is still
        // no way to release a lock, so locking here would strand notes rather than protect
        // them. `pczt_extract` records the transaction, which is what marks them spent.
        None,
        // Do not request a specific transaction version; building falls back to the version
        // implied by the target height.
        None,
    )
    // TODO: Map errors to `zcashd` shape.
    .map_err(|e| {
        LegacyCode::Wallet
            .with_message(fl!("err-propose-transaction-failed", error = e.to_string()))
    })?;

    check_sapling_pool_deposit(params, &proposal)?;
    enforce_privacy_policy(&proposal, privacy_policy)?;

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

    Ok(proposal)
}

/// Reads the pools that a proposal step spends from and pays into.
fn step_pools<NoteRef>(step: &Step<NoteRef>) -> StepPools<TransparentReceiver> {
    StepPools {
        transparent_inputs: step
            .transparent_inputs()
            .iter()
            .map(|input| input.recipient())
            .collect(),
        spends_prior_step: !step.prior_step_inputs().is_empty(),
        spent_notes: step
            .shielded_inputs()
            .iter()
            .flat_map(|inputs| inputs.notes())
            .map(|note| note.note().pool())
            .collect(),
        payments: step.payment_pools().values().copied().collect(),
        change: step
            .balance()
            .proposed_change()
            .iter()
            .map(|change| change.output_pool())
            .collect(),
    }
}

/// Reads from a proposal step the facts that decide what the step reveals.
fn step_flows<NoteRef>(step: &Step<NoteRef>) -> StepFlows {
    step_pools(step).flows()
}

/// Returns whether the only receiver of `ua` that a payment could use is a post-quantum
/// P2SH receiver.
fn only_pq_receiver_payable(ua: &UnifiedAddress) -> bool {
    !ua.receiver_types().contains(&unified::Typecode::ORCHARD)
        && !ua.receiver_types().contains(&unified::Typecode::SAPLING)
        && ua
            .transparent()
            .is_some_and(|receiver| !receiver.is_legacy())
}

/// Returns whether a transaction built now could pay a post-quantum P2SH receiver, which
/// consensus allows from NU8.
///
/// Returns `true` when the wallet does not know the chain tip, leaving that to be
/// reported by input selection.
fn pq_receivers_payable(wallet: &DbConnection, params: &Network) -> RpcResult<bool> {
    let target_height = wallet
        .get_target_and_anchor_heights(NonZeroU32::MIN)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        .map(|(target_height, _)| target_height);
    Ok(target_height.is_none_or(|height| pq_receivers_payable_at(params, height.into())))
}

/// Returns whether a transaction targeting `target_height` may pay a post-quantum P2SH
/// receiver.
fn pq_receivers_payable_at<P: consensus::Parameters>(
    params: &P,
    target_height: consensus::BlockHeight,
) -> bool {
    params.is_nu_active(NetworkUpgrade::Nu8, target_height)
}

pub(super) fn enforce_privacy_policy<FeeRuleT, NoteRef>(
    proposal: &Proposal<FeeRuleT, NoteRef>,
    privacy_policy: PrivacyPolicy,
) -> Result<(), IncompatiblePrivacyPolicy> {
    privacy::enforce_policy(proposal.steps().iter().map(step_flows), privacy_policy)
}

/// Returns the privacy policy required to execute the given proposal.
///
/// This is the inverse of [`enforce_privacy_policy`]: rather than checking a caller-supplied
/// policy against the information a proposal would leak, it computes the strictest
/// [`PrivacyPolicy`] that still permits the proposal. Any policy that
/// [`PrivacyPolicy::is_compatible_with`] the returned value is sufficient to execute the
/// transaction; the returned value is itself the strictest such policy.
///
/// Both directions read the same per-step classification from
/// [`StepFlows::requirement`], so `enforce_privacy_policy(proposal, p)` succeeds exactly
/// when `p.is_compatible_with(required_privacy_policy(proposal))`.
///
/// This reports the privacy implications of a proposed transaction without requiring the
/// caller to commit to a policy up front.
pub(super) fn required_privacy_policy<FeeRuleT, NoteRef>(
    proposal: &Proposal<FeeRuleT, NoteRef>,
) -> PrivacyPolicy {
    privacy::required_policy(proposal.steps().iter().map(step_flows))
}

/// A proposal step that would create a Sapling output while spending value from outside the
/// Sapling pool, which [ZIP 219] forbids a wallet from constructing once NU8 is active.
///
/// [ZIP 219]: https://zips.z.cash/zip-0219
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SaplingPoolDeposit;

impl From<SaplingPoolDeposit> for ErrorObjectOwned {
    fn from(_: SaplingPoolDeposit) -> Self {
        LegacyCode::InvalidParameter.with_message(fl!("err-sapling-pool-deposit"))
    }
}

/// Checks that no step of the proposal would have the wallet add value to the Sapling pool
/// once NU8 is active at the proposal's target height.
///
/// [ZIP 219] makes the Sapling pool withdrawal-only from NU8: from activation a wallet must
/// not construct a transaction that adds value to the Sapling pool. Rather than compare
/// values, this enforces the shape that rule reduces to for a wallet-built transaction — a
/// step is rejected when it both creates a Sapling output and draws on an input from outside
/// the Sapling pool:
///
/// - A **Sapling output** is any payment routed to the Sapling pool or any change returned
///   to it, whatever its value: a zero-value memo-only payment to a Sapling receiver still
///   creates one, so this does not filter on amount.
/// - An **outside input** is a transparent input, a shielded input note in another pool, or
///   an output carried in from a prior step.
///
/// A step that spends only Sapling notes into Sapling outputs is a pure Sapling-to-Sapling
/// transfer and stays valid, as does any step with no Sapling output at all (a withdrawal,
/// or a transaction that does not touch Sapling). Note that this is stricter than the
/// consensus value rule: a step whose Sapling spends would cover its Sapling outputs is
/// still rejected if it also spends from another pool.
///
/// The transaction builder enforces the consensus rule itself, but only after the caller has
/// been handed an operation and the proofs are underway, and its error does not say what to
/// change. This rejects the proposal up front with an error naming the rule and the fix.
///
/// [ZIP 219]: https://zips.z.cash/zip-0219
pub(super) fn check_sapling_pool_deposit<P, FeeRuleT, NoteRef>(
    params: &P,
    proposal: &Proposal<FeeRuleT, NoteRef>,
) -> Result<(), SaplingPoolDeposit>
where
    P: consensus::Parameters,
{
    let nu8_active = params.is_nu_active(NetworkUpgrade::Nu8, proposal.min_target_height().into());

    if breaks_sapling_deposit_rule(nu8_active, proposal.steps().iter().map(step_pools)) {
        Err(SaplingPoolDeposit)
    } else {
        Ok(())
    }
}

/// A shielded pool in which a proposal step exceeds the per-pool action limit.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ShieldedActionLimitExceeded {
    pub(super) pool: ShieldedPool,
    pub(super) count: usize,
    /// Which side of the pool's bundle exceeds the limit: `"inputs"`, `"outputs"`, or
    /// `"actions"` when both do.
    pub(super) kind: &'static str,
}

/// Checks every step of the proposal against the per-pool action limit.
///
/// The limit applies per shielded pool: each pool's spends and outputs bound the memory
/// needed to prove and construct that pool's part of the transaction.
pub(super) fn check_shielded_action_limits<FeeRuleT, NoteRef>(
    proposal: &Proposal<FeeRuleT, NoteRef>,
    limit: usize,
) -> Result<(), ShieldedActionLimitExceeded> {
    for step in proposal.steps() {
        for pool in all_shielded_pools() {
            let spends = step
                .shielded_inputs()
                .iter()
                .flat_map(|inputs| inputs.notes())
                .filter(|note| note.note().pool() == pool)
                .count();

            let outputs = step
                .payment_pools()
                .values()
                .filter(|payment_pool| **payment_pool == PoolType::Shielded(pool))
                .count()
                + step
                    .balance()
                    .proposed_change()
                    .iter()
                    .filter(|change| change.output_pool() == PoolType::Shielded(pool))
                    .count();

            if let Some((count, kind)) = action_limit::exceeded(spends, outputs, limit) {
                return Err(ShieldedActionLimitExceeded { pool, count, kind });
            }
        }
    }

    Ok(())
}

/// Parses the optional `privacy_policy` JSON-RPC argument into a [`PrivacyPolicy`],
/// defaulting to [`PrivacyPolicy::FullPrivacy`] when absent and rejecting the unsupported
/// `"LegacyCompat"` policy.
pub(super) fn parse_privacy_policy(privacy_policy: Option<&str>) -> RpcResult<PrivacyPolicy> {
    match privacy_policy {
        Some("LegacyCompat") => {
            Err(LegacyCode::InvalidParameter.with_message(fl!("err-privacy-policy-legacy-compat")))
        }
        Some(s) => PrivacyPolicy::from_str(s).ok_or_else(|| {
            LegacyCode::InvalidParameter.with_message(fl!("err-privacy-policy-unknown", policy = s))
        }),
        None => Ok(PrivacyPolicy::FullPrivacy),
    }
}

impl From<IncompatiblePrivacyPolicy> for ErrorObjectOwned {
    fn from(e: IncompatiblePrivacyPolicy) -> Self {
        LegacyCode::InvalidParameter.with_message(match e {
            IncompatiblePrivacyPolicy::NoPrivacy => fl!(
                "err-privpol-no-privacy-not-allowed",
                parameter = "privacyPolicy",
                policy = "NoPrivacy"
            ),
            IncompatiblePrivacyPolicy::LinkingAccountAddresses => format!(
                "{} {}",
                fl!("err-privpol-linking-addrs-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowLinkingAccountAddresses"
                )
            ),
            IncompatiblePrivacyPolicy::FullyTransparent => format!(
                "{} {}",
                fl!("err-privpol-fully-transparent-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowFullyTransparent"
                )
            ),
            IncompatiblePrivacyPolicy::TransparentSender => format!(
                "{} {}",
                fl!("err-privpol-transparent-sender-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedSenders"
                )
            ),
            IncompatiblePrivacyPolicy::TransparentRecipient => format!(
                "{} {}",
                fl!("err-privpol-transparent-recipient-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedRecipients"
                )
            ),
            IncompatiblePrivacyPolicy::TransparentChange => format!(
                "{} {}",
                fl!("err-privpol-transparent-change-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedRecipients"
                )
            ),
            IncompatiblePrivacyPolicy::TransparentReceiver => format!(
                "{} {}",
                fl!("err-privpol-transparent-receiver-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedRecipients"
                )
            ),
            IncompatiblePrivacyPolicy::RevealingShieldedAmount(pool) => format!(
                "{} {}",
                fl!(
                    "err-privpol-revealing-amount-not-allowed",
                    pool = PoolType::Shielded(pool).to_string()
                ),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedAmounts"
                )
            ),
            IncompatiblePrivacyPolicy::RevealingReceiverAmounts => format!(
                "{} {}",
                fl!("err-privpol-revealing-receiver-amounts-not-allowed"),
                fl!(
                    "rec-privpol-privacy-weakening",
                    parameter = "privacyPolicy",
                    policy = "AllowRevealedAmounts"
                )
            ),
        })
    }
}

/// Maximum decoded memo size in bytes, matching [`MemoBytes::from_bytes`].
const MAX_MEMO_BYTES: usize = 512;

pub(super) fn parse_memo(memo_hex: &str) -> RpcResult<MemoBytes> {
    if memo_hex.len() > MAX_MEMO_BYTES * 2 {
        return Err(LegacyCode::InvalidParameter
            .with_static("Invalid parameter, memo is longer than the maximum allowed 512 bytes."));
    }

    let memo_bytes = hex::decode(memo_hex).map_err(|_| {
        LegacyCode::InvalidParameter
            .with_static("Invalid parameter, expected memo data in hexadecimal format.")
    })?;

    MemoBytes::from_bytes(&memo_bytes).map_err(|_| {
        LegacyCode::InvalidParameter
            .with_static("Invalid parameter, memo is longer than the maximum allowed 512 bytes.")
    })
}

#[cfg(test)]
mod amount_parameter_tests {
    use super::AmountParameter;

    #[test]
    fn accepts_the_known_keys() {
        for json in [
            r#"{"address": "taddr", "amount": 1}"#,
            r#"{"address": "zaddr", "amount": "0.5", "memo": "00"}"#,
        ] {
            serde_json::from_str::<AmountParameter>(json).expect("known keys parse");
        }
    }

    /// An unknown key must be rejected, as in `zcashd`: silently ignoring one
    /// means a misspelled `memo` sends the payment without its memo.
    #[test]
    fn rejects_an_unknown_key() {
        let err = match serde_json::from_str::<AmountParameter>(
            r#"{"address": "zaddr", "amount": 1, "memmo": "00"}"#,
        ) {
            Ok(_) => panic!("unknown key should be rejected"),
            Err(e) => e,
        };
        assert!(err.to_string().contains("memmo"), "{err}");
    }
}

#[cfg(test)]
mod parse_memo_tests {
    use super::*;
    use jsonrpsee::types::ErrorObject;

    fn invalid_parameter_message(err: ErrorObject<'_>) -> String {
        err.message().to_string()
    }

    #[test]
    fn parse_memo_accepts_max_length_hex() {
        let memo_hex = "00".repeat(MAX_MEMO_BYTES);
        assert!(parse_memo(&memo_hex).is_ok());
    }

    #[test]
    fn parse_memo_rejects_overlong_hex_before_decode() {
        let memo_hex = "00".repeat(MAX_MEMO_BYTES + 1);
        let err = parse_memo(&memo_hex).expect_err("overlong memo should be rejected");
        assert_eq!(
            invalid_parameter_message(err),
            "Invalid parameter, memo is longer than the maximum allowed 512 bytes."
        );
    }

    #[test]
    fn parse_memo_rejects_invalid_hex() {
        let err = parse_memo("not-hex").expect_err("invalid hex should be rejected");
        assert_eq!(
            invalid_parameter_message(err),
            "Invalid parameter, expected memo data in hexadecimal format."
        );
    }
}

#[cfg(test)]
mod legacy_pool_tests {
    use proptest::prelude::*;
    use zip32::{AccountId, fingerprint::SeedFingerprint};

    use super::{ZCASH_LEGACY_ACCOUNT, Zip32Derivation, is_legacy_pool_account};

    /// Arbitrary fingerprint shared by the legacy pool and child key.
    const TEST_SEED_FINGERPRINT: [u8; 32] = [1; 32];

    /// The first hardened child of the reserved legacy Sapling account.
    const LEGACY_CHILD_INDEX: u32 = 0;

    #[test]
    fn legacy_sapling_child_is_not_legacy_pool() {
        let seed_fp = SeedFingerprint::from_bytes(TEST_SEED_FINGERPRINT);
        let account_index = AccountId::try_from(ZCASH_LEGACY_ACCOUNT).unwrap();

        let parent = Zip32Derivation::new(seed_fp, account_index, None);
        let child = Zip32Derivation::new(
            seed_fp,
            account_index,
            Some(LEGACY_CHILD_INDEX.try_into().unwrap()),
        );

        assert!(is_legacy_pool_account(&parent, &seed_fp));
        assert!(!is_legacy_pool_account(&child, &seed_fp));
    }

    /// A ZIP 32 account index that is not the legacy one. Indices are non-hardened, so they
    /// occupy the low 31 bits, and the legacy index is the largest of them.
    fn arb_regular_account_index() -> impl Strategy<Value = u32> {
        0u32..ZCASH_LEGACY_ACCOUNT
    }

    proptest! {
        /// The legacy pool is one account of one seed: the account at the legacy ZIP 32
        /// index, derived from the seed the operator named. Nothing else may be spent as
        /// `ANY_TADDR`, since every other account is a separate pool of funds under Zallet's
        /// semantics.
        ///
        /// Established over arbitrary seeds and arbitrary regular account indices, rather
        /// than a hardcoded pair, so it holds for whatever seed a wallet actually carries.
        #[test]
        fn legacy_pool_is_only_the_named_seeds_legacy_account(
            legacy_seed in any::<[u8; 32]>(),
            other_seed in any::<[u8; 32]>(),
            regular_index in arb_regular_account_index(),
        ) {
            // Two distinct `zcashd` wallets, hence two distinct seeds.
            prop_assume!(legacy_seed != other_seed);

            let legacy_seed_fp = SeedFingerprint::from_bytes(legacy_seed);
            let other_seed_fp = SeedFingerprint::from_bytes(other_seed);
            let legacy_index = AccountId::try_from(ZCASH_LEGACY_ACCOUNT)
                .expect("the legacy account index is a valid ZIP 32 account index");
            let regular_index = AccountId::try_from(regular_index)
                .expect("indices below the legacy one are valid ZIP 32 account indices");

            let derivation = |seed_fp, account_index| {
                Zip32Derivation::new(seed_fp, account_index, None)
            };

            prop_assert!(is_legacy_pool_account(
                &derivation(legacy_seed_fp, legacy_index),
                &legacy_seed_fp,
            ));

            // A regular account of the legacy seed is a pool of funds in its own right.
            prop_assert!(!is_legacy_pool_account(
                &derivation(legacy_seed_fp, regular_index),
                &legacy_seed_fp,
            ));

            // Another `zcashd` wallet's legacy account is not this wallet's legacy pool.
            prop_assert!(!is_legacy_pool_account(
                &derivation(other_seed_fp, legacy_index),
                &legacy_seed_fp,
            ));

            // And neither is any other account of that other wallet.
            prop_assert!(!is_legacy_pool_account(
                &derivation(other_seed_fp, regular_index),
                &legacy_seed_fp,
            ));
        }
    }
}

pub(super) fn get_account_for_address(
    wallet: &DbConnection,
    address: &Address,
) -> RpcResult<Account> {
    // A bare transparent address is generally not a wallet address in its own right: it is
    // a *receiver* of one of the account's unified addresses, so it never compares equal to
    // any `AddressInfo` in the scan below (those hold the whole UA). `find_account_for_address`
    // resolves an address through its receivers, so it maps such a taddr back to its owning
    // account; without it, a taddr `fromaddress` can never be spent from.
    if let Some(account_id) = wallet
        .find_account_for_address(wallet.params(), address)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
    {
        return Ok(wallet
            .get_account(account_id)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            .expect("present"));
    }

    // Fall back to scanning the account address lists, which also covers address kinds the
    // receiver index does not resolve.
    // TODO: Make this more efficient with a `WalletRead` method.
    //       https://github.com/zcash/librustzcash/issues/1944
    for account_id in wallet
        .get_account_ids()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
    {
        for address_info in wallet
            .list_addresses(account_id)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        {
            if address_info.address() == address {
                return Ok(wallet
                    .get_account(account_id)
                    .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                    .expect("present"));
            }
        }
    }

    Err(LegacyCode::InvalidAddressOrKey.with_message(fl!("err-from-address-no-payment-source")))
}

/// Where the key that signs for an account comes from.
// Only tests compare or print it: its Sapling variant holds a viewing key.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(super) enum SpendingKeySource {
    /// Derived from the seed the account's derivation names.
    Seed(Zip32Derivation),
    /// The standalone Sapling key stored for the account's own Sapling viewing key.
    StandaloneSapling(Box<DiversifiableFullViewingKey>),
}

/// Classifies an account by where its spending key comes from. `None` if the wallet
/// cannot sign for it.
///
/// A key imported with `z_importkey`, or held by `zcashd` outside a unified account, is not
/// an account-level key of the wallet's mnemonics: its account records no derivation, a
/// legacy child index, or the fingerprint of a legacy seed. Its key is the stored one, and
/// its viewing key holds that Sapling key alone. Any other account signs from the seed its
/// derivation names, or not at all.
pub(super) fn spending_key_source(
    source: &AccountSource,
    ufvk: Option<&UnifiedFullViewingKey>,
    mnemonic_seeds: &HashSet<SeedFingerprint>,
) -> Option<SpendingKeySource> {
    if matches!(
        source,
        AccountSource::Imported {
            purpose: AccountPurpose::ViewOnly,
            ..
        }
    ) {
        return None;
    }

    match (source.key_derivation(), ufvk.and_then(sapling_only_key)) {
        (Some(derivation), _)
            if derivation.legacy_address_index().is_none()
                && mnemonic_seeds.contains(derivation.seed_fingerprint()) =>
        {
            Some(SpendingKeySource::Seed(derivation.clone()))
        }
        (_, Some(dfvk)) => Some(SpendingKeySource::StandaloneSapling(Box::new(dfvk.clone()))),
        (derivation, None) => derivation.cloned().map(SpendingKeySource::Seed),
    }
}

/// The Sapling key of a viewing key that holds no Orchard or transparent key.
fn sapling_only_key(ufvk: &UnifiedFullViewingKey) -> Option<&DiversifiableFullViewingKey> {
    ufvk.sapling()
        .filter(|_| !ufvk.has_orchard() && ufvk.p2pkh().is_none() && ufvk.p2sh().is_none())
}

/// The spending key that signs for `account`.
///
/// The caller must not hold a wallet database connection: the keystore takes its own.
pub(super) async fn account_spending_key(
    keystore: &KeyStore,
    params: &Network,
    account: &Account,
) -> RpcResult<UnifiedSpendingKey> {
    let mnemonic_seeds = keystore
        .list_seed_fingerprints()
        .await
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    match spending_key_source(account.source(), account.ufvk(), &mnemonic_seeds) {
        Some(SpendingKeySource::Seed(derivation)) => {
            ensure_account_level_derivation(&derivation)?;
            let seed = match keystore.decrypt_seed(derivation.seed_fingerprint()).await {
                Ok(seed) => seed,
                Err(e) => {
                    // As for a stored key, a locked wallet answers that it is locked.
                    ensure_wallet_is_unlocked(keystore).await?;
                    return Err(LegacyCode::Database.with_message(e.to_string()));
                }
            };
            UnifiedSpendingKey::from_seed(params, seed.expose_secret(), derivation.account_index())
                .map_err(|e| LegacyCode::InvalidAddressOrKey.with_message(e.to_string()))
        }
        Some(SpendingKeySource::StandaloneSapling(dfvk)) => {
            match keystore
                .decrypt_standalone_sapling_key_for_dfvk(&dfvk)
                .await
            {
                Ok(Some(extsk)) => Ok(UnifiedSpendingKey::from_parts(None, Some(extsk), None)
                    .expect("a Sapling key is a valid spending key")),
                Ok(None) => Err(LegacyCode::InvalidAddressOrKey
                    .with_message(fl!("err-from-address-no-sapling-spending-key"))),
                Err(e) => {
                    // A locked wallet fails the lookup too: answer that as for any other
                    // key, not with how the lookup failed.
                    ensure_wallet_is_unlocked(keystore).await?;
                    Err(LegacyCode::Wallet.with_message(e.to_string()))
                }
            }
        }
        None => {
            Err(LegacyCode::InvalidAddressOrKey
                .with_message(fl!("err-from-address-no-payment-source")))
        }
    }
}

/// Refuses a proposal that spends transparent funds when `usk` has no transparent key:
/// an account that signs with its stored Sapling key can send only its Sapling funds.
pub(super) fn ensure_key_spends_inputs<FeeRuleT, NoteRef>(
    usk: &UnifiedSpendingKey,
    proposal: &Proposal<FeeRuleT, NoteRef>,
) -> RpcResult<()> {
    if usk.transparent().is_none()
        && proposal
            .steps()
            .iter()
            .any(|step| step.input_in_pool(PoolType::Transparent))
    {
        return Err(LegacyCode::InvalidAddressOrKey
            .with_message(fl!("err-from-address-sapling-funds-only")));
    }
    Ok(())
}

#[cfg(test)]
mod account_spending_key_tests {
    use std::collections::{BTreeMap, HashSet};

    use proptest::prelude::*;
    use sapling::zip32::ExtendedSpendingKey;
    use secrecy::ExposeSecret as _;
    use tempfile::tempdir;
    use zcash_client_backend::data_api::{
        Account as _, AccountBirthday, AccountPurpose, AccountSource, WalletRead as _,
        WalletWrite as _, Zip32Derivation, chain::ChainState,
    };
    use zcash_client_sqlite::AccountUuid;
    use zcash_keys::keys::{UnifiedFullViewingKey, UnifiedSpendingKey};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::{
        consensus::{H0, Network},
        constants::testnet::COIN_TYPE,
    };
    use zip32::{AccountId, ChildIndex, fingerprint::SeedFingerprint};

    use super::{SpendingKeySource, account_spending_key, spending_key_source};
    use crate::components::{
        database::Database,
        json_rpc::{
            server::LegacyCode, testing::import_legacy_sapling_child, utils::ZCASH_LEGACY_ACCOUNT,
        },
        keystore::{
            BackupStatus, KeyStore,
            testing::{
                keystore_and_database_with_config, locked_keystore_and_database, phrase, run_async,
            },
        },
    };

    /// The number of ZIP 32 account indices: they are hardened, so below 2^31.
    const ACCOUNT_INDICES: u32 = 1 << 31;

    /// The most mnemonics a wallet holds in these tests: none, one and two are the cases
    /// that matter, since a stored key must not depend on any seed.
    const MAX_MNEMONICS: usize = 2;

    /// The passphrase that locks the wallet in the lock test.
    const PASSPHRASE: &str = "correct horse battery staple";

    /// How long the lock test unlocks the wallet for, in seconds: longer than the test.
    const UNLOCK_SECONDS: u64 = 600;

    /// The Sapling key of ZIP 32 account `account` of `seed`, on the test network.
    fn sapling_key(seed: &[u8], account: u32) -> ExtendedSpendingKey {
        zcash_keys::keys::sapling::spending_key(
            seed,
            COIN_TYPE,
            AccountId::try_from(account).expect("a valid account"),
        )
        .expect("a valid key")
    }

    /// The Sapling-only viewing key that `z_importkey` and the migration give a key's
    /// account.
    fn sapling_only_ufvk(key: &ExtendedSpendingKey) -> UnifiedFullViewingKey {
        UnifiedSpendingKey::from_parts(None, Some(key.clone()), None)
            .expect("a Sapling key")
            .to_unified_full_viewing_key()
    }

    fn spending(derivation: Option<Zip32Derivation>) -> AccountPurpose {
        AccountPurpose::Spending { derivation }
    }

    fn birthday() -> AccountBirthday {
        AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None)
    }

    proptest! {
        #[test]
        fn spending_key_source_follows_the_account_kind(
            seed in any::<[u8; 32]>(),
            legacy_seed_fp in any::<[u8; 32]>(),
            account in 0..ACCOUNT_INDICES,
            child in 0..ACCOUNT_INDICES,
        ) {
            let mnemonic_fp = SeedFingerprint::from_seed(&seed).expect("a valid seed");
            let legacy_seed_fp = SeedFingerprint::from_bytes(legacy_seed_fp);
            prop_assume!(legacy_seed_fp != mnemonic_fp);
            let account = AccountId::try_from(account).expect("a valid account");
            let usk = UnifiedSpendingKey::from_seed(&Network::TestNetwork, &seed, account)
                .expect("a valid seed");
            let with_parts = |transparent, orchard| {
                UnifiedSpendingKey::from_parts(transparent, usk.sapling().cloned(), orchard)
                    .expect("a Sapling key")
                    .to_unified_full_viewing_key()
            };
            let full = usk.to_unified_full_viewing_key();
            let ufvk = with_parts(None, None);
            let with_orchard = with_parts(None, usk.orchard().cloned());
            let with_transparent = with_parts(usk.transparent().cloned(), None);
            let stored = || {
                Some(SpendingKeySource::StandaloneSapling(Box::new(
                    ufvk.sapling().expect("a Sapling key").clone(),
                )))
            };
            let seed_derivation = Zip32Derivation::new(mnemonic_fp, account, None);
            let legacy_child = Zip32Derivation::new(
                mnemonic_fp,
                AccountId::try_from(ZCASH_LEGACY_ACCOUNT).expect("a valid account"),
                Some(child.try_into().expect("a valid index")),
            );
            let mnemonics = HashSet::from([mnemonic_fp]);
            let no_mnemonics = HashSet::new();
            let imported = |purpose, key_source: Option<&str>| AccountSource::Imported {
                purpose,
                key_source: key_source.map(String::from),
            };
            let derived = AccountSource::Derived {
                derivation: seed_derivation.clone(),
                key_source: None,
            };

            let cases = [
                ("seed account", derived.clone(), Some(&full), &mnemonics),
                ("seed account without its mnemonic", derived, Some(&full), &no_mnemonics),
                (
                    "imported account at a seed account's index",
                    imported(spending(Some(seed_derivation.clone())), None),
                    Some(&ufvk),
                    &mnemonics,
                ),
                ("z_importkey key", imported(spending(None), None), Some(&ufvk), &mnemonics),
                (
                    "migrated standalone key",
                    imported(spending(None), Some("zcashd_sapling_key")),
                    Some(&ufvk),
                    &mnemonics,
                ),
                (
                    "migrated legacy child",
                    imported(spending(Some(legacy_child.clone())), Some("zcashd_sapling_key")),
                    Some(&ufvk),
                    &mnemonics,
                ),
                (
                    "migrated legacy seed key",
                    imported(
                        spending(Some(Zip32Derivation::new(legacy_seed_fp, account, None))),
                        Some("zcashd_sapling_key"),
                    ),
                    Some(&ufvk),
                    &mnemonics,
                ),
                (
                    "key with an Orchard key too",
                    imported(spending(None), None),
                    Some(&with_orchard),
                    &mnemonics,
                ),
                (
                    "key with a transparent key too",
                    imported(spending(None), None),
                    Some(&with_transparent),
                    &mnemonics,
                ),
                (
                    "legacy child with more than a Sapling key",
                    imported(spending(Some(legacy_child.clone())), None),
                    Some(&full),
                    &mnemonics,
                ),
                ("view-only", imported(AccountPurpose::ViewOnly, None), Some(&ufvk), &mnemonics),
                ("no viewing key", imported(spending(None), None), None, &mnemonics),
            ];
            let classified = cases
                .iter()
                .map(|(name, source, ufvk, mnemonics)| {
                    (*name, spending_key_source(source, *ufvk, mnemonics))
                })
                .collect::<Vec<_>>();
            prop_assert_eq!(
                classified,
                vec![
                    ("seed account", Some(SpendingKeySource::Seed(seed_derivation.clone()))),
                    (
                        "seed account without its mnemonic",
                        Some(SpendingKeySource::Seed(seed_derivation.clone())),
                    ),
                    (
                        "imported account at a seed account's index",
                        Some(SpendingKeySource::Seed(seed_derivation)),
                    ),
                    ("z_importkey key", stored()),
                    ("migrated standalone key", stored()),
                    ("migrated legacy child", stored()),
                    ("migrated legacy seed key", stored()),
                    ("key with an Orchard key too", None),
                    ("key with a transparent key too", None),
                    (
                        "legacy child with more than a Sapling key",
                        Some(SpendingKeySource::Seed(legacy_child)),
                    ),
                    ("view-only", None),
                    ("no viewing key", None),
                ]
            );
        }
    }

    /// Stores `key` in the keystore, as `z_importkey` and the migration do.
    async fn store_key(database: &Database, keystore: &KeyStore, key: &ExtendedSpendingKey) {
        let row = keystore.encrypt_standalone_sapling_key(key).await.unwrap();
        database
            .handle()
            .await
            .unwrap()
            .with_mut(|mut db| db.transactionally_with_extension(|_, ext| row.insert(ext)))
            .unwrap();
    }

    /// Imports `key`'s Sapling-only viewing key as an account with `purpose`.
    async fn import_account(
        database: &Database,
        name: &str,
        key: &ExtendedSpendingKey,
        purpose: AccountPurpose,
    ) -> AccountUuid {
        database
            .handle()
            .await
            .unwrap()
            .import_account_ufvk(name, &sapling_only_ufvk(key), &birthday(), purpose, None)
            .unwrap()
            .id()
    }

    /// What `account_spending_key` gives for the account `id`: the encoded viewing key of
    /// the spending key, and the account that viewing key belongs to; or the error's code
    /// and message.
    async fn spending_key_outcome(
        database: &Database,
        keystore: &KeyStore,
        id: AccountUuid,
    ) -> Result<(String, Option<AccountUuid>), (i32, String)> {
        let params = *database.params();
        let account = database
            .handle()
            .await
            .unwrap()
            .get_account(id)
            .unwrap()
            .expect("present");
        let ufvk = account_spending_key(keystore, &params, &account)
            .await
            .map_err(|e| (e.code(), e.message().to_owned()))?
            .to_unified_full_viewing_key();
        let owner = database
            .handle()
            .await
            .unwrap()
            .get_account_for_ufvk(&ufvk)
            .unwrap()
            .map(|account| account.id());
        Ok((
            ufvk.encode(&params).expect("a Sapling viewing key encodes"),
            owner,
        ))
    }

    /// What `account_spending_key` gives for an account that signs with `ufvk`.
    fn signs_with(
        database: &Database,
        ufvk: &UnifiedFullViewingKey,
        id: AccountUuid,
    ) -> Result<(String, Option<AccountUuid>), (i32, String)> {
        Ok((
            ufvk.encode(database.params())
                .expect("a Sapling viewing key encodes"),
            Some(id),
        ))
    }

    proptest! {
        // Each case opens a wallet database and stretches each mnemonic more than once.
        #![proptest_config(ProptestConfig::with_cases(8))]

        #[test]
        fn account_spending_key_is_the_accounts_own_key(
            seed in any::<[u8; 32]>(),
            lost_seed in any::<[u8; 32]>(),
            entropies in proptest::collection::vec(any::<[u8; 32]>(), 0..=MAX_MNEMONICS),
            child in 0..ACCOUNT_INDICES,
        ) {
            prop_assume!(entropies.iter().collect::<HashSet<_>>().len() == entropies.len());
            prop_assume!(lost_seed != seed);
            let datadir = tempdir().unwrap();
            run_async(|| async {
                let (keystore, database) =
                    keystore_and_database_with_config(&datadir, None, |_| {}).await;
                let mut accounts = BTreeMap::new();
                let mut expected = BTreeMap::new();

                let mut mnemonic_seeds = vec![];
                for (i, entropy) in entropies.iter().enumerate() {
                    let fp = keystore
                        .encrypt_and_store_mnemonic(phrase(*entropy), BackupStatus::Confirmed)
                        .await
                        .unwrap();
                    let mnemonic_seed = keystore.decrypt_seed(&fp).await.unwrap();
                    let name = format!("seed account {i}");
                    let (id, usk) = database
                        .handle()
                        .await
                        .unwrap()
                        .create_account(&name, &mnemonic_seed, &birthday(), None)
                        .unwrap();
                    // Its own Sapling key imported with `z_importkey` does not replace the
                    // key derived from its mnemonic.
                    store_key(&database, &keystore, usk.sapling().expect("a Sapling key")).await;
                    let ufvk = usk.to_unified_full_viewing_key();
                    expected.insert(name.clone(), signs_with(&database, &ufvk, id));
                    accounts.insert(name, id);
                    mnemonic_seeds.push(mnemonic_seed);
                }
                // A second account of a mnemonic signs as itself, not as the first.
                if let Some(mnemonic_seed) = mnemonic_seeds.first() {
                    let (id, usk) = database
                        .handle()
                        .await
                        .unwrap()
                        .create_account("second seed account", mnemonic_seed, &birthday(), None)
                        .unwrap();
                    let ufvk = usk.to_unified_full_viewing_key();
                    expected.insert("second seed account".into(), signs_with(&database, &ufvk, id));
                    accounts.insert("second seed account".into(), id);
                }

                // A seed account whose mnemonic is missing signs from its seed or not at
                // all, even with its own Sapling key stored.
                let lost_seed = secrecy::SecretVec::new(lost_seed.to_vec());
                let (id, usk) = database
                    .handle()
                    .await
                    .unwrap()
                    .create_account(
                        "seed account without its mnemonic",
                        &lost_seed,
                        &birthday(),
                        None,
                    )
                    .unwrap();
                store_key(&database, &keystore, usk.sapling().expect("a Sapling key")).await;
                let lost_fp =
                    SeedFingerprint::from_seed(lost_seed.expose_secret()).expect("a valid seed");
                let missing = keystore
                    .decrypt_seed(&lost_fp)
                    .await
                    .err()
                    .expect("the mnemonic is not stored");
                expected.insert(
                    "seed account without its mnemonic".into(),
                    Err((LegacyCode::Database as i32, missing.to_string())),
                );
                accounts.insert("seed account without its mnemonic".into(), id);

                // A legacy child whose viewing key holds more than a Sapling key is refused as
                // a legacy child, before its seed is looked for.
                let name = "legacy child with more than a Sapling key";
                let full_ufvk = UnifiedSpendingKey::from_seed(
                    database.params(),
                    lost_seed.expose_secret(),
                    AccountId::try_from(1).expect("a valid account"),
                )
                .expect("a valid seed")
                .to_unified_full_viewing_key();
                let derivation = Zip32Derivation::new(
                    lost_fp,
                    AccountId::try_from(ZCASH_LEGACY_ACCOUNT).expect("a valid account"),
                    Some(child.try_into().expect("a valid index")),
                );
                let id = database
                    .handle()
                    .await
                    .unwrap()
                    .import_account_ufvk(
                        name,
                        &full_ufvk,
                        &birthday(),
                        spending(Some(derivation)),
                        None,
                    )
                    .unwrap()
                    .id();
                expected.insert(
                    name.into(),
                    Err((
                        LegacyCode::Wallet as i32,
                        "Account-level key derivation is not supported for legacy Sapling child \
                         accounts."
                            .into(),
                    )),
                );
                accounts.insert(name.into(), id);

                // A key and its change key, whose default address is the key's change
                // address, each imported as its own account (#582 R-8).
                let key = sapling_key(&seed, 0);
                let change_key = key.derive_internal().expect("a valid change key");
                for (name, key) in [("imported key", &key), ("its change key", &change_key)] {
                    store_key(&database, &keystore, key).await;
                    let id = import_account(&database, name, key, spending(None)).await;
                    let ufvk = sapling_only_ufvk(key);
                    expected.insert(name.into(), signs_with(&database, &ufvk, id));
                    accounts.insert(name.into(), id);
                }

                // A legacy child of the first mnemonic, or of a seed the wallet lacks.
                let child_seed = mnemonic_seeds
                    .first()
                    .map_or(&seed[..], |mnemonic_seed| mnemonic_seed.expose_secret());
                let child_key = ExtendedSpendingKey::from_path(
                    &sapling_key(child_seed, ZCASH_LEGACY_ACCOUNT),
                    &[ChildIndex::hardened(child)],
                )
                .expect("a valid child");
                store_key(&database, &keystore, &child_key).await;
                let (id, _) = import_legacy_sapling_child(
                    &mut database.handle().await.unwrap(),
                    "legacy child",
                    child_seed,
                    child,
                    &birthday(),
                );
                let ufvk = sapling_only_ufvk(&child_key);
                expected.insert("legacy child".into(), signs_with(&database, &ufvk, id));
                accounts.insert("legacy child".into(), id);

                // A key of a legacy seed, which no mnemonic covers: `seed` itself.
                let legacy_seed_key = sapling_key(&seed, 1);
                store_key(&database, &keystore, &legacy_seed_key).await;
                // Its seed is stored as the migration stores it, which makes it no mnemonic.
                #[cfg(feature = "zcashd-import")]
                keystore
                    .encrypt_and_store_legacy_seed(&secrecy::SecretVec::new(seed.to_vec()))
                    .await
                    .unwrap();
                let legacy_derivation = Zip32Derivation::new(
                    SeedFingerprint::from_seed(&seed).expect("a valid seed"),
                    AccountId::try_from(1).expect("a valid account"),
                    None,
                );
                let id = import_account(
                    &database,
                    "legacy seed key",
                    &legacy_seed_key,
                    spending(Some(legacy_derivation)),
                )
                .await;
                let ufvk = sapling_only_ufvk(&legacy_seed_key);
                expected.insert("legacy seed key".into(), signs_with(&database, &ufvk, id));
                accounts.insert("legacy seed key".into(), id);

                let missing_key = sapling_key(&seed, 2);
                let id = import_account(&database, "key not stored", &missing_key, spending(None))
                    .await;
                expected.insert(
                    "key not stored".into(),
                    Err((
                        LegacyCode::InvalidAddressOrKey as i32,
                        crate::fl!("err-from-address-no-sapling-spending-key"),
                    )),
                );
                accounts.insert("key not stored".into(), id);

                let view_only_key = sapling_key(&seed, 3);
                store_key(&database, &keystore, &view_only_key).await;
                let id =
                    import_account(&database, "view-only", &view_only_key, AccountPurpose::ViewOnly)
                        .await;
                expected.insert(
                    "view-only".into(),
                    Err((
                        LegacyCode::InvalidAddressOrKey as i32,
                        crate::fl!("err-from-address-no-payment-source"),
                    )),
                );
                accounts.insert("view-only".into(), id);

                let mut outcomes = BTreeMap::new();
                for (name, id) in &accounts {
                    let outcome = spending_key_outcome(&database, &keystore, *id).await;
                    outcomes.insert(name.clone(), outcome);
                }
                assert_eq!(outcomes, expected);

                // A row that holds another key's ciphertext is refused for its account.
                database
                    .handle()
                    .await
                    .unwrap()
                    .with_raw_mut(|conn, _| {
                        conn.execute(
                            "UPDATE ext_zallet_keystore_standalone_sapling_keys
                             SET encrypted_sapling_extsk = (
                                 SELECT encrypted_sapling_extsk
                                 FROM ext_zallet_keystore_standalone_sapling_keys
                                 WHERE dfvk = :other
                             )
                             WHERE dfvk = :dfvk",
                            rusqlite::named_params! {
                                ":dfvk": key.to_diversifiable_full_viewing_key().to_bytes(),
                                ":other": change_key.to_diversifiable_full_viewing_key().to_bytes(),
                            },
                        )
                    })
                    .unwrap();
                let mismatch = crate::error::Error::from(
                    crate::error::ErrorKind::Generic
                        .context(crate::fl!("err-keystore-key-material-mismatch")),
                );
                assert_eq!(
                    spending_key_outcome(&database, &keystore, accounts["imported key"]).await,
                    Err((LegacyCode::Wallet as i32, mismatch.to_string())),
                );
            });
        }
    }

    #[test]
    fn account_spending_key_needs_the_wallet_unlocked() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, database) = locked_keystore_and_database(&datadir, PASSPHRASE).await;
            let key = sapling_key(&[0x11; 32], 0);
            store_key(&database, &keystore, &key).await;
            let stored = import_account(&database, "imported key", &key, spending(None)).await;
            // A seed account whose mnemonic is stored; its seed comes from the phrase, as
            // the locked keystore cannot decrypt it.
            let entropy = [0x22; 32];
            keystore
                .encrypt_and_store_mnemonic(phrase(entropy), BackupStatus::Confirmed)
                .await
                .unwrap();
            let seed = secrecy::SecretVec::new(phrase(entropy).to_seed("").to_vec());
            let (seeded, usk) = database
                .handle()
                .await
                .unwrap()
                .create_account("seed account", &seed, &birthday(), None)
                .unwrap();

            let locked = [
                spending_key_outcome(&database, &keystore, stored).await,
                spending_key_outcome(&database, &keystore, seeded).await,
            ];
            keystore
                .unlock(
                    age::secrecy::SecretString::from(PASSPHRASE.to_owned()),
                    UNLOCK_SECONDS,
                )
                .await
                .unwrap();
            let unlocked = [
                spending_key_outcome(&database, &keystore, stored).await,
                spending_key_outcome(&database, &keystore, seeded).await,
            ];
            let needs_unlock = Err((
                LegacyCode::WalletUnlockNeeded as i32,
                "Error: Please enter the wallet passphrase with walletpassphrase first.".to_owned(),
            ));
            assert_eq!(
                (locked, unlocked),
                (
                    [needs_unlock.clone(), needs_unlock],
                    [
                        signs_with(&database, &sapling_only_ufvk(&key), stored),
                        signs_with(&database, &usk.to_unified_full_viewing_key(), seeded),
                    ],
                ),
            );
        });
    }
}

/// Whether an account with this ZIP 32 derivation holds the legacy `zcashd` pool of funds
/// belonging to the wallet identified by `legacy_seed_fp`.
///
/// From v4.7.0 onwards, `zcashd` derived every address handed out by the legacy
/// `getnewaddress` and `z_getnewaddress` methods from the wallet's mnemonic at ZIP 32
/// account index [`ZCASH_LEGACY_ACCOUNT`], so the pool is exactly that one account of that
/// one seed. `zallet migrate-zcashd-wallet` preserves it: it re-points a pre-v4.7.0 wallet's
/// legacy account at the mnemonic `zcashd` would have grown on upgrade, and imports the
/// wallet's standalone (`importprivkey`) transparent keys into the same account.
///
/// A regular account of the legacy seed is therefore not the legacy pool, and neither is
/// another seed's legacy account: both would spend funds the caller did not name.
fn is_legacy_pool_account(derivation: &Zip32Derivation, legacy_seed_fp: &SeedFingerprint) -> bool {
    derivation.legacy_address_index().is_none()
        && derivation.seed_fingerprint() == legacy_seed_fp
        && u32::from(derivation.account_index()) == ZCASH_LEGACY_ACCOUNT
}

/// Returns the account holding the legacy `zcashd` pool of funds.
///
/// Which of the wallet's seeds is the legacy one cannot be inferred: a Zallet wallet may hold
/// accounts derived from several seeds, while `zcashd`'s legacy semantics were defined for a
/// single wallet. The operator names it with the `features.legacy_pool_seed_fingerprint`
/// config option (whose value `zallet migrate-zcashd-wallet` prints on import). With the
/// option unset, this wallet has no legacy pool and callers that ask to spend from it are
/// rejected.
pub(super) fn get_legacy_pool_account(wallet: &DbConnection) -> RpcResult<Account> {
    legacy_pool_account(wallet).map_err(|e| match e {
        LegacyPoolError::Disabled => {
            LegacyCode::WalletAccountsUnsupported.with_message(fl!("err-legacy-pool-disabled"))
        }
        LegacyPoolError::NotFound(legacy_seed_fp) => LegacyCode::Wallet.with_message(fl!(
            "err-legacy-pool-not-found",
            seed_fp = legacy_seed_fp.to_string(),
        )),
        LegacyPoolError::Db(msg) => LegacyCode::Database.with_message(msg),
    })
}

/// The ways in which resolving the legacy `zcashd` pool account can fail.
pub(crate) enum LegacyPoolError {
    /// `features.legacy_pool_seed_fingerprint` is not set in the Zallet config.
    Disabled,
    /// No account of the wallet is the legacy account of the configured seed.
    NotFound(SeedFingerprint),
    /// A wallet database error occurred.
    Db(String),
}

/// Returns the account holding the legacy `zcashd` pool of funds. See
/// [`get_legacy_pool_account`] for the semantics; this is the transport-neutral core shared
/// with the CLI command layer.
pub(crate) fn legacy_pool_account(wallet: &DbConnection) -> Result<Account, LegacyPoolError> {
    let legacy_seed_fp = APP
        .config()
        .features
        .legacy_pool_seed_fingerprint
        .ok_or(LegacyPoolError::Disabled)?;

    // TODO: Make this more efficient with a `WalletRead` method.
    //       https://github.com/zcash/librustzcash/issues/1944
    for account_id in wallet
        .get_account_ids()
        .map_err(|e| LegacyPoolError::Db(e.to_string()))?
    {
        let account = wallet
            .get_account(account_id)
            .map_err(|e| LegacyPoolError::Db(e.to_string()))?
            // This would be a race condition between this and account deletion.
            .ok_or_else(|| LegacyPoolError::Db("Account vanished mid-call".into()))?;

        // A legacy Sapling child can share the seed fingerprint and account index
        // of the legacy pool without being the legacy pool itself.
        if account
            .source()
            .key_derivation()
            .is_some_and(|derivation| is_legacy_pool_account(derivation, &legacy_seed_fp))
        {
            return Ok(account);
        }
    }

    Err(LegacyPoolError::NotFound(legacy_seed_fp))
}

/// Checks that every transparent output of a built transaction is accounted for.
///
/// Shielded outputs are constructed in-process from the spending key material passed to
/// the transaction builder, but transparent change and ephemeral (ZIP 320) output
/// addresses are read from wallet database records that are not integrity-protected.
/// Each transparent output must therefore either exactly match one of `expected_payments`
/// (consuming it, so a payment vouches for at most one output), or re-derive from
/// `account_pubkey` — the account's seed-derived transparent key — at the derivation path
/// the wallet records for its address. The record itself is untrusted; only the
/// re-derivation equality establishes that the funds remain under the account's key.
///
/// All of `expected_payments` must be consumed: a transaction that fails to pay a
/// requested recipient is as unaccountable as one that pays an unrecognized output.
pub(super) fn check_transparent_outputs<E>(
    outputs: impl IntoIterator<Item = (Option<TransparentAddress>, Zatoshis)>,
    expected_payments: Vec<(TransparentAddress, Zatoshis)>,
    account_pubkey: Option<&AccountPubKey>,
    mut address_source: impl FnMut(&TransparentAddress) -> Result<Option<TransparentAddressSource>, E>,
) -> Result<(), TransparentOutputError<TransparentAddress, E>> {
    let derive_address = account_pubkey.map(|key| {
        move |(scope, address_index)| {
            key.derive_address_pubkey(scope, address_index)
                .ok()
                .map(|pubkey| TransparentAddress::from_pubkey(&pubkey))
        }
    });

    account_for_outputs(outputs, expected_payments, derive_address, |addr| {
        Ok(address_source(addr)?.map(|source| match source {
            TransparentAddressSource::Derived {
                scope,
                address_index,
            } => RecordedSource::Derived((scope, address_index)),
            // Neither a ZIP 48 P2SH multisig address nor a post-quantum receiver is
            // derived from the account's single transparent key, so neither can be tied
            // to that key.
            TransparentAddressSource::Zip48 { .. } | TransparentAddressSource::PqP2sh { .. } => {
                RecordedSource::NotDerived
            }
            // Sources without derivation information (standalone imported keys) cannot be
            // tied to the account key. Change and ephemeral outputs are always derived, so
            // fail closed.
            #[cfg(feature = "transparent-key-import")]
            _ => RecordedSource::NotDerived,
        }))
    })
}

/// Why a post-quantum output of a built transaction failed verification against the
/// proposal.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PqOutputError {
    /// The post-quantum output at this position pays no requested payment.
    Unrequested { index: usize },
    /// A requested payment output is absent from the transaction.
    MissingPayment(PqP2shReceiver),
}

/// Checks that the post-quantum outputs of a built transaction are exactly the requested
/// payments to post-quantum P2SH receivers.
///
/// Each output must match one of `expected_payments` by receiver and value, consuming
/// it, and all of `expected_payments` must be consumed. Unlike
/// [`check_transparent_outputs`], an output that matches no payment is never accepted as
/// the account's own: a transaction sends change to a post-quantum receiver only when it
/// spends post-quantum coins, which Zallet does not do.
pub(super) fn check_pq_outputs(
    outputs: impl IntoIterator<Item = (PqP2shReceiver, Zatoshis)>,
    mut expected_payments: Vec<(PqP2shReceiver, Zatoshis)>,
) -> Result<(), PqOutputError> {
    for (index, output) in outputs.into_iter().enumerate() {
        let position = expected_payments
            .iter()
            .position(|expected| *expected == output)
            .ok_or(PqOutputError::Unrequested { index })?;
        expected_payments.swap_remove(position);
    }

    match expected_payments.first() {
        Some((receiver, _)) => Err(PqOutputError::MissingPayment(*receiver)),
        None => Ok(()),
    }
}

/// The payments that a proposal step makes through the transparent pool to requested
/// recipients.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct TransparentPayments {
    /// Payments to P2PKH and P2SH addresses, which are paid with legacy outputs.
    legacy: Vec<(TransparentAddress, Zatoshis)>,
    /// Payments to post-quantum P2SH receivers, which are paid with post-quantum outputs.
    pq: Vec<(PqP2shReceiver, Zatoshis)>,
}

impl FromIterator<(TransparentReceiver, Zatoshis)> for TransparentPayments {
    fn from_iter<I: IntoIterator<Item = (TransparentReceiver, Zatoshis)>>(payments: I) -> Self {
        let mut by_kind = Self::default();
        for (receiver, value) in payments {
            match receiver {
                TransparentReceiver::Legacy(addr) => by_kind.legacy.push((addr, value)),
                TransparentReceiver::PqP2sh(receiver) => by_kind.pq.push((receiver, value)),
            }
        }
        by_kind
    }
}

/// The transparent-pool payments that the given proposal explicitly makes to requested
/// recipients, one entry per proposal step.
///
/// Transparent-pool payments resolve to the receiver the transaction builder pays: a
/// unified address's transparent receiver (a P2PKH or P2SH address, or a post-quantum
/// P2SH receiver), a bare transparent address, or the P2PKH address underlying a TEX
/// address. Ephemeral (ZIP 320) intermediate outputs are not
/// payments — they appear in a step's proposed change and must instead verify as
/// wallet-derived.
fn proposed_transparent_payments<FeeRuleT, NoteRef>(
    params: &Network,
    proposal: &Proposal<FeeRuleT, NoteRef>,
) -> RpcResult<Vec<TransparentPayments>> {
    let payments_by_step = transparent_payments(proposal.steps().iter().map(|step| {
        let pools = step
            .payment_pools()
            .iter()
            .map(|(index, pool)| (*index, *pool));
        let payment = move |index| {
            let payment = step.transaction_request().payments().get(&index)?;
            let receiver = transparent_receiver(params, payment.recipient_address());
            Some((payment.amount(), receiver))
        };
        (pools, payment)
    }))
    .map_err(|e| {
        LegacyCode::Wallet.with_static(match e {
            PaymentError::Nonexistent => {
                "Internal error: proposal step references a nonexistent payment."
            }
            PaymentError::NoAmount => "Internal error: proposal step payment has no amount.",
            PaymentError::NoTransparentReceiver => {
                "Internal error: transparent-pool payment to a unified address without a \
                 transparent receiver."
            }
            PaymentError::NotTransparent => {
                "Internal error: transparent-pool payment to a non-transparent address."
            }
        })
    })?;
    Ok(payments_by_step
        .into_iter()
        .map(TransparentPayments::from_iter)
        .collect())
}

/// The receiver that the transaction builder pays for a transparent-pool payment to
/// `recipient`.
fn transparent_receiver(
    params: &Network,
    recipient: &ZcashAddress,
) -> Result<TransparentReceiver, PaymentError> {
    match Address::try_from_zcash_address(params, recipient.clone()) {
        Ok(Address::Transparent(addr)) => Ok(TransparentReceiver::Legacy(addr)),
        Ok(Address::Tex(data)) => Ok(TransparentReceiver::Legacy(
            TransparentAddress::PublicKeyHash(data),
        )),
        Ok(Address::Unified(ua)) => ua
            .transparent()
            .copied()
            .ok_or(PaymentError::NoTransparentReceiver),
        Ok(Address::Sapling(_)) | Err(_) => Err(PaymentError::NotTransparent),
    }
}

/// The transparent outputs of a built transaction, each kind in output order.
#[derive(Debug, Default, PartialEq, Eq)]
struct BuiltOutputs {
    /// The address and the value of each P2PKH or P2SH output. The address is `None` if the
    /// script has no recognizable address form.
    legacy: Vec<(Option<TransparentAddress>, Zatoshis)>,
    /// The receiver and the value of each post-quantum output.
    pq: Vec<(PqP2shReceiver, Zatoshis)>,
}

/// Reads all transparent outputs of a built transaction.
fn built_outputs<A: Authorization>(bundle: Option<&Bundle<A, Zatoshis>>) -> BuiltOutputs {
    bundle.map_or_else(BuiltOutputs::default, |bundle| BuiltOutputs {
        legacy: bundle
            .vout()
            .iter()
            .map(|txout| (txout.recipient_address(), txout.value()))
            .collect(),
        pq: bundle
            .pq_outputs()
            .iter()
            .map(|output| (output_receiver(output), output.value()))
            .collect(),
    })
}

/// Reads the built transactions from the wallet and verifies their transparent outputs
/// against the proposal and the key material of the spending key that signed them.
///
/// A transaction containing a P2PKH or P2SH output that verifies neither as a payment
/// requested by the proposal nor as an address derived from `ufvk` (see
/// [`check_transparent_outputs`]), or a post-quantum output that is not a payment
/// requested by the proposal (see [`check_pq_outputs`]), is rejected rather than returned
/// for broadcast. `ufvk` must be derived from that spending key, not read from the
/// database.
///
/// This is the database half of sending: it is synchronous, so the caller's pooled
/// connection cannot be held across an await here. Release that connection before the
/// async [`broadcast_transactions`] half, which needs no database access.
pub(super) fn verify_transactions<FeeRuleT, NoteRef>(
    wallet: &DbConnection,
    account_id: AccountUuid,
    ufvk: &UnifiedFullViewingKey,
    proposal: &Proposal<FeeRuleT, NoteRef>,
    txids: &[TxId],
) -> RpcResult<Vec<Transaction>> {
    let params = *wallet.params();

    verify_built_transactions(
        &params,
        ufvk.p2pkh(),
        proposed_transparent_payments(&params, proposal)?,
        txids,
        |txid| wallet.get_transaction(*txid),
        |addr| {
            wallet
                .get_transparent_address_metadata(account_id, &TransparentReceiver::Legacy(*addr))
                .map(|meta| meta.map(|m| m.source().clone()))
        },
    )
}

/// The part of [`verify_transactions`] that needs no wallet.
///
/// `expected_payments` has the payments of each proposal step, in step order. `txids` has the
/// transaction of each step, in the same order. `get_transaction` and `address_source` read the
/// wallet: a built transaction, and the derivation record of an address.
fn verify_built_transactions<E: fmt::Display>(
    params: &Network,
    account_pubkey: Option<&AccountPubKey>,
    expected_payments: Vec<TransparentPayments>,
    txids: &[TxId],
    get_transaction: impl Fn(&TxId) -> Result<Option<Transaction>, E>,
    address_source: impl Fn(&TransparentAddress) -> Result<Option<TransparentAddressSource>, E>,
) -> RpcResult<Vec<Transaction>> {
    let read = |txid: &TxId| {
        get_transaction(txid)
            .map_err(|e| {
                LegacyCode::Database.with_message(format!("Failed to get transaction: {e}"))
            })?
            .ok_or_else(|| {
                LegacyCode::Wallet
                    .with_message(format!("Wallet does not contain transaction {txid}"))
            })
    };
    let check = |outputs: BuiltOutputs, expected: TransparentPayments| {
        check_pq_outputs(outputs.pq, expected.pq).map_err(|e| match e {
            PqOutputError::Unrequested { index } => LegacyCode::Wallet.with_message(fl!(
                "err-transparent-output-not-wallet-derived",
                output = format!("post-quantum output index {index}"),
            )),
            PqOutputError::MissingPayment(receiver) => LegacyCode::Wallet.with_message(fl!(
                "err-transparent-payment-missing",
                address = Address::from(TransparentReceiver::PqP2sh(receiver)).encode(params),
            )),
        })?;

        check_transparent_outputs(
            outputs.legacy,
            expected.legacy,
            account_pubkey,
            &address_source,
        )
        .map_err(|e| match e {
            TransparentOutputError::Lookup(e) => LegacyCode::Database.with_message(e.to_string()),
            TransparentOutputError::UnrecognizedScript { vout } => {
                LegacyCode::Wallet.with_message(fl!(
                    "err-transparent-output-not-wallet-derived",
                    output = format!("output index {vout}"),
                ))
            }
            TransparentOutputError::MissingPayment(addr) => LegacyCode::Wallet.with_message(fl!(
                "err-transparent-payment-missing",
                address = Address::Transparent(addr).encode(params),
            )),
            TransparentOutputError::UnknownAddress(addr)
            | TransparentOutputError::DerivationMismatch(addr)
            | TransparentOutputError::NoTransparentKey(addr) => {
                LegacyCode::Wallet.with_message(fl!(
                    "err-transparent-output-not-wallet-derived",
                    output = Address::Transparent(addr).encode(params),
                ))
            }
            TransparentOutputError::NotDerived(addr) => LegacyCode::Wallet.with_message(fl!(
                "err-transparent-output-not-wallet-derived",
                output = Address::Transparent(addr).encode(params),
            )),
        })
    };

    // The builder creates one transaction per proposal step, in step order.
    verify_each_step(
        txids,
        expected_payments,
        read,
        |tx: &Transaction| built_outputs(tx.transparent_bundle()),
        check,
    )
    .map_err(|e| match e {
        StepError::CountMismatch => LegacyCode::Wallet.with_static(
            "Internal error: built transaction count does not match proposal step count.",
        ),
        StepError::Refused(e) => e,
    })
}

/// Broadcasts transactions already verified by [`verify_transactions`].
///
/// The network half of sending: it touches no wallet database state, so callers MUST
/// release their pooled connection before awaiting it. A slow or unresponsive node
/// otherwise pins a connection per in-flight send (see `Database::handle`).
pub(super) async fn broadcast_transactions<C: Chain>(
    chain: C,
    txids: Vec<TxId>,
    transactions: Vec<Transaction>,
) -> RpcResult<SendResult> {
    let broadcast = APP.config().external.broadcast();
    if broadcast {
        for tx in &transactions {
            chain.broadcast_transaction(tx).await.map_err(|e| {
                LegacyCode::Wallet
                    .with_message(format!("SendTransaction: Transaction commit failed:: {e}"))
            })?;
        }
    }

    Ok(SendResult::new(txids, broadcast))
}

/// The result of sending a payment.
#[derive(Clone, Debug, Serialize, documented::Documented, JsonSchema)]
pub(crate) struct SendResult {
    /// The ID of the resulting transaction, if the payment only produced one.
    ///
    /// Omitted if more than one transaction was sent; see [`SendResult::txids`] in that
    /// case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    txid: Option<String>,

    /// The IDs of the transactions resulting from the payment.
    ///
    /// These are created and recorded in the wallet regardless of whether they were
    /// broadcast; see [`SendResult::broadcast`].
    txids: Vec<String>,

    /// Whether the transactions were submitted to the network.
    ///
    /// `false` when the `external.broadcast` config option is disabled: the
    /// transactions were built and recorded in the wallet, marking their inputs
    /// pending-spent, but never sent. Nothing else in this response distinguishes that
    /// from a completed send, so a client that treats a successful operation as "the
    /// payment is on its way" must check this field.
    broadcast: bool,
}

impl SendResult {
    fn new(txids: Vec<TxId>, broadcast: bool) -> Self {
        let txids = txids
            .into_iter()
            .map(|txid| txid.to_string())
            .collect::<Vec<_>>();

        Self {
            txid: (txids.len() == 1).then(|| txids.first().expect("present").clone()),
            txids,
            broadcast,
        }
    }
}

#[cfg(test)]
pub(crate) mod arb {
    //! Reusable test constructors for [`AmountParameter`], shared across the send-path RPC
    //! method tests (`z_sendmany` and, later, the account-based send methods).
    use serde_json::json;

    use super::AmountParameter;

    // Transparent addresses reused from the `validate_address` / `fund_source` tests.
    pub(crate) const T_ADDR_1: &str = "t1VydNnkjBzfL1iAMyUbwGKJAF7PgvuCfMY";
    pub(crate) const T_ADDR_2: &str = "t3Vz22vK5z2LcKEdg16Yv4FFneEL1zg9ojd";
    pub(crate) const SAPLING_ADDR: &str =
        "zs1qqqqqqqqqqqqqqqqqqcguyvaw2vjk4sdyeg0lc970u659lvhqq7t0np6hlup5lusxle75c8v35z";
    // Unified addresses (carrying Orchard/Sapling/transparent receivers) from the
    // librustzcash test vectors.
    pub(crate) const UNIFIED_ADDR_1: &str = "u10j2s9sy4dmuakf57z58jc5t8yuswega82jpd2hk3q62l6fsphwyjxvmvfwy8skvvvea6dnkl8l9zpjf3m27qsav9y9nlj59hagmjf5xh0xxyqr8lymnmtjn6gzgrn04dr5s0k9k9wuxc2udzjh4llv47zm6jn6ff0j65s54h3m6p0n9ajswrqzpvy8eh4d5pvypyc6rp5m07uwmjp4sr0upca5hl7gr4pxg45m7vlnx5r7va4n6mfyr98twvjrhcyalwhddelnnjrkhcj0wcp5eyas2c2kcadrxyzw28vvv47q74";
    pub(crate) const UNIFIED_ADDR_2: &str = "u13j3q8q8f9hx2nx0w9l52dqksy4png7fgm0lqjh8ahn9enyvz5z9xnwzdcdjmpf756s2y88rnyr9px4f4k9w03sl6fr4vwsqcvg8ggfjx";

    // A pool of distinct, valid recipient addresses spanning the transparent, Sapling, and
    // unified (Orchard) protocols.
    pub(crate) const ADDR_POOL: &[&str] = &[
        T_ADDR_1,
        T_ADDR_2,
        SAPLING_ADDR,
        UNIFIED_ADDR_1,
        UNIFIED_ADDR_2,
    ];

    /// Constructs an [`AmountParameter`] paying `zec` (a decimal ZEC string) to `address`.
    pub(crate) fn amount(address: &str, zec: &str) -> AmountParameter {
        serde_json::from_value(json!({ "address": address, "amount": zec }))
            .expect("valid AmountParameter")
    }

    /// Constructs an [`AmountParameter`] paying `zec` to `address` carrying a hex `memo`.
    pub(crate) fn amount_with_memo(address: &str, zec: &str, memo: &str) -> AmountParameter {
        serde_json::from_value(json!({ "address": address, "amount": zec, "memo": memo }))
            .expect("valid AmountParameter")
    }
}

#[cfg(test)]
mod transparent_output_tests {
    use std::convert::Infallible;

    use proptest::prelude::*;
    use transparent::{
        address::{Script, TransparentAddress},
        bundle::{Authorized, Bundle, OutPoint, TxIn, TxOut, pq},
    };
    use zcash_address::unified::{PqP2shReceiver, PqScheme};
    use zcash_client_backend::wallet::TransparentAddressSource;
    use zcash_keys::address::{Address, TransparentReceiver};
    use zcash_keys::keys::UnifiedSpendingKey;
    use zcash_keys::keys::transparent::{
        AccountPubKey, NonHardenedChildIndex, TransparentKeyScope, pq::PqKeyIndex,
    };
    use zcash_primitives::transaction::{self, Transaction, TransactionData};
    use zcash_protocol::{
        TxId,
        consensus::{self, BlockHeight, BranchId},
        value::{MAX_MONEY, ZatBalance, Zatoshis},
    };
    use zip32::AccountId;

    use crate::{components::json_rpc::server::LegacyCode, fl, network::Network};

    use super::{
        BuiltOutputs, TransparentOutputError, TransparentPayments, built_outputs,
        check_transparent_outputs, verify_built_transactions,
    };

    /// The account-level transparent public key derived from `seed` and `account`; the
    /// trusted key the checks under test re-derive against. No wallet database: the check
    /// is a pure function of the outputs, the expected payments, this key, and the
    /// (untrusted) derivation records fed to it, which is what makes it unit-testable
    /// here rather than in `integration-tests`.
    ///
    /// Returns `None` for the seeds ZIP 32 rejects, so a property can skip them.
    fn account_pubkey_from(seed: &[u8; 32], account: u32) -> Option<AccountPubKey> {
        let account = AccountId::try_from(account).ok()?;
        let usk =
            UnifiedSpendingKey::from_seed(&consensus::Network::TestNetwork, seed, account).ok()?;
        usk.to_unified_full_viewing_key().p2pkh().cloned()
    }

    /// The address the wallet would legitimately place at (`scope`, `index`) under `key`.
    fn derived_addr(
        key: &AccountPubKey,
        scope: TransparentKeyScope,
        index: NonHardenedChildIndex,
    ) -> Option<TransparentAddress> {
        key.derive_address_pubkey(scope, index)
            .ok()
            .map(|pk| TransparentAddress::from_pubkey(&pk))
    }

    /// A derivation-record lookup that claims every address lives at (`scope`, `index`).
    /// The record is untrusted input to the check, so a property may claim whatever an
    /// attacker could write.
    fn claims(
        scope: TransparentKeyScope,
        index: NonHardenedChildIndex,
    ) -> impl FnMut(&TransparentAddress) -> Result<Option<TransparentAddressSource>, Infallible>
    {
        move |_| {
            Ok(Some(TransparentAddressSource::Derived {
                scope,
                address_index: index,
            }))
        }
    }

    /// A derivation-record lookup with no record for any address.
    fn no_record(_: &TransparentAddress) -> Result<Option<TransparentAddressSource>, Infallible> {
        Ok(None)
    }

    /// ZIP 32 account indices are non-hardened, so they occupy the low 31 bits.
    fn arb_account() -> impl Strategy<Value = u32> {
        0u32..(1 << 31)
    }

    /// Every scope the wallet derives transparent addresses under, including the
    /// ephemeral (ZIP 320) scope.
    fn arb_scope() -> impl Strategy<Value = TransparentKeyScope> {
        prop_oneof![
            Just(TransparentKeyScope::EXTERNAL),
            Just(TransparentKeyScope::INTERNAL),
            Just(TransparentKeyScope::EPHEMERAL),
        ]
    }

    fn arb_index() -> impl Strategy<Value = NonHardenedChildIndex> {
        (0u32..(1 << 31)).prop_map(NonHardenedChildIndex::const_from_index)
    }

    fn arb_value() -> impl Strategy<Value = Zatoshis> {
        (0u64..=MAX_MONEY).prop_map(Zatoshis::const_from_u64)
    }

    proptest! {
        // Each case derives key material, which is expensive, so take fewer samples than
        // the default 256. The properties hold for every key, not for rare corners of the
        // seed space, so a modest sample establishes them.
        #![proptest_config(ProptestConfig::with_cases(32))]

        /// An output whose recorded (scope, index) re-derives to its own address is the
        /// wallet's, whatever the scope: internal change, an ephemeral (ZIP 320) output,
        /// or an external receiver.
        #[test]
        fn derived_output_accepted_at_its_recorded_path(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
        ) {
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(addr), value)],
                    vec![],
                    Some(&key),
                    claims(scope, index),
                ),
                Ok(()),
            );
        }

        /// The attack this check exists for: a change or ephemeral output substituted
        /// with an address under someone else's key is rejected, even though its
        /// derivation record is internally consistent.
        #[test]
        fn substituted_output_address_rejected(
            wallet_seed in any::<[u8; 32]>(),
            attacker_seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
        ) {
            prop_assume!(wallet_seed != attacker_seed);
            let Some(wallet_key) = account_pubkey_from(&wallet_seed, account) else {
                return Ok(());
            };
            let Some(attacker_key) = account_pubkey_from(&attacker_seed, account) else {
                return Ok(());
            };
            let Some(attacker_addr) = derived_addr(&attacker_key, scope, index) else {
                return Ok(());
            };

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(attacker_addr), value)],
                    vec![],
                    Some(&wallet_key),
                    claims(scope, index),
                ),
                Err(TransparentOutputError::DerivationMismatch(attacker_addr)),
            );
        }

        /// A record claiming a different index than the one the address was derived at is
        /// rejected: the check trusts the re-derivation equality, not the record.
        #[test]
        fn record_claiming_wrong_index_rejected(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            other_index in arb_index(),
            value in arb_value(),
        ) {
            prop_assume!(index != other_index);
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };
            let Some(other_addr) = derived_addr(&key, scope, other_index) else {
                return Ok(());
            };
            prop_assume!(addr != other_addr);

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(addr), value)],
                    vec![],
                    Some(&key),
                    claims(scope, other_index),
                ),
                Err(TransparentOutputError::DerivationMismatch(addr)),
            );
        }

        /// An output exactly matching a requested payment is accepted without consulting
        /// any derivation record, and each payment vouches for exactly one output: a
        /// duplicate of the same output does not ride along.
        #[test]
        fn requested_payment_accepted_exactly_once(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
        ) {
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            // Any address serves as a recipient; one not under the wallet's key is the
            // interesting case.
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(addr), value)],
                    vec![(addr, value)],
                    None,
                    no_record,
                ),
                Ok(()),
            );

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(addr), value), (Some(addr), value)],
                    vec![(addr, value)],
                    None,
                    no_record,
                ),
                Err(TransparentOutputError::UnknownAddress(addr)),
            );
        }

        /// An output with no derivation record at all is rejected, as is an output
        /// paying a requested recipient a different amount than requested.
        #[test]
        fn unrecorded_output_rejected(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
            other_value in arb_value(),
        ) {
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };

            prop_assert_eq!(
                check_transparent_outputs([(Some(addr), value)], vec![], Some(&key), no_record),
                Err(TransparentOutputError::UnknownAddress(addr)),
            );

            prop_assume!(value != other_value);
            prop_assert!(
                check_transparent_outputs(
                    [(Some(addr), other_value)],
                    vec![(addr, value)],
                    Some(&key),
                    no_record,
                )
                .is_err(),
            );
        }

        /// A transaction missing a requested payment output is rejected.
        #[test]
        fn missing_requested_payment_rejected(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
        ) {
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };

            prop_assert_eq!(
                check_transparent_outputs::<Infallible>(
                    [],
                    vec![(addr, value)],
                    Some(&key),
                    no_record,
                ),
                Err(TransparentOutputError::MissingPayment(addr)),
            );
        }

        /// A derived record cannot vouch for anything when the account has no
        /// transparent key component to re-derive from.
        #[test]
        fn output_without_transparent_key_rejected(
            seed in any::<[u8; 32]>(),
            account in arb_account(),
            scope in arb_scope(),
            index in arb_index(),
            value in arb_value(),
        ) {
            let Some(key) = account_pubkey_from(&seed, account) else { return Ok(()) };
            let Some(addr) = derived_addr(&key, scope, index) else { return Ok(()) };

            prop_assert_eq!(
                check_transparent_outputs(
                    [(Some(addr), value)],
                    vec![],
                    None,
                    claims(scope, index),
                ),
                Err(TransparentOutputError::NoTransparentKey(addr)),
            );
        }
    }

    /// A record that does not claim derivation from the account key vouches for nothing. The
    /// address here is the account's own, so only the kind of the record causes the refusal.
    #[test]
    fn output_with_underived_source_rejected() {
        let index = NonHardenedChildIndex::ZERO;
        let key = account_pubkey_from(&[7; 32], 0).expect("the seed is valid");
        let addr = derived_addr(&key, TransparentKeyScope::EXTERNAL, index)
            .expect("the path has an address");

        for source in [
            TransparentAddressSource::Zip48 {
                scope: zip32::Scope::External,
                address_index: index,
            },
            TransparentAddressSource::PqP2sh {
                key_index: PqKeyIndex::ZERO,
            },
            #[cfg(feature = "transparent-key-import")]
            TransparentAddressSource::StandaloneAddress,
        ] {
            assert_eq!(
                check_transparent_outputs::<Infallible>(
                    [(Some(addr), Zatoshis::ZERO)],
                    vec![],
                    Some(&key),
                    |_| Ok(Some(source.clone())),
                ),
                Err(TransparentOutputError::NotDerived(addr)),
                "{source:?}",
            );
        }
    }

    /// Each output of a bundle reaches the check of its own kind, in output order, with its
    /// address or receiver and its value.
    #[test]
    fn bundle_outputs_are_read_in_order() {
        let p2pkh = TransparentAddress::PublicKeyHash([1; 20]);
        let p2sh = TransparentAddress::ScriptHash([2; 20]);
        let value = Zatoshis::const_from_u64;
        let pq_output = |amount, commitment| {
            pq::Output::new(
                value(amount),
                pq::Scheme::BONSAI,
                pq::Commitment::from_bytes(commitment),
            )
        };
        let pq_receiver = |commitment| PqP2shReceiver::from_parts(PqScheme::BONSAI, commitment);
        let bundle = Bundle::from_parts(
            vec![],
            vec![
                TxOut::new(value(30), p2sh.script().into()),
                TxOut::new(value(10), Script::default()),
                TxOut::new(value(20), p2pkh.script().into()),
                TxOut::new(value(30), p2sh.script().into()),
            ],
            vec![],
            vec![pq_output(50, [4; 32]), pq_output(40, [3; 32])],
            Authorized,
        );

        assert_eq!(
            built_outputs(Some(&bundle)),
            BuiltOutputs {
                legacy: vec![
                    (Some(p2sh), value(30)),
                    (None, value(10)),
                    (Some(p2pkh), value(20)),
                    (Some(p2sh), value(30)),
                ],
                pq: vec![
                    (pq_receiver([4; 32]), value(50)),
                    (pq_receiver([3; 32]), value(40)),
                ],
            },
        );
        assert_eq!(built_outputs::<Authorized>(None), BuiltOutputs::default());
    }

    /// All outputs of a long transaction reach the check, of both kinds.
    #[test]
    fn each_output_of_a_long_bundle_is_read() {
        /// The number of outputs of each kind.
        const LONG: u8 = 40;
        let addr = |index| TransparentAddress::PublicKeyHash([index; 20]);
        let legacy = (0..LONG).map(|i| paid_to(addr(i), i.into())).collect();
        let pq = (0..LONG).map(|i| (i, i.into())).collect::<Vec<_>>();

        assert_eq!(
            built_outputs(transaction(legacy, &pq).transparent_bundle()),
            BuiltOutputs {
                legacy: (0..LONG).map(|i| (Some(addr(i)), zat(i.into()))).collect(),
                pq: (0..LONG).map(|i| (pq_receiver(i), zat(i.into()))).collect(),
            },
        );
    }

    /// A wallet for [`verify_built_transactions`]: the transactions that it stores, and the
    /// answer for the record of each address.
    struct Wallet {
        transactions: Vec<Transaction>,
        record: Result<Option<TransparentAddressSource>, &'static str>,
    }

    impl Wallet {
        /// A wallet that records the path (external scope, index 0) for each address.
        fn with(transactions: &[&Transaction]) -> Self {
            Self {
                transactions: transactions.iter().map(|tx| (*tx).clone()).collect(),
                record: Ok(Some(TransparentAddressSource::Derived {
                    scope: TransparentKeyScope::EXTERNAL,
                    address_index: NonHardenedChildIndex::ZERO,
                })),
            }
        }

        /// Verifies the transactions `txids`. The result has the ID of each returned
        /// transaction, or the code and the message of the error.
        fn verify(
            &self,
            key: Option<&AccountPubKey>,
            expected: &[TransparentPayments],
            txids: &[TxId],
        ) -> Result<Vec<TxId>, (i32, String)> {
            verify_built_transactions(
                &PARAMS,
                key,
                expected.to_vec(),
                txids,
                |txid| {
                    Ok(self
                        .transactions
                        .iter()
                        .find(|tx| tx.txid() == *txid)
                        .cloned())
                },
                |_| self.record.clone(),
            )
            .map(|txs| txs.iter().map(|tx| tx.txid()).collect())
            .map_err(|e| (e.code(), e.message().to_owned()))
        }
    }

    const PARAMS: Network = Network::Consensus(consensus::Network::TestNetwork);
    const P2SH: TransparentAddress = TransparentAddress::ScriptHash([2; 20]);

    fn zat(value: u64) -> Zatoshis {
        Zatoshis::const_from_u64(value)
    }

    fn paid_to(addr: TransparentAddress, value: u64) -> TxOut<Zatoshis> {
        TxOut::new(zat(value), addr.script().into())
    }

    fn pq_receiver(byte: u8) -> PqP2shReceiver {
        PqP2shReceiver::from_parts(PqScheme::BONSAI, [byte; 32])
    }

    /// A transaction with the given P2PKH or P2SH outputs, and with one post-quantum output
    /// for each receiver and value in `pq`. One input pays for all outputs.
    fn transaction(legacy: Vec<TxOut<Zatoshis>>, pq: &[(u8, u64)]) -> Transaction {
        let pq = pq
            .iter()
            .map(|(byte, value)| {
                pq::Output::new(
                    zat(*value),
                    pq::Scheme::BONSAI,
                    pq::Commitment::from_bytes([*byte; 32]),
                )
            })
            .collect();
        let input = TxIn::from_parts(OutPoint::new([9; 32], 0), Script::default(), u32::MAX);
        let bundle = Bundle::from_parts(vec![input], legacy, vec![], pq, Authorized);
        let total = bundle.output_values().map(|v| v.into_u64()).sum();

        // Only the version 7 format has post-quantum outputs.
        TransactionData::<transaction::Authorized>::from_parts_v7(
            BranchId::Nu8,
            0,
            BlockHeight::from_u32(0),
            ZatBalance::zero(),
            |_| Some(zat(total)),
            Zatoshis::ZERO,
            Zatoshis::ZERO,
            Some(bundle),
            None,
            None,
            None,
        )
        .expect("the input pays for all outputs")
        .freeze()
        .expect("the transaction is valid")
    }

    fn payments(legacy: &[(TransparentAddress, u64)], pq: &[(u8, u64)]) -> TransparentPayments {
        TransparentPayments {
            legacy: legacy.iter().map(|(a, v)| (*a, zat(*v))).collect(),
            pq: pq.iter().map(|(b, v)| (pq_receiver(*b), zat(*v))).collect(),
        }
    }

    /// Each transaction is checked against the payments of its own step, with both kinds of
    /// outputs, and the transactions are returned in step order.
    #[test]
    fn built_transactions_are_verified_against_their_own_steps() {
        let key = account_pubkey_from(&[7; 32], 0).expect("the seed is valid");
        let own = derived_addr(
            &key,
            TransparentKeyScope::EXTERNAL,
            NonHardenedChildIndex::ZERO,
        )
        .expect("the path has an address");

        let first = transaction(vec![paid_to(own, 7), paid_to(P2SH, 100)], &[]);
        let second = transaction(vec![paid_to(P2SH, 200)], &[(3, 300)]);
        let expected = [
            payments(&[(P2SH, 100)], &[]),
            payments(&[(P2SH, 200)], &[(3, 300)]),
        ];
        // The wallet stores the transactions in a different order.
        let wallet = Wallet::with(&[&second, &first]);

        assert_eq!(
            wallet.verify(Some(&key), &expected, &[first.txid(), second.txid()]),
            Ok(vec![first.txid(), second.txid()]),
        );
        assert_eq!(wallet.verify(Some(&key), &[], &[]), Ok(vec![]));

        // Each transaction pays the other step.
        assert!(
            wallet
                .verify(Some(&key), &expected, &[second.txid(), first.txid()])
                .is_err()
        );
        // The error of a later step is not lost.
        let unpaid = [expected[0].clone(), payments(&[(P2SH, 200)], &[(3, 301)])];
        assert!(
            wallet
                .verify(Some(&key), &unpaid, &[first.txid(), second.txid()])
                .is_err()
        );
    }

    /// Each reason for a refusal gives its own error code and message.
    #[test]
    fn refused_transactions_report_the_reason() {
        // Without a loaded language, a message does not have its arguments.
        crate::i18n::load_languages(&[]);

        let key = account_pubkey_from(&[7; 32], 0).expect("the seed is valid");
        let p2sh = Address::Transparent(P2SH).encode(&PARAMS);
        let pq_address =
            |byte| Address::from(TransparentReceiver::PqP2sh(pq_receiver(byte))).encode(&PARAMS);
        let refused = |output: String| {
            (
                LegacyCode::Wallet,
                fl!("err-transparent-output-not-wallet-derived", output = output),
            )
        };
        let missing = |address: String| {
            (
                LegacyCode::Wallet,
                fl!("err-transparent-payment-missing", address = address),
            )
        };
        let wallet_error = |message: &str| (LegacyCode::Wallet, message.to_owned());

        let pays_p2sh = transaction(vec![paid_to(P2SH, 100)], &[]);
        let pays_script = transaction(
            vec![paid_to(P2SH, 100), TxOut::new(zat(1), Script::default())],
            &[],
        );
        let pays_pq = transaction(vec![], &[(3, 100), (4, 100)]);
        let none = payments(&[], &[]);
        let asks_p2sh = payments(&[(P2SH, 100)], &[]);

        let check = |tx: &Transaction,
                     record: Result<Option<TransparentAddressSource>, &'static str>,
                     key: Option<&AccountPubKey>,
                     expected: &TransparentPayments| {
            Wallet {
                record,
                ..Wallet::with(&[tx])
            }
            .verify(key, std::slice::from_ref(expected), &[tx.txid()])
        };
        let derived = || Wallet::with(&[]).record;

        for (result, (code, message)) in [
            (
                check(&pays_script, Ok(None), Some(&key), &asks_p2sh),
                refused("output index 1".to_owned()),
            ),
            (
                check(&pays_p2sh, Ok(None), Some(&key), &none),
                refused(p2sh.clone()),
            ),
            (
                check(&pays_p2sh, derived(), Some(&key), &none),
                refused(p2sh.clone()),
            ),
            (
                check(&pays_p2sh, derived(), None, &none),
                refused(p2sh.clone()),
            ),
            (
                check(
                    &pays_p2sh,
                    Ok(Some(TransparentAddressSource::PqP2sh {
                        key_index: PqKeyIndex::ZERO,
                    })),
                    Some(&key),
                    &none,
                ),
                refused(p2sh.clone()),
            ),
            (
                check(&pays_p2sh, Err("no such table"), Some(&key), &none),
                (LegacyCode::Database, "no such table".to_owned()),
            ),
            (
                check(
                    &pays_p2sh,
                    Ok(None),
                    Some(&key),
                    &payments(&[(P2SH, 100), (P2SH, 101)], &[]),
                ),
                missing(p2sh.clone()),
            ),
            (
                check(&pays_pq, Ok(None), Some(&key), &payments(&[], &[(3, 100)])),
                refused("post-quantum output index 1".to_owned()),
            ),
            (
                check(
                    &pays_pq,
                    Ok(None),
                    Some(&key),
                    &payments(&[], &[(3, 100), (4, 100), (5, 100)]),
                ),
                missing(pq_address(5)),
            ),
            (
                Wallet::with(&[]).verify(
                    Some(&key),
                    std::slice::from_ref(&asks_p2sh),
                    &[pays_p2sh.txid()],
                ),
                wallet_error(&format!(
                    "Wallet does not contain transaction {}",
                    pays_p2sh.txid()
                )),
            ),
            (
                Wallet::with(&[&pays_p2sh]).verify(Some(&key), &[], &[pays_p2sh.txid()]),
                wallet_error(
                    "Internal error: built transaction count does not match proposal step count.",
                ),
            ),
            (
                Wallet::with(&[&pays_p2sh]).verify(
                    Some(&key),
                    &[asks_p2sh.clone(), none.clone()],
                    &[pays_p2sh.txid()],
                ),
                wallet_error(
                    "Internal error: built transaction count does not match proposal step count.",
                ),
            ),
            (
                verify_built_transactions(
                    &PARAMS,
                    Some(&key),
                    vec![asks_p2sh.clone()],
                    &[pays_p2sh.txid()],
                    |_| Err("disk error"),
                    |_| Ok(None),
                )
                .map(|_| vec![])
                .map_err(|e| (e.code(), e.message().to_owned())),
                (
                    LegacyCode::Database,
                    "Failed to get transaction: disk error".to_owned(),
                ),
            ),
        ] {
            assert_eq!(result, Err((code as i32, message)));
        }
    }

    /// An output whose script has no transparent address form cannot be verified.
    #[test]
    fn unrecognized_script_rejected() {
        assert_eq!(
            check_transparent_outputs::<Infallible>(
                [(None, Zatoshis::ZERO)],
                vec![],
                None,
                no_record,
            ),
            Err(TransparentOutputError::UnrecognizedScript { vout: 0 }),
        );
    }
}

#[cfg(test)]
mod build_request_tests {
    use std::collections::HashSet;

    use proptest::prelude::*;

    use zcash_address::{ToAddress, unified::PqScheme};
    use zcash_protocol::consensus::NetworkType;

    use super::arb::*;
    use super::*;
    use crate::components::json_rpc::utils::zec_str;

    fn err_message(amounts: &[AmountParameter]) -> String {
        build_request(amounts)
            .expect_err("build_request should fail")
            .message()
            .to_string()
    }

    #[test]
    fn rejects_empty_array() {
        assert_eq!(
            err_message(&[]),
            "Invalid parameter, amounts array is empty.",
        );
    }

    #[test]
    fn builds_single_recipient() {
        let request = build_request(&[amount(T_ADDR_1, "0.1")]).expect("valid request");
        assert_eq!(request.payments().len(), 1);
    }

    #[test]
    fn builds_multiple_distinct_recipients() {
        let request = build_request(&[amount(T_ADDR_1, "0.1"), amount(T_ADDR_2, "0.2")])
            .expect("valid request");
        assert_eq!(request.payments().len(), 2);
    }

    #[test]
    fn rejects_duplicate_recipient() {
        let msg = err_message(&[amount(T_ADDR_1, "0.1"), amount(T_ADDR_1, "0.2")]);
        assert_eq!(
            msg,
            format!("Invalid parameter, duplicated recipient address: {T_ADDR_1}"),
        );
    }

    #[test]
    fn rejects_unknown_address_format() {
        let msg = err_message(&[amount("not-an-address", "0.1")]);
        assert_eq!(
            msg,
            "Invalid parameter, unknown address format: not-an-address",
        );
    }

    #[test]
    fn rejects_dust_output_to_p2pkh_recipient() {
        for zat in [1u64, 53] {
            let msg = err_message(&[amount(T_ADDR_1, &zec_str(zat))]);
            assert_eq!(
                msg,
                format!(
                    "Invalid parameter, amount {zat} zatoshis to transparent recipient {T_ADDR_1} is below the dust threshold of 54 zatoshis"
                ),
            );
        }
    }

    #[test]
    fn rejects_dust_output_to_p2sh_recipient() {
        let msg = err_message(&[amount(T_ADDR_2, "0.00000053")]);
        assert_eq!(
            msg,
            format!(
                "Invalid parameter, amount 53 zatoshis to transparent recipient {T_ADDR_2} is below the dust threshold of 54 zatoshis"
            ),
        );
    }

    #[test]
    fn accepts_smallest_non_dust_transparent_output() {
        let request = build_request(&[
            amount(T_ADDR_1, "0.00000054"),
            amount(T_ADDR_2, "0.00000054"),
        ])
        .expect("54 zatoshis is the smallest standard transparent output");
        assert_eq!(request.payments().len(), 2);
    }

    /// A post-quantum output is larger than a P2PKH or P2SH output, thus its threshold is
    /// higher.
    #[test]
    fn post_quantum_recipient_has_its_own_dust_threshold() {
        let recipient = Address::Unified(Box::new(UnifiedAddress::from_pq_p2sh_receiver(
            None,
            PqP2shReceiver::from_parts(PqScheme::BONSAI, [7; 32]),
            None,
            None,
        )))
        .encode(&consensus::Network::MainNetwork);

        assert_eq!(
            build_request(&[amount(&recipient, &zec_str(56))])
                .map(|request| request.payments().len())
                .map_err(|e| e.message().to_owned()),
            Err(format!(
                "Invalid parameter, amount 56 zatoshis to transparent recipient {recipient} is below the dust threshold of 57 zatoshis"
            )),
        );
        let request = build_request(&[amount(&recipient, &zec_str(57))])
            .expect("57 zatoshis is the smallest standard post-quantum output");
        assert_eq!(request.payments().len(), 1);
    }

    #[test]
    fn dust_rule_does_not_apply_to_shielded_or_unified_recipients() {
        // Shielded outputs have no dust rule; a UA with shielded receivers is paid shielded.
        for addr in [SAPLING_ADDR, UNIFIED_ADDR_1] {
            let request = build_request(&[amount(addr, "0.00000001")]).expect("valid request");
            assert_eq!(request.payments().len(), 1);
        }
    }

    #[test]
    fn dust_check_runs_before_the_total_is_accumulated() {
        // A dust recipient is reported even when it is not the first payment.
        let msg = err_message(&[amount(SAPLING_ADDR, "1"), amount(T_ADDR_1, "0.00000001")]);
        assert!(msg.contains("below the dust threshold"), "{msg}");
    }

    #[test]
    fn rejects_memo_to_transparent_recipient() {
        // The memo is valid hex (so memo parsing succeeds), but transparent recipients
        // cannot carry a memo.
        let msg = err_message(&[amount_with_memo(T_ADDR_1, "0.1", "00")]);
        assert_eq!(msg, "Cannot send memo to transparent recipient");
    }

    #[test]
    fn builds_batch_across_all_protocols_at_once() {
        // An exchange paying out to recipients on different protocols (transparent, Sapling,
        // and two unified/Orchard) in a single transaction.
        let request = build_request(&[
            amount(T_ADDR_1, "0.1"),
            amount(SAPLING_ADDR, "0.2"),
            amount(UNIFIED_ADDR_1, "0.3"),
            amount(UNIFIED_ADDR_2, "0.4"),
        ])
        .expect("a mixed-protocol batch should build a request");
        assert_eq!(request.payments().len(), 4);
    }

    proptest! {
        /// For any non-empty list of recipients drawn from the address pool, `build_request`
        /// succeeds with one payment per recipient exactly when all addresses are distinct,
        /// and otherwise rejects the request as a duplicate.
        #[test]
        fn dedups_iff_all_recipients_distinct(
            indices in prop::collection::vec(0..ADDR_POOL.len(), 1..8),
        ) {
            let amounts = indices
                .iter()
                .map(|&i| amount(ADDR_POOL[i], "0.1"))
                .collect::<Vec<_>>();

            let unique = indices.iter().collect::<HashSet<_>>().len();
            let result = build_request(&amounts);

            if unique == indices.len() {
                let request = result.expect("distinct recipients should build a request");
                prop_assert_eq!(request.payments().len(), indices.len());
            } else {
                let err = result.expect_err("duplicate recipients should be rejected");
                prop_assert!(err.message().contains("duplicated recipient address"));
            }
        }

        /// An exchange-style batch withdrawal: any set of distinct recipients drawn from the
        /// mixed-protocol pool, each with its own amount at or above the transparent dust
        /// threshold, builds a request with exactly that many payments. Exercises N
        /// recipients spanning the transparent, Sapling, and unified (Orchard) protocols
        /// simultaneously.
        #[test]
        fn builds_distinct_mixed_protocol_batches(
            pool_indices in prop::sample::subsequence(
                (0..ADDR_POOL.len()).collect::<Vec<_>>(),
                1..=ADDR_POOL.len(),
            ),
            zatoshis in prop::collection::vec(
                u64::from(TRANSPARENT_DUST_THRESHOLD)..=1_000_000_000,
                ADDR_POOL.len(),
            ),
        ) {
            let amounts = pool_indices
                .iter()
                .enumerate()
                .map(|(i, &pool_idx)| amount(ADDR_POOL[pool_idx], &zec_str(zatoshis[i])))
                .collect::<Vec<_>>();

            let request = build_request(&amounts)
                .expect("a batch of distinct mixed-protocol recipients should build a request");
            prop_assert_eq!(request.payments().len(), pool_indices.len());
        }

        /// Any amount below the dust threshold is rejected for a transparent recipient and
        /// accepted for a shielded or unified one, wherever it sits in the batch.
        #[test]
        fn dust_rejection_depends_only_on_the_recipient_kind(
            pool_idx in 0..ADDR_POOL.len(),
            zat in 1u64..u64::from(TRANSPARENT_DUST_THRESHOLD),
            dust_first in any::<bool>(),
        ) {
            let dust = amount(ADDR_POOL[pool_idx], &zec_str(zat));
            let other = ADDR_POOL
                .iter()
                .find(|a| **a != ADDR_POOL[pool_idx])
                .map(|a| amount(a, "1"))
                .expect("pool has more than one address");
            let amounts = if dust_first { [dust, other] } else { [other, dust] };

            let result = build_request(&amounts);
            if ZcashAddress::try_from_encoded(ADDR_POOL[pool_idx])
                .expect("pool addresses are valid")
                .is_transparent_only()
            {
                let err = result.expect_err("dust to a transparent recipient is rejected");
                prop_assert!(err.message().contains("below the dust threshold"), "{}", err.message());
            } else {
                let request = result.expect("shielded recipients have no dust rule");
                prop_assert_eq!(request.payments().len(), 2);
            }
        }

        /// A Sprout recipient is rejected as an invalid parameter, as in `zcashd`, on
        /// every network and for every Sprout payload.
        #[test]
        fn rejects_a_sprout_recipient(
            net in prop_oneof![Just(NetworkType::Main), Just(NetworkType::Test)],
            payload in prop::array::uniform(any::<u8>()),
        ) {
            let sprout = ZcashAddress::from_sprout(net, payload).encode();
            let err = build_request(&[amount(&sprout, "0.1")])
                .expect_err("a Sprout recipient should be rejected");
            prop_assert_eq!(
                err,
                LegacyCode::InvalidParameter
                    .with_static("Sending funds into the Sprout pool is no longer supported.")
            );
        }
    }
}

#[cfg(test)]
mod privacy_policy_tests {
    use proptest::prelude::*;

    use super::*;

    const ALL_POLICIES: &[PrivacyPolicy] = &[
        PrivacyPolicy::FullPrivacy,
        PrivacyPolicy::AllowRevealedAmounts,
        PrivacyPolicy::AllowRevealedRecipients,
        PrivacyPolicy::AllowRevealedSenders,
        PrivacyPolicy::AllowFullyTransparent,
        PrivacyPolicy::AllowLinkingAccountAddresses,
        PrivacyPolicy::NoPrivacy,
    ];

    #[test]
    fn parse_privacy_policy_defaults_to_full_privacy_when_absent() {
        assert_eq!(
            parse_privacy_policy(None).unwrap(),
            PrivacyPolicy::FullPrivacy,
        );
    }

    #[test]
    fn parse_privacy_policy_accepts_every_known_policy() {
        // Every policy round-trips through its string name.
        for &policy in ALL_POLICIES {
            let name: &'static str = policy.into();
            assert_eq!(parse_privacy_policy(Some(name)).unwrap(), policy);
        }
    }

    #[test]
    fn parse_privacy_policy_rejects_legacy_compat() {
        // These messages are localized, so the loader must be populated before
        // asserting on them; `fl!` is inert until a language is loaded.
        crate::i18n::load_languages(&[]);

        let err = parse_privacy_policy(Some("LegacyCompat"))
            .expect_err("LegacyCompat should be rejected");
        assert_eq!(
            err.message(),
            "LegacyCompat privacy policy is unsupported in Zallet",
        );
    }

    #[test]
    fn parse_privacy_policy_rejects_unknown_policy() {
        crate::i18n::load_languages(&[]);

        let err =
            parse_privacy_policy(Some("Whatever")).expect_err("unknown policy should be rejected");
        assert_eq!(err.message(), "Unknown privacy policy Whatever");
    }

    #[test]
    fn meet_with_full_privacy_is_identity() {
        // `FullPrivacy` is the lattice top: meeting it with any policy yields that policy.
        for &policy in ALL_POLICIES {
            assert_eq!(PrivacyPolicy::FullPrivacy.meet(policy), policy);
            assert_eq!(policy.meet(PrivacyPolicy::FullPrivacy), policy);
        }
    }

    #[test]
    fn meet_with_no_privacy_is_no_privacy() {
        // `NoPrivacy` is the lattice bottom: meeting it with any policy yields `NoPrivacy`.
        for &policy in ALL_POLICIES {
            assert_eq!(
                PrivacyPolicy::NoPrivacy.meet(policy),
                PrivacyPolicy::NoPrivacy,
            );
            assert_eq!(
                policy.meet(PrivacyPolicy::NoPrivacy),
                PrivacyPolicy::NoPrivacy,
            );
        }
    }

    #[test]
    fn meet_is_commutative() {
        for &a in ALL_POLICIES {
            for &b in ALL_POLICIES {
                assert_eq!(
                    a.meet(b),
                    b.meet(a),
                    "meet should be commutative: {a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn meet_combines_transparent_sender_and_recipient() {
        // Revealing both senders and recipients requires the fully-transparent policy.
        assert_eq!(
            PrivacyPolicy::AllowRevealedSenders.meet(PrivacyPolicy::AllowRevealedRecipients),
            PrivacyPolicy::AllowFullyTransparent,
        );
    }

    #[test]
    fn a_policy_is_compatible_with_itself_and_stricter_ones() {
        // A caller-supplied policy must permit everything a required policy needs. Any policy
        // satisfies `FullPrivacy`, and `NoPrivacy` satisfies any required policy.
        for &policy in ALL_POLICIES {
            assert!(policy.is_compatible_with(PrivacyPolicy::FullPrivacy));
            assert!(PrivacyPolicy::NoPrivacy.is_compatible_with(policy));
        }
    }

    /// A proptest strategy yielding an arbitrary [`PrivacyPolicy`].
    fn arb_policy() -> impl Strategy<Value = PrivacyPolicy> {
        prop::sample::select(ALL_POLICIES.to_vec())
    }

    proptest! {
        /// `meet` is the greatest-lower-bound of a lattice, so it must be idempotent,
        /// commutative, and associative. `required_privacy_policy` folds proposal steps with
        /// `meet`, so these algebraic laws are what make that fold well-defined.
        #[test]
        fn meet_is_idempotent(a in arb_policy()) {
            prop_assert_eq!(a.meet(a), a);
        }

        #[test]
        fn meet_is_commutative_prop(a in arb_policy(), b in arb_policy()) {
            prop_assert_eq!(a.meet(b), b.meet(a));
        }

        #[test]
        fn meet_is_associative(a in arb_policy(), b in arb_policy(), c in arb_policy()) {
            prop_assert_eq!(a.meet(b).meet(c), a.meet(b.meet(c)));
        }

        /// Any string that is neither a known policy name nor the rejected `"LegacyCompat"`
        /// is reported as an unknown policy.
        #[test]
        fn parse_privacy_policy_rejects_arbitrary_unknown_strings(s in "[A-Za-z]{0,24}") {
            crate::i18n::load_languages(&[]);

            prop_assume!(PrivacyPolicy::from_str(&s).is_none() && s != "LegacyCompat");
            let err = parse_privacy_policy(Some(&s))
                .expect_err("an unknown policy name should be rejected");
            let expected = format!("Unknown privacy policy {s}");
            prop_assert_eq!(err.message(), expected);
        }
    }
}

#[cfg(test)]
mod proposal_policy_tests {
    //! Tests for the pure proposal checks — [`enforce_privacy_policy`],
    //! [`required_privacy_policy`], [`check_shielded_action_limits`],
    //! [`check_sapling_pool_deposit`], and [`ensure_key_spends_inputs`] — over
    //! in-memory proposals built from dummy notes. Note contents beyond pool and value
    //! are irrelevant to the code under test, so fixed keys and randomness suffice.

    use std::collections::BTreeMap;

    use incrementalmerkletree::Position;
    use nonempty::NonEmpty;
    use proptest::prelude::*;
    use transparent::{
        address::TransparentAddress,
        bundle::{OutPoint, TxOut},
    };
    use zcash_address::unified::{PqP2shReceiver, PqScheme};
    use zcash_client_backend::{
        data_api::{
            AccountMeta, ChangeReceivers,
            anchor_retention::{AnchorRetentionInterval, PoolMigrationParams},
            wallet::{ConfirmationsPolicy, TargetHeight},
        },
        fees::{ChangeError, ChangeStrategy, ChangeValue, TransactionBalance},
        proposal::{ShieldedInputs, StepOutput, StepOutputIndex},
        wallet::{Note, ReceivedNote, WalletTransparentOutput},
    };
    use zcash_primitives::transaction::{
        TxVersion, components::orchard::bundle_version_for_branch,
    };
    use zcash_protocol::{
        consensus::{self, BlockHeight},
        zip318::BlockSpacing,
    };

    use super::{privacy::TransparentInputs, *};
    use crate::config::ZalletConfig;

    /// The value of every dummy input note.
    const NOTE_VALUE: u64 = 20_000;

    /// Constructs a dummy note in the given shielded pool.
    fn note_in_pool(pool: ShieldedPool, value: u64) -> Note {
        match pool {
            ShieldedPool::Sapling => {
                let (_, recipient) = sapling::zip32::ExtendedSpendingKey::master(&[0x2a; 32])
                    .expect("the test seed derives a valid master key")
                    .default_address();
                Note::Sapling(sapling::Note::from_parts(
                    recipient,
                    sapling::value::NoteValue::from_raw(value),
                    sapling::Rseed::AfterZip212([0x1b; 32]),
                ))
            }
            ShieldedPool::Orchard | ShieldedPool::Ironwood => {
                let sk: orchard::keys::SpendingKey =
                    Option::from(orchard::keys::SpendingKey::from_bytes([0x2a; 32]))
                        .expect("valid spending key");
                let recipient = orchard::keys::FullViewingKey::from(&sk)
                    .address_at(0u32, zip32::Scope::External);
                let rho =
                    Option::from(orchard::note::Rho::from_bytes(&[0; 32])).expect("valid rho");
                let rseed = Option::from(orchard::note::RandomSeed::from_bytes([0x1b; 32], &rho))
                    .expect("valid rseed");
                let (version, value_pool) = if pool == ShieldedPool::Ironwood {
                    (orchard::note::NoteVersion::V3, orchard::ValuePool::Ironwood)
                } else {
                    (orchard::note::NoteVersion::V2, orchard::ValuePool::Orchard)
                };
                Note::Orchard {
                    note: Option::from(orchard::note::Note::from_parts(
                        recipient,
                        orchard::value::NoteValue::from_raw(value),
                        rho,
                        rseed,
                        version,
                    ))
                    .expect("valid note"),
                    pool: value_pool,
                }
            }
        }
    }

    /// Wraps one dummy note of [`NOTE_VALUE`] per entry of `pools` as a step's shielded
    /// inputs.
    fn shielded_inputs_spending(pools: &[ShieldedPool]) -> ShieldedInputs<u32> {
        shielded_inputs_from(TxId::from_bytes([0; 32]), pools)
    }

    /// As [`shielded_inputs_spending`], with notes that the transaction `txid` created.
    fn shielded_inputs_from(txid: TxId, pools: &[ShieldedPool]) -> ShieldedInputs<u32> {
        let notes = pools
            .iter()
            .enumerate()
            .map(|(i, pool)| {
                ReceivedNote::from_parts(
                    i as u32,
                    txid,
                    i as u16,
                    note_in_pool(*pool, NOTE_VALUE),
                    zip32::Scope::External,
                    Position::from(i as u64),
                    Some(BlockHeight::from_u32(100)),
                    None,
                )
            })
            .collect::<Vec<_>>();
        ShieldedInputs::from_parts(NonEmpty::from_vec(notes).expect("at least one input pool"))
    }

    /// A single-step proposal spending one dummy note per entry of `input_pools`, paying
    /// `request` (whose payments are placed in `payment_pools`) and returning `change`;
    /// the input value not consumed by payments or change becomes the fee, keeping the
    /// step balanced.
    fn build_proposal(
        input_pools: &[ShieldedPool],
        request: TransactionRequest,
        payment_pools: BTreeMap<usize, PoolType>,
        change: Vec<ChangeValue>,
    ) -> Proposal<(), u32> {
        let input_total = NOTE_VALUE * input_pools.len() as u64;
        let payments_total = u64::from(
            request
                .total()
                .expect("no overflow")
                .expect("all payments carry amounts"),
        );
        let change_total = change.iter().map(|c| u64::from(c.value())).sum::<u64>();
        let fee = input_total
            .checked_sub(payments_total + change_total)
            .expect("inputs cover outputs");

        Proposal::single_step(
            request,
            payment_pools,
            vec![],
            Some(shielded_inputs_spending(input_pools)),
            BlockHeight::from_u32(100),
            TransactionBalance::new(change, Zatoshis::const_from_u64(fee)).expect("valid balance"),
            (),
            TargetHeight::from(BlockHeight::from_u32(TARGET_HEIGHT)),
            ConfirmationsPolicy::default(),
            false,
            false,
        )
        .expect("valid proposal")
    }

    /// A proposal spending one Orchard note to pay `amount` to `recipient` from `pool`.
    fn payment_proposal(
        params: &Network,
        recipient: Address,
        pool: PoolType,
        amount: u64,
    ) -> Proposal<(), u32> {
        build_proposal(
            &[ShieldedPool::Orchard],
            TransactionRequest::new(vec![Payment::without_memo(
                recipient.to_zcash_address(params),
                Zatoshis::const_from_u64(amount),
            )])
            .expect("a single payment is a valid request"),
            BTreeMap::from([(0, pool)]),
            vec![],
        )
    }

    proptest! {
        /// A transparent-pool payment to a unified address is expected as a post-quantum
        /// output exactly when the address's transparent receiver is a post-quantum P2SH
        /// receiver, and as a P2PKH or P2SH output otherwise. A payment from a shielded
        /// pool is expected as neither.
        #[test]
        fn transparent_payments_follow_the_transparent_receiver(
            commitment in any::<[u8; 32]>(),
            orchard_sk in any::<[u8; 32]>(),
            p2pkh in any::<[u8; 20]>(),
            p2sh in any::<[u8; 20]>(),
            amount in 1..NOTE_VALUE,
        ) {
            let orchard_sk: Option<orchard::keys::SpendingKey> =
                orchard::keys::SpendingKey::from_bytes(orchard_sk).into();
            prop_assume!(orchard_sk.is_some());
            let orchard = orchard::keys::FullViewingKey::from(
                &orchard_sk.expect("checked by prop_assume"),
            )
            .address_at(0u32, zip32::Scope::External);
            let params = Network::Consensus(consensus::Network::TestNetwork);
            let pq_receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, commitment);
            let pq = Address::Unified(Box::new(UnifiedAddress::from_pq_p2sh_receiver(
                None,
                pq_receiver,
                None,
                None,
            )));
            let orchard_and_pq = Address::Unified(Box::new(
                UnifiedAddress::from_pq_p2sh_receiver(Some(orchard), pq_receiver, None, None),
            ));
            let p2pkh = TransparentAddress::PublicKeyHash(p2pkh);
            let p2sh = TransparentAddress::ScriptHash(p2sh);
            let ua_legacy_p2sh = Address::Unified(Box::new(
                UnifiedAddress::from_receivers(Some(orchard), None, Some(p2sh), None, None)
                    .expect("a receiver set with a shielded receiver is valid"),
            ));
            let orchard_pool = PoolType::Shielded(ShieldedPool::Orchard);
            let value = Zatoshis::const_from_u64(amount);

            let expected = |recipient: Address, pool| {
                let proposal = payment_proposal(&params, recipient, pool, amount);
                proposed_transparent_payments(&params, &proposal)
            };
            let pq_payment = vec![TransparentPayments {
                legacy: vec![],
                pq: vec![(pq_receiver, value)],
            }];
            let legacy_payment = |addr| {
                vec![TransparentPayments {
                    legacy: vec![(addr, value)],
                    pq: vec![],
                }]
            };
            let no_payment = vec![TransparentPayments::default()];

            prop_assert_eq!(expected(pq, PoolType::Transparent), Ok(pq_payment.clone()));
            prop_assert_eq!(
                expected(orchard_and_pq.clone(), PoolType::Transparent),
                Ok(pq_payment)
            );
            prop_assert_eq!(expected(orchard_and_pq, orchard_pool), Ok(no_payment.clone()));
            prop_assert_eq!(
                expected(Address::Transparent(p2pkh), PoolType::Transparent),
                Ok(legacy_payment(p2pkh))
            );
            prop_assert_eq!(
                expected(ua_legacy_p2sh.clone(), PoolType::Transparent),
                Ok(legacy_payment(p2sh))
            );
            prop_assert_eq!(expected(ua_legacy_p2sh, orchard_pool), Ok(no_payment));
        }

        /// A unified address can only be paid at its post-quantum P2SH receiver exactly
        /// when that is its only receiver.
        #[test]
        fn only_pq_receiver_payable_addresses_are_detected(
            commitment in any::<[u8; 32]>(),
            orchard_sk in any::<[u8; 32]>(),
            p2sh in any::<[u8; 20]>(),
        ) {
            let orchard_sk: Option<orchard::keys::SpendingKey> =
                orchard::keys::SpendingKey::from_bytes(orchard_sk).into();
            prop_assume!(orchard_sk.is_some());
            let orchard = orchard::keys::FullViewingKey::from(
                &orchard_sk.expect("checked by prop_assume"),
            )
            .address_at(0u32, zip32::Scope::External);
            let pq_receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, commitment);

            prop_assert!(only_pq_receiver_payable(&UnifiedAddress::from_pq_p2sh_receiver(
                None,
                pq_receiver,
                None,
                None,
            )));
            prop_assert!(!only_pq_receiver_payable(&UnifiedAddress::from_pq_p2sh_receiver(
                Some(orchard),
                pq_receiver,
                None,
                None,
            )));
            prop_assert!(!only_pq_receiver_payable(
                &UnifiedAddress::from_receivers(
                    None,
                    None,
                    Some(TransparentAddress::ScriptHash(p2sh)),
                    None,
                    None,
                )
                .expect("a transparent-only receiver set is valid"),
            ));
        }

        /// A post-quantum P2SH receiver is payable exactly from the NU8 activation
        /// height, and never on a network that does not schedule NU8.
        #[test]
        fn pq_receivers_are_payable_from_nu8(
            nu8_height in 2u32..1_000_000,
            target_height in 1u32..2_000_000,
        ) {
            let params = regtest_with_nu8(Some(nu8_height));
            prop_assert_eq!(
                pq_receivers_payable_at(&params, BlockHeight::from_u32(target_height)),
                target_height >= nu8_height
            );
            prop_assert!(!pq_receivers_payable_at(
                &regtest_with_nu8(None),
                BlockHeight::from_u32(target_height)
            ));
        }

        /// The post-quantum outputs of a transaction verify exactly when they are the
        /// requested payments, in any order, each paid once.
        #[test]
        fn pq_outputs_must_be_exactly_the_requested_payments(
            commitments in proptest::collection::hash_set(any::<[u8; 32]>(), 2..6),
            other_commitment in any::<[u8; 32]>(),
            amount in 1..NOTE_VALUE,
            rotation in any::<prop::sample::Index>(),
        ) {
            prop_assume!(!commitments.contains(&other_commitment));
            let value = Zatoshis::const_from_u64(amount);
            let other_value = (value + Zatoshis::const_from_u64(1)).expect("below MAX_MONEY");
            let receiver =
                |commitment| PqP2shReceiver::from_parts(PqScheme::BONSAI, commitment);
            let payments: Vec<_> = commitments
                .into_iter()
                .map(|commitment| (receiver(commitment), value))
                .collect();
            let mut outputs = payments.clone();
            outputs.rotate_left(rotation.index(payments.len()));

            // The requested payments verify whatever their order.
            prop_assert_eq!(check_pq_outputs(outputs.clone(), payments.clone()), Ok(()));
            prop_assert_eq!(check_pq_outputs(vec![], vec![]), Ok(()));

            // An output to a receiver that was not requested is refused.
            let mut extra = outputs.clone();
            extra.push((receiver(other_commitment), value));
            prop_assert_eq!(
                check_pq_outputs(extra, payments.clone()),
                Err(PqOutputError::Unrequested { index: outputs.len() })
            );

            // So is one output redirected to another receiver, or with another value.
            let mut redirected = outputs.clone();
            redirected[0].0 = receiver(other_commitment);
            prop_assert_eq!(
                check_pq_outputs(redirected, payments.clone()),
                Err(PqOutputError::Unrequested { index: 0 })
            );
            let mut revalued = outputs.clone();
            revalued[0].1 = other_value;
            prop_assert_eq!(
                check_pq_outputs(revalued, payments.clone()),
                Err(PqOutputError::Unrequested { index: 0 })
            );

            // A payment is not satisfied twice by paying another one twice.
            let mut repeated = outputs.clone();
            repeated[1] = repeated[0];
            prop_assert_eq!(
                check_pq_outputs(repeated, payments.clone()),
                Err(PqOutputError::Unrequested { index: 1 })
            );

            // Two equal payments need two outputs.
            let twice = vec![payments[0], payments[0]];
            prop_assert_eq!(check_pq_outputs(twice.clone(), twice.clone()), Ok(()));
            prop_assert_eq!(
                check_pq_outputs(vec![payments[0]], twice),
                Err(PqOutputError::MissingPayment(payments[0].0))
            );

            // A requested payment that the transaction lacks is refused.
            let dropped = outputs[1..].to_vec();
            prop_assert_eq!(
                check_pq_outputs(dropped, payments.clone()),
                Err(PqOutputError::MissingPayment(outputs[0].0))
            );
            prop_assert_eq!(
                check_pq_outputs(vec![], vec![payments[0]]),
                Err(PqOutputError::MissingPayment(payments[0].0))
            );
        }
    }

    fn orchard_receiver() -> orchard::Address {
        let sk: orchard::keys::SpendingKey =
            Option::from(orchard::keys::SpendingKey::from_bytes([0x2a; 32]))
                .expect("valid spending key");
        orchard::keys::FullViewingKey::from(&sk).address_at(0u32, zip32::Scope::External)
    }

    /// A unified address with an Orchard receiver, and with `transparent` if it is present.
    fn unified_address(transparent: Option<TransparentAddress>) -> Address {
        Address::Unified(Box::new(
            UnifiedAddress::from_receivers(Some(orchard_receiver()), None, transparent, None, None)
                .expect("a receiver set with a shielded receiver is valid"),
        ))
    }

    /// The receiver of a transparent-pool payment is the one that the transaction builder
    /// pays, for each kind of address.
    #[test]
    fn the_receiver_is_known_for_each_address_kind() {
        let params = Network::Consensus(consensus::Network::TestNetwork);
        let p2pkh = TransparentAddress::PublicKeyHash([1; 20]);
        let p2sh = TransparentAddress::ScriptHash([2; 20]);
        let pq_receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, [3; 32]);
        let pq = UnifiedAddress::from_pq_p2sh_receiver(
            Some(orchard_receiver()),
            pq_receiver,
            None,
            None,
        );
        let legacy = TransparentReceiver::Legacy;
        let (_, sapling) = sapling::zip32::ExtendedSpendingKey::master(&[0x2a; 32])
            .expect("the test seed derives a valid master key")
            .default_address();

        for (address, expected) in [
            (Address::Transparent(p2pkh), Ok(legacy(p2pkh))),
            (Address::Transparent(p2sh), Ok(legacy(p2sh))),
            (
                Address::Tex([4; 20]),
                Ok(legacy(TransparentAddress::PublicKeyHash([4; 20]))),
            ),
            (unified_address(Some(p2pkh)), Ok(legacy(p2pkh))),
            (unified_address(Some(p2sh)), Ok(legacy(p2sh))),
            (
                unified_address(None),
                Err(PaymentError::NoTransparentReceiver),
            ),
            (
                Address::Unified(Box::new(pq)),
                Ok(TransparentReceiver::PqP2sh(pq_receiver)),
            ),
            (
                Address::Sapling(Box::new(sapling)),
                Err(PaymentError::NotTransparent),
            ),
        ] {
            let address = address.to_zcash_address(&params);
            assert_eq!(
                transparent_receiver(&params, &address),
                expected,
                "{address}"
            );
        }

        // An address of a different network has no receiver on this one.
        let mainnet = Network::Consensus(consensus::Network::MainNetwork);
        let address = Address::Transparent(p2pkh).to_zcash_address(&mainnet);
        assert_eq!(
            transparent_receiver(&params, &address),
            Err(PaymentError::NotTransparent),
        );
    }

    /// The payments of a proposal are those of the transparent pool, each with its own
    /// receiver and amount. A shielded payment is not one of them, also if its recipient has
    /// a transparent receiver.
    #[test]
    fn proposed_payments_are_those_of_the_transparent_pool() {
        let params = Network::Consensus(consensus::Network::TestNetwork);
        let p2pkh = TransparentAddress::PublicKeyHash([1; 20]);
        let p2sh = TransparentAddress::ScriptHash([2; 20]);
        let value = Zatoshis::const_from_u64;
        let pq_receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, [3; 32]);
        let pq = Address::Unified(Box::new(UnifiedAddress::from_pq_p2sh_receiver(
            None,
            pq_receiver,
            None,
            None,
        )));
        let orchard_pool = PoolType::Shielded(ShieldedPool::Orchard);
        let payments = [
            (
                Address::Transparent(p2pkh),
                value(100),
                PoolType::Transparent,
            ),
            (unified_address(Some(p2pkh)), value(200), orchard_pool),
            (
                unified_address(Some(p2sh)),
                value(300),
                PoolType::Transparent,
            ),
            (pq, value(400), PoolType::Transparent),
        ];

        let request = TransactionRequest::new(
            payments
                .iter()
                .map(|(address, amount, _)| {
                    Payment::without_memo(address.to_zcash_address(&params), *amount)
                })
                .collect(),
        )
        .expect("the request is valid");
        let pools = payments
            .iter()
            .enumerate()
            .map(|(index, (_, _, pool))| (index, *pool))
            .collect();
        let proposal = build_proposal(&[ShieldedPool::Orchard], request, pools, vec![]);

        assert_eq!(
            proposed_transparent_payments(&params, &proposal),
            Ok(vec![TransparentPayments {
                legacy: vec![(p2pkh, value(100)), (p2sh, value(300))],
                pq: vec![(pq_receiver, value(400))],
            }]),
        );
    }

    /// A proposal with no payments: spends one dummy note per entry of `input_pools` and
    /// returns `change`.
    fn change_only_proposal(
        input_pools: &[ShieldedPool],
        change: Vec<ChangeValue>,
    ) -> Proposal<(), u32> {
        build_proposal(
            input_pools,
            TransactionRequest::empty(),
            BTreeMap::new(),
            change,
        )
    }

    fn change(pool: ShieldedPool, value: u64) -> ChangeValue {
        ChangeValue::shielded(pool, Zatoshis::const_from_u64(value), None)
    }

    /// A single-step proposal funded by one transparent input worth `input_value`, paying
    /// `request` (whose payments are placed in `payment_pools`) and returning `change`; the
    /// value not consumed by payments or change becomes the fee, keeping the step balanced.
    ///
    /// A P2PKH outpoint stands in for the transparent input; its script only has to parse
    /// back to an address so that the proposal reports a transparent input.
    fn transparent_funded_proposal(
        input_value: u64,
        request: TransactionRequest,
        payment_pools: BTreeMap<usize, PoolType>,
        change: Vec<ChangeValue>,
    ) -> Proposal<(), u32> {
        let address = TransparentAddress::PublicKeyHash([0; 20]);
        transparent_inputs_proposal(&[(address, input_value)], request, payment_pools, change)
    }

    /// The general form of [`transparent_funded_proposal`]: `inputs` has the address and the
    /// value of each transparent input.
    fn transparent_inputs_proposal(
        inputs: &[(TransparentAddress, u64)],
        request: TransactionRequest,
        payment_pools: BTreeMap<usize, PoolType>,
        change: Vec<ChangeValue>,
    ) -> Proposal<(), u32> {
        let input_value = inputs.iter().map(|(_, value)| value).sum::<u64>();
        let payments_total = u64::from(
            request
                .total()
                .expect("no overflow")
                .expect("all payments carry amounts"),
        );
        let change_total = change.iter().map(|c| u64::from(c.value())).sum::<u64>();
        let fee = input_value
            .checked_sub(payments_total + change_total)
            .expect("input covers outputs");

        let utxo = |(i, (address, value)): (usize, &(TransparentAddress, u64))| {
            let txout = TxOut::new(Zatoshis::const_from_u64(*value), address.script().into());
            WalletTransparentOutput::<()>::from_parts(
                OutPoint::new([0; 32], i as u32),
                txout,
                Some(BlockHeight::from_u32(100)),
                None,
                None,
                None,
            )
            .expect("a P2PKH output has a recipient address")
        };

        Proposal::single_step(
            request,
            payment_pools,
            inputs.iter().enumerate().map(utxo).collect(),
            None,
            BlockHeight::from_u32(100),
            TransactionBalance::new(change, Zatoshis::const_from_u64(fee)).expect("valid balance"),
            (),
            TargetHeight::from(BlockHeight::from_u32(TARGET_HEIGHT)),
            ConfirmationsPolicy::default(),
            false,
            false,
        )
        .expect("valid proposal")
    }

    /// [`step_flows`] reads each transparent fact of a step: how many addresses the step
    /// spends from, whether it pays a transparent recipient, and whether it has transparent
    /// change.
    #[test]
    fn step_flows_reads_the_transparent_facts() {
        const OUTPUT_VALUE: u64 = 1_000;
        let [first, second] = [[1; 20], [2; 20]].map(TransparentAddress::PublicKeyHash);

        for (inputs, transparent_inputs) in [
            (vec![], TransparentInputs::None),
            (vec![first], TransparentInputs::OneAddress),
            (vec![first, first], TransparentInputs::OneAddress),
            (vec![first, second], TransparentInputs::SeveralAddresses),
        ] {
            for (transparent_recipient, transparent_change) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                let (request, payment_pools) = if transparent_recipient {
                    let recipient = Address::Transparent(first)
                        .to_zcash_address(&Network::Consensus(consensus::Network::MainNetwork));
                    let payment =
                        Payment::without_memo(recipient, Zatoshis::const_from_u64(OUTPUT_VALUE));
                    (
                        TransactionRequest::new(vec![payment]).expect("one payment is valid"),
                        BTreeMap::from([(0, PoolType::Transparent)]),
                    )
                } else {
                    (TransactionRequest::empty(), BTreeMap::new())
                };
                let change = transparent_change
                    .then(|| ChangeValue::transparent(Zatoshis::const_from_u64(OUTPUT_VALUE)))
                    .into_iter()
                    .collect();

                let proposal = if inputs.is_empty() {
                    build_proposal(&[ShieldedPool::Orchard], request, payment_pools, change)
                } else {
                    let inputs = inputs.iter().map(|addr| (*addr, NOTE_VALUE));
                    let inputs = inputs.collect::<Vec<_>>();
                    transparent_inputs_proposal(&inputs, request, payment_pools, change)
                };

                assert_eq!(
                    step_flows(proposal.steps().first()),
                    StepFlows {
                        transparent_inputs,
                        transparent_recipient,
                        transparent_change,
                        shielded_pool_crossed_into: None,
                    },
                    "inputs {inputs:?}",
                );
            }
        }
    }

    /// [`step_pools`] reads each input and each output of a step, with none left out.
    #[test]
    fn step_pools_reads_each_input_and_output() {
        let [first, second] = [[1; 20], [2; 20]].map(TransparentAddress::PublicKeyHash);
        let (sapling, orchard) = (ShieldedPool::Sapling, ShieldedPool::Orchard);

        let from_transparent = transparent_inputs_proposal(
            &[(first, 10_000), (second, 10_000), (first, 10_000)],
            sapling_payment(5_000),
            sapling_payment_pools(),
            vec![
                change(orchard, 1_000),
                ChangeValue::transparent(Zatoshis::const_from_u64(1_000)),
            ],
        );
        assert_eq!(
            step_pools(from_transparent.steps().first()),
            StepPools {
                transparent_inputs: [first, second, first]
                    .map(TransparentReceiver::Legacy)
                    .to_vec(),
                spends_prior_step: false,
                spent_notes: vec![],
                payments: vec![PoolType::SAPLING],
                change: vec![PoolType::ORCHARD, PoolType::Transparent],
            },
        );

        let from_notes = change_only_proposal(
            &[sapling, orchard, sapling],
            vec![change(sapling, 1_000), change(orchard, 1_000)],
        );
        assert_eq!(
            step_pools(from_notes.steps().first()),
            StepPools {
                transparent_inputs: vec![],
                spends_prior_step: false,
                spent_notes: vec![sapling, orchard, sapling],
                payments: vec![],
                change: vec![PoolType::SAPLING, PoolType::ORCHARD],
            },
        );
    }

    /// The number of items in each list of a long step, and of steps in a long proposal. A
    /// test with few items cannot find a reader that stops after them.
    const LONG: usize = 40;

    /// The pools of the payments and of the change outputs of a long step, in order.
    const OUTPUT_POOLS: [PoolType; 3] =
        [PoolType::ORCHARD, PoolType::SAPLING, PoolType::Transparent];

    /// The address that receives the payment `index` of a long step in the transparent pool.
    fn long_recipient(index: usize) -> TransparentAddress {
        TransparentAddress::PublicKeyHash([index as u8; 20])
    }

    /// A step with [`LONG`] transparent inputs, notes, payments and change outputs. The items
    /// of each list differ.
    fn long_step(params: &Network) -> Step<u32> {
        let value = Zatoshis::const_from_u64;
        let (_, sapling) = sapling::zip32::ExtendedSpendingKey::master(&[0x2a; 32])
            .expect("the test seed derives a valid master key")
            .default_address();
        let pool = |index: usize| OUTPUT_POOLS[index % OUTPUT_POOLS.len()];

        let inputs = (0..LONG).map(|index| {
            let txout = TxOut::new(value(NOTE_VALUE), long_recipient(index).script().into());
            WalletTransparentOutput::from_parts(
                OutPoint::new([0; 32], index as u32),
                txout,
                Some(BlockHeight::from_u32(100)),
                None,
                None,
                None,
            )
            .expect("a P2PKH output has a recipient address")
        });
        let notes = (0..LONG)
            .map(|index| all_shielded_pools()[index % 3])
            .collect::<Vec<_>>();
        let payments = (0..LONG).map(|index| {
            let recipient = match pool(index) {
                PoolType::Transparent => Address::Transparent(long_recipient(index)),
                PoolType::SAPLING => Address::Sapling(Box::new(sapling)),
                _ => unified_address(None),
            };
            Payment::without_memo(recipient.to_zcash_address(params), value(1 + index as u64))
        });
        let request = TransactionRequest::new(payments.collect()).expect("the request is valid");
        let change = (0..LONG).map(|index| match pool(index) {
            PoolType::Shielded(pool) => change(pool, 1),
            PoolType::Transparent => ChangeValue::transparent(value(1)),
        });
        let paid = u64::from(
            request
                .total()
                .expect("no overflow")
                .expect("amounts are set"),
        );
        let fee = 2 * LONG as u64 * NOTE_VALUE - paid - LONG as u64;

        Step::from_parts(
            &[],
            request,
            (0..LONG).map(|index| (index, pool(index))).collect(),
            inputs.collect(),
            Some(shielded_inputs_spending(&notes)),
            Some(BlockHeight::from_u32(100)),
            vec![],
            TransactionBalance::new(change.collect(), value(fee)).expect("valid balance"),
            false,
            false,
        )
        .expect("valid step")
    }

    /// Each reader of a step reads all items of each list.
    #[test]
    fn each_item_of_a_long_step_is_read() {
        let params = Network::Consensus(consensus::Network::TestNetwork);
        let step = long_step(&params);
        let outputs = (0..LONG)
            .map(|index| OUTPUT_POOLS[index % 3])
            .collect::<Vec<_>>();

        assert_eq!(
            step_pools(&step),
            StepPools {
                transparent_inputs: (0..LONG)
                    .map(|index| TransparentReceiver::Legacy(long_recipient(index)))
                    .collect(),
                spends_prior_step: false,
                spent_notes: (0..LONG)
                    .map(|index| all_shielded_pools()[index % 3])
                    .collect(),
                payments: outputs.clone(),
                change: outputs.clone(),
            },
        );

        let proposal = proposal_of(vec![step]);
        let transparent = (0..LONG)
            .filter(|index| outputs[*index] == PoolType::Transparent)
            .map(|index| {
                (
                    long_recipient(index),
                    Zatoshis::const_from_u64(1 + index as u64),
                )
            })
            .collect();
        assert_eq!(
            proposed_transparent_payments(&params, &proposal),
            Ok(vec![TransparentPayments {
                legacy: transparent,
                pq: vec![],
            }]),
        );
    }

    /// The action limit counts all notes, payments and change outputs of a long step.
    #[test]
    fn each_action_of_a_long_step_is_counted() {
        let params = Network::Consensus(consensus::Network::TestNetwork);
        let (pool, orchard) = (ShieldedPool::Orchard, PoolType::ORCHARD);
        let request = || {
            let recipient = unified_address(None).to_zcash_address(&params);
            let payment = Payment::without_memo(recipient, Zatoshis::const_from_u64(1));
            TransactionRequest::new(vec![payment; LONG]).expect("the request is valid")
        };
        let pools = || (0..LONG).map(|index| (index, orchard)).collect();
        let changes = |count| vec![change(pool, 1); count];
        let exceeded = |count, kind| Err(ShieldedActionLimitExceeded { pool, count, kind });

        let notes = change_only_proposal(&[pool; LONG], changes(1));
        assert_eq!(check_shielded_action_limits(&notes, LONG), Ok(()));
        assert_eq!(
            check_shielded_action_limits(&notes, LONG - 1),
            exceeded(LONG, "inputs"),
        );
        let outputs = build_proposal(&[pool], request(), pools(), changes(LONG));
        assert_eq!(check_shielded_action_limits(&outputs, 2 * LONG), Ok(()));
        assert_eq!(
            check_shielded_action_limits(&outputs, 2 * LONG - 1),
            exceeded(2 * LONG, "outputs"),
        );
    }

    /// A proposal with the given steps. No step spends an output of a prior step.
    fn proposal_of(steps: Vec<Step<u32>>) -> Proposal<(), u32> {
        Proposal::multi_step(
            (),
            TargetHeight::from(BlockHeight::from_u32(TARGET_HEIGHT)),
            ConfirmationsPolicy::default(),
            NonEmpty::from_vec(steps).expect("a proposal has a step"),
        )
        .expect("valid proposal")
    }

    /// The last step of a long proposal counts in each check, also if all other steps are
    /// private.
    #[test]
    fn each_step_of_a_long_proposal_is_read() {
        let params = regtest_with_nu8(Some(TARGET_HEIGHT));
        let orchard = ShieldedPool::Orchard;
        let private = change_only_proposal(&[orchard], vec![change(orchard, 1)]);
        // No two steps of a proposal can spend the same note.
        let with_own_notes = |index: usize, step: &Step<u32>| {
            let txid = TxId::from_bytes([index as u8; 32]);
            Step::from_parts(
                &[],
                step.transaction_request().clone(),
                step.payment_pools().clone(),
                vec![],
                Some(shielded_inputs_from(txid, &step_pools(step).spent_notes)),
                Some(BlockHeight::from_u32(100)),
                vec![],
                step.balance().clone(),
                false,
                false,
            )
            .expect("valid step")
        };
        let with_last = |last: Proposal<(), u32>| {
            let mut steps = vec![private.steps().first(); LONG - 1];
            steps.push(last.steps().first());
            proposal_of(
                steps
                    .into_iter()
                    .enumerate()
                    .map(|(index, step)| with_own_notes(index, step))
                    .collect(),
            )
        };

        let recipient = TransparentAddress::PublicKeyHash([1; 20]);
        let pays = with_last(payment_proposal(
            &params,
            Address::Transparent(recipient),
            PoolType::Transparent,
            100,
        ));
        assert_eq!(
            enforce_privacy_policy(&pays, PrivacyPolicy::FullPrivacy),
            Err(IncompatiblePrivacyPolicy::TransparentRecipient),
        );
        assert_eq!(
            required_privacy_policy(&pays),
            PrivacyPolicy::AllowRevealedRecipients,
        );
        let mut expected = vec![TransparentPayments::default(); LONG];
        expected[LONG - 1].legacy = vec![(recipient, Zatoshis::const_from_u64(100))];
        assert_eq!(proposed_transparent_payments(&params, &pays), Ok(expected));

        // Three Orchard notes and then a Sapling note: the last note crosses between pools.
        let crosses = [orchard, orchard, orchard, ShieldedPool::Sapling];
        let crosses = change_only_proposal(&crosses, vec![change(orchard, 1)]);
        assert_eq!(
            enforce_privacy_policy(&crosses, PrivacyPolicy::FullPrivacy),
            Err(IncompatiblePrivacyPolicy::RevealingShieldedAmount(orchard)),
        );

        let sapling_change = vec![change(ShieldedPool::Sapling, 1)];
        let deposits = with_last(change_only_proposal(&[orchard], sapling_change));
        assert_eq!(
            check_sapling_pool_deposit(&params, &deposits),
            Err(SaplingPoolDeposit),
        );

        let spends = with_last(change_only_proposal(
            &[orchard; 2],
            vec![change(orchard, 1)],
        ));
        assert_eq!(
            check_shielded_action_limits(&spends, 1),
            Err(ShieldedActionLimitExceeded {
                pool: orchard,
                count: 2,
                kind: "inputs",
            }),
        );
    }

    /// Each payment of a step is read, not only the first one: a transparent payment after a
    /// Sapling payment still reveals its recipient.
    #[test]
    fn each_payment_of_a_step_is_read() {
        let params = regtest_with_nu8(None);
        let (_, sapling) = sapling::zip32::ExtendedSpendingKey::master(&[0x2a; 32])
            .expect("the test seed derives a valid master key")
            .default_address();
        let recipients = [
            Address::Sapling(Box::new(sapling)),
            Address::Transparent(TransparentAddress::PublicKeyHash([1; 20])),
        ];
        let payments = recipients.map(|recipient| {
            Payment::without_memo(
                recipient.to_zcash_address(&params),
                Zatoshis::const_from_u64(1_000),
            )
        });
        let pools = [PoolType::SAPLING, PoolType::Transparent];

        let proposal = build_proposal(
            &[ShieldedPool::Sapling],
            TransactionRequest::new(payments.to_vec()).expect("the request is valid"),
            pools.into_iter().enumerate().collect(),
            vec![],
        );

        assert_eq!(step_pools(proposal.steps().first()).payments, pools);
        assert_eq!(
            enforce_privacy_policy(&proposal, PrivacyPolicy::FullPrivacy),
            Err(IncompatiblePrivacyPolicy::TransparentRecipient),
        );
    }

    /// A step that spends the output of a prior step into Sapling is a deposit from NU8. A
    /// payment to a TEX address (ZIP 320) also has two steps, and the second one spends the
    /// output of the first.
    #[test]
    fn sapling_output_from_a_prior_step_is_a_deposit() {
        let value = Zatoshis::const_from_u64;
        let balance =
            |change, fee| TransactionBalance::new(vec![change], value(fee)).expect("valid balance");
        let anchor = Some(BlockHeight::from_u32(100));
        let first = Step::from_parts(
            &[],
            TransactionRequest::empty(),
            BTreeMap::new(),
            vec![],
            Some(shielded_inputs_spending(&[ShieldedPool::Sapling])),
            anchor,
            vec![],
            balance(ChangeValue::transparent(value(15_000)), NOTE_VALUE - 15_000),
            false,
            false,
        )
        .expect("valid step");
        let second = Step::from_parts(
            std::slice::from_ref(&first),
            TransactionRequest::empty(),
            BTreeMap::new(),
            vec![],
            None,
            anchor,
            vec![StepOutput::new(0, StepOutputIndex::Change(0))],
            balance(change(ShieldedPool::Sapling, 5_000), 10_000),
            false,
            false,
        )
        .expect("valid step");
        let proposal = Proposal::multi_step(
            (),
            TargetHeight::from(BlockHeight::from_u32(TARGET_HEIGHT)),
            ConfirmationsPolicy::default(),
            NonEmpty::from((first, vec![second])),
        )
        .expect("valid proposal");

        assert_eq!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
            Err(SaplingPoolDeposit),
        );
    }

    /// The payments of each step are read from the request of that step, at the payment index,
    /// and in step order. As in a payment to a TEX address (ZIP 320), the second step spends
    /// the output of the first.
    #[test]
    fn proposed_payments_are_read_for_each_step() {
        let params = Network::Consensus(consensus::Network::TestNetwork);
        let value = Zatoshis::const_from_u64;
        let balance = |change, fee| TransactionBalance::new(change, value(fee)).expect("valid");
        let anchor = Some(BlockHeight::from_u32(100));
        let request = |index, recipient: Address, amount| {
            TransactionRequest::from_indexed(BTreeMap::from([(
                index,
                Payment::without_memo(recipient.to_zcash_address(&params), value(amount)),
            )]))
            .expect("the index is valid")
        };
        let p2sh = TransparentAddress::ScriptHash([2; 20]);

        let first = Step::from_parts(
            &[],
            request(1, Address::Transparent(p2sh), 100),
            BTreeMap::from([(1, PoolType::Transparent)]),
            vec![],
            Some(shielded_inputs_spending(&[ShieldedPool::Orchard])),
            anchor,
            vec![],
            balance(
                vec![ChangeValue::transparent(value(15_000))],
                NOTE_VALUE - 15_100,
            ),
            false,
            false,
        )
        .expect("valid step");
        let second = Step::from_parts(
            std::slice::from_ref(&first),
            request(0, Address::Tex([4; 20]), 200),
            BTreeMap::from([(0, PoolType::Transparent)]),
            vec![],
            None,
            anchor,
            vec![StepOutput::new(0, StepOutputIndex::Change(0))],
            balance(vec![], 14_800),
            false,
            false,
        )
        .expect("valid step");
        let proposal = Proposal::multi_step(
            (),
            TargetHeight::from(BlockHeight::from_u32(TARGET_HEIGHT)),
            ConfirmationsPolicy::default(),
            NonEmpty::from((first, vec![second])),
        )
        .expect("valid proposal");

        let paid = |addr, amount| TransparentPayments {
            legacy: vec![(addr, value(amount))],
            pq: vec![],
        };
        assert_eq!(
            proposed_transparent_payments(&params, &proposal),
            Ok(vec![
                paid(p2sh, 100),
                paid(TransparentAddress::PublicKeyHash([4; 20]), 200),
            ]),
        );
    }

    /// A step that keeps value within a single shielded pool reveals nothing, whichever
    /// pool it is.
    #[test]
    fn same_pool_spend_satisfies_full_privacy() {
        for pool in all_shielded_pools() {
            let proposal = change_only_proposal(&[pool], vec![change(pool, 10_000)]);
            assert_eq!(
                enforce_privacy_policy(&proposal, PrivacyPolicy::FullPrivacy),
                Ok(()),
                "within {pool:?}",
            );
            assert_eq!(
                required_privacy_policy(&proposal),
                PrivacyPolicy::FullPrivacy,
                "within {pool:?}",
            );
        }
    }

    /// Moving value between two distinct shielded pools reveals the crossing amount in
    /// the transaction's public value balances, so `FullPrivacy` must reject it for
    /// every ordered pool pair — including the pairs involving Ironwood that a pairwise
    /// Sapling↔Orchard check would miss.
    #[test]
    fn crossing_into_any_other_pool_requires_revealed_amounts() {
        for from in all_shielded_pools() {
            for to in all_shielded_pools() {
                if from == to {
                    continue;
                }
                let proposal = change_only_proposal(&[from], vec![change(to, 10_000)]);
                assert_eq!(
                    enforce_privacy_policy(&proposal, PrivacyPolicy::FullPrivacy),
                    Err(IncompatiblePrivacyPolicy::RevealingShieldedAmount(to)),
                    "crossing {from:?} -> {to:?}",
                );
                assert_eq!(
                    enforce_privacy_policy(&proposal, PrivacyPolicy::AllowRevealedAmounts),
                    Ok(()),
                    "crossing {from:?} -> {to:?}",
                );
                assert_eq!(
                    required_privacy_policy(&proposal),
                    PrivacyPolicy::AllowRevealedAmounts,
                    "crossing {from:?} -> {to:?}",
                );
            }
        }
    }

    /// A payment (not just change) into a pool the inputs don't come from is likewise a
    /// crossing.
    #[test]
    fn payment_into_another_pool_requires_revealed_amounts() {
        let request = TransactionRequest::new(vec![
            Payment::new(
                arb::SAPLING_ADDR.parse::<ZcashAddress>().expect("valid"),
                Some(Zatoshis::const_from_u64(10_000)),
                None,
                None,
                None,
                vec![],
            )
            .expect("valid payment"),
        ])
        .expect("valid request");

        let proposal = build_proposal(
            &[ShieldedPool::Orchard],
            request,
            [(0, PoolType::SAPLING)].into_iter().collect(),
            vec![],
        );

        assert_eq!(
            enforce_privacy_policy(&proposal, PrivacyPolicy::FullPrivacy),
            Err(IncompatiblePrivacyPolicy::RevealingShieldedAmount(
                ShieldedPool::Sapling
            )),
        );
        assert_eq!(
            required_privacy_policy(&proposal),
            PrivacyPolicy::AllowRevealedAmounts,
        );
    }

    /// The transaction-size cap applies to every shielded pool's spends, not only
    /// Orchard's.
    #[test]
    fn action_limit_applies_to_spends_in_every_pool() {
        for pool in all_shielded_pools() {
            let proposal = change_only_proposal(&[pool; 3], vec![change(pool, 10_000)]);
            assert_eq!(
                check_shielded_action_limits(&proposal, 2),
                Err(ShieldedActionLimitExceeded {
                    pool,
                    count: 3,
                    kind: "inputs",
                }),
                "spends in {pool:?}",
            );
            assert_eq!(
                check_shielded_action_limits(&proposal, 3),
                Ok(()),
                "spends in {pool:?}",
            );
        }
    }

    /// Change outputs count against the same per-pool limit as spends.
    #[test]
    fn action_limit_applies_to_outputs_in_every_pool() {
        for pool in all_shielded_pools() {
            let proposal = change_only_proposal(&[pool; 2], vec![change(pool, 10_000); 3]);
            assert_eq!(
                check_shielded_action_limits(&proposal, 2),
                Err(ShieldedActionLimitExceeded {
                    pool,
                    count: 3,
                    kind: "outputs",
                }),
                "outputs in {pool:?}",
            );
        }
    }

    /// When both sides of a pool's bundle exceed the limit, the combined action count is
    /// reported.
    #[test]
    fn action_limit_reports_actions_when_both_sides_exceed() {
        for pool in all_shielded_pools() {
            let proposal = change_only_proposal(&[pool; 3], vec![change(pool, 10_000); 3]);
            assert_eq!(
                check_shielded_action_limits(&proposal, 2),
                Err(ShieldedActionLimitExceeded {
                    pool,
                    count: 3,
                    kind: "actions",
                }),
                "actions in {pool:?}",
            );
        }
    }

    /// The limit is per pool: spends spread across pools may exceed it in aggregate as
    /// long as no single pool does.
    #[test]
    fn action_limit_is_per_pool() {
        let proposal = change_only_proposal(
            &[
                ShieldedPool::Sapling,
                ShieldedPool::Sapling,
                ShieldedPool::Orchard,
                ShieldedPool::Orchard,
            ],
            vec![],
        );
        assert_eq!(check_shielded_action_limits(&proposal, 2), Ok(()));
    }

    /// Sending all the notes of an account that holds only a Sapling key, for their total
    /// less the fee worked out as in the section "Moving the funds of old Sapling addresses"
    /// of `book/src/zcashd/README.md`, spends them all with nothing left over and pays exactly
    /// that fee, and one zatoshi more is refused; by default one send spends at most 50 notes,
    /// as that section says. When this fails, correct that section. The change strategy and the
    /// configuration are those of [`propose_and_check`], and must stay so.
    #[test]
    fn sending_every_sapling_note_leaves_nothing() {
        // The fee, in zatoshis: 1,000 for each note, but at least 2,000, plus 2,000 for a
        // payment to an Ironwood address or 1,000 for one to a transparent address.
        const PER_NOTE: u64 = 1_000;
        const LEAST_FOR_NOTES: u64 = 2_000;
        const IRONWOOD_PAYMENT: u64 = 2_000;
        const TRANSPARENT_PAYMENT: u64 = 1_000;
        // One note of `NOTE` zatoshis sends `AMOUNT` to an Ironwood address.
        const NOTE: u64 = 10_020_000;
        const AMOUNT: u64 = 10_016_000;
        // The most notes one send spends.
        const MOST_NOTES: u16 = 50;
        // After every network upgrade known today, so that a fee change in a later one fails
        // this test.
        const HEIGHT: u32 = 10_000_000;

        /// A Sapling note of the given value, as a change strategy sees it.
        struct SaplingInput(u64);
        impl zcash_client_backend::fees::sapling::InputView<()> for SaplingInput {
            fn note_id(&self) -> &() {
                &()
            }
            fn value(&self) -> Zatoshis {
                Zatoshis::const_from_u64(self.0)
            }
        }

        let fee_for = |n: usize, payment| (PER_NOTE * n as u64).max(LEAST_FOR_NOTES) + payment;
        assert_eq!(NOTE - fee_for(1, IRONWOOD_PAYMENT), AMOUNT);

        let config = ZalletConfig::default();
        assert_eq!(config.builder.limits.orchard_actions(), MOST_NOTES);
        let strategy = MultiOutputChangeStrategy::<DbConnection>::new(
            StandardFeeRule::Zip317,
            None,
            ShieldedPool::Orchard,
            DustOutputPolicy::default(),
            config.note_management.split_policy(),
        )
        .with_transparent_change_policy(TransparentChangePolicy::ShieldChange);

        let params = Network::Consensus(consensus::Network::MainNetwork);
        let height = BlockHeight::from_u32(HEIGHT);
        let version = |pool| {
            bundle_version_for_branch(consensus::BranchId::for_height(&params, height), pool)
                .expect("NU6.3 is active at the test height")
        };
        let zip318 = PoolMigrationParams::new(
            BlockSpacing::for_network(&params),
            AnchorRetentionInterval::ZIP_318,
        );
        let meta = AccountMeta::new(None, None, None, ChangeReceivers::new(true, false, None));
        let empty: &[Infallible] = &[];
        let zat = Zatoshis::const_from_u64;
        let script = TransparentAddress::PublicKeyHash([0; 20]).script();
        let to_transparent = |amount| TxOut::new(zat(amount), script.clone().into());

        // 50 notes of uneven values.
        let fifty: Vec<_> = (1..=u64::from(MOST_NOTES)).map(|i| NOTE / i).collect();
        let ironwood = PoolType::Shielded(ShieldedPool::Ironwood);
        for (notes, pool, payment) in [
            (&[NOTE][..], ironwood, IRONWOOD_PAYMENT),
            (&fifty[..], ironwood, IRONWOOD_PAYMENT),
            (&[NOTE][..], PoolType::Transparent, TRANSPARENT_PAYMENT),
        ] {
            let inputs: Vec<_> = notes.iter().copied().map(SaplingInput).collect();
            let balance = |amount| {
                let (transparent, shielded) = match pool {
                    PoolType::Transparent => (vec![to_transparent(amount)], vec![]),
                    PoolType::Shielded(_) => (vec![], vec![zat(amount)]),
                };
                strategy
                    .compute_balance(
                        &params,
                        TargetHeight::from(height),
                        TxVersion::suggested_for_height(&params, height),
                        height - 1,
                        &zip318,
                        empty,
                        &transparent[..],
                        &(sapling::builder::BundleType::DEFAULT, &inputs[..], empty),
                        &(version(orchard::ValuePool::Orchard), empty, empty),
                        &(version(orchard::ValuePool::Ironwood), empty, &shielded[..]),
                        None,
                        &meta,
                    )
                    .map(|balance| {
                        let change = balance.proposed_change().iter().map(ChangeValue::value);
                        (change.map(u64::from).sum::<u64>(), balance.fee_required())
                    })
            };
            let total: u64 = notes.iter().sum();
            let fee = fee_for(notes.len(), payment);
            let case = format!("{} notes to {pool}", notes.len());
            // Nothing is left over: the change, if the strategy makes an output for it, is
            // worth 0.
            assert_eq!(balance(total - fee), Ok((0, zat(fee))), "{case}");
            assert_eq!(
                balance(total - fee + 1),
                Err(ChangeError::InsufficientFunds {
                    available: zat(total),
                    required: zat(total + 1),
                }),
                "{case}",
            );
        }
    }

    /// The height every proposal built by [`build_proposal`] targets.
    const TARGET_HEIGHT: u32 = 101;

    /// A regtest network on which every upgrade before NU8 is active from height 1, and
    /// NU8 activates at `nu8`.
    fn regtest_with_nu8(nu8: Option<u32>) -> Network {
        let before_nu8 = (NetworkUpgrade::Nu7, BlockHeight::from_u32(1));
        let steps: Vec<_> = core::iter::once(before_nu8)
            .chain(nu8.map(|h| (NetworkUpgrade::Nu8, BlockHeight::from_u32(h))))
            .collect();
        Network::RegTest(
            zcash_protocol::local_consensus::LocalNetwork::new(&steps)
                .expect("NU8 is scheduled at or after height 1"),
        )
    }

    /// A request paying `value` zatoshis to a Sapling address.
    fn sapling_payment(value: u64) -> TransactionRequest {
        TransactionRequest::new(vec![
            Payment::new(
                arb::SAPLING_ADDR.parse::<ZcashAddress>().expect("valid"),
                Some(Zatoshis::const_from_u64(value)),
                None,
                None,
                None,
                vec![],
            )
            .expect("valid payment"),
        ])
        .expect("valid request")
    }

    fn sapling_payment_pools() -> BTreeMap<usize, PoolType> {
        [(0, PoolType::SAPLING)].into_iter().collect()
    }

    /// From NU8, a payment into Sapling funded from another shielded pool is rejected: it
    /// creates a Sapling output while spending from outside the Sapling pool.
    #[test]
    fn sapling_payment_from_another_pool_is_a_deposit_from_nu8() {
        for from in [ShieldedPool::Orchard, ShieldedPool::Ironwood] {
            let proposal = build_proposal(
                &[from],
                sapling_payment(10_000),
                sapling_payment_pools(),
                vec![],
            );
            assert_eq!(
                check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
                Err(SaplingPoolDeposit),
                "from {from:?}",
            );
        }
    }

    /// The rule takes effect exactly at the activation height: a proposal targeting the
    /// block before it may still deposit, as may one on a network with no NU8 scheduled.
    #[test]
    fn sapling_deposit_is_allowed_before_nu8() {
        let proposal = build_proposal(
            &[ShieldedPool::Orchard],
            sapling_payment(10_000),
            sapling_payment_pools(),
            vec![],
        );
        for nu8 in [None, Some(TARGET_HEIGHT + 1)] {
            assert_eq!(
                check_sapling_pool_deposit(&regtest_with_nu8(nu8), &proposal),
                Ok(()),
                "NU8 at {nu8:?}",
            );
        }
        assert!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT - 1)), &proposal)
                .is_err(),
        );
    }

    /// Sapling change counts as a Sapling output in the same way a payment does: change
    /// returned to Sapling while spending an Orchard note is rejected from NU8.
    #[test]
    fn sapling_change_from_another_pool_is_a_deposit_from_nu8() {
        let proposal = change_only_proposal(
            &[ShieldedPool::Orchard],
            vec![change(ShieldedPool::Sapling, 7_000)],
        );
        assert_eq!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
            Err(SaplingPoolDeposit),
        );
    }

    /// A Sapling recipient stays payable from NU8 while the Sapling notes spent are worth
    /// at least the Sapling outputs created, including when the two are equal.
    #[test]
    fn sapling_payment_covered_by_sapling_notes_is_not_a_deposit() {
        let params = regtest_with_nu8(Some(TARGET_HEIGHT));

        let with_change = build_proposal(
            &[ShieldedPool::Sapling],
            sapling_payment(5_000),
            sapling_payment_pools(),
            vec![change(ShieldedPool::Sapling, 5_000)],
        );
        assert_eq!(check_sapling_pool_deposit(&params, &with_change), Ok(()));

        let exact = build_proposal(
            &[ShieldedPool::Sapling],
            sapling_payment(NOTE_VALUE),
            sapling_payment_pools(),
            vec![],
        );
        assert_eq!(check_sapling_pool_deposit(&params, &exact), Ok(()));
    }

    /// The Sapling notes spent cover the Sapling outputs, but an Orchard note is spent too:
    /// rejected from NU8. The shape check does not net the Sapling spends against the Sapling
    /// outputs, so covering them is not enough once value also comes from another pool. This
    /// is the behaviour that can now refuse an account holding both Sapling and Orchard funds
    /// when the selector mixes pools and leaves a Sapling output.
    #[test]
    fn sapling_outputs_covered_but_an_orchard_note_also_spent_is_rejected() {
        let proposal = build_proposal(
            &[ShieldedPool::Sapling, ShieldedPool::Orchard],
            sapling_payment(10_000),
            sapling_payment_pools(),
            vec![change(ShieldedPool::Orchard, 10_000)],
        );
        assert_eq!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
            Err(SaplingPoolDeposit),
        );
    }

    /// A zero-value (memo-only) Sapling payment funded from Orchard is rejected: it still
    /// creates a Sapling output, so the check must not filter it out on value.
    #[test]
    fn zero_value_sapling_payment_funded_from_orchard_is_rejected() {
        let proposal = build_proposal(
            &[ShieldedPool::Orchard],
            sapling_payment(0),
            sapling_payment_pools(),
            vec![change(ShieldedPool::Orchard, 10_000)],
        );
        assert_eq!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
            Err(SaplingPoolDeposit),
        );
    }

    /// A transparent input funding a Sapling output is rejected from NU8: shielding
    /// transparent funds into Sapling adds value to the pool, which is the move ZIP 219
    /// forbids. (`z_shieldcoinbase` reaches the same outcome by this path, its inputs always
    /// being transparent.)
    #[test]
    fn transparent_input_with_sapling_output_is_rejected() {
        let proposal = transparent_funded_proposal(
            20_000,
            sapling_payment(10_000),
            sapling_payment_pools(),
            vec![],
        );
        assert_eq!(
            check_sapling_pool_deposit(&regtest_with_nu8(Some(TARGET_HEIGHT)), &proposal),
            Err(SaplingPoolDeposit),
        );
    }

    /// Withdrawing from Sapling, and transactions that do not touch it, are unaffected.
    #[test]
    fn sapling_withdrawal_and_other_pools_are_not_deposits() {
        let params = regtest_with_nu8(Some(TARGET_HEIGHT));
        for (from, to) in [
            (ShieldedPool::Sapling, ShieldedPool::Orchard),
            (ShieldedPool::Sapling, ShieldedPool::Ironwood),
            (ShieldedPool::Orchard, ShieldedPool::Orchard),
            (ShieldedPool::Orchard, ShieldedPool::Ironwood),
        ] {
            let proposal = change_only_proposal(&[from], vec![change(to, 10_000)]);
            assert_eq!(
                check_sapling_pool_deposit(&params, &proposal),
                Ok(()),
                "{from:?} -> {to:?}",
            );
        }
    }

    /// The caller is told the parameter is at fault, and which rule it breaks.
    #[test]
    fn sapling_deposit_error_is_an_invalid_parameter_naming_zip_219() {
        crate::i18n::load_languages(&[]);

        let err = ErrorObjectOwned::from(SaplingPoolDeposit);
        assert_eq!(err.code(), LegacyCode::InvalidParameter as i32);
        assert!(err.message().contains("ZIP 219"), "{}", err.message());
    }

    proptest! {
        /// A key without a transparent part is refused for a proposal that spends
        /// transparent funds, and for nothing else.
        #[test]
        fn key_without_transparent_part_spends_no_transparent_inputs(
            seed in any::<[u8; 32]>(),
        ) {
            let usk = UnifiedSpendingKey::from_seed(
                &consensus::Network::TestNetwork,
                &seed,
                zip32::AccountId::ZERO,
            )
            .expect("a valid seed");
            let sapling_only = UnifiedSpendingKey::from_parts(None, usk.sapling().cloned(), None)
                .expect("a Sapling key");
            let shielded = build_proposal(
                &[ShieldedPool::Sapling],
                sapling_payment(NOTE_VALUE / 2),
                sapling_payment_pools(),
                vec![],
            );
            let transparent = transparent_funded_proposal(
                NOTE_VALUE,
                sapling_payment(NOTE_VALUE / 2),
                sapling_payment_pools(),
                vec![],
            );
            let outcome = |usk, proposal| {
                ensure_key_spends_inputs(usk, proposal)
                    .map_err(|e| (e.code(), e.message().to_owned()))
            };
            prop_assert_eq!(
                [
                    outcome(&usk, &shielded),
                    outcome(&usk, &transparent),
                    outcome(&sapling_only, &shielded),
                    outcome(&sapling_only, &transparent),
                ],
                [
                    Ok(()),
                    Ok(()),
                    Ok(()),
                    Err((
                        LegacyCode::InvalidAddressOrKey as i32,
                        crate::fl!("err-from-address-sapling-funds-only"),
                    )),
                ],
            );
        }
    }
}
