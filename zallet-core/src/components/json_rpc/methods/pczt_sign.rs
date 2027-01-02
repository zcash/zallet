//! PCZT sign method — sign a PCZT with the wallet's keys.

use std::collections::HashSet;

use documented::Documented;
use jsonrpsee::core::RpcResult;
use pczt::Pczt;
use pczt::roles::signer::{Error as SignerError, Signer, extract_orchard_spend_auth_signatures};
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use schemars::JsonSchema;
use secrecy::ExposeSecret;
use serde::Serialize;
use zcash_client_backend::data_api::{Account as _, AccountSource, WalletRead as _};
use zcash_client_sqlite::{AccountUuid, wallet::Account};
use zcash_keys::keys::UnifiedSpendingKey;
use zcash_keys::keys::transparent::{NonHardenedChildIndex, TransparentKeyScope};

use super::pczt_common::{
    PROP_ADDRESS_INDEX, PROP_PRIVACY_POLICY, PROP_SCOPE, RecordedHints, SigningHints,
    decode_key_scope, decode_pczt_base64, encode_pczt_base64, read_signing_hints,
};
use zcash_protocol::consensus::Parameters as _;

use super::pczt_error::PcztError;
use crate::{
    components::{
        database::Database,
        json_rpc::{
            payments::{PrivacyPolicy, parse_privacy_policy},
            server::LegacyCode,
            utils::{ensure_account_level_derivation, ensure_wallet_is_unlocked, wallet_handle},
        },
        keystore::KeyStore,
    },
    fl,
};

pub(crate) type Response = RpcResult<ResultType>;

/// Result of signing a PCZT.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct SignResult {
    /// The base64-encoded signed PCZT.
    pub pczt: String,
    /// Number of transparent inputs signed.
    pub transparent_signed: usize,
    /// Number of Sapling spends signed.
    pub sapling_signed: usize,
    /// Number of Orchard actions signed.
    ///
    /// Actions that already carried a signature (a previous signer's, or the
    /// padding dummies signed when the PCZT was created) are not counted here,
    /// nor reported as unsigned.
    pub orchard_signed: usize,
    /// Number of Ironwood actions signed, under the same accounting as
    /// `orchard_signed`.
    pub ironwood_signed: usize,
    /// Indices of transparent inputs that could not be signed.
    pub unsigned_transparent: Vec<usize>,
    /// Indices of Sapling spends that could not be signed.
    pub unsigned_sapling: Vec<usize>,
    /// Indices of Orchard actions that could not be signed.
    pub unsigned_orchard: Vec<usize>,
    /// Indices of Ironwood actions that could not be signed.
    pub unsigned_ironwood: Vec<usize>,
}

pub(crate) type ResultType = SignResult;

pub(super) const PARAM_PCZT_DESC: &str = "The base64-encoded PCZT to sign.";
pub(super) const PARAM_PRIVACY_POLICY_DESC: &str = "Policy acknowledging what information the transaction may reveal, using the same values as \
     `z_sendmany`. Defaults to \"FullPrivacy\".";
pub(super) const PARAM_STRICT_DESC: &str = "If true, fail if any inputs cannot be signed.";
pub(super) const PARAM_ACCOUNT_DESC: &str =
    "The UUID of the account of this wallet that signs, for a PCZT that names no account.";

/// Attempts to sign each candidate index, returning how many were signed and
/// which were left unsigned.
///
/// `attempt` returns `None` when the wallet holds no key for the pool at all,
/// which reports every candidate unsigned — the same outcome as a key that
/// turns out not to match, and true either way: this wallet did not sign them.
/// `pool` names the input kind for the debug log.
fn sign_each(
    pool: &str,
    candidates: impl Iterator<Item = usize>,
    mut attempt: impl FnMut(usize) -> Option<Result<(), SignerError>>,
) -> (usize, Vec<usize>) {
    let mut signed = 0;
    let mut unsigned = Vec::new();

    for i in candidates {
        match attempt(i) {
            Some(Ok(())) => signed += 1,
            Some(Err(e)) => {
                tracing::debug!("{pool} {i} left unsigned: {e:?}");
                unsigned.push(i);
            }
            None => unsigned.push(i),
        }
    }

    (signed, unsigned)
}

/// Checks the caller's privacy-policy acknowledgement against the requirement
/// recorded in the PCZT.
///
/// A PCZT without a recorded requirement (one created elsewhere) cannot be
/// checked: the requirement is not re-derivable from the PCZT alone, so the
/// supplied policy is accepted as the caller's own acknowledgement.
fn check_privacy_policy(pczt: &Pczt, acknowledged: PrivacyPolicy) -> RpcResult<()> {
    let Some(recorded) = pczt.global().proprietary().get(PROP_PRIVACY_POLICY) else {
        return Ok(());
    };

    let required = std::str::from_utf8(recorded)
        .ok()
        .and_then(PrivacyPolicy::from_str)
        .ok_or_else(|| {
            LegacyCode::InvalidParameter.with_message(fl!("err-pczt-invalid-recorded-policy"))
        })?;

    if acknowledged.is_compatible_with(required) {
        Ok(())
    } else {
        Err(LegacyCode::InvalidParameter.with_message(fl!(
            "err-pczt-policy-not-acknowledged",
            required = <&'static str>::from(required),
            acknowledged = <&'static str>::from(acknowledged),
        )))
    }
}

/// Reads the account that the `account` parameter names.
///
/// An account that does not exist is an error, and so is a malformed UUID.
async fn read_account(wallet: &Database, account: &str) -> RpcResult<Account> {
    let account_id = account.parse().map(AccountUuid::from_uuid).map_err(|_| {
        LegacyCode::InvalidParameter.with_message(format!("not a valid UUID: {account}"))
    })?;

    wallet_handle(wallet)
        .await?
        .get_account(account_id)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        .ok_or_else(|| LegacyCode::InvalidParameter.with_message(fl!("err-account-not-found")))
}

/// Selects the hints that locate the signing key.
///
/// `recorded` holds the hints of the PCZT. `account` is the source of the account that
/// the caller named, or `None` if the caller named no account.
///
/// - With no `account`, the recorded hints are selected. An incomplete pair selects no key.
/// - With an `account`, the hints of that account are selected. These are the hints
///   that `pczt_create` records for it.
///
/// # Errors
///
/// - The account has no account-level derivation from a seed.
/// - The recorded hints name a different seed or a different account index. The PCZT and
///   the caller then disagree about the signer, and neither is a safe choice.
/// - The PCZT has only one of the two hints, so the comparison is not possible.
fn select_signing_hints(
    recorded: RecordedHints,
    account: Option<&AccountSource>,
) -> RpcResult<Option<SigningHints>> {
    let Some(source) = account else {
        return Ok(recorded.complete());
    };

    let derivation = source.key_derivation().ok_or_else(|| {
        LegacyCode::InvalidAddressOrKey.with_message(fl!("err-pczt-account-without-seed"))
    })?;
    ensure_account_level_derivation(derivation)?;
    let named = SigningHints {
        seed_fp: *derivation.seed_fingerprint(),
        account_idx: derivation.account_index(),
    };

    match recorded {
        RecordedHints::Absent => Ok(Some(named)),
        RecordedHints::Complete(recorded) if recorded == named => Ok(Some(named)),
        RecordedHints::Complete(_) => {
            Err(LegacyCode::InvalidParameter.with_message(fl!("err-pczt-account-mismatch")))
        }
        RecordedHints::Incomplete => {
            Err(LegacyCode::InvalidParameter.with_message(fl!("err-pczt-incomplete-hints")))
        }
    }
}

/// Requires that `usk` is the spending key of `account`.
///
/// `usk` comes from the seed and the account index in the account record. The wallet
/// database does not protect the integrity of that record. A changed seed fingerprint or
/// index can thus select a different key that the keystore holds. So `usk` must give
/// exactly the viewing key that the record holds.
fn ensure_key_belongs_to_account(usk: &UnifiedSpendingKey, account: &Account) -> RpcResult<()> {
    if account
        .ufvk()
        .is_some_and(|recorded| recorded.is_equivalent_to(&usk.to_unified_full_viewing_key()))
    {
        Ok(())
    } else {
        Err(LegacyCode::Wallet.with_message(fl!("err-pczt-account-key-mismatch")))
    }
}

/// Signs a PCZT with the wallet's keys.
///
/// Signs every input that the wallet holds keys for, using one account. The account is
/// `account`, or the one identified by the `zallet.v1.*` signing hints that `pczt_create`
/// records. See [`select_signing_hints`] for a PCZT that has both.
///
/// Inputs that do not belong to this wallet are left unsigned and reported. With no
/// `account`, so is every input of a PCZT that carries no hints (one created by a
/// different wallet, or from a view-only account).
pub(crate) async fn call(
    wallet: &Database,
    keystore: KeyStore,
    pczt_base64: &str,
    privacy_policy: Option<String>,
    strict: Option<bool>,
    account: Option<String>,
) -> Response {
    let params = wallet.params();
    let pczt = decode_pczt_base64(pczt_base64)?;

    // Signing is the point of no return for the information the transaction
    // reveals, so the acknowledgement is checked here. The default of
    // `FullPrivacy` refuses to sign anything that reveals more than a fully
    // shielded transfer.
    check_privacy_policy(&pczt, parse_privacy_policy(privacy_policy.as_deref())?)?;

    // The wallet connection is released here, before the keystore takes its own to
    // decrypt the seed (see `Database::handle`).
    let account = match account.as_deref() {
        Some(account) => Some(read_account(wallet, account).await?),
        None => None,
    };
    let hints = select_signing_hints(
        read_signing_hints(&pczt)?,
        account.as_ref().map(|account| account.source()),
    )?;

    // Read the per-input transparent derivation hints before the Signer
    // consumes the PCZT.
    //
    // An unusable hint only means the input goes unsigned, so it is logged at
    // `debug!` alongside the per-input signing failures below rather than at
    // `warn!`: these messages name the account's HD address index, which is a
    // privacy signal that should not reach a default-level log.
    let transparent_derivation_info: Vec<Option<(TransparentKeyScope, NonHardenedChildIndex)>> =
        pczt.transparent()
            .inputs()
            .iter()
            .enumerate()
            .map(|(i, input)| {
                let scope_bytes = input.proprietary().get(PROP_SCOPE)?;
                let addr_idx_bytes = input.proprietary().get(PROP_ADDRESS_INDEX)?;

                let scope_u32 = match scope_bytes.as_slice().try_into() {
                    Ok(bytes) => u32::from_le_bytes(bytes),
                    Err(_) => {
                        tracing::debug!("Malformed {PROP_SCOPE} for transparent input {i}");
                        return None;
                    }
                };
                let addr_idx_u32 = match addr_idx_bytes.as_slice().try_into() {
                    Ok(bytes) => u32::from_le_bytes(bytes),
                    Err(_) => {
                        tracing::debug!("Malformed {PROP_ADDRESS_INDEX} for transparent input {i}");
                        return None;
                    }
                };

                let Some(scope) = decode_key_scope(scope_u32) else {
                    tracing::debug!("Invalid scope {scope_u32} for transparent input {i}");
                    return None;
                };

                let addr_idx = NonHardenedChildIndex::from_index(addr_idx_u32).or_else(|| {
                    tracing::debug!(
                        "Invalid address index {addr_idx_u32} for transparent input {i}"
                    );
                    None
                })?;

                Some((scope, addr_idx))
            })
            .collect();

    // Actions that already carry a spend-auth signature: a previous signer's
    // contribution, or the padding dummies that the IO Finalizer signs when the
    // PCZT is created. Attempting to re-sign them can only fail (we do not hold
    // a dummy's ephemeral key), so they are skipped rather than reported as
    // unsigned.
    //
    // There is no equivalent skip for Sapling spends or transparent inputs: as
    // of pczt 0.8.0-rc.1 neither `Spend::spend_auth_sig` nor an input's
    // `partial_signatures` has a public accessor, so an already-signed one
    // cannot be recognized. It is reported unsigned instead, which is at least
    // true of *this* wallet. Neither pool pads with dummies, so this affects
    // only the report for a PCZT another party has already signed.
    let (presigned_orchard, presigned_ironwood): (HashSet<usize>, HashSet<usize>) = {
        let mut orchard_set = HashSet::new();
        let mut ironwood_set = HashSet::new();
        for sig in extract_orchard_spend_auth_signatures(&pczt) {
            match sig.value_pool() {
                orchard::ValuePool::Orchard => orchard_set.insert(sig.action_index()),
                orchard::ValuePool::Ironwood => ironwood_set.insert(sig.action_index()),
            };
        }
        (orchard_set, ironwood_set)
    };

    // Count shielded inputs before the Signer consumes the PCZT.
    let sapling_count = pczt.sapling().spends().len();
    let orchard_count = pczt.orchard().actions().len();
    let ironwood_count = pczt.ironwood().actions().len();

    // Locate the spending key named by the hints. Failure to decrypt the named
    // seed (other than the wallet being locked) means this wallet does not hold
    // it — the multi-party case — and is treated like an absent hint rather
    // than a server fault. That case does not apply when the caller named the
    // account: the wallet must then sign with it, or fail.
    let usk = match &hints {
        None => None,
        Some(hints) => match keystore.decrypt_seed(&hints.seed_fp).await {
            Ok(seed) => Some(
                UnifiedSpendingKey::from_seed(params, seed.expose_secret(), hints.account_idx)
                    .map_err(|e| {
                        LegacyCode::InvalidAddressOrKey.with_message(fl!(
                            "err-pczt-derive-spending-key",
                            error = e.to_string()
                        ))
                    })?,
            ),
            Err(e)
                if matches!(e.kind(), crate::error::ErrorKind::Generic)
                    && e.to_string() == "Wallet is locked" =>
            {
                return Err(LegacyCode::WalletUnlockNeeded.with_message(e.to_string()));
            }
            Err(e) if account.is_some() => {
                // A locked wallet gets here too, because the display text of its error is
                // longer than the text above. The caller can unlock it, so say that.
                ensure_wallet_is_unlocked(&keystore).await?;
                return Err(LegacyCode::Database
                    .with_message(fl!("err-pczt-account-seed", error = e.to_string())));
            }
            Err(e) => {
                tracing::info!(
                    "Seed named by the PCZT's signing hints is not in this wallet; \
                     leaving all inputs unsigned: {e}"
                );
                None
            }
        },
    };

    if let (Some(usk), Some(account)) = (&usk, &account) {
        ensure_key_belongs_to_account(usk, account)?;
    }

    let mut signer = Signer::new(pczt, params.network_type()).map_err(PcztError::SignerInit)?;

    // Ironwood notes are Orchard-shaped, so both pools sign under the same
    // spend authorizing key. Both keys are absent exactly when the wallet does
    // not hold the seed the PCZT names.
    let sapling_ask = usk
        .as_ref()
        .and_then(|usk| usk.sapling())
        .map(|sk| sk.expsk().ask());
    let orchard_ask = usk
        .as_ref()
        .and_then(|usk| usk.orchard())
        .map(orchard::keys::SpendAuthorizingKey::from);

    // Sign transparent inputs. An input we lack derivation info for, or whose
    // key derivation or signature fails, is recorded as unsigned: it may belong
    // to a different key. This pass is not `sign_each`'s shape, because
    // deriving the per-input key is itself a step that can fail.
    let (transparent_signed, unsigned_transparent) = {
        let mut signed = 0;
        let mut unsigned = Vec::new();
        for (i, derivation_info) in transparent_derivation_info.iter().enumerate() {
            let Some((tsk, (scope, addr_idx))) = usk
                .as_ref()
                .and_then(|usk| usk.transparent())
                .zip(derivation_info.as_ref())
            else {
                unsigned.push(i);
                continue;
            };
            match tsk.derive_secret_key(*scope, *addr_idx) {
                Ok(sk) => match signer.sign_transparent(i, &sk) {
                    Ok(()) => signed += 1,
                    Err(e) => {
                        tracing::debug!("Transparent input {i} left unsigned: {e:?}");
                        unsigned.push(i);
                    }
                },
                Err(e) => {
                    tracing::debug!(
                        "Transparent input {i} left unsigned: key derivation failed: {e:?}"
                    );
                    unsigned.push(i);
                }
            }
        }
        (signed, unsigned)
    };

    let (sapling_signed, unsigned_sapling) = sign_each("Sapling spend", 0..sapling_count, |i| {
        sapling_ask.map(|ask| signer.sign_sapling(UnwrapErr(SysRng), i, ask))
    });

    let (orchard_signed, unsigned_orchard) = sign_each(
        "Orchard action",
        (0..orchard_count).filter(|i| !presigned_orchard.contains(i)),
        |i| {
            orchard_ask
                .as_ref()
                .map(|ask| signer.sign_orchard(UnwrapErr(SysRng), i, ask))
        },
    );

    let (ironwood_signed, unsigned_ironwood) = sign_each(
        "Ironwood action",
        (0..ironwood_count).filter(|i| !presigned_ironwood.contains(i)),
        |i| {
            orchard_ask
                .as_ref()
                .map(|ask| signer.sign_ironwood(UnwrapErr(SysRng), i, ask))
        },
    );

    if strict.unwrap_or(false)
        && (!unsigned_transparent.is_empty()
            || !unsigned_sapling.is_empty()
            || !unsigned_orchard.is_empty()
            || !unsigned_ironwood.is_empty())
    {
        return Err(LegacyCode::Verify.with_message(fl!(
            "err-pczt-strict-unsigned",
            transparent = unsigned_transparent.len(),
            sapling = unsigned_sapling.len(),
            orchard = unsigned_orchard.len(),
            ironwood = unsigned_ironwood.len(),
        )));
    }

    Ok(SignResult {
        pczt: encode_pczt_base64(signer.finish())?,
        transparent_signed,
        sapling_signed,
        orchard_signed,
        ironwood_signed,
        unsigned_transparent,
        unsigned_sapling,
        unsigned_orchard,
        unsigned_ironwood,
    })
}

#[cfg(test)]
mod tests {
    use pczt::roles::{creator::Creator, updater::Updater};
    use proptest::prelude::*;
    use secrecy::SecretVec;
    use tempfile::TempDir;
    use transparent::{
        address::TransparentAddress,
        bundle::{OutPoint, TxOut},
    };
    use uuid::Uuid;
    use zcash_client_backend::data_api::{
        AccountBirthday, AccountPurpose, WalletWrite as _, Zip32Derivation, chain::ChainState,
    };
    use zcash_primitives::{
        block::BlockHash,
        transaction::{
            builder::{BuildConfig, Builder, BundlePadding},
            fees::zip317,
        },
    };
    use zcash_protocol::{
        consensus::{H0, NetworkUpgrade},
        value::Zatoshis,
    };
    use zip32::{AccountId, fingerprint::SeedFingerprint};

    use super::*;
    use crate::components::{
        json_rpc::methods::pczt_common::{
            PROP_ACCOUNT_INDEX, PROP_SEED_FINGERPRINT, encode_key_scope,
        },
        keystore::{
            BackupStatus,
            testing::{
                keystore_and_database_with_config, locked_keystore_and_database, phrase, run_async,
            },
        },
    };

    /// The entropy of the mnemonic that the keystore holds.
    const STORED_ENTROPY: [u8; 32] = [7; 32];

    /// The passphrase of a locked test wallet.
    const PASSPHRASE: &str = "correct horse battery staple";

    /// The time for which a test unlocks the wallet: more than the time of a test.
    const UNLOCK_SECONDS: u64 = 600;

    /// A seed that the keystore does not hold.
    const FOREIGN_SEED: [u8; 32] = [8; 32];

    /// The largest ZIP 32 account index: a hardened index has 31 bits.
    const MAX_ACCOUNT_INDEX: u32 = (1 << 31) - 1;

    /// The ID of the transaction that holds the coin of the test PCZT.
    const FUNDING_TXID: [u8; 32] = [0x11; 32];

    /// The value of the output of the test PCZT, in zatoshis.
    const PAYMENT: Zatoshis = Zatoshis::const_from_u64(70_000);

    /// The hash of the public key that the test PCZT pays.
    const RECIPIENT: TransparentAddress = TransparentAddress::PublicKeyHash([0x5a; 20]);

    /// The privacy policy that permits a fully transparent transaction.
    const TRANSPARENT_POLICY: PrivacyPolicy = PrivacyPolicy::AllowFullyTransparent;

    /// The code and the message of an error, for comparison.
    fn refusal(code: LegacyCode, message: String) -> (i32, String) {
        (code as i32, message)
    }

    fn outcome<T>(result: RpcResult<T>) -> Result<T, (i32, String)> {
        result.map_err(|e| (e.code(), e.message().to_owned()))
    }

    fn mismatch() -> (i32, String) {
        refusal(
            LegacyCode::InvalidParameter,
            fl!("err-pczt-account-mismatch"),
        )
    }

    fn key_mismatch() -> (i32, String) {
        refusal(LegacyCode::Wallet, fl!("err-pczt-account-key-mismatch"))
    }

    fn incomplete() -> (i32, String) {
        refusal(
            LegacyCode::InvalidParameter,
            fl!("err-pczt-incomplete-hints"),
        )
    }

    fn without_seed() -> (i32, String) {
        refusal(
            LegacyCode::InvalidAddressOrKey,
            fl!("err-pczt-account-without-seed"),
        )
    }

    fn arb_hints() -> impl Strategy<Value = SigningHints> {
        (any::<[u8; 32]>(), 0..=MAX_ACCOUNT_INDEX).prop_map(|(seed_fp, index)| SigningHints {
            seed_fp: SeedFingerprint::from_bytes(seed_fp),
            account_idx: AccountId::try_from(index).expect("the index is in range"),
        })
    }

    fn arb_recorded() -> impl Strategy<Value = RecordedHints> {
        prop_oneof![
            Just(RecordedHints::Absent),
            Just(RecordedHints::Incomplete),
            arb_hints().prop_map(RecordedHints::Complete),
        ]
    }

    /// The source of a derived account for which `pczt_create` records `hints`.
    fn derived(hints: SigningHints) -> AccountSource {
        AccountSource::Derived {
            derivation: Zip32Derivation::new(hints.seed_fp, hints.account_idx, None),
            key_source: None,
        }
    }

    fn imported(purpose: AccountPurpose) -> AccountSource {
        AccountSource::Imported {
            purpose,
            key_source: None,
        }
    }

    proptest! {
        /// With no `account`, the hints of the PCZT select the key, as before. A PCZT that
        /// does not have the two hints selects no key.
        #[test]
        fn no_account_selects_the_recorded_hints(hints in arb_hints()) {
            for (recorded, expected) in [
                (RecordedHints::Absent, None),
                (RecordedHints::Incomplete, None),
                (RecordedHints::Complete(hints), Some(hints)),
            ] {
                prop_assert_eq!(outcome(select_signing_hints(recorded, None)), Ok(expected));
            }
        }

        /// A PCZT from a view-only account has no hints. The account selects the key.
        #[test]
        fn account_selects_its_key_for_a_pczt_without_hints(named in arb_hints()) {
            prop_assert_eq!(
                outcome(select_signing_hints(RecordedHints::Absent, Some(&derived(named)))),
                Ok(Some(named)),
            );
        }

        /// Hints that name the same seed and index agree with the account.
        #[test]
        fn account_agrees_with_equal_hints(named in arb_hints()) {
            prop_assert_eq!(
                outcome(select_signing_hints(
                    RecordedHints::Complete(named),
                    Some(&derived(named)),
                )),
                Ok(Some(named)),
            );
        }

        /// One hint is not sufficient for the comparison with the account.
        #[test]
        fn account_refuses_an_incomplete_pair_of_hints(named in arb_hints()) {
            crate::i18n::load_languages(&[]);
            prop_assert_eq!(
                outcome(select_signing_hints(
                    RecordedHints::Incomplete,
                    Some(&derived(named)),
                )),
                Err(incomplete()),
            );
        }

        /// Hints that differ in the seed, in the index, or in both, are refused.
        #[test]
        fn account_that_disagrees_with_the_hints_is_refused(
            named in arb_hints(),
            other in arb_hints(),
        ) {
            crate::i18n::load_languages(&[]);
            prop_assume!(
                named.seed_fp != other.seed_fp && named.account_idx != other.account_idx
            );

            let other_seed = SigningHints { seed_fp: other.seed_fp, ..named };
            let other_index = SigningHints { account_idx: other.account_idx, ..named };
            for recorded in [other_seed, other_index, other] {
                prop_assert_eq!(
                    outcome(select_signing_hints(
                        RecordedHints::Complete(recorded),
                        Some(&derived(named)),
                    )),
                    Err(mismatch()),
                );
            }
        }

        /// An account with no account-level derivation has no key for this method, with or
        /// without hints in the PCZT.
        #[test]
        fn account_without_an_account_level_derivation_is_refused(
            recorded in arb_recorded(),
            legacy in arb_hints(),
        ) {
            crate::i18n::load_languages(&[]);
            let legacy_child = Zip32Derivation::new(
                legacy.seed_fp,
                legacy.account_idx,
                Some(0.try_into().expect("the index is in range")),
            );
            let legacy_refusal = outcome(ensure_account_level_derivation(&legacy_child))
                .expect_err("a legacy child has no account-level derivation");

            for (source, expected) in [
                (imported(AccountPurpose::ViewOnly), without_seed()),
                (imported(AccountPurpose::Spending { derivation: None }), without_seed()),
                (
                    imported(AccountPurpose::Spending { derivation: Some(legacy_child) }),
                    legacy_refusal,
                ),
            ] {
                prop_assert_eq!(
                    outcome(select_signing_hints(recorded, Some(&source))),
                    Err(expected),
                );
            }
        }
    }

    /// A wallet with one account, for which the keystore holds the seed.
    struct TestWallet {
        keystore: KeyStore,
        database: Database,
        account: AccountUuid,
        hints: SigningHints,
        usk: UnifiedSpendingKey,
        _datadir: TempDir,
    }

    impl TestWallet {
        async fn new() -> Self {
            let datadir = tempfile::tempdir().unwrap();
            let (keystore, database) =
                keystore_and_database_with_config(&datadir, None, |_| {}).await;
            Self::from_parts(datadir, keystore, database).await
        }

        /// A wallet that needs [`PASSPHRASE`] before it can decrypt its seed.
        async fn locked() -> Self {
            let datadir = tempfile::tempdir().unwrap();
            let (keystore, database) = locked_keystore_and_database(&datadir, PASSPHRASE).await;
            Self::from_parts(datadir, keystore, database).await
        }

        async fn from_parts(datadir: TempDir, keystore: KeyStore, database: Database) -> Self {
            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase(STORED_ENTROPY), BackupStatus::Confirmed)
                .await
                .unwrap();
            // A locked keystore cannot decrypt the seed, so it comes from the phrase.
            let seed = SecretVec::new(phrase(STORED_ENTROPY).to_seed("").to_vec());
            let (account, usk) = create_account(&database, &seed).await;

            TestWallet {
                keystore,
                database,
                account,
                hints: SigningHints {
                    seed_fp,
                    account_idx: AccountId::ZERO,
                },
                usk,
                _datadir: datadir,
            }
        }

        /// A PCZT with one P2PKH input, which the account of this wallet can spend.
        ///
        /// `recorded` holds the account hints. A view-only account records none.
        fn pczt(&self, recorded: Option<SigningHints>) -> String {
            self.pczt_spending(
                &self.usk,
                recorded.map(|hints| hints.seed_fp),
                recorded.map(|hints| hints.account_idx),
            )
        }

        /// A PCZT with one P2PKH input, which `usk` can spend.
        ///
        /// It has the hints of a transparent input and a recorded privacy policy. A
        /// view-only account records the same.
        fn pczt_spending(
            &self,
            usk: &UnifiedSpendingKey,
            seed_fp: Option<SeedFingerprint>,
            account_idx: Option<AccountId>,
        ) -> String {
            let params = *self.database.params();
            let scope = TransparentKeyScope::EXTERNAL;
            let address_index = NonHardenedChildIndex::ZERO;
            let pubkey = usk
                .transparent()
                .expect("the key has a transparent part")
                .derive_secret_key(scope, address_index)
                .unwrap()
                .public_key();
            let coin_address = TransparentAddress::from_pubkey(&pubkey);

            let builder_spending = |coin_value| {
                let mut builder = Builder::new(
                    params,
                    params
                        .activation_height(NetworkUpgrade::Nu6)
                        .expect("NU6 is active on the test network"),
                    BuildConfig::Standard {
                        sapling_anchor: None,
                        orchard_anchor: None,
                        ironwood_anchor: None,
                        orchard_padding: BundlePadding::DEFAULT,
                        ironwood_padding: BundlePadding::DEFAULT,
                    },
                );
                builder
                    .add_transparent_p2pkh_input(
                        pubkey,
                        OutPoint::new(FUNDING_TXID, 0),
                        TxOut::new(coin_value, coin_address.script().into()),
                    )
                    .expect("the coin pays the key of the account");
                builder
                    .add_transparent_output(&RECIPIENT, PAYMENT)
                    .expect("the output is valid");
                builder
            };

            // The fee does not depend on the values.
            let fee_rule = zip317::FeeRule::standard();
            let fee = builder_spending(PAYMENT).get_fee(&fee_rule).unwrap();
            let parts = builder_spending((PAYMENT + fee).unwrap())
                .build_for_pczt(UnwrapErr(SysRng), &fee_rule)
                .expect("the transaction is balanced")
                .pczt_parts;

            let pczt = Updater::new(Creator::build_from_parts(parts).unwrap())
                .unwrap()
                .update_global_with(|mut global| {
                    global.set_proprietary(
                        PROP_PRIVACY_POLICY.to_string(),
                        TRANSPARENT_POLICY.to_string().into_bytes(),
                    );
                    if let Some(seed_fp) = seed_fp {
                        global.set_proprietary(
                            PROP_SEED_FINGERPRINT.to_string(),
                            seed_fp.to_bytes().to_vec(),
                        );
                    }
                    if let Some(account_idx) = account_idx {
                        global.set_proprietary(
                            PROP_ACCOUNT_INDEX.to_string(),
                            u32::from(account_idx).to_le_bytes().to_vec(),
                        );
                    }
                })
                .update_transparent_with(|mut bundle| {
                    bundle.update_input_with(0, |mut input| {
                        input.set_proprietary(
                            PROP_SCOPE.to_string(),
                            encode_key_scope(scope).to_le_bytes().to_vec(),
                        );
                        input.set_proprietary(
                            PROP_ADDRESS_INDEX.to_string(),
                            address_index.index().to_le_bytes().to_vec(),
                        );
                        Ok(())
                    })
                })
                .unwrap()
                .finish();

            encode_pczt_base64(pczt).unwrap()
        }

        /// The spending key that `hints` name. The keystore holds the seed.
        async fn derive(&self, hints: SigningHints) -> UnifiedSpendingKey {
            let seed = self.keystore.decrypt_seed(&hints.seed_fp).await.unwrap();
            UnifiedSpendingKey::from_seed(
                self.database.params(),
                seed.expose_secret(),
                hints.account_idx,
            )
            .unwrap()
        }

        /// Writes `value` to one column of the account record, as a tool outside the
        /// wallet can do.
        async fn change_account_record(&self, column: &str, value: impl rusqlite::ToSql) {
            let changed = self
                .database
                .handle()
                .await
                .unwrap()
                .with_raw_mut(|conn, _| {
                    conn.execute(
                        &format!("UPDATE accounts SET {column} = :value WHERE uuid = :uuid"),
                        rusqlite::named_params! {
                            ":value": value,
                            ":uuid": self.account.expose_uuid().as_bytes(),
                        },
                    )
                })
                .unwrap();
            assert_eq!(changed, 1);
        }

        /// Calls `pczt_sign`. Returns the count of signed inputs and the unsigned inputs.
        async fn sign(
            &self,
            pczt: &str,
            policy: PrivacyPolicy,
            account: Option<String>,
        ) -> Result<(usize, Vec<usize>), (i32, String)> {
            let response = call(
                &self.database,
                self.keystore.clone(),
                pczt,
                Some(policy.to_string()),
                None,
                account,
            )
            .await;

            outcome(response).map(|r| (r.transparent_signed, r.unsigned_transparent))
        }
    }

    async fn create_account(
        database: &Database,
        seed: &SecretVec<u8>,
    ) -> (AccountUuid, UnifiedSpendingKey) {
        let birthday = AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None);
        database
            .handle()
            .await
            .unwrap()
            .create_account("test", seed, &birthday, None)
            .unwrap()
    }

    fn uuid_of(account: AccountUuid) -> Option<String> {
        Some(account.expose_uuid().to_string())
    }

    /// A PCZT from a view-only account is signed only if the caller names the account.
    #[test]
    fn named_account_signs_a_pczt_without_hints() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let pczt = wallet.pczt(None);

            assert_eq!(
                (
                    wallet.sign(&pczt, TRANSPARENT_POLICY, None).await,
                    wallet
                        .sign(&pczt, TRANSPARENT_POLICY, uuid_of(wallet.account))
                        .await,
                ),
                (Ok((0, vec![0])), Ok((1, vec![]))),
            );
        });
    }

    /// A PCZT with the hints of the account is signed with and without `account`. A PCZT
    /// that names a different account is refused if the caller names one.
    #[test]
    fn recorded_hints_are_compared_with_the_named_account() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let account = uuid_of(wallet.account);
            let own = wallet.pczt(Some(wallet.hints));
            let other = wallet.pczt(Some(SigningHints {
                seed_fp: SeedFingerprint::from_seed(&FOREIGN_SEED).expect("the length is valid"),
                ..wallet.hints
            }));

            assert_eq!(
                (
                    wallet.sign(&own, TRANSPARENT_POLICY, None).await,
                    wallet.sign(&own, TRANSPARENT_POLICY, account.clone()).await,
                    wallet.sign(&other, TRANSPARENT_POLICY, None).await,
                    wallet.sign(&other, TRANSPARENT_POLICY, account).await,
                ),
                (
                    Ok((1, vec![])),
                    Ok((1, vec![])),
                    Ok((0, vec![0])),
                    Err(mismatch()),
                ),
            );
        });
    }

    /// A PCZT with only a seed fingerprint, or only an account index, is refused if the
    /// caller names an account. Without `account`, its inputs stay unsigned, as before.
    #[test]
    fn incomplete_hints_are_refused_for_a_named_account() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let foreign_seed_fp =
                SeedFingerprint::from_seed(&FOREIGN_SEED).expect("the length is valid");
            let other_index = wallet
                .hints
                .account_idx
                .next()
                .expect("the index is in range");

            for (case, (seed_fp, account_idx)) in [
                (Some(foreign_seed_fp), None),
                (None, Some(other_index)),
                (Some(wallet.hints.seed_fp), None),
                (None, Some(wallet.hints.account_idx)),
            ]
            .into_iter()
            .enumerate()
            {
                let pczt = wallet.pczt_spending(&wallet.usk, seed_fp, account_idx);
                assert_eq!(
                    (
                        wallet.sign(&pczt, TRANSPARENT_POLICY, None).await,
                        wallet
                            .sign(&pczt, TRANSPARENT_POLICY, uuid_of(wallet.account))
                            .await,
                    ),
                    (Ok((0, vec![0])), Err(incomplete())),
                    "case {case}",
                );
            }
        });
    }

    /// The key must be the key of the account that the caller names, also if the account
    /// record was changed to select a different key of the same seed.
    #[test]
    fn named_account_with_a_changed_index_is_refused() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let other = SigningHints {
                account_idx: wallet
                    .hints
                    .account_idx
                    .next()
                    .expect("the index is in range"),
                ..wallet.hints
            };
            let other_usk = wallet.derive(other).await;
            wallet
                .change_account_record("hd_account_index", u32::from(other.account_idx))
                .await;

            // The wallet can sign with the other key. Only the named account forbids it.
            let without_hints = wallet.pczt_spending(&other_usk, None, None);
            let with_hints =
                wallet.pczt_spending(&other_usk, Some(other.seed_fp), Some(other.account_idx));
            assert_eq!(
                (
                    wallet.sign(&with_hints, TRANSPARENT_POLICY, None).await,
                    wallet
                        .sign(&without_hints, TRANSPARENT_POLICY, uuid_of(wallet.account))
                        .await,
                    wallet
                        .sign(&with_hints, TRANSPARENT_POLICY, uuid_of(wallet.account))
                        .await,
                ),
                (Ok((1, vec![])), Err(key_mismatch()), Err(key_mismatch())),
            );
        });
    }

    /// The comparison with the recorded viewing key includes each component of the key.
    #[test]
    fn named_account_with_one_changed_key_component_is_refused() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let other_index = wallet
                .hints
                .account_idx
                .next()
                .expect("the index is in range");
            let other = wallet
                .derive(SigningHints {
                    account_idx: other_index,
                    ..wallet.hints
                })
                .await;
            let changed = UnifiedSpendingKey::from_parts(
                wallet.usk.transparent().cloned(),
                wallet.usk.sapling().cloned(),
                other.orchard().cloned(),
            )
            .expect("the components make a valid key")
            .to_unified_full_viewing_key();
            wallet
                .change_account_record(
                    "ufvk",
                    changed
                        .encode(wallet.database.params())
                        .expect("the key has an encoding"),
                )
                .await;

            assert_eq!(
                wallet
                    .sign(
                        &wallet.pczt(None),
                        TRANSPARENT_POLICY,
                        uuid_of(wallet.account),
                    )
                    .await,
                Err(key_mismatch()),
            );
        });
    }

    /// An `account` that is not a UUID, or that names no account of the wallet, is refused.
    #[test]
    fn unknown_account_is_refused() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let pczt = wallet.pczt(None);

            assert_eq!(
                (
                    wallet
                        .sign(&pczt, TRANSPARENT_POLICY, Some("0".into()))
                        .await,
                    wallet
                        .sign(&pczt, TRANSPARENT_POLICY, Some(Uuid::nil().to_string()))
                        .await,
                ),
                (
                    Err(refusal(
                        LegacyCode::InvalidParameter,
                        "not a valid UUID: 0".into(),
                    )),
                    Err(refusal(
                        LegacyCode::InvalidParameter,
                        fl!("err-account-not-found"),
                    )),
                ),
            );
        });
    }

    /// The caller expects a signature from the account that they name. A missing seed is
    /// thus an error, and not a PCZT with zero signed inputs.
    #[test]
    fn named_account_with_no_seed_in_the_keystore_is_refused() {
        run_async(|| async {
            let wallet = TestWallet::new().await;
            let foreign_seed = SecretVec::new(FOREIGN_SEED.to_vec());
            let (account, _) = create_account(&wallet.database, &foreign_seed).await;
            let missing = wallet
                .keystore
                .decrypt_seed(&SeedFingerprint::from_seed(&FOREIGN_SEED).unwrap())
                .await
                .err()
                .expect("the keystore does not hold this seed");

            assert_eq!(
                wallet
                    .sign(&wallet.pczt(None), TRANSPARENT_POLICY, uuid_of(account))
                    .await,
                Err(refusal(
                    LegacyCode::Database,
                    fl!("err-pczt-account-seed", error = missing.to_string()),
                )),
            );
        });
    }

    /// A locked wallet holds the seed but cannot decrypt it. The caller can repair that, so
    /// the error is the one that asks for the passphrase.
    #[test]
    fn named_account_of_a_locked_wallet_needs_the_passphrase() {
        run_async(|| async {
            let wallet = TestWallet::locked().await;
            let pczt = wallet.pczt(None);
            let account = uuid_of(wallet.account);
            let wallet_is_locked = outcome(ensure_wallet_is_unlocked(&wallet.keystore).await)
                .expect_err("the wallet is locked");
            assert_eq!(wallet_is_locked.0, LegacyCode::WalletUnlockNeeded as i32);

            let locked = wallet
                .sign(&pczt, TRANSPARENT_POLICY, account.clone())
                .await;
            wallet
                .keystore
                .unlock(
                    age::secrecy::SecretString::from(PASSPHRASE.to_owned()),
                    UNLOCK_SECONDS,
                )
                .await
                .unwrap();
            let unlocked = wallet.sign(&pczt, TRANSPARENT_POLICY, account).await;

            assert_eq!((locked, unlocked), (Err(wallet_is_locked), Ok((1, vec![]))),);
        });
    }

    /// `account` gives no way around the privacy policy that the PCZT records.
    #[test]
    fn named_account_does_not_replace_the_policy_check() {
        run_async(|| async {
            let wallet = TestWallet::new().await;

            assert_eq!(
                wallet
                    .sign(
                        &wallet.pczt(None),
                        PrivacyPolicy::FullPrivacy,
                        uuid_of(wallet.account),
                    )
                    .await,
                Err(refusal(
                    LegacyCode::InvalidParameter,
                    fl!(
                        "err-pczt-policy-not-acknowledged",
                        required = <&'static str>::from(TRANSPARENT_POLICY),
                        acknowledged = <&'static str>::from(PrivacyPolicy::FullPrivacy),
                    ),
                )),
            );
        });
    }
}
