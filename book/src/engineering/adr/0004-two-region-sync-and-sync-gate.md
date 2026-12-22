# ADR 0004. Two-region sync and the sync gate

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The sync engine](../architecture/sync-engine.md),
[The JSON-RPC interface](../architecture/json-rpc.md#the-sync-gate),
[Operations and diagnosis](../architecture/operations-and-diagnosis.md#sync-gate).

## Context

[Tasks and channels](../architecture/sync-engine.md#tasks-and-channels) lists the
work of each task of the [sync engine](../glossary.md#sync-engine).
[zcash/zallet#180 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/180)
identified stale balances during Zallet's out-of-order scan and compared the
proposed gate with zcashd's two guards, initial block download and
[safe mode](../glossary.md#safe-mode).

## Decision

1. **Two regions.** Zallet assigns near-tip scanning
   ([steady-state sync](../glossary.md#steady-state-sync)) and historical
   scanning ([history recovery](../glossary.md#history-recovery)) to separate
   tasks, divided at the [sync boundary](../glossary.md#sync-boundary). The
   module documentation ties the split to Zebra's non-finalized and finalized
   state
   ([The sync engine](../architecture/sync-engine.md#the-sync-boundary-and-history-recovery);
   [`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328)).
2. **One status, derived from published signals.** The tasks share their
   signals, and each reader derives the
   [sync status](../glossary.md#sync-status) from them
   ([The sync engine](../architecture/sync-engine.md#sync-status-and-the-sync-gate);
   [`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59)).
3. **A gate on balance and spend methods.** Issue 180 and pull request 675
   chose an entry-time wallet [sync gate](../glossary.md#sync-gate) for balance
   and spend calls
   ([The JSON-RPC interface](../architecture/json-rpc.md#the-sync-gate);
   [zcash/zallet#675 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/675)).

## Consequences

Positive:

- Admission depends on recovery state and on the configured lag, the
  [lock threshold](../glossary.md#lock-threshold), so a successful check does
  not certify that every block has been scanned. The unit test accepts a fully
  scanned height exactly one threshold below the tip
  ([The sync engine](../architecture/sync-engine.md#sync-status-and-the-sync-gate);
  [`zallet-core/src/components/sync/status.rs` § `synced_at_exact_tolerance_boundary_but_not_one_past`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L245)).
- The pull request notes that "a lagging wallet would otherwise fail during
  input selection and report 'insufficient funds'".
- The gate is a non-blocking read of the channel; it adds no call to the node.
- A gated call distinguishes catching up from recovery by error code;
  `getwalletstatus.locked` does not
  ([Operations and diagnosis](../architecture/operations-and-diagnosis.md#getwalletstatus);
  [`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L116)).

Negative:

- With the default threshold, a restore or a large rescan blocks every gated
  method until it finishes (derived from the source at the baseline;
  [The sync engine](../architecture/sync-engine.md#sync-status-and-the-sync-gate)).
- Zallet assigns work beyond its 100-block split to history recovery, where a
  block conflict is fatal even inside the Zebra backend's 1000-block
  reorganization window
  ([The chain interface](../architecture/chain-interface.md#snapshots-and-height-resolution);
  [`zebra-chain 20.0.0` `src/parameters/constants.rs` § `MAX_BLOCK_REORG_HEIGHT`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/constants.rs#L33);
  [zcashd's limit](../zcashd-gap/wallet-architecture.md#persistence-and-flush-behaviour)).
- Pull request 675 explains the exemption of `pczt_sign`, `pczt_prove`,
  `pczt_combine` and `pczt_inspect` ("none of them consults the balance view")
  and leaves the exemption of `z_sendfromaccount` unexplained.

## Alternatives visible in the record

All from [zcash/zallet#180](https://github.com/zcash/zallet/issues/180) and
the "Deferred, with rationale" section of
[zcash/zallet#675](https://github.com/zcash/zallet/pull/675):

- **Spend before sync, with or without a spendability oracle.** Listed as
  modes of lower reliability. Deferred because "The oracle doesn't exist" and
  spend before sync is "the underlying default".
- **Configurable or multiple locks.** Deferred: "Per-method or multi-lock
  granularity adds config surface with no concrete use case yet."
- **Truncating a fixed 100 blocks on restart.** The proposal in the issue was
  superseded by locator-based search for the
  [fork point](../glossary.md#fork-point)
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
