//! Proof of the dust rule.

#[path = "../../../zallet-core/src/components/json_rpc/payments/dust.rs"]
mod code;

/// Model: `transparent::Output::is_dust` in Zebra, for an output of `size` bytes.
fn node_calls_it_dust(value: u64, size: u64) -> bool {
    /// `ONE_THIRD_DUST_THRESHOLD_RATE` in Zebra, in zatoshis for 1000 bytes.
    const RATE: u64 = 100;
    /// The bytes that Zebra adds for the input that spends the output.
    const SPEND_SIZE: u64 = 148;
    value < 3 * (RATE * (size + SPEND_SIZE) / 1000)
}

/// DU-1: Zallet refuses a value exactly when the node calls a standard output with it dust.
#[kani::proof]
fn the_threshold_is_the_node_rule() {
    /// The bytes of a P2PKH output and of a P2SH output.
    const SIZES: [u64; 2] = [34, 32];
    let value: u64 = kani::any();
    let refused = value < code::TRANSPARENT_DUST_THRESHOLD.into_u64();
    kani::cover!(refused);
    kani::cover!(!refused);
    assert!([code::P2PKH_OUTPUT_SIZE, code::P2SH_OUTPUT_SIZE] == SIZES);
    for size in SIZES {
        assert!(refused == node_calls_it_dust(value, size));
    }
}
