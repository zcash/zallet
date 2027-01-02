//! Proof of the scan boundary rule.

use std::ops::ControlFlow;

use zcash_protocol::consensus::BlockHeight;

#[path = "../../../zallet-core/src/components/sync/boundary.rs"]
mod code;

/// SB-1: the scan covers exactly the blocks of the range that are below the boundary.
///
/// The scan stops exactly when the range has a block at or above the boundary.
#[kani::proof]
fn the_scan_stops_at_the_boundary() {
    let (start, end): (u32, u32) = (kani::any(), kani::any());
    let boundary: Option<u32> = kani::any();
    let block: u32 = kani::any();
    kani::assume(start < end);

    let range = BlockHeight::from_u32(start)..BlockHeight::from_u32(end);
    let result = code::clamp_to_boundary(&range, boundary.map(BlockHeight::from_u32));
    kani::cover!(matches!(result, ControlFlow::Break(_)));
    kani::cover!(matches!(result, ControlFlow::Continue(Some(_))));
    kani::cover!(matches!(result, ControlFlow::Continue(None)));

    let in_range = |end: u32| start <= block && block < end;
    let (scanned, stop) = match result {
        ControlFlow::Break(height) => (false, Some(height)),
        ControlFlow::Continue(Some(height)) => (in_range(height.into()), Some(height)),
        ControlFlow::Continue(None) => (in_range(end), None),
    };
    assert!(scanned == (in_range(end) && boundary.is_none_or(|b| block < b)));
    let passes_boundary = boundary.filter(|b| *b < end);
    assert!(stop.map(u32::from) == passes_boundary);
}
