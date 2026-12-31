//! The limit on the shielded actions of one bundle.

/// Returns the count that exceeds `limit`, and the side of the bundle that it belongs to.
///
/// A bundle has as many actions as the larger of its spends and its outputs. The side is
/// `"inputs"`, `"outputs"`, or `"actions"` when both sides exceed the limit.
pub(crate) fn exceeded(
    spends: usize,
    outputs: usize,
    limit: usize,
) -> Option<(usize, &'static str)> {
    let actions = spends.max(outputs);

    if actions <= limit {
        None
    } else if outputs <= limit {
        Some((spends, "inputs"))
    } else if spends <= limit {
        Some((outputs, "outputs"))
    } else {
        Some((actions, "actions"))
    }
}
