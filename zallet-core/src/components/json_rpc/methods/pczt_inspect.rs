//! PCZT inspect method — decode a PCZT and describe what it commits to.
//!
//! This is the review step of the PCZT flow: before handing a PCZT to
//! `pczt_sign`, a caller (particularly one whose PCZT has passed through
//! other parties) can see the transaction's recipients, amounts, and recorded
//! privacy requirement, and check them against what they originally created.
//!
//! Everything reported here is read from the PCZT as the creator recorded it;
//! none of it is cryptographically verified until `pczt_extract`. A malicious
//! counterparty can misstate values or strip fields, so treat this as a
//! description of what the PCZT *claims*, sufficient for spotting alterations
//! relative to a PCZT you created yourself.

use documented::Documented;
use jsonrpsee::core::RpcResult;
use pczt::roles::prover::Prover;
use pczt::roles::signer::extract_orchard_spend_auth_signatures;
use schemars::JsonSchema;
use serde::Serialize;
use transparent::{address::TransparentAddress, bundle::pq};
use zcash_address::unified::{PqP2shReceiver, PqScheme};
use zcash_keys::address::{Address, TransparentReceiver};
use zcash_protocol::TxId;
use zcash_script::script;

use super::pczt_common::{
    PROP_BACKEND_PROPOSAL_INFO, PROP_PRIVACY_POLICY, RecordedHints, decode_pczt_base64,
    read_signing_hints,
};
use super::pczt_error::PcztError;
use crate::network::Network;

pub(crate) type Response = RpcResult<ResultType>;

/// A transparent input of the PCZT.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct TransparentInputInfo {
    /// The ID of the transaction whose output is being spent.
    pub prevout_txid: String,
    /// The index of the output being spent.
    pub prevout_index: u32,
    /// The value of the output being spent, in zatoshis, as claimed by the
    /// PCZT's creator.
    pub value_zat: u64,
    /// The address the spent output was received at, when its script is a
    /// standard one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// A transparent output of the PCZT.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct TransparentOutputInfo {
    /// The value of the output, in zatoshis.
    pub value_zat: u64,
    /// The recipient address, when the output script is a standard one. For a
    /// post-quantum output of format 0, the unified address that holds only the
    /// receiver of the output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The user-facing address this output pays, as recorded by the creator
    /// (e.g. the unified address whose transparent receiver `address` is).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_address: Option<String>,
}

/// The transparent half of the PCZT.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct TransparentInfo {
    /// The transparent inputs.
    pub inputs: Vec<TransparentInputInfo>,
    /// The transparent outputs: the P2PKH and P2SH outputs, then the post-quantum
    /// outputs.
    pub outputs: Vec<TransparentOutputInfo>,
}

/// A shielded output of the PCZT, as recorded by its creator.
///
/// These fields are optional in the PCZT format and may have been redacted;
/// an on-chain observer cannot recover them, and neither can this method.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct ShieldedOutputInfo {
    /// The value of the output, in zatoshis, if recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_zat: Option<u64>,
    /// The user-facing address this output pays, if recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_address: Option<String>,
}

/// The Sapling bundle of the PCZT.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct SaplingInfo {
    /// The number of Sapling spends.
    pub spends: usize,
    /// The Sapling outputs.
    pub outputs: Vec<ShieldedOutputInfo>,
    /// The net value of Sapling spends minus outputs, in zatoshis.
    pub value_balance_zat: i128,
    /// Whether every required Sapling proof is present.
    pub proofs_complete: bool,
}

/// An Orchard-family (Orchard or Ironwood) bundle of the PCZT.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct OrchardInfo {
    /// The number of actions.
    pub actions: usize,
    /// The number of actions that carry a spend-auth signature (including the
    /// padding dummies signed at creation).
    pub signed_actions: usize,
    /// The outputs of the actions.
    pub outputs: Vec<ShieldedOutputInfo>,
    /// The net value of spends minus outputs, in zatoshis.
    pub value_balance_zat: i128,
    /// Whether the bundle proof is present (or no proof is required).
    pub proof_complete: bool,
}

/// The account signing hints recorded in the PCZT by `pczt_create`.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct SigningHintsInfo {
    /// The fingerprint of the wallet seed whose keys should sign.
    pub seed_fingerprint: String,
    /// The ZIP 32 account index within that seed.
    pub account_index: u32,
}

/// Description of a PCZT.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct InspectResult {
    /// The transaction version.
    pub tx_version: u32,
    /// The consensus branch the transaction commits to, as hex.
    pub consensus_branch_id: String,
    /// The block height after which the transaction can no longer be mined.
    pub expiry_height: u32,
    /// The minimum privacy policy the transaction requires, as recorded by
    /// `pczt_create`. Absent for a PCZT created elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy_policy: Option<String>,
    /// The account signing hints recorded by `pczt_create`, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signing_hints: Option<SigningHintsInfo>,
    /// Whether this wallet's backend created the PCZT (and can therefore
    /// record the extracted transaction; see `pczt_extract`).
    pub wallet_created: bool,
    /// The transaction fee implied by the recorded values, in zatoshis:
    /// transparent inputs minus transparent outputs, plus each shielded
    /// bundle's net value balance. Relies on the creator-claimed transparent
    /// input values, which are not verified here.
    pub fee_zat: i128,
    /// The transparent inputs and outputs.
    pub transparent: TransparentInfo,
    /// The Sapling bundle.
    pub sapling: SaplingInfo,
    /// The Orchard bundle.
    pub orchard: OrchardInfo,
    /// The Ironwood bundle.
    pub ironwood: OrchardInfo,
}

pub(crate) type ResultType = InspectResult;

pub(super) const PARAM_PCZT_DESC: &str = "The base64-encoded PCZT to inspect.";

/// The address paying `script_pubkey`, when it is a standard script.
fn address_for_script(params: &Network, script_pubkey: &[u8]) -> Option<String> {
    script::FromChain::parse(&script::Code(script_pubkey.to_vec()))
        .ok()
        .as_ref()
        .and_then(TransparentAddress::from_script_from_chain)
        .map(|addr| Address::Transparent(addr).encode(params))
}

/// The address paying a post-quantum output of `format` to `receiver`, when `format` is
/// format 0: the unified address that holds only `receiver`.
fn address_for_pq_output(
    params: &Network,
    format: pq::Format,
    receiver: PqP2shReceiver,
) -> Option<String> {
    (format == pq::Format::V0)
        .then(|| Address::from(TransparentReceiver::PqP2sh(receiver)).encode(params))
}

/// Converts a magnitude-and-is-negative pair into a signed zatoshi amount.
fn value_balance(&(magnitude, is_negative): &(u64, bool)) -> i128 {
    let magnitude = i128::from(magnitude);
    if is_negative { -magnitude } else { magnitude }
}

/// Summarizes an Orchard-family bundle.
///
/// The Orchard and Ironwood bundles of a PCZT are the same type — Ironwood
/// notes are Orchard-shaped — so one summary serves both. Only the
/// signature count and the proof status are read from outside the bundle,
/// since both come from whole-PCZT queries.
fn orchard_info(
    bundle: &pczt::orchard::Bundle,
    signed_actions: usize,
    proof_complete: bool,
) -> OrchardInfo {
    OrchardInfo {
        actions: bundle.actions().len(),
        signed_actions,
        outputs: bundle
            .actions()
            .iter()
            .map(|action| ShieldedOutputInfo {
                value_zat: *action.output().value(),
                user_address: action.output().user_address().clone(),
            })
            .collect(),
        value_balance_zat: value_balance(bundle.value_sum()),
        proof_complete,
    }
}

/// Decodes a PCZT and describes what it commits to.
pub(crate) fn call(params: &Network, pczt_base64: &str) -> Response {
    let pczt = decode_pczt_base64(pczt_base64)?;

    let proprietary = pczt.global().proprietary();

    let privacy_policy = proprietary
        .get(PROP_PRIVACY_POLICY)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(String::from);

    // Malformed hints are reported as absent rather than rejected: inspection
    // should describe as much of a questionable PCZT as it can, and the strict
    // validation belongs to `pczt_sign`.
    let signing_hints = read_signing_hints(&pczt)
        .ok()
        .and_then(RecordedHints::complete)
        .map(|hints| SigningHintsInfo {
            seed_fingerprint: hints.seed_fp.to_string(),
            account_index: hints.account_idx.into(),
        });

    let wallet_created = proprietary.contains_key(PROP_BACKEND_PROPOSAL_INFO);

    let transparent = TransparentInfo {
        inputs: pczt
            .transparent()
            .inputs()
            .iter()
            .map(|input| TransparentInputInfo {
                prevout_txid: TxId::from_bytes(*input.prevout_txid()).to_string(),
                prevout_index: *input.prevout_index(),
                value_zat: *input.value(),
                address: address_for_script(params, input.script_pubkey()),
            })
            .collect(),
        outputs: pczt
            .transparent()
            .outputs()
            .iter()
            .map(|output| TransparentOutputInfo {
                value_zat: *output.value(),
                address: address_for_script(params, output.script_pubkey()),
                user_address: output.user_address().clone(),
            })
            .chain(
                pczt.transparent()
                    .pq_outputs()
                    .iter()
                    .map(|output| TransparentOutputInfo {
                        value_zat: *output.value(),
                        address: address_for_pq_output(
                            params,
                            pq::Format::from_byte(*output.format()),
                            PqP2shReceiver::from_parts(
                                PqScheme::from_u8(*output.scheme()),
                                *output.commitment(),
                            ),
                        ),
                        user_address: output.user_address().clone(),
                    }),
            )
            .collect(),
    };

    // Which actions already carry spend-auth signatures, per pool.
    let (orchard_signed, ironwood_signed) = {
        let mut orchard = 0;
        let mut ironwood = 0;
        for sig in extract_orchard_spend_auth_signatures(&pczt) {
            match sig.value_pool() {
                orchard::ValuePool::Orchard => orchard += 1,
                orchard::ValuePool::Ironwood => ironwood += 1,
            }
        }
        (orchard, ironwood)
    };

    let sapling_outputs = pczt
        .sapling()
        .outputs()
        .iter()
        .map(|out| ShieldedOutputInfo {
            value_zat: *out.value(),
            user_address: out.user_address().clone(),
        })
        .collect();

    let sapling_value_balance = *pczt.sapling().value_sum();

    let transparent_in: i128 = transparent
        .inputs
        .iter()
        .map(|input| i128::from(input.value_zat))
        .sum();
    let transparent_out: i128 = transparent
        .outputs
        .iter()
        .map(|output| i128::from(output.value_zat))
        .sum();

    // The Prover reports which proofs are still missing.
    let prover = Prover::new(pczt.clone()).map_err(PcztError::from)?;

    let orchard = orchard_info(
        pczt.orchard(),
        orchard_signed,
        !prover.requires_orchard_proof(),
    );
    let ironwood = orchard_info(
        pczt.ironwood(),
        ironwood_signed,
        !prover.requires_ironwood_proof(),
    );

    // fee = net transparent inflow + each shielded bundle's net outflow. As
    // with everything here, this is as claimed: the transparent input values
    // are the creator's assertions about the chain.
    let fee_zat = transparent_in - transparent_out
        + sapling_value_balance
        + orchard.value_balance_zat
        + ironwood.value_balance_zat;

    Ok(InspectResult {
        tx_version: *pczt.global().tx_version(),
        consensus_branch_id: format!("{:08x}", pczt.global().consensus_branch_id()),
        expiry_height: *pczt.global().expiry_height(),
        privacy_policy,
        signing_hints,
        wallet_created,
        fee_zat,
        transparent,
        sapling: SaplingInfo {
            spends: pczt.sapling().spends().len(),
            outputs: sapling_outputs,
            value_balance_zat: sapling_value_balance,
            proofs_complete: !prover.requires_sapling_proofs(),
        },
        orchard,
        ironwood,
    })
}

#[cfg(test)]
mod tests {
    use pczt::roles::creator::Creator;
    use rand::{rand_core::UnwrapErr, rngs::SysRng};
    use transparent::{
        address::TransparentAddress,
        bundle::{OutPoint, TxOut, pq},
    };
    use zcash_address::unified::{PqP2shReceiver, PqScheme};
    use zcash_keys::{
        address::{Address, UnifiedAddress},
        keys::transparent::pq::receiver_output,
    };
    use zcash_primitives::transaction::{
        TxVersion,
        builder::{BuildConfig, Builder, BundlePadding},
        fees::zip317,
    };
    use zcash_protocol::{
        consensus::{BlockHeight, NetworkUpgrade},
        local_consensus::LocalNetwork,
        value::Zatoshis,
    };

    use super::{address_for_pq_output, call, value_balance};
    use crate::{components::json_rpc::methods::pczt_common::encode_pczt_base64, network::Network};

    /// The height at which NU7 activates on the test network.
    const NU7_HEIGHT: u32 = 1;

    /// The height at which NU8 activates on the test network. The test transaction has
    /// this target height, because a post-quantum output is valid only from NU8.
    const NU8_HEIGHT: u32 = 2;

    /// The value of the post-quantum output, in zatoshis.
    const PQ_PAYMENT: u64 = 70_000;

    /// The secret key of the P2PKH coin that funds the test transaction.
    const FUNDING_KEY: [u8; 32] = [0x01; 32];

    /// The ID of the transaction that holds the funding coin.
    const FUNDING_TXID: [u8; 32] = [0x11; 32];

    /// The commitment of the post-quantum P2SH receiver that the test transaction pays.
    const PQ_COMMITMENT: [u8; 32] = [0x5a; 32];

    /// A format byte of a post-quantum output that has no definition.
    const UNDEFINED_PQ_FORMAT: u8 = 0x01;

    /// The test network: NU7 activates at [`NU7_HEIGHT`] and NU8 at [`NU8_HEIGHT`].
    fn test_network() -> Network {
        Network::RegTest(
            LocalNetwork::new(&[
                (NetworkUpgrade::Nu7, BlockHeight::from_u32(NU7_HEIGHT)),
                (NetworkUpgrade::Nu8, BlockHeight::from_u32(NU8_HEIGHT)),
            ])
            .expect("the upgrades are in activation order"),
        )
    }

    /// The unified address that holds only `receiver`, in its encoding for `params`.
    fn pq_only_address(params: &Network, receiver: PqP2shReceiver) -> String {
        Address::Unified(Box::new(UnifiedAddress::from_pq_p2sh_receiver(
            None, receiver, None, None,
        )))
        .encode(params)
    }

    /// A post-quantum output has an address only if its format is format 0. A receiver
    /// has a definition for format 0 only.
    #[test]
    fn pq_output_address_is_reported_for_format_0_only() {
        let params = test_network();
        let receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, PQ_COMMITMENT);

        assert_eq!(
            (
                address_for_pq_output(&params, pq::Format::V0, receiver),
                address_for_pq_output(
                    &params,
                    pq::Format::from_byte(UNDEFINED_PQ_FORMAT),
                    receiver
                ),
            ),
            (Some(pq_only_address(&params, receiver)), None),
        );
    }

    /// `pczt_inspect` must report each transparent output of the PCZT and the fee of the
    /// transaction. The address of a post-quantum output must be the unified address
    /// that holds only the receiver of the output.
    ///
    /// The PCZT has one P2PKH input and one post-quantum output. It has no legacy
    /// transparent output and no shielded bundle. `Builder::build_for_pczt` returns the
    /// parts only if the coin value is equal to the payment plus the fee. Thus the fee
    /// is known.
    #[test]
    fn pq_output_is_reported_and_is_subtracted_from_the_fee() {
        let params = test_network();
        let fee_rule = zip317::FeeRule::standard();
        let funding_pubkey = secp256k1::SecretKey::from_secret_bytes(FUNDING_KEY)
            .expect("the bytes are a valid secret key")
            .public_key();
        let funding_address = TransparentAddress::from_pubkey(&funding_pubkey);
        let receiver = PqP2shReceiver::from_parts(PqScheme::BONSAI, PQ_COMMITMENT);
        let payment = Zatoshis::const_from_u64(PQ_PAYMENT);

        // The builder of a transaction with one coin of `coin_value` as input and one
        // output of `payment` to `receiver`.
        let builder_spending = |coin_value: Zatoshis| {
            let mut builder = Builder::new(
                params,
                BlockHeight::from_u32(NU8_HEIGHT),
                BuildConfig::Standard {
                    sapling_anchor: None,
                    orchard_anchor: None,
                    ironwood_anchor: None,
                    orchard_padding: BundlePadding::DEFAULT,
                    ironwood_padding: BundlePadding::DEFAULT,
                },
            );
            builder
                .propose_version::<zip317::FeeError>(TxVersion::V7)
                .expect("version 7 is valid from NU8");
            builder
                .add_transparent_p2pkh_input(
                    funding_pubkey,
                    OutPoint::new(FUNDING_TXID, 0),
                    TxOut::new(coin_value, funding_address.script().into()),
                )
                .expect("the coin pays the funding key");
            builder.add_transparent_pq_output(receiver_output(&receiver, payment));
            builder
        };

        // The fee is a function of the count and the size of the inputs and outputs only.
        let fee = builder_spending(payment)
            .get_fee(&fee_rule)
            .expect("the fee rule accepts the transaction");
        let coin_value = (payment + fee).expect("the sum is below the maximum");

        let parts = builder_spending(coin_value)
            .build_for_pczt(UnwrapErr(SysRng), &fee_rule)
            .expect("the transaction is balanced and valid at NU8")
            .pczt_parts;
        let pczt = Creator::build_from_parts(parts).expect("the parts make a valid PCZT");

        // The PCZT holds the payment in its post-quantum output list only.
        assert_eq!(
            (
                pczt.transparent().outputs().len(),
                pczt.transparent()
                    .pq_outputs()
                    .iter()
                    .map(|output| *output.value())
                    .collect::<Vec<_>>(),
            ),
            (0, vec![PQ_PAYMENT]),
        );

        let encoded = encode_pczt_base64(pczt).expect("the PCZT has a serialization");
        let result = call(&params, &encoded).expect("the PCZT is valid input");

        let reported_output_values = result
            .transparent
            .outputs
            .iter()
            .map(|output| output.value_zat)
            .collect::<Vec<_>>();
        assert_eq!(
            (reported_output_values, result.fee_zat),
            (vec![PQ_PAYMENT], i128::from(u64::from(fee))),
        );

        let reported_addresses = result
            .transparent
            .outputs
            .into_iter()
            .map(|output| output.address)
            .collect::<Vec<_>>();
        assert_eq!(
            reported_addresses,
            vec![Some(pq_only_address(&params, receiver))]
        );
    }

    #[test]
    fn value_balance_sign_convention() {
        assert_eq!(value_balance(&(0, false)), 0);
        assert_eq!(value_balance(&(0, true)), 0);
        assert_eq!(value_balance(&(5000, false)), 5000);
        assert_eq!(value_balance(&(5000, true)), -5000);
        // The magnitude of the most negative sum representable in the wire
        // format survives the conversion.
        assert_eq!(value_balance(&(u64::MAX, true)), -i128::from(u64::MAX));
    }
}
