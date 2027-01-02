//! The dust rule for transparent outputs.

use zcash_protocol::value::Zatoshis;

/// Smallest value a P2PKH or P2SH output can carry and still be relayed.
///
/// Both zcashd and zebra reject a transaction with a smaller non-`OP_RETURN` transparent
/// output as non-standard, so it would never reach the mempool. The node applies this
/// rule only at broadcast, after the wallet has signed and recorded the transaction, so
/// we check it up front. Value and formula follow `CTxOut::GetDustThreshold`:
/// `3 * (rate * (output_size + 148) / 1000)` with a rate of 100 zat/kB.
pub(crate) const TRANSPARENT_DUST_THRESHOLD: Zatoshis = {
    let p2pkh = transparent_dust_threshold(P2PKH_OUTPUT_SIZE);
    let p2sh = transparent_dust_threshold(P2SH_OUTPUT_SIZE);
    Zatoshis::const_from_u64(if p2pkh > p2sh { p2pkh } else { p2sh })
};

/// Smallest value a post-quantum output can carry and still be relayed.
///
/// Zebra applies the same formula to the size of this output, in `PqOutput::is_dust`.
pub(crate) const PQ_DUST_THRESHOLD: Zatoshis =
    Zatoshis::const_from_u64(transparent_dust_threshold(PQ_OUTPUT_SIZE));

/// Relay fee rate used by the dust rule, in zatoshis per 1000 bytes (`DEFAULT_MIN_RELAY_TX_FEE / 10`
/// in zcashd, `ONE_THIRD_DUST_THRESHOLD_RATE` in zebra).
const DUST_THRESHOLD_RATE: u64 = 100;

/// Serialized size of a P2PKH output: 8-byte value, 1-byte script length, 25-byte script.
pub(super) const P2PKH_OUTPUT_SIZE: u64 = 8 + 1 + 25;

/// Serialized size of a P2SH output: 8-byte value, 1-byte script length, 23-byte script.
pub(super) const P2SH_OUTPUT_SIZE: u64 = 8 + 1 + 23;

/// Serialized size of a post-quantum output: 8-byte value, 1-byte format, 1-byte scheme,
/// 32-byte commitment.
pub(super) const PQ_OUTPUT_SIZE: u64 = 8 + 1 + 1 + 32;

/// Dust threshold in zatoshis for a transparent output of the given serialized size.
///
/// Spending an output costs about 148 bytes of input, so the node treats an output
/// as dust when that input would cost more than a third of the output's value at the
/// relay fee rate.
const fn transparent_dust_threshold(output_size: u64) -> u64 {
    3 * (DUST_THRESHOLD_RATE * (output_size + 148) / 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dust_threshold_matches_the_node_rule() {
        // zcashd `CTxOut::GetDustThreshold` / zebra `transparent::Output::is_dust` at a
        // rate of 100 zat/kB: 54 zatoshis for both standard output kinds.
        assert_eq!(transparent_dust_threshold(P2PKH_OUTPUT_SIZE), 54);
        assert_eq!(transparent_dust_threshold(P2SH_OUTPUT_SIZE), 54);
        assert_eq!(u64::from(TRANSPARENT_DUST_THRESHOLD), 54);
        // zebra `transparent::PqOutput::is_dust`.
        assert_eq!(u64::from(PQ_DUST_THRESHOLD), 57);
    }
}
