//! Proof of the shielded action limit.

#[path = "../../../zallet-core/src/components/json_rpc/payments/action_limit.rs"]
mod code;

/// AL-1: the limit is exceeded exactly when one side of the bundle exceeds it.
///
/// The reported count is the larger side, and the reported kind names each side in excess.
#[kani::proof]
#[kani::unwind(10)]
fn the_limit_applies_to_each_side() {
    let (spends, outputs, limit): (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
    let result = code::exceeded(spends, outputs, limit);
    kani::cover!(result.is_none());
    match (spends > limit, outputs > limit) {
        (false, false) => assert!(result.is_none()),
        (true, false) => assert!(result == Some((spends, "inputs"))),
        (false, true) => assert!(result == Some((outputs, "outputs"))),
        (true, true) => assert!(result == Some((spends.max(outputs), "actions"))),
    }
}
