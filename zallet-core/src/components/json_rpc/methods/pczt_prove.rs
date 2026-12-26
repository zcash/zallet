//! PCZT prove method — create the zero-knowledge proofs for a PCZT.
//!
//! Proving is a prerequisite for extracting a transaction from any PCZT that
//! has shielded components: `pczt_extract` verifies proofs and will reject a
//! PCZT whose Sapling, Orchard, or Ironwood proofs are missing.
//!
//! The first call for each circuit version pays a one-time key-generation and
//! parameter-parsing cost of tens of seconds, which can exceed the RPC
//! timeout; the work continues and completes in the background, and a retry
//! reuses the cached keys. Concurrent proving is bounded, so retries queue
//! rather than stack. When the RPC server starts, the keys for the current
//! consensus branch are warmed in the background (see
//! [`super::pczt_common::spawn_proving_cache_warmer`]), so in steady state
//! this cost is paid before the first call arrives.

use documented::Documented;
use jsonrpsee::core::RpcResult;
use jsonrpsee::types::ErrorObjectOwned;
use pczt::Pczt;
use pczt::roles::prover::{OrchardError, Prover};
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use schemars::JsonSchema;
use serde::Serialize;

use super::pczt_common::{
    PROVING_SLOTS, circuit_version_for_branch, decode_pczt_base64, encode_pczt_base64,
    orchard_proving_key, sapling_prover,
};
#[cfg(zallet_build = "wallet")]
use super::pczt_common::{
    add_sapling_proof_generation_keys, clear_sapling_proof_generation_keys,
    lacks_sapling_proof_generation_keys, read_signing_hints, spending_key_for_hints,
};
use super::pczt_error::PcztError;
use crate::{components::json_rpc::server::LegacyCode, fl};
#[cfg(zallet_build = "wallet")]
use crate::{components::keystore::KeyStore, network::Network};

pub(crate) type Response = RpcResult<ResultType>;

/// Result of proving a PCZT.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct ProveResult {
    /// The base64-encoded PCZT with proofs added.
    pub pczt: String,
    /// Whether Sapling proofs were created.
    pub sapling_proven: bool,
    /// Whether the Orchard proof was created.
    pub orchard_proven: bool,
    /// Whether the Ironwood proof was created.
    pub ironwood_proven: bool,
}

pub(crate) type ResultType = ProveResult;

pub(super) const PARAM_PCZT_DESC: &str = "The base64-encoded PCZT to add proofs to.";

/// Creates the Sapling, Orchard, and/or Ironwood proofs required by a PCZT.
#[cfg(not(zallet_build = "wallet"))]
pub(crate) async fn call(pczt_base64: &str) -> Response {
    prove(decode_pczt_base64(pczt_base64)?).await?.into_result()
}

/// Creates the proofs required by a PCZT, first recording the Sapling proof
/// generation keys this wallet holds.
///
/// Sapling spend proofs need a per-spend proof generation key, which a PCZT
/// built from a proposal does not carry. When the PCZT's signing hints name a
/// seed in this wallet's keystore, the keys for that account's notes are set
/// before proving. The seed is read only if a Sapling spend lacks its key, so
/// proving a PCZT that needs nothing from the keystore works on a locked
/// wallet. Spends this wallet has no key for are left as they are, and the
/// prover reports them.
///
/// The keys set here are removed again before the PCZT is returned: only the
/// Prover needs them, and they reveal the account's incoming viewing key to
/// whoever the PCZT is passed to next.
#[cfg(zallet_build = "wallet")]
pub(crate) async fn call_with_keystore(
    params: &Network,
    keystore: &KeyStore,
    pczt_base64: &str,
) -> Response {
    let pczt = decode_pczt_base64(pczt_base64)?;

    let hints = if lacks_sapling_proof_generation_keys(&pczt)? {
        read_signing_hints(&pczt)?
    } else {
        None
    };
    let usk = match &hints {
        None => None,
        Some(hints) => spending_key_for_hints(params, keystore, hints).await?,
    };
    let (pczt, added) = match usk.as_ref().and_then(|usk| usk.sapling()) {
        None => (pczt, vec![]),
        Some(extsk) => add_sapling_proof_generation_keys(pczt, extsk)?,
    };

    let mut proved = prove(pczt).await?;
    proved.pczt = clear_sapling_proof_generation_keys(proved.pczt, &added)?;
    proved.into_result()
}

/// A proved PCZT, before it is encoded for the caller.
struct Proved {
    pczt: Pczt,
    sapling_proven: bool,
    orchard_proven: bool,
    ironwood_proven: bool,
}

impl Proved {
    fn into_result(self) -> Response {
        Ok(ProveResult {
            pczt: encode_pczt_base64(self.pczt)?,
            sapling_proven: self.sapling_proven,
            orchard_proven: self.orchard_proven,
            ironwood_proven: self.ironwood_proven,
        })
    }
}

async fn prove(pczt: Pczt) -> RpcResult<Proved> {
    // The circuit version is fixed by the PCZT's consensus branch, and is the
    // same for the Orchard and Ironwood bundles of a given PCZT.
    let circuit_version = circuit_version_for_branch(*pczt.global().consensus_branch_id());

    let prover = Prover::new(pczt).map_err(PcztError::from)?;
    let need_sapling = prover.requires_sapling_proofs();
    let need_orchard = prover.requires_orchard_proof();
    let need_ironwood = prover.requires_ironwood_proof();

    let circuit_version = match (need_orchard || need_ironwood, circuit_version) {
        (true, None) => {
            // The same condition `create_orchard_proof` reports; surfaced here
            // because the proving key must be selected before calling it.
            return Err(PcztError::OrchardProve(OrchardError::UnsupportedConsensusBranchId).into());
        }
        (_, version) => version,
    };

    // Proving is CPU-bound (and generating the proving keys is expensive), so
    // run it off the async runtime, and at bounded concurrency.
    let _permit = PROVING_SLOTS
        .acquire()
        .await
        .expect("the proving semaphore is never closed");

    let (pczt, sapling_proven, orchard_proven, ironwood_proven): (Pczt, bool, bool, bool) =
        crate::spawn_blocking!("pczt_prove", move || -> Result<_, ErrorObjectOwned> {
            let mut prover = prover;

            if need_sapling {
                let local = sapling_prover();
                prover = prover
                    .create_sapling_proofs(UnwrapErr(SysRng), local, local)
                    .map_err(PcztError::SaplingProve)?;
            }

            if let Some(version) = circuit_version {
                let pk = orchard_proving_key(version);

                if need_orchard {
                    prover = prover
                        .create_orchard_proof(UnwrapErr(SysRng), pk)
                        .map_err(PcztError::OrchardProve)?;
                }

                if need_ironwood {
                    // The prover's `IronwoodError` is not publicly nameable at
                    // this `pczt` rev, so it is formatted here rather than
                    // carried in `PcztError`.
                    prover = prover
                        .create_ironwood_proof(UnwrapErr(SysRng), pk)
                        .map_err(|e| {
                            LegacyCode::Verify.with_message(fl!(
                                "err-pczt-prove-ironwood",
                                error = format!("{e:?}")
                            ))
                        })?;
                }
            }

            Ok((prover.finish(), need_sapling, need_orchard, need_ironwood))
        })
        .await
        .map_err(|source| PcztError::TaskFailed {
            task: "pczt_prove",
            source,
        })??;

    Ok(Proved {
        pczt,
        sapling_proven,
        orchard_proven,
        ironwood_proven,
    })
}
