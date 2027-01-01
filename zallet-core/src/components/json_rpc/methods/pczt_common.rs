//! Shared helpers for the PCZT RPC methods.

use std::sync::OnceLock;

use base64ct::{Base64, Encoding};
use jsonrpsee::core::RpcResult;
use jsonrpsee::types::ErrorObjectOwned;
use orchard::circuit::{OrchardCircuitVersion, ProvingKey, VerifyingKey};
#[cfg(zallet_build = "wallet")]
use pczt::roles::prover::Prover;
use pczt::{Pczt, roles::updater::Updater};
use sapling::circuit::{OutputVerifyingKey, SpendVerifyingKey};
use tokio::sync::Semaphore;
use zcash_keys::keys::transparent::TransparentKeyScope;
use zcash_proofs::prover::LocalTxProver;
use zcash_protocol::consensus::{BranchId, OrchardProtocolRevision};
use zip32::{AccountId, fingerprint::SeedFingerprint};

use super::pczt_error::PcztError;
#[cfg(zallet_build = "wallet")]
use crate::{components::keystore::KeyStore, network::Network};
use crate::{
    components::{
        chain::{Chain, ChainView},
        json_rpc::server::LegacyCode,
    },
    fl,
};
#[cfg(zallet_build = "wallet")]
use {
    pczt::roles::redactor::Redactor, sapling::zip32::ExtendedSpendingKey, secrecy::ExposeSecret,
    zcash_keys::keys::UnifiedSpendingKey,
};

/// Maximum size, in bytes, accepted for a base64-encoded PCZT.
///
/// PCZTs grow with the number of inputs and outputs (and their proofs), but a
/// 10 MiB ceiling comfortably exceeds any realistic transaction while bounding
/// the work an unauthenticated decode can be made to do.
pub(super) const MAX_PCZT_BASE64_LEN: usize = 10 * 1024 * 1024;

/// Maximum number of PCZTs accepted by `pczt_combine` in a single call.
pub(super) const MAX_PCZTS_TO_COMBINE: usize = 20;

// Proprietary-field keys carrying Zallet's signing hints inside a PCZT.
//
// `pczt_create` writes these and `pczt_sign` reads them back — a private
// contract between the two methods. A PCZT does carry native ZIP 32 / BIP 32
// derivation metadata, but as of pczt 0.8.0-rc.1 it cannot be read back out:
// `Zip32Derivation` is crate-private, and the only public API touching the
// metadata is the Redactor, which clears it. So we stash our own copy.
// Defining these in one place keeps the writer and reader from drifting; the
// `v1` prefix leaves room for the format to evolve.

/// Global: the wallet seed fingerprint (32 bytes).
pub(super) const PROP_SEED_FINGERPRINT: &str = "zallet.v1.seed_fingerprint";

/// Global: the minimum privacy policy the transaction requires, as the UTF-8
/// name of the policy (e.g. `AllowRevealedAmounts`).
///
/// `pczt_create` computes this from the proposal and `pczt_sign` checks the
/// caller's acknowledgement against it. Living in the PCZT rather than in
/// server-side state, it survives restarts and travels with the PCZT to offline
/// signers. It is a guardrail against accidental disclosure, not tamper-proof
/// protection: a caller (or counterparty) editing the field could weaken the
/// recorded requirement, so a signer that did not create the PCZT should
/// inspect what it is signing regardless.
pub(super) const PROP_PRIVACY_POLICY: &str = "zallet.v1.privacy_policy";

/// Global: the ZIP 32 account index (`u32`, little-endian).
pub(super) const PROP_ACCOUNT_INDEX: &str = "zallet.v1.account_index";

/// Per transparent input: the key scope (`u32`, little-endian; see [`encode_key_scope`]).
pub(super) const PROP_SCOPE: &str = "zallet.v1.scope";

/// Per transparent input: the non-hardened address index (`u32`, little-endian).
pub(super) const PROP_ADDRESS_INDEX: &str = "zallet.v1.address_index";

/// Encodes a transparent key scope as the `u32` stored in the [`PROP_SCOPE`] hint.
///
/// Inverse of [`decode_key_scope`]. The stored value is the scope's BIP 32 child
/// number, so every scope — including custom ones — round-trips faithfully.
///
/// The round trip through `ChildNumber` is what forces the `bip32` dependency:
/// `TransparentKeyScope` wraps a `u32` but exposes no accessor for it, and
/// `From<TransparentKeyScope> for ChildNumber` is the only public way to read
/// it back out. An upstream `to_u32` (the inverse of the existing
/// [`TransparentKeyScope::custom`]) would let this drop the dependency.
pub(super) fn encode_key_scope(scope: TransparentKeyScope) -> u32 {
    bip32::ChildNumber::from(scope).index()
}

/// Decodes a [`PROP_SCOPE`] `u32` back into a key scope, or `None` if the value
/// is out of range (scopes are BIP 32 child numbers, so they occupy 31 bits).
pub(super) fn decode_key_scope(value: u32) -> Option<TransparentKeyScope> {
    TransparentKeyScope::custom(value)
}

/// The account signing hints recorded in a PCZT by `pczt_create`.
pub(super) struct SigningHints {
    pub(super) seed_fp: SeedFingerprint,
    pub(super) account_idx: AccountId,
}

/// Reads the `zallet.v1.*` account signing hints, if present.
///
/// A PCZT created elsewhere (another wallet, `zcash-devtool`, a multi-party
/// flow this wallet did not initiate) carries no hints; that is not an error —
/// the wallet simply has no way to locate its keys.
///
/// Hints that are present but malformed are rejected: they indicate a corrupted
/// or tampered PCZT, not a foreign one. A caller that would rather describe a
/// questionable PCZT than reject it can treat that as “no hints” with
/// `.ok().flatten()`.
///
/// This is the only place that knows the hints' byte layout, so the reader
/// cannot drift from [`PROP_SEED_FINGERPRINT`] and [`PROP_ACCOUNT_INDEX`] as
/// `pczt_create` writes them.
pub(super) fn read_signing_hints(pczt: &Pczt) -> RpcResult<Option<SigningHints>> {
    let proprietary = pczt.global().proprietary();

    let (Some(seed_fp_bytes), Some(account_idx_bytes)) = (
        proprietary.get(PROP_SEED_FINGERPRINT),
        proprietary.get(PROP_ACCOUNT_INDEX),
    ) else {
        return Ok(None);
    };

    let seed_fp =
        SeedFingerprint::from_bytes(seed_fp_bytes.as_slice().try_into().map_err(|_| {
            LegacyCode::InvalidParameter.with_message(fl!("err-pczt-invalid-seed-fingerprint"))
        })?);

    let account_idx_u32 =
        u32::from_le_bytes(account_idx_bytes.as_slice().try_into().map_err(|_| {
            LegacyCode::InvalidParameter.with_message(fl!("err-pczt-invalid-account-index"))
        })?);

    let account_idx = AccountId::try_from(account_idx_u32).map_err(|_| {
        LegacyCode::InvalidParameter.with_message(fl!(
            "err-pczt-account-index-out-of-range",
            index = account_idx_u32,
        ))
    })?;

    Ok(Some(SigningHints {
        seed_fp,
        account_idx,
    }))
}

/// Derives the unified spending key named by a PCZT's signing hints.
///
/// Returns `None` when this wallet does not hold the named seed: the PCZT was
/// created by another wallet, which is the multi-party case rather than a
/// server fault. A locked wallet that does hold the seed is an error, because
/// the caller can fix it.
#[cfg(zallet_build = "wallet")]
pub(super) async fn spending_key_for_hints(
    params: &Network,
    keystore: &KeyStore,
    hints: &SigningHints,
) -> RpcResult<Option<UnifiedSpendingKey>> {
    match keystore.decrypt_seed(&hints.seed_fp).await {
        Ok(seed) => UnifiedSpendingKey::from_seed(params, seed.expose_secret(), hints.account_idx)
            .map(Some)
            .map_err(|e| {
                LegacyCode::InvalidAddressOrKey
                    .with_message(fl!("err-pczt-derive-spending-key", error = e.to_string()))
            }),
        // TODO: Improve internal error types.
        //       https://github.com/zcash/zallet/issues/256
        //
        // The keystore reports a locked wallet as the source of a generic error.
        // The error's own `Display` appends bug-report text, so it never equals
        // the bare message.
        Err(e)
            if matches!(e.kind(), crate::error::ErrorKind::Generic)
                && std::error::Error::source(&e)
                    .is_some_and(|source| source.to_string() == fl!("err-wallet-locked")) =>
        {
            // A locked keystore refuses before it looks the seed up. Unlocking
            // only helps if the seed is this wallet's, which the fingerprints,
            // stored unencrypted, tell.
            let held = keystore
                .list_seed_fingerprints()
                .await
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                .contains(&hints.seed_fp);
            if held {
                Err(LegacyCode::WalletUnlockNeeded.with_message(fl!("err-wallet-locked")))
            } else {
                tracing::info!("Seed named by the PCZT's signing hints is not in this wallet");
                Ok(None)
            }
        }
        Err(e) => {
            tracing::info!("Seed named by the PCZT's signing hints is not in this wallet: {e}");
            Ok(None)
        }
    }
}

/// Reads, for each Sapling spend in the PCZT, whether it carries a proof
/// generation key.
///
/// The key is not readable from the encoded PCZT, only from the parsed Sapling
/// bundle the Updater role exposes, so this runs a read-only update on a copy.
/// It fails for a PCZT whose Sapling bundle cannot be parsed.
pub(super) fn sapling_proof_generation_key_presence(pczt: &Pczt) -> Result<Vec<bool>, PcztError> {
    if pczt.sapling().spends().is_empty() {
        return Ok(vec![]);
    }

    let mut presence = vec![];
    Updater::new(pczt.clone())?
        .update_sapling_with(|updater| {
            presence = updater
                .bundle()
                .spends()
                .iter()
                .map(|spend| spend.proof_generation_key().is_some())
                .collect();
            Ok(())
        })
        .map_err(PcztError::SaplingProofKeys)?;

    Ok(presence)
}

/// Whether the Prover role cannot create the Sapling proofs the PCZT still
/// needs as it stands, because some Sapling spend lacks its proof generation
/// key.
///
/// Creating Sapling proofs needs the key of every spend, including spends that
/// are already proved, whenever any Sapling proof is missing, a spend's or an
/// output's. A PCZT with every Sapling proof present needs no key, so proving
/// an already proved PCZT again never requires the keystore, and its Sapling
/// bundle is not parsed.
#[cfg(zallet_build = "wallet")]
pub(super) fn lacks_sapling_proof_generation_keys(pczt: &Pczt) -> Result<bool, PcztError> {
    if !Prover::new(pczt.clone())?.requires_sapling_proofs() {
        return Ok(false);
    }
    Ok(sapling_proof_generation_key_presence(pczt)?
        .iter()
        .any(|has_key| !has_key))
}

/// Records the Sapling proof generation key on every spend of a note that
/// `extsk` can spend, so the Prover role can create the spend proofs.
///
/// A PCZT built from a proposal carries only the account's ZIP 32 path on each
/// Sapling spend, which does not say whether the note was received under the
/// external key or the internal (change) key. The two have the same `ak` but a
/// different `nsk`, so the scope is recovered per spend by checking which
/// full viewing key reproduces the spend's nullifier. Setting the external key
/// on a change-note spend would prove, and then be rejected by the Signer.
///
/// Spends that already carry a key (dummy spends, or ones another party filled
/// in) and spends of notes that belong to neither scope are left unchanged.
///
/// Returns the indices of the spends a key was recorded on, so the caller can
/// remove exactly those keys again with
/// [`clear_sapling_proof_generation_keys`] before the PCZT leaves the wallet.
#[cfg(zallet_build = "wallet")]
pub(super) fn add_sapling_proof_generation_keys(
    pczt: Pczt,
    extsk: &ExtendedSpendingKey,
) -> Result<(Pczt, Vec<usize>), PcztError> {
    let external_fvk = extsk.to_diversifiable_full_viewing_key().fvk().clone();
    // `derive_internal` fails only if the internal incoming viewing key is zero,
    // in which case no note can have been received under it.
    let internal = extsk.derive_internal().map(|internal| {
        (
            internal.to_diversifiable_full_viewing_key().fvk().clone(),
            internal.expsk().proof_generation_key(),
        )
    });

    let mut added = vec![];
    let pczt = Updater::new(pczt)?
        .update_sapling_with(|mut updater| {
            let keys = updater
                .bundle()
                .spends()
                .iter()
                .enumerate()
                .filter(|(_, spend)| spend.proof_generation_key().is_none())
                .filter_map(|(index, spend)| {
                    internal
                        .as_ref()
                        .filter(|(fvk, _)| spend.verify_nullifier(Some(fvk)).is_ok())
                        .map(|(_, key)| key.clone())
                        .or_else(|| {
                            spend
                                .verify_nullifier(Some(&external_fvk))
                                .is_ok()
                                .then(|| extsk.expsk().proof_generation_key())
                        })
                        .map(|key| (index, key))
                })
                .collect::<Vec<_>>();

            for (index, key) in keys {
                updater
                    .update_spend_with(index, |mut spend| spend.set_proof_generation_key(key))?;
                added.push(index);
            }

            Ok(())
        })
        .map_err(PcztError::SaplingProofKeys)?
        .finish();

    Ok((pczt, added))
}

/// Removes the Sapling proof generation key from the spends at `indices`.
///
/// A proof generation key is `(ak, nsk)`, from which the incoming viewing key
/// of the note's scope can be derived. Only the Prover role needs it (and the
/// `pczt` crate's Signer, to check the spend it signs), so ZIP 374 says to
/// redact it from a PCZT sent on to anyone else. The keys this wallet derived
/// from its seed are therefore removed before a PCZT is returned to the RPC
/// caller. Keys that were already in the PCZT are the caller's to manage, and
/// are kept.
#[cfg(zallet_build = "wallet")]
pub(super) fn clear_sapling_proof_generation_keys(
    pczt: Pczt,
    indices: &[usize],
) -> Result<Pczt, PcztError> {
    if indices.is_empty() {
        return Ok(pczt);
    }

    Ok(Redactor::new(pczt)?
        .redact_sapling_with(|mut sapling| {
            for index in indices {
                sapling.redact_spend(*index, |mut spend| spend.clear_proof_generation_key());
            }
        })
        .finish())
}

/// The proprietary-field key under which `zcash_client_backend` records its
/// proposal metadata when a PCZT is created via `create_pczt_from_proposal`.
///
/// Its presence marks a PCZT this wallet('s backend) created, which is the
/// precondition for `extract_and_store_transaction_from_pczt`. The upstream
/// constant is private, but the key is part of the PCZT's serialized format,
/// so it cannot change without breaking upstream's own compatibility.
pub(super) const PROP_BACKEND_PROPOSAL_INFO: &str = "zcash_client_backend:proposal_info";

/// Bounds the number of concurrently running proving/verification tasks.
///
/// Proof creation and Halo2 key generation are CPU-bound and take seconds to
/// minutes; they run on the blocking-thread pool, which tokio grows up to 512
/// threads. Without a bound, a client retrying a timed-out `pczt_prove` stacks
/// uncancellable proving tasks. Two permits let a prove and an extract overlap
/// without oversubscribing the machine.
///
/// The `z_sendmany` and `z_shieldcoinbase` operations also prove under these
/// permits, which additionally bounds how many wallet database connections
/// their concurrently running operations can hold (each takes its permit
/// before its connection; keep that order so the semaphore is never awaited
/// while a pooled connection is held).
pub(super) static PROVING_SLOTS: Semaphore = Semaphore::const_new(2);

/// The Orchard-family circuit version in force under the given consensus
/// branch, or `None` if the branch is unknown or predates Orchard.
///
/// The version is a function of the branch alone: under a given branch, an
/// Orchard bundle and an Ironwood bundle prove and verify against the same
/// circuit, so one proving/verifying key serves both bundles of a PCZT.
pub(super) fn circuit_version_for_branch(
    consensus_branch_id: u32,
) -> Option<OrchardCircuitVersion> {
    match BranchId::try_from(consensus_branch_id)
        .ok()?
        .orchard_protocol_revision()?
    {
        OrchardProtocolRevision::InsecureV1 => Some(OrchardCircuitVersion::InsecurePreNu6_2),
        OrchardProtocolRevision::V2 => Some(OrchardCircuitVersion::FixedPostNu6_2),
        OrchardProtocolRevision::V3 => Some(OrchardCircuitVersion::PostNu6_3),
    }
}

/// A process-lifetime cache holding one value per Orchard-family circuit
/// version.
///
/// The versions are a closed set, so a fixed array gives each its own
/// [`OnceLock`] — no map, and no locking on the read path once built. Keeping
/// the version-to-slot mapping in one place means adding a circuit version
/// touches this type rather than every cache keyed by one.
struct PerCircuitVersion<T>([OnceLock<T>; 3]);

impl<T> PerCircuitVersion<T> {
    const fn new() -> Self {
        Self([OnceLock::new(), OnceLock::new(), OnceLock::new()])
    }

    /// Returns the cached value for `version`, building it on first use.
    fn get_or_init(
        &self,
        version: OrchardCircuitVersion,
        build: impl FnOnce(OrchardCircuitVersion) -> T,
    ) -> &T {
        let slot = match version {
            OrchardCircuitVersion::InsecurePreNu6_2 => &self.0[0],
            OrchardCircuitVersion::FixedPostNu6_2 => &self.0[1],
            OrchardCircuitVersion::PostNu6_3 => &self.0[2],
        };
        slot.get_or_init(|| build(version))
    }
}

/// Returns the Orchard proving key for the given circuit version, building it
/// once and caching it for the lifetime of the process.
///
/// `ProvingKey::build` takes several seconds, so the first proving call under
/// each circuit version pays it and every later call reuses the key.
pub(super) fn orchard_proving_key(version: OrchardCircuitVersion) -> &'static ProvingKey {
    static KEYS: PerCircuitVersion<ProvingKey> = PerCircuitVersion::new();
    KEYS.get_or_init(version, ProvingKey::build)
}

/// Returns the Orchard verifying key for the given circuit version, building it
/// once and caching it for the lifetime of the process.
///
/// `VerifyingKey::build` runs a full Halo2 key generation (seconds of CPU), so
/// extraction must not rebuild it per call.
pub(super) fn orchard_verifying_key(version: OrchardCircuitVersion) -> &'static VerifyingKey {
    static KEYS: PerCircuitVersion<VerifyingKey> = PerCircuitVersion::new();
    KEYS.get_or_init(version, VerifyingKey::build)
}

/// Warms the proving caches in the background.
///
/// The first `pczt_prove`/`pczt_extract` call otherwise pays tens of seconds
/// of key generation and parameter parsing, likely exceeding the RPC timeout.
/// This builds the Sapling prover/verifying keys and the Orchard-family
/// proving/verifying keys for the consensus branch at the chain tip, so that
/// cost is paid at startup instead. Detached and best-effort: failure to read
/// the tip just skips the warmup, and the caches fill on first use as before.
///
/// The warmup holds a [`PROVING_SLOTS`] permit, so it counts against the same
/// concurrency bound as the RPC methods; a prove request arriving mid-warmup
/// blocks on the cache initialization it needs and completes as soon as that
/// key is built.
pub(crate) fn spawn_proving_cache_warmer<C: Chain>(chain: C) {
    tokio::spawn(async move {
        let tip = match async { chain.snapshot().await?.tip().await }.await {
            Ok(tip) => tip,
            Err(e) => {
                tracing::debug!("Skipping proving-cache warmup: failed to read chain tip: {e}");
                return;
            }
        };

        // Transactions are built to be mined in the next block.
        let branch = BranchId::for_height(chain.params(), tip.height() + 1);
        let version = circuit_version_for_branch(u32::from(branch));

        let _permit = PROVING_SLOTS
            .acquire()
            .await
            .expect("the proving semaphore is never closed");

        let warmed = tokio::task::spawn_blocking(move || {
            sapling_prover();
            sapling_verifying_keys();
            if let Some(version) = version {
                orchard_proving_key(version);
                orchard_verifying_key(version);
            }
        })
        .await;

        match warmed {
            Ok(()) => tracing::info!("Proving caches warmed for consensus branch {branch:?}"),
            Err(e) => tracing::warn!("Proving-cache warmup task failed: {e}"),
        }
    });
}

/// Returns the bundled Sapling prover, parsing the parameters once and caching
/// them for the lifetime of the process.
pub(super) fn sapling_prover() -> &'static LocalTxProver {
    static PROVER: OnceLock<LocalTxProver> = OnceLock::new();
    PROVER.get_or_init(LocalTxProver::bundled)
}

/// Returns the bundled Sapling verifying keys, derived once from
/// [`sapling_prover`] and cached for the lifetime of the process.
pub(super) fn sapling_verifying_keys() -> &'static (SpendVerifyingKey, OutputVerifyingKey) {
    static KEYS: OnceLock<(SpendVerifyingKey, OutputVerifyingKey)> = OnceLock::new();
    KEYS.get_or_init(|| sapling_prover().verifying_keys())
}

/// Decodes a base64-encoded PCZT, rejecting oversized inputs before allocating.
pub(super) fn decode_pczt_base64(s: &str) -> Result<Pczt, ErrorObjectOwned> {
    if s.len() > MAX_PCZT_BASE64_LEN {
        return Err(LegacyCode::InvalidParameter.with_message(fl!("err-pczt-too-large")));
    }
    let pczt_bytes = Base64::decode_vec(s).map_err(|e| {
        LegacyCode::Deserialization
            .with_message(fl!("err-pczt-invalid-base64", error = e.to_string()))
    })?;
    // The parse error names which part of the encoding was malformed, which is
    // what a caller debugging a rejected PCZT needs.
    Ok(Pczt::parse(&pczt_bytes).map_err(PcztError::Parse)?)
}

/// Serializes a PCZT and base64-encodes it for a JSON-RPC response.
///
/// `Pczt::serialize` consumes the PCZT and can fail if it holds values that
/// exceed the wire format's bounds; that would be an internal inconsistency
/// rather than bad user input, so it maps to a generic error code, with the
/// cause carried in the message.
pub(super) fn encode_pczt_base64(pczt: Pczt) -> Result<String, ErrorObjectOwned> {
    let bytes = pczt.serialize().map_err(PcztError::Serialize)?;
    Ok(Base64::encode_string(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(zallet_build = "wallet")]
    mod sapling_proof_generation_keys {
        use incrementalmerkletree::{Position, Retention};
        use pczt::roles::{
            creator::Creator, io_finalizer::IoFinalizer, prover::Prover, signer::Signer,
            tx_extractor::TransactionExtractor,
        };
        use proptest::prelude::*;
        use rand::{rand_core::UnwrapErr, rngs::SysRng};
        use sapling::{Note, Rseed, value::NoteValue, zip32::DiversifiableFullViewingKey};
        use shardtree::{ShardTree, store::memory::MemoryShardStore};
        use zcash_primitives::transaction::{
            builder::{BuildConfig, Builder, BundlePadding, PcztResult},
            fees::zip317,
        };
        use zcash_protocol::{
            consensus::{BlockHeight, NetworkType, NetworkUpgrade},
            local_consensus::LocalNetwork,
            memo::MemoBytes,
            value::{COIN, Zatoshis},
        };
        use zip32::Scope;

        use super::super::*;

        /// The height the test transactions are built for. It is far enough
        /// above the Canopy activation height in [`network`] that the ZIP 212
        /// grace period is over, which a PCZT with Sapling outputs requires.
        const TARGET_HEIGHT: u32 = 1_000_000;

        /// The SLIP 44 coin type of the test network.
        const COIN_TYPE: u32 = 1;

        /// The depth of the shards in the test note commitment tree.
        const SHARD_HEIGHT: u8 = 16;

        /// The number of checkpoints the test note commitment tree retains.
        const MAX_CHECKPOINTS: usize = 1;

        /// The identifier of the test tree's only checkpoint.
        const CHECKPOINT: u32 = 0;

        /// The value of each spent note, in zatoshis.
        const NOTE_VALUE: u64 = COIN;

        /// A network with every upgrade that Sapling spending needs active.
        fn network() -> LocalNetwork {
            let upgrades = [
                NetworkUpgrade::Overwinter,
                NetworkUpgrade::Sapling,
                NetworkUpgrade::Blossom,
                NetworkUpgrade::Heartwood,
                NetworkUpgrade::Canopy,
                NetworkUpgrade::Nu5,
            ];
            LocalNetwork::new(&upgrades.map(|upgrade| (upgrade, BlockHeight::from_u32(1))))
                .expect("the activation heights are in activation order")
        }

        /// The viewing key that receives notes under `scope`.
        fn scoped_dfvk(extsk: &ExtendedSpendingKey, scope: Scope) -> DiversifiableFullViewingKey {
            match scope {
                Scope::External => extsk.to_diversifiable_full_viewing_key(),
                Scope::Internal => extsk
                    .derive_internal()
                    .expect("the test keys have an internal key")
                    .to_diversifiable_full_viewing_key(),
            }
        }

        /// Builds a PCZT that spends one Sapling note per entry of `scopes`,
        /// each received by `extsk` under that scope, into a single Sapling
        /// change output. As with a PCZT built from a proposal, no spend
        /// carries a proof generation key.
        fn pczt_spending(extsk: &ExtendedSpendingKey, scopes: &[Scope]) -> Pczt {
            let notes = scopes
                .iter()
                .zip(0u8..)
                .map(|(scope, tag)| {
                    let dfvk = scoped_dfvk(extsk, *scope);
                    let note = Note::from_parts(
                        dfvk.default_address().1,
                        NoteValue::from_raw(NOTE_VALUE),
                        Rseed::AfterZip212([tag; 32]),
                    );
                    (dfvk, note)
                })
                .collect::<Vec<_>>();

            let mut tree =
                ShardTree::<_, { sapling::NOTE_COMMITMENT_TREE_DEPTH }, SHARD_HEIGHT>::new(
                    MemoryShardStore::<sapling::Node, u32>::empty(),
                    MAX_CHECKPOINTS,
                );
            for (_, note) in &notes {
                tree.append(sapling::Node::from_cmu(&note.cmu()), Retention::Marked)
                    .unwrap();
            }
            tree.checkpoint(CHECKPOINT).unwrap();
            let paths = (0u64..)
                .zip(&notes)
                .map(|(position, _)| {
                    tree.witness_at_checkpoint_depth(Position::from(position), 0)
                        .unwrap()
                        .unwrap()
                })
                .collect::<Vec<_>>();
            let anchor = paths[0].root(sapling::Node::from_cmu(&notes[0].1.cmu()));

            let mut builder = Builder::new(
                network(),
                BlockHeight::from_u32(TARGET_HEIGHT),
                BuildConfig::Standard {
                    sapling_anchor: Some(anchor.into()),
                    orchard_anchor: None,
                    ironwood_anchor: None,
                    orchard_padding: BundlePadding::DEFAULT,
                    ironwood_padding: BundlePadding::DEFAULT,
                },
            );
            for ((dfvk, note), path) in notes.into_iter().zip(paths) {
                builder
                    .add_sapling_spend::<zip317::FeeRule>(dfvk.fvk().clone(), note, path)
                    .unwrap();
            }
            let fee_rule = zip317::FeeRule::standard();
            let fee = builder.get_fee(&fee_rule).unwrap();
            let total = (Zatoshis::const_from_u64(NOTE_VALUE) * scopes.len()).unwrap();
            builder
                .add_sapling_output::<zip317::FeeRule>(
                    None,
                    scoped_dfvk(extsk, Scope::Internal).default_address().1,
                    (total - fee).unwrap(),
                    MemoBytes::empty(),
                )
                .unwrap();
            let PcztResult { pczt_parts, .. } = builder
                .build_for_pczt(UnwrapErr(SysRng), &fee_rule)
                .unwrap();

            IoFinalizer::new(Creator::build_from_parts(pczt_parts).unwrap())
                .finalize_io(UnwrapErr(SysRng))
                .unwrap()
        }

        /// Whether each Sapling spend's nullifier is consistent with the proof
        /// generation key recorded on that spend, which is the check the Signer
        /// role applies. A spend with no key recorded fails it.
        fn spends_with_consistent_keys(pczt: Pczt) -> Vec<bool> {
            let mut consistent = vec![];
            Updater::new(pczt)
                .unwrap()
                .update_sapling_with(|updater| {
                    consistent = updater
                        .bundle()
                        .spends()
                        .iter()
                        .map(|spend| spend.verify_nullifier(None).is_ok())
                        .collect();
                    Ok(())
                })
                .unwrap();
            consistent
        }

        fn arb_extsk() -> impl Strategy<Value = ExtendedSpendingKey> {
            any::<[u8; 32]>().prop_filter_map("seed yields no usable Sapling key", |seed| {
                ExtendedSpendingKey::master(&seed).filter(|extsk| extsk.derive_internal().is_some())
            })
        }

        fn arb_scopes() -> impl Strategy<Value = Vec<Scope>> {
            // Enough spends to cover every ordering of the two scopes.
            const MAX_SPENDS: usize = 4;
            prop::collection::vec(
                prop_oneof![Just(Scope::External), Just(Scope::Internal)],
                1..=MAX_SPENDS,
            )
        }

        proptest! {
            #[test]
            fn every_spend_gets_the_key_of_its_scope(
                extsk in arb_extsk(),
                scopes in arb_scopes(),
            ) {
                let pczt = pczt_spending(&extsk, &scopes);
                let without_keys = pczt.clone().serialize().unwrap();
                prop_assert!(lacks_sapling_proof_generation_keys(&pczt).unwrap());
                prop_assert_eq!(
                    spends_with_consistent_keys(pczt.clone()),
                    vec![false; scopes.len()]
                );

                let (pczt, added) = add_sapling_proof_generation_keys(pczt, &extsk).unwrap();
                prop_assert!(!lacks_sapling_proof_generation_keys(&pczt).unwrap());
                prop_assert_eq!(
                    spends_with_consistent_keys(pczt.clone()),
                    vec![true; scopes.len()]
                );

                prop_assert_eq!(&added, &(0..scopes.len()).collect::<Vec<_>>());

                // Keys that are already recorded are kept as they are.
                let (again, added_again) =
                    add_sapling_proof_generation_keys(pczt.clone(), &extsk).unwrap();
                prop_assert_eq!(again.serialize().unwrap(), pczt.clone().serialize().unwrap());
                prop_assert_eq!(added_again, Vec::<usize>::new());

                // Clearing the keys that were added restores the original PCZT.
                let cleared = clear_sapling_proof_generation_keys(pczt, &added).unwrap();
                prop_assert_eq!(cleared.serialize().unwrap(), without_keys);
            }

            /// Only the keys at the given indices are cleared, so a key that
            /// was in the PCZT before this wallet handled it survives.
            #[test]
            fn only_the_named_keys_are_cleared(
                extsk in arb_extsk(),
                scopes in arb_scopes(),
                selector in any::<prop::sample::Index>(),
            ) {
                let cleared_index = selector.index(scopes.len());
                let (pczt, _) =
                    add_sapling_proof_generation_keys(pczt_spending(&extsk, &scopes), &extsk)
                        .unwrap();

                let pczt = clear_sapling_proof_generation_keys(pczt, &[cleared_index]).unwrap();
                prop_assert_eq!(
                    spends_with_keys(&pczt),
                    (0..scopes.len()).map(|index| index != cleared_index).collect::<Vec<_>>()
                );

                // Adding again sets, and reports, only the key that was missing.
                let (pczt, added) = add_sapling_proof_generation_keys(pczt, &extsk).unwrap();
                prop_assert_eq!(added, vec![cleared_index]);
                prop_assert_eq!(spends_with_keys(&pczt), vec![true; scopes.len()]);
            }

            #[test]
            fn spends_of_another_key_are_left_unchanged(
                extsk in arb_extsk(),
                other in arb_extsk(),
                scopes in arb_scopes(),
            ) {
                prop_assume!(extsk != other);
                let pczt = pczt_spending(&extsk, &scopes);

                let (updated, added) =
                    add_sapling_proof_generation_keys(pczt.clone(), &other).unwrap();
                prop_assert_eq!(updated.serialize().unwrap(), pczt.serialize().unwrap());
                prop_assert_eq!(added, Vec::<usize>::new());
            }
        }

        #[test]
        fn pczt_without_sapling_spends_lacks_no_keys() {
            let pczt = Creator::new(BranchId::Nu5.into(), TARGET_HEIGHT, COIN_TYPE, None, None)
                .unwrap()
                .build()
                .unwrap();

            assert!(!lacks_sapling_proof_generation_keys(&pczt).unwrap());
        }

        /// A PCZT spending a received note and a change note proves, signs and
        /// extracts once the keys are added. With the external key on the
        /// change-note spend it would prove and then fail to sign.
        #[test]
        fn external_and_change_note_spends_prove_sign_and_extract() {
            let extsk = ExtendedSpendingKey::master(&[0; 32]).unwrap();
            let scopes = [Scope::External, Scope::Internal];
            let (pczt, _) =
                add_sapling_proof_generation_keys(pczt_spending(&extsk, &scopes), &extsk).unwrap();

            let prover = sapling_prover();
            let pczt = Prover::new(pczt)
                .unwrap()
                .create_sapling_proofs(UnwrapErr(SysRng), prover, prover)
                .unwrap()
                .finish();

            let mut signer = Signer::new(pczt, NetworkType::Regtest).unwrap();
            for index in 0..scopes.len() {
                signer
                    .sign_sapling(UnwrapErr(SysRng), index, extsk.expsk().ask())
                    .unwrap();
            }

            let (spend_vk, output_vk) = sapling_verifying_keys();
            TransactionExtractor::new(signer.finish())
                .with_sapling(spend_vk, output_vk)
                .extract(UnwrapErr(SysRng))
                .unwrap();
        }

        fn spends_with_keys(pczt: &Pczt) -> Vec<bool> {
            sapling_proof_generation_key_presence(pczt).unwrap()
        }

        /// Whether each Sapling spend in the encoded PCZT carries a proof
        /// generation key, checked against the count `pczt_inspect` reports.
        fn encoded_spends_with_keys(pczt: &str) -> Vec<bool> {
            use crate::components::json_rpc::methods::pczt_inspect;

            let with_keys = spends_with_keys(&decode_pczt_base64(pczt).unwrap());
            let inspected = pczt_inspect::call(&Network::RegTest(network()), pczt).unwrap();
            assert_eq!(
                inspected.sapling.spends_with_proof_generation_key,
                Some(with_keys.iter().filter(|with_key| **with_key).count())
            );
            with_keys
        }

        /// The scopes of the notes spent by the PCZTs of the RPC tests below: a
        /// received note and a change note.
        const RPC_TEST_SCOPES: [Scope; 2] = [Scope::External, Scope::Internal];

        /// Entropy of the mnemonic the RPC tests store in the keystore.
        const WALLET_ENTROPY: [u8; 32] = [0; 32];

        /// Entropy of a mnemonic that is never stored in the keystore.
        const FOREIGN_ENTROPY: [u8; 32] = [1; 32];

        /// Stores the mnemonic for `WALLET_ENTROPY` in a new keystore, and
        /// returns the keystore, the seed's fingerprint and the Sapling key of
        /// its first account.
        async fn keystore_with_seed(
            datadir: &tempfile::TempDir,
        ) -> (KeyStore, SeedFingerprint, ExtendedSpendingKey) {
            use crate::components::keystore::{
                BackupStatus,
                testing::{keystore, phrase},
            };

            let keystore = keystore(datadir).await;
            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase(WALLET_ENTROPY), BackupStatus::Confirmed)
                .await
                .unwrap();
            let seed = keystore.decrypt_seed(&seed_fp).await.unwrap();
            let usk = UnifiedSpendingKey::from_seed(
                &Network::RegTest(network()),
                seed.expose_secret(),
                AccountId::ZERO,
            )
            .unwrap();
            (keystore, seed_fp, usk.sapling().unwrap().clone())
        }

        /// Records the signing hints `pczt_create` writes, naming the first
        /// account of the seed with the given fingerprint.
        fn with_signing_hints(pczt: Pczt, seed_fp: &SeedFingerprint) -> Pczt {
            Updater::new(pczt)
                .unwrap()
                .update_global_with(|mut global| {
                    global
                        .set_proprietary(PROP_SEED_FINGERPRINT.into(), seed_fp.to_bytes().to_vec());
                    global.set_proprietary(
                        PROP_ACCOUNT_INDEX.into(),
                        u32::from(AccountId::ZERO).to_le_bytes().to_vec(),
                    );
                })
                .finish()
        }

        fn extracts(pczt: &str) {
            let (spend_vk, output_vk) = sapling_verifying_keys();
            TransactionExtractor::new(decode_pczt_base64(pczt).unwrap())
                .with_sapling(spend_vk, output_vk)
                .extract(UnwrapErr(SysRng))
                .unwrap();
        }

        /// `pczt_prove` and `pczt_sign` prove and sign every spend of a PCZT
        /// whose Sapling spends carry no proof generation key, and neither
        /// returns a PCZT in which a spend carries one.
        #[test]
        fn prove_and_sign_return_no_proof_generation_keys() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::run_async,
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let pczt = with_signing_hints(pczt_spending(&extsk, &RPC_TEST_SCOPES), &seed_fp);

                let proved = pczt_prove::call_with_keystore(
                    &params,
                    &keystore,
                    &encode_pczt_base64(pczt).unwrap(),
                )
                .await
                .unwrap();
                assert!(proved.sapling_proven);
                assert_eq!(
                    encoded_spends_with_keys(&proved.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );

                let signed = pczt_sign::call(&params, keystore, &proved.pczt, None, Some(true))
                    .await
                    .expect("`pczt_sign` signs every spend");
                assert_eq!(signed.sapling_signed, RPC_TEST_SCOPES.len());
                assert_eq!(
                    encoded_spends_with_keys(&signed.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );

                extracts(&signed.pczt);
            });
        }

        /// The two RPCs do not depend on each other's keys, so a PCZT can be
        /// signed before it is proved.
        #[test]
        fn sign_then_prove_returns_no_proof_generation_keys() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::run_async,
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let pczt = with_signing_hints(pczt_spending(&extsk, &RPC_TEST_SCOPES), &seed_fp);

                let signed = pczt_sign::call(
                    &params,
                    keystore.clone(),
                    &encode_pczt_base64(pczt).unwrap(),
                    None,
                    Some(true),
                )
                .await
                .expect("`pczt_sign` signs every spend");
                assert_eq!(
                    encoded_spends_with_keys(&signed.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );

                let proved = pczt_prove::call_with_keystore(&params, &keystore, &signed.pczt)
                    .await
                    .unwrap();
                assert_eq!(
                    encoded_spends_with_keys(&proved.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );

                extracts(&proved.pczt);
            });
        }

        /// Keys that were in the PCZT when it reached this wallet are not this
        /// wallet's to remove.
        #[test]
        fn prove_and_sign_keep_keys_the_caller_supplied() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::run_async,
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let (pczt, _) = add_sapling_proof_generation_keys(
                    with_signing_hints(pczt_spending(&extsk, &RPC_TEST_SCOPES), &seed_fp),
                    &extsk,
                )
                .unwrap();

                let proved = pczt_prove::call_with_keystore(
                    &params,
                    &keystore,
                    &encode_pczt_base64(pczt).unwrap(),
                )
                .await
                .unwrap();
                assert_eq!(
                    encoded_spends_with_keys(&proved.pczt),
                    vec![true; RPC_TEST_SCOPES.len()],
                );

                let signed = pczt_sign::call(&params, keystore, &proved.pczt, None, Some(true))
                    .await
                    .unwrap();
                assert_eq!(
                    encoded_spends_with_keys(&signed.pczt),
                    vec![true; RPC_TEST_SCOPES.len()],
                );

                extracts(&signed.pczt);
            });
        }

        /// A locked wallet is reported as such when its seed is needed: by
        /// `pczt_prove` for a spend with neither a proof nor a proof generation
        /// key, and by `pczt_sign` always.
        #[test]
        fn prove_and_sign_report_a_locked_wallet() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::{run_async, simulate_relock},
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let pczt = encode_pczt_base64(with_signing_hints(
                    pczt_spending(&extsk, &RPC_TEST_SCOPES),
                    &seed_fp,
                ))
                .unwrap();

                simulate_relock(&keystore).await;

                let error = pczt_prove::call_with_keystore(&params, &keystore, &pczt)
                    .await
                    .expect_err("`pczt_prove` needs the locked seed");
                assert_eq!(error.code(), LegacyCode::WalletUnlockNeeded as i32);
                assert_eq!(error.message(), fl!("err-wallet-locked"));

                let error = pczt_sign::call(&params, keystore, &pczt, None, None)
                    .await
                    .expect_err("`pczt_sign` needs the locked seed");
                assert_eq!(error.code(), LegacyCode::WalletUnlockNeeded as i32);
                assert_eq!(error.message(), fl!("err-wallet-locked"));
            });
        }

        /// `pczt_prove` reads the seed only for spends it still has to prove, so
        /// a locked wallet proves again a PCZT it already proved, and proves a
        /// PCZT whose keys the caller supplied.
        #[test]
        fn prove_on_a_locked_wallet_needs_no_seed_for_proved_or_keyed_spends() {
            use crate::components::{
                json_rpc::methods::pczt_prove,
                keystore::testing::{run_async, simulate_relock},
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let unproved =
                    with_signing_hints(pczt_spending(&extsk, &RPC_TEST_SCOPES), &seed_fp);
                let (keyed, _) =
                    add_sapling_proof_generation_keys(unproved.clone(), &extsk).unwrap();

                let proved = pczt_prove::call_with_keystore(
                    &params,
                    &keystore,
                    &encode_pczt_base64(unproved).unwrap(),
                )
                .await
                .unwrap();
                assert!(proved.sapling_proven);

                simulate_relock(&keystore).await;

                let again = pczt_prove::call_with_keystore(&params, &keystore, &proved.pczt)
                    .await
                    .expect("an already proved PCZT needs nothing from the keystore");
                assert!(!again.sapling_proven);
                assert_eq!(
                    encoded_spends_with_keys(&again.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );

                let from_keys = pczt_prove::call_with_keystore(
                    &params,
                    &keystore,
                    &encode_pczt_base64(keyed).unwrap(),
                )
                .await
                .expect("a PCZT carrying its keys needs nothing from the keystore");
                assert!(from_keys.sapling_proven);
                assert_eq!(
                    encoded_spends_with_keys(&from_keys.pczt),
                    vec![true; RPC_TEST_SCOPES.len()],
                );
            });
        }

        /// Creating any Sapling proof needs the key of every spend, so a PCZT
        /// whose spends are proved and whose outputs are not still gets its
        /// keys from the seed, and reports a locked wallet when it cannot.
        #[test]
        fn prove_sets_keys_on_proved_spends_when_an_output_proof_is_missing() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::{run_async, simulate_relock},
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, seed_fp, extsk) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());
                let unproved =
                    with_signing_hints(pczt_spending(&extsk, &RPC_TEST_SCOPES), &seed_fp);

                let proved = pczt_prove::call_with_keystore(
                    &params,
                    &keystore,
                    &encode_pczt_base64(unproved).unwrap(),
                )
                .await
                .unwrap();
                let without_output_proofs = encode_pczt_base64(
                    Redactor::new(decode_pczt_base64(&proved.pczt).unwrap())
                        .unwrap()
                        .redact_sapling_with(|mut sapling| {
                            sapling.redact_outputs(|mut output| output.clear_zkproof());
                        })
                        .finish(),
                )
                .unwrap();
                assert!(
                    lacks_sapling_proof_generation_keys(
                        &decode_pczt_base64(&without_output_proofs).unwrap()
                    )
                    .unwrap()
                );

                let reproved =
                    pczt_prove::call_with_keystore(&params, &keystore, &without_output_proofs)
                        .await
                        .expect("the wallet holds the seed of the proved spends");
                assert!(reproved.sapling_proven);
                assert_eq!(
                    encoded_spends_with_keys(&reproved.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );
                let signed =
                    pczt_sign::call(&params, keystore.clone(), &reproved.pczt, None, Some(true))
                        .await
                        .expect("`pczt_sign` signs every spend");
                extracts(&signed.pczt);

                simulate_relock(&keystore).await;

                let error =
                    pczt_prove::call_with_keystore(&params, &keystore, &without_output_proofs)
                        .await
                        .expect_err("`pczt_prove` needs the locked seed");
                assert_eq!(error.code(), LegacyCode::WalletUnlockNeeded as i32);
                assert_eq!(error.message(), fl!("err-wallet-locked"));
            });
        }

        /// `pczt_inspect` describes a PCZT whose Sapling bundle cannot be
        /// parsed, here because its anchor was redacted, and leaves out the
        /// number of spends carrying a proof generation key.
        #[test]
        fn inspect_describes_a_pczt_whose_sapling_bundle_cannot_be_parsed() {
            use crate::components::json_rpc::methods::pczt_inspect;

            let extsk = ExtendedSpendingKey::master(&[0; 32]).unwrap();
            let pczt = Redactor::new(pczt_spending(&extsk, &RPC_TEST_SCOPES))
                .unwrap()
                .redact_sapling_with(|mut sapling| sapling.clear_anchor())
                .finish();
            assert!(sapling_proof_generation_key_presence(&pczt).is_err());

            let inspected = pczt_inspect::call(
                &Network::RegTest(network()),
                &encode_pczt_base64(pczt).unwrap(),
            )
            .expect("an unparseable Sapling bundle is still described");
            assert_eq!(inspected.sapling.spends, RPC_TEST_SCOPES.len());
            assert_eq!(inspected.sapling.spends_with_proof_generation_key, None);
            assert!(!inspected.sapling.proofs_complete);
            let json = serde_json::to_value(&inspected).unwrap();
            assert!(
                json["sapling"]
                    .get("spends_with_proof_generation_key")
                    .is_none()
            );
        }

        /// A seed this wallet does not hold is not mistaken for a locked wallet,
        /// whether or not the wallet is locked: `pczt_prove` leaves the spends
        /// to the prover, which reports the missing key, and `pczt_sign` signs
        /// nothing.
        #[test]
        fn prove_reports_a_missing_key_for_spends_of_another_seed() {
            use crate::components::{
                json_rpc::methods::{pczt_prove, pczt_sign},
                keystore::testing::{phrase, run_async, simulate_relock},
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, _, _) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());

                let foreign_seed = phrase(FOREIGN_ENTROPY).to_seed("");
                let foreign_fp = SeedFingerprint::from_seed(&foreign_seed).unwrap();
                let foreign_usk =
                    UnifiedSpendingKey::from_seed(&params, &foreign_seed, AccountId::ZERO).unwrap();
                let pczt = with_signing_hints(
                    pczt_spending(foreign_usk.sapling().unwrap(), &RPC_TEST_SCOPES),
                    &foreign_fp,
                );

                let pczt = encode_pczt_base64(pczt).unwrap();

                // Unlocking would not help, so a locked wallet answers the same.
                for relock in [false, true] {
                    if relock {
                        simulate_relock(&keystore).await;
                    }
                    let error = pczt_prove::call_with_keystore(&params, &keystore, &pczt)
                        .await
                        .expect_err("the prover has no key for these spends");
                    assert_ne!(error.code(), LegacyCode::WalletUnlockNeeded as i32);

                    let signed = pczt_sign::call(&params, keystore.clone(), &pczt, None, None)
                        .await
                        .unwrap();
                    assert_eq!(signed.sapling_signed, 0);
                }
            });
        }

        /// A PCZT whose hints name a seed this wallet does not hold is neither
        /// signed nor given any key.
        #[test]
        fn sign_leaves_spends_of_another_seed_unsigned_and_without_keys() {
            use crate::components::{
                json_rpc::methods::pczt_sign,
                keystore::testing::{phrase, run_async},
            };

            let datadir = tempfile::tempdir().unwrap();
            run_async(|| async {
                let (keystore, _, _) = keystore_with_seed(&datadir).await;
                let params = Network::RegTest(network());

                let foreign_seed = phrase(FOREIGN_ENTROPY).to_seed("");
                let foreign_fp = SeedFingerprint::from_seed(&foreign_seed).unwrap();
                let foreign_usk =
                    UnifiedSpendingKey::from_seed(&params, &foreign_seed, AccountId::ZERO).unwrap();
                let pczt = with_signing_hints(
                    pczt_spending(foreign_usk.sapling().unwrap(), &RPC_TEST_SCOPES),
                    &foreign_fp,
                );

                let signed = pczt_sign::call(
                    &params,
                    keystore,
                    &encode_pczt_base64(pczt).unwrap(),
                    None,
                    None,
                )
                .await
                .unwrap();
                assert_eq!(signed.sapling_signed, 0);
                assert_eq!(
                    signed.unsigned_sapling,
                    (0..RPC_TEST_SCOPES.len()).collect::<Vec<_>>()
                );
                assert_eq!(
                    encoded_spends_with_keys(&signed.pczt),
                    vec![false; RPC_TEST_SCOPES.len()],
                );
            });
        }
    }

    #[test]
    fn key_scope_round_trips() {
        for scope in [
            TransparentKeyScope::EXTERNAL,
            TransparentKeyScope::INTERNAL,
            TransparentKeyScope::EPHEMERAL,
            // A custom scope must survive the codec, not be collapsed onto a
            // standard one.
            TransparentKeyScope::custom(0x7000_0007).expect("in range"),
        ] {
            assert_eq!(decode_key_scope(encode_key_scope(scope)), Some(scope));
        }

        // Values with the hardened bit set are not scopes.
        assert_eq!(decode_key_scope(1 << 31), None);
    }

    #[test]
    fn rejects_oversized_input() {
        crate::i18n::load_languages(&[]);

        let oversized = "A".repeat(MAX_PCZT_BASE64_LEN + 1);
        let err = decode_pczt_base64(&oversized).unwrap_err();
        assert!(err.message().contains("maximum size limit"));
    }

    #[test]
    fn rejects_invalid_base64() {
        crate::i18n::load_languages(&[]);

        let err = decode_pczt_base64("not valid base64 !!!").unwrap_err();
        assert!(err.message().contains("base64"));
    }

    #[test]
    fn rejects_valid_base64_that_is_not_a_pczt() {
        // These messages are localized, so the loader must be populated before
        // asserting on them; `fl!` is inert until a language is loaded. It also
        // disables the Unicode directionality isolation marks that would
        // otherwise surround the interpolated cause.
        crate::i18n::load_languages(&[]);

        // Valid base64, but not the PCZT magic/format.
        let err = decode_pczt_base64("AAAAAAAA").unwrap_err();
        let message = err.message();

        // The parse failure must name its cause, not just report that the PCZT
        // was invalid; this is the regression guard for surfacing the error
        // rather than discarding it.
        let prefix = "Invalid PCZT: ";
        let cause = message.strip_prefix(prefix).unwrap_or_else(|| {
            panic!("expected message to start with {prefix:?}, got {message:?}")
        });
        assert!(!cause.is_empty(), "expected a cause after {prefix:?}");
    }
}
