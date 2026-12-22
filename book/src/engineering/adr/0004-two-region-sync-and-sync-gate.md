# ADR 0004. Two-region sync and the sync gate

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The sync engine](../architecture/sync-engine.md),
[The JSON-RPC interface](../architecture/json-rpc.md#the-sync-gate),
[Operations and diagnosis](../architecture/operations-and-diagnosis.md#sync-gate).

## Context

The [sync engine](../glossary.md#sync-engine) keeps the [wallet database](../glossary.md#wallet-database)'s
view of the chain close to the node's. Its module documentation lists the
events it handles: a new block, a [reorganization](../glossary.md#reorganization),
a [mempool](../glossary.md#mempool) transaction, a new viewing capability, and
a restart after time offline.

The wallet crates scan out of order. In the discussion of
[zcash/zallet#180 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/180)
a maintainer states the consequence for balances: "given out-of-order
scanning, we don't have any guarantee that notes we discover won't end up
having been spent in later commits until the wallet is fully scanned".
[zcashd](../glossary.md#zcashd) protected balance methods with two guards,
[initial block download](../glossary.md#initial-block-download) and
[safe mode](../glossary.md#safe-mode), which the issue names as the closest
analogues.

## Decision

1. **Two regions.** The module documentation states: "we split the chain into
   two 'regions of responsibility'". [Steady-state sync](../glossary.md#steady-state-sync)
   handles blocks near the tip and follows reorganizations.
   [History recovery](../glossary.md#history-recovery) scans older ranges in
   batches. The [sync boundary](../glossary.md#sync-boundary) between them is
   `max(boundary, tip − 100)`. The documentation ties the 100 blocks to
   [Zebra](../glossary.md#zebra)'s
   [non-finalized state](../glossary.md#non-finalized-state) and
   [finalized state](../glossary.md#finalized-state). Before the two region
   tasks start, `initialize` runs a verification and catch-up phase that
   scans queued ranges, including ranges below the prospective boundary, and
   recomputes the candidate boundary from each tip it reads. From the end of
   that phase the boundary shared by the two tasks never decreases while the
   process runs
   ([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
   [The sync engine](../architecture/sync-engine.md#initialization)).
2. **One status, derived from published signals.** The engine publishes raw
   signals (tip, [fully scanned height](../glossary.md#fully-scanned-height), whether steady state has reached the
   tip, recovery target) on a `watch` channel. Each reader derives the
   [sync status](../glossary.md#sync-status) (`CatchingUp`, `Synced`,
   `Recovering`) from the latest signals with its lag tolerance. `Recovering`
   takes priority. `Synced` requires that steady state has reached the tip at
   least once since startup, a flag that is never cleared, and that the
   fully scanned height is known and
   trails the latest tip by at most the
   [lock threshold](../glossary.md#lock-threshold) (`sync.lock_threshold`,
   default 100)
   ([`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59)).
3. **A gate on balance and spend methods.** Nine wallet methods call the
   [sync gate](../glossary.md#sync-gate) before any other work and fail with
   -10 while catching up and -2 while recovering. The gate is an admission
   check at entry: it does not hold the wallet synced for the rest of the
   handler, nor for the execution of a spend that `z_sendmany` or
   `z_shieldcoinbase` has queued
   ([The JSON-RPC interface](../architecture/json-rpc.md#the-sync-gate)). The pull request describes
   the lock as "mirroring `zcashd`'s two guards — initial block download and
   safe mode", and implementing "the highest-reliability option from the
   thread", "Require full sync"
   ([zcash/zallet#675 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/675)).

## Consequences

Positive:

- Balance and spend methods do not start while the wallet trails the tip by
  more than the lock threshold, or before steady state has reached the tip
  once, or during a recovery. Within the threshold they answer from a wallet
  whose most recent blocks can still be unscanned (the unit test
  `synced_at_exact_tolerance_boundary_but_not_one_past` accepts a fully
  scanned height of 900 at tip 1000). The pull request notes that "a lagging
  wallet would otherwise fail during [input
  selection](../glossary.md#input-selection) and report 'insufficient funds'"
  ([`zallet-core/src/components/sync/status.rs` § `synced_at_exact_tolerance_boundary_but_not_one_past`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L245)).
- The gate is a non-blocking read of the channel; it adds no call to the node.
- A gated call distinguishes catching up (-10) from recovery (-2) by error
  code. `getwalletstatus.locked` is true for both, so it reports only that the
  gate is closed. A recovery follows either a
  [reorganization](../glossary.md#reorganization) or a repair of a wallet
  [note commitment tree](../glossary.md#note-commitment-tree) that diverges
  from the chain's, which need not involve a reorganization
  ([`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L116);
  [The sync engine](../architecture/sync-engine.md#tree-divergence-and-the-recovery-ladder)).

Negative:

- With the default `lock_threshold` of 100 and a tip that has only risen, a
  wallet that is at the tip but still recovering history is `CatchingUp`,
  because outstanding history keeps the fully scanned height below the
  boundary; a restore or a large rescan then blocks every gated method until
  it finishes. With a larger `lock_threshold`, or after a reorganization
  lowered the tip, a wallet can be `Synced` while history work remains
  (derived from the source at the baseline;
  [The sync engine](../architecture/sync-engine.md#sync-status-and-the-sync-gate)).
- The boundary and the lock threshold are separate literals, both 100, and
  nothing links the boundary to the backend's reorganization depth
  ([The sync engine](../architecture/sync-engine.md#where-the-module-comments-differ-from-the-code)).
- Several statements in the module documentation differ from the code, among
  them that "any error will cause Zallet to shut down" in steady state
  (same section).
- `z_sendfromaccount` and the `pczt_sign`, `pczt_prove`, `pczt_combine` and
  `pczt_inspect` methods are not gated. The pull request gives the reason for
  the four [PCZT](../glossary.md#partially-created-zcash-transaction) methods ("none of them consults the balance view"); it does not
  mention `z_sendfromaccount`.

Neutral:

- History recovery treats a block conflict as fatal; only steady state handles
  reorganizations.
- The issue describes 100 blocks as "the max rollback state we should ever
  see, which zcashd probabilistically ensures and Zebra enforces". The pinned
  sources give three different values. zcashd refuses a reorganization longer
  than `MAX_REORG_LENGTH` = `COINBASE_MATURITY − 1` = 99 blocks
  ([`zcashd` `src/main.h` § `MAX_REORG_LENGTH`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.h#L64)).
  Zebra's `MAX_BLOCK_REORG_HEIGHT` is 1000
  ([`zebra-chain 20.0.0` `src/parameters/constants.rs` § `MAX_BLOCK_REORG_HEIGHT`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/constants.rs#L33)),
  and Zallet's [block locator](../glossary.md#block-locator) and the Zebra
  backend use that 1000-block depth
  ([The chain interface](../architecture/chain-interface.md#snapshot-consistency)).
  The 100-block split is Zallet policy: blocks between 100 and 1000 below the
  tip are within Zebra's reorganization window but assigned to history
  recovery, which treats a block conflict as fatal.

## Alternatives visible in the record

All from [zcash/zallet#180](https://github.com/zcash/zallet/issues/180) and
the "Deferred, with rationale" section of
[zcash/zallet#675](https://github.com/zcash/zallet/pull/675):

- **Spend before sync, with or without a spendability oracle.** Listed as
  modes of lower reliability. Deferred because "The oracle doesn't exist" and
  spend before sync is "the underlying default".
- **Configurable or multiple locks.** Deferred: "Per-method or multi-lock
  granularity adds config surface with no concrete use case yet."
- **Truncating a fixed 100 blocks on restart.** Proposed in the issue. The pull
  request instead relies on the engine's fork search, which it describes as
  rolling back "to the actual [fork point](../glossary.md#fork-point) rather
  than a fixed depth". In the code the search samples the wallet's block
  hashes, so it finds a common block that can be below the exact fork point;
  the rewind then lands at a checkpoint the wallet can truncate to, and sync
  resumes from the height actually reached
  ([The sync engine](../architecture/sync-engine.md#fork-location)).
- **An online backup on leaving safe mode.** Suggested in the issue; deferred
  pending zcash/zallet#195.

## Evidence

- [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L15):
  the design section of the module documentation.
- [`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282),
  [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126).
- [`zallet-core/src/components/sync/status.rs` § `SyncStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L28),
  [`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131),
  [`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047).
- [`CHANGELOG.md` § `global sync lock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L353):
  `0.1.0-beta.3`.
- [zcash/zallet#180 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/180)
  and [zcash/zallet#675 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/675).

## Open questions for maintainers

1. Is the omission of `z_sendfromaccount` from the gate intended?
2. Should the boundary depth follow the backend's reorganization depth rather
   than a literal 100?
3. The rationale for splitting the chain at the boundary, rather than scanning
   one queue in priority order, is recorded only as the correspondence with
   Zebra's two states. Is there a further reason?
