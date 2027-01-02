//! Compares the dust rule of Zallet with the dust rule of Zebra.
//!
//! The proof of rule DU-1 in `tools/proofs` uses a copy of the Zebra formula, because its
//! workspace has no Zebra crate. This test calls the functions of Zebra. It thus fails when a
//! new version of `zebra-chain` changes the rule.

use zebra_chain::{
    amount::{Amount, MAX_MONEY, NonNegative},
    parameters::NetworkKind,
    transparent::{Address, Output, PqFormat, PqLock, PqOutput, PqScheme},
};

#[path = "../../../zallet-core/src/components/json_rpc/payments/dust.rs"]
mod code;

/// The test examines each value from zero to this one, in zatoshis. It is more than 100 times
/// each threshold.
const LAST_VALUE: i64 = 10_000;

/// The hash or the commitment in each output. The dust rule reads only its length.
const HASH_BYTE: u8 = 7;

/// Checks that Zallet refuses a value exactly when Zebra calls an output with it dust.
fn assert_same_rule(
    kind: &str,
    threshold: zcash_protocol::value::Zatoshis,
    zebra_calls_it_dust: impl Fn(Amount<NonNegative>) -> bool,
) {
    for zatoshis in (0..=LAST_VALUE).chain([MAX_MONEY]) {
        let value = Amount::try_from(zatoshis).expect("the value is in the range of an amount");
        assert_eq!(
            u64::from(value) < threshold.into_u64(),
            zebra_calls_it_dust(value),
            "{kind} output of {zatoshis} zatoshis, with a threshold of {threshold:?} in Zallet",
        );
    }
}

#[test]
fn p2pkh_and_p2sh_outputs_have_the_zebra_threshold() {
    for (kind, address) in [
        (
            "P2PKH",
            Address::from_pub_key_hash(NetworkKind::Mainnet, [HASH_BYTE; 20]),
        ),
        (
            "P2SH",
            Address::from_script_hash(NetworkKind::Mainnet, [HASH_BYTE; 20]),
        ),
    ] {
        assert_same_rule(kind, code::TRANSPARENT_DUST_THRESHOLD, |value| {
            Output::new(value, address.script()).is_dust()
        });
    }
}

#[test]
fn post_quantum_outputs_have_the_zebra_threshold() {
    let lock = PqLock {
        format: PqFormat::ZERO,
        scheme: PqScheme::BONSAI,
        commitment: [HASH_BYTE; 32],
    };
    assert_same_rule("post-quantum", code::PQ_DUST_THRESHOLD, |value| {
        PqOutput::new(value, lock).is_dust()
    });
}
