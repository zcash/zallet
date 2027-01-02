//! The height at which the sync engine stops before a consensus change.

use std::ops::{ControlFlow, Range};

use zcash_protocol::consensus::BlockHeight;

/// Clamps a scan `range` so it stops before a known consensus-divergence height: scanning at
/// or beyond that height would interpret the chain under rules this build does not follow.
///
/// The result distinguishes the three ways a range relates to the boundary:
///
/// * `Break(height)` — the whole range lies at or beyond the boundary; scan nothing and stop
///   at `height`.
/// * `Continue(Some(height))` — the range straddles the boundary; scan `range.start..height`,
///   then stop at `height`.
/// * `Continue(None)` — the range lies entirely below the boundary (or there is no boundary);
///   scan it in full and carry on.
///
/// A range whose exclusive end is exactly the boundary is *not* trimmed: its last block is
/// `boundary - 1`, which is still below the divergence height.
pub(super) fn clamp_to_boundary(
    range: &Range<BlockHeight>,
    shutdown_height: Option<BlockHeight>,
) -> ControlFlow<BlockHeight, Option<BlockHeight>> {
    let end = shutdown_height.map_or(range.end, |h| h.min(range.end));
    if end <= range.start {
        ControlFlow::Break(end)
    } else if end < range.end {
        ControlFlow::Continue(Some(end))
    } else {
        ControlFlow::Continue(None)
    }
}
