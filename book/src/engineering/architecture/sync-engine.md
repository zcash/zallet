# The sync engine

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Overview

The engine lives in `zallet-core/src/components/sync.rs` and its submodules.
It is compiled in both the [wallet build](../glossary.md#wallet-build) and the [merchant terminal build](../glossary.md#merchant-terminal-build): the
module declaration carries no build condition
([`zallet-core/src/components.rs` § `sync`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L13)).
Only the wallet build has the [sync gate](../glossary.md#sync-gate) on wallet methods and the decryptor
handle that those methods use to request a key reload
([`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74)).

| Module | Content |
|---|---|
| `sync.rs` | `WalletSync`, the four tasks, `initialize`, fork location, tree recovery, data requests |
| `sync/steps.rs` | `update_subtree_roots`, `scan_blocks` (a range), `scan_block` (one block) |
| `sync/locator.rs` | Block locator construction |
| `sync/status.rs` | `SyncStatus`, its writer and reader, `ensure_available` |
| `sync/error.rs` | `SyncError` and its conversions |

The engine scans full blocks only, with `zcash_client_backend::scanning::full`;
the compact-block scanner is not used
([`zallet-core/src/components/sync/steps.rs` § `full`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L14)).
All persistent effects go through the
[`zcash_client_backend`](../references.md#zcash_client_backend) wallet traits,
called on Zallet's
[`DbConnection`](data-model.md#dbconnection-and-the-write-lock); the scan steps
use `WalletRead`, `WalletWrite` and `WalletCommitmentTrees`
([`zallet-core/src/components/sync/steps.rs` § `WalletCommitmentTrees`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L9)).
The engine owns no table of its own.

`WalletSync` is an empty struct with two associated functions,
`build_decryptor` and `spawn`. `zallet start` gives the RPC server its
decryptor handle before `WalletSync::spawn` begins the initial scan
([`zallet-core/src/components/sync.rs` § `WalletSync::build_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L144);
[startup sequence](startup-and-supervision.md#order-of-run_with_config)).

## Tasks and channels

`WalletSync::spawn` performs these steps, in order
([`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160)):

1. Acquire a pooled database connection and spawn the [batch decryptor](../glossary.md#batch-decryptor) task.
2. Acquire a second connection and await `initialize` on it.
3. Create the boundary, an `Arc<AtomicU32>` holding the boundary that
   `initialize` returned, and the data-request signal, an `Arc<Notify>`.
4. Spawn "Steady state sync", which takes over the second connection.
5. Acquire a third connection and spawn "Recover history".
6. Acquire a fourth connection and spawn "Data requests".
7. Hand the four task handles to the caller with no await in between.

Until step 7, a guard aborts every task already spawned if `spawn` fails or is
cancelled; a test asserts this
([`zallet-core/src/components/sync.rs` § `late_wallet_sync_error_cancels_all_earlier_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1688)).

![Component diagram: the four long-lived tasks steady_state, recover_history, data_requests and batch_decryptor, the awaited initialize step, and the shared state and channels inside the sync engine; steady_state and recover_history share an AtomicU32 boundary and a Notify signal to data_requests; initialize, steady_state and recover_history queue blocks to the batch decryptor queue, and JsonRpc requests key reloads in the wallet build; three writers update the SyncStatus watch channel that JsonRpc reads; every task uses its own database connection.](../diagrams/a6-tasks.svg)

*Figure A6-1. The four long-lived tasks started by `WalletSync::spawn`, the
shared state and channels between them, and their calls to the wallet
database. `initialize` runs on the connection that `steady_state` later takes
over. Edges marked [wallet build] exist only in that build. Omits: the reads
from the [chain view](../glossary.md#chain-view) (see the task table), the short-lived reply tasks that the
decryptor engine spawns, and the supervisor.*

| Task (spawn name) | Function | Work | Ends |
|---|---|---|---|
| Batch decryptor | `batch_decryptor` | Runs the upstream decryptor engine; reloads scanning keys on request | `Ok` when every handle is dropped; `Err` when a key reload fails |
| Steady state sync | `steady_state` | Applies blocks above the wallet tip, handles reorganizations and [tree divergence](../glossary.md#tree-divergence), streams the mempool | `Ok` at the [shutdown height](#shutdown-height); `Err` on an unrecovered error |
| Recover history | `recover_history` | Scans scan-queue ranges below the boundary in batches | Only with `Err` |
| Data requests | `data_requests` | Services the wallet's transaction data requests | Only with `Err` |

Sources: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824),
[`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126),
[`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347),
[`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467).

The objects shared between the tasks:

| Object | Type | Writers | Readers |
|---|---|---|---|
| Decryptor queue | `WalletDecryptorHandle`, a bounded `mpsc` queue ([`DEFAULT_QUEUE_SIZE`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L23)) with a `oneshot` reply per request | `initialize`, steady state and [history recovery](../glossary.md#history-recovery) (`queue_block`); the JSON-RPC methods `z_getnewaccount`, `z_recoveraccounts` and `z_importkey` (`reload_keys`) [wallet build] | Batch decryptor |
| Boundary | `Arc<AtomicU32>` | Steady state, with `try_update(SeqCst)` to the maximum of the old and new values | History recovery, with `load(Acquire)` |
| Data-request signal | `Arc<Notify>` | Steady state and history recovery (`notify_one`) | Data requests (`notified`) |
| Status channel | `SyncStatusWriter` over a `tokio::sync::watch` channel | `initialize`, steady state, history recovery | JSON-RPC server (`SyncStatusReader`) |

Each long-lived task holds one pooled connection for the life of the process.
`LONG_LIVED_SYNC_CONNECTIONS` (4) records that count, which the compiler does
not check
([`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139));
[The connection pool](data-model.md#the-connection-pool) gives the effect of
the pool size.

## Initialization

`initialize` runs after RPC setup and before `WalletSync::spawn` hands the
tasks to supervision, so an initialization error fails startup
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[RPC before sync](startup-and-supervision.md#rpc-before-sync);
[Supervision](startup-and-supervision.md#supervision)). It uses the connection
that steady state later takes over.

1. `steps::update_subtree_roots` fetches the Sapling subtree roots from the
   `Chain` and inserts them from index 0, then does the same for Orchard, then
   for Ironwood. Each insert is its own database transaction, so a failure on
   a later pool leaves the earlier pools updated; the next start fetches every
   list from index 0 again. An empty list, for a pool without a completed
   subtree, is accepted and inserts nothing. Any error, including
   `Unavailable`, fails startup.
   This import is the only step that records the end heights of completed
   shards, so they are not refreshed between starts
   ([`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30);
   [Commitment tree storage](data-model.md#commitment-tree-storage)).
2. Loop:
   1. Take a snapshot and read its tip; an error is fatal.
   2. `update_chain_tip(tip)` on the wallet, then `status.set_tip(tip)`.
   3. Starting boundary = `max(0, tip − 100)` (height subtraction saturates).
   4. Choose a range with `select_initial_scan_range` from
      `suggest_scan_ranges()`: each range is first cut to end at `tip + 1`
      (ranges wholly above the tip are dropped); a `Verify` range is kept
      whole; a range of priority `Historic` or higher is cut to start at the
      boundary (boundary through tip is 101 heights, inclusive, when the tip is
      at least 100); lower priorities are skipped; the first survivor wins
      ([`zallet-core/src/components/sync.rs` § `select_initial_scan_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L304)).
      Unit tests assert each of these rules
      ([`zallet-core/src/components/sync.rs` § `initial_scan_range_historic_is_truncated_to_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1920)).
   5. With a range, run `steps::scan_blocks` on the same snapshot. `Break`
      (shutdown height reached) leaves the loop; `Unavailable` or
      `ViewExpired` sleeps 200 ms and repeats; any other error fails startup.
   6. With no range, if the tip is above 0 and the wallet has no block
      metadata at the tip, scan the tip block from the same snapshot so that
      `getwalletstatus` can report a wallet tip; only a retryable error is
      ignored. Then leave the loop.
3. Publish `set_fully_synced(block_fully_scanned)` and return the tip and the
   boundary.

Derived from the source at the baseline: when the best-effort tip scan fails
with a retryable error, `initialize` still returns the snapshot tip, and steady
state starts with it as `prev_tip` although no block metadata was committed
for it. Steady state applies blocks only when the view tip changes, so an
unchanged node tip does not cause that block to be scanned again, and
`getwalletstatus` cannot report a wallet tip until it is
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L416)).

Upstream decides which ranges exist
([`update_chain_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L1009),
[`mark_anchor_priority_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L185)). When the node
is behind the wallet's highest scanned block, `update_chain_tip` leaves the
scan queue unchanged. [Scan queue](data-model.md#scan-queue) lists the other
writers of the queue.

Derived from the source at the baseline: a wallet with no account has no
birthday, so the fully scanned height is `None` and the status stays
`CatchingUp`. Its scan queue is not only an `Ignored` range: after
`update_subtree_roots` has stored shard metadata, `update_chain_tip` also
writes a `ChainTip` shard range, which `ChainTip` priority keeps over
`Ignored`. `initialize` can therefore select and scan blocks with no keys
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `fully_scanned_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3891)).

## One steady-state iteration

Steady state starts with `prev_tip` set to the tip that `initialize` returned
and calls `notify_one` once so that requests left from a previous run are
served. It then repeats `steady_state_iteration`
([`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)).

![Activity diagram of one steady-state iteration: snapshot and tip; if the tip changed, raise the boundary, publish the tip, locate the fork point, rewind if the fork point differs from prev_tip, then scan each block to the tip and notify the data-requests task; stop at the shutdown height; publish the fully scanned height, mark the tip reached and end recovery; then stream the mempool or sleep 500 ms.](../diagrams/a6-steady-state.svg)

*Figure A6-2. One steady-state iteration with its guards and assertions.
Omits: the error branch, shown in Figure A6-4, and the logging.*

![Sequence diagram of steps::scan_block: read the tree state before the block from the chain view, queue the block on the batch decryptor, read the tracked nullifiers and transparent addresses, await the decryption results, call full::scan_block, and write the result with put_blocks in one SQLite transaction that stores rows, extends the trees, keeps a checkpoint at h when the policy requires one and updates the scan queue; an error rolls the whole batch back.](../diagrams/p3-scan-block.svg)

*Figure A6-5. Scan of one block at height h by
[`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238).
`scan_blocks` does the same for a range: it collects the whole range from one
chain view before queuing any block, and stores the batch with one `put_blocks`
call. An error inside `put_blocks` rolls back the entire batch, including the
rows written before tree insertion. Omits: the refusal at the shutdown height
and the error mapping.*

Zallet propagates the `BlockHeightDiscontinuity` and `PrevHashMismatch` errors
of the full scanner as fatal scan errors
([`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399)).

Notes on the iteration:

- "Tip changed" compares both height and hash (`ChainBlock` derives
  `PartialEq`).
- Blocks are applied one at a time, each in its own `put_blocks` transaction,
  followed by
  [`update_chain_tip(height)`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1045) in a
  separate transaction. `prev_tip` advances only after that second transaction
  succeeds, and the database tip can already be ahead of the block
  ([Heights the wallet derives](data-model.md#heights-the-wallet-derives)).
- Steady state does not consult the boundary when it scans. It applies the
  blocks from `prev_tip + 1` that the view's block stream yields, including
  after a rewind that lands far below the boundary.
- The loop ends when the stream returns `None`, and the code does not check
  that `prev_tip` then equals the view tip. The Zebra backend ends the stream
  cleanly when `get_block` returns `None` for a height
  ([`backends/zebra/src/chain.rs` § `stream_blocks_inner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L286)).
  Derived from the source at the baseline: a stream that ends early leads to
  `mark_tip_reached`, `end_recovery` and the mempool phase with `prev_tip`
  still below the view tip; a unit test exercises an empty stream that leaves
  `prev_tip` behind. A stream error instead returns `Err` from the iteration.
- Three assertions guard the iteration: the [fork point](../glossary.md#fork-point) is at or below the view
  tip, a reorganization fork point is below `prev_tip`, and each streamed block
  is at `prev_tip + 1`. A failed assertion panics the task; the panic does not
  reach the error branch of `steady_state`.
- `set_fully_synced`, `mark_tip_reached` and `end_recovery` run when the
  iteration reaches its normal fall-through after the block loop and the
  shutdown-height check, whether the tip changed or not. They run before the
  mempool stream is acquired; an error returned earlier in the iteration skips
  them.

Source: [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956).

[End-to-end traces](end-to-end-traces.md) follows one received note through
this iteration to a balance.

## The sync boundary and history recovery

The boundary is `max(boundary, tip − 100)`, where the subtraction saturates at
0. `initialize` sets it to `max(0, tip − 100)`, and only steady state raises
it, so it never decreases while the process runs
([`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282)).

History recovery
([`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126)):

1. Load the boundary. Read
   [`suggest_scan_ranges()`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1150)
   afresh and take the first range that survives being cut to end below the
   boundary (the boundary block itself belongs to the initial scan). If none
   survives, wait for the next 30-second tick and repeat.
2. Split the range into batches of `sync.recover_batch_size` blocks (default
   1000, greater than 0).
3. For each batch, take a fresh snapshot (an error is fatal) and call
   `steps::scan_blocks`. `Unavailable` or `ViewExpired`: sleep 200 ms and
   retry with a new snapshot. Tree divergence: sleep 1, 2, 5, 15 and 30 s, up
   to 5 times, then fail. Each retry scans the same batch again; history
   recovery sends no repair signal and does not reselect the queue between
   attempts. Any other error, including `BlockConflict`, is fatal.
4. After each batch: `notify_one`; on `Break`, stop the range without
   publishing status and reselect; otherwise
   `set_fully_synced(block_fully_scanned)`, then stop the range if the first
   suggested range now has a higher priority than the current one.

Derived from the source at the baseline: a divergence that only history
recovery meets can exhaust all five retries and stop Zallet without a
steady-state rewind.

`steps::scan_blocks` first cuts the range at the
[shutdown height](#shutdown-height). It then collects the
predecessor tree state and the blocks of the range from one snapshot before it
queues anything for decryption, so a stream error such as `ViewExpired`
discards the whole batch; a stream that ends cleanly but early yields the
blocks received so far. It writes them with one `put_blocks` call, in one
database transaction. When the view has no tree state at `start − 1` (the predecessor is
above the view tip), the range is skipped with `Continue`
([`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134)).
The transparent receiver map is read once per call. Derived from source: an
address that storing a batch generates (the
[gap limits](data-model.md#transparent-addresses-and-gap-limits)) is not
matched in any block of that batch. A payment to it is recovered from the
stored address observations only if its transaction involves the wallet in
another way; otherwise the wallet misses it until the block is scanned again or
the transaction arrives by another route
([`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134);
[`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `transparent_address_observations`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L698);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent/observations.rs` § `reconcile_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent/observations.rs#L374)).

A range that returns `Continue` without progress is selected again at once:
history recovery waits for the 30-second tick only when no range survives.

History recovery makes no finality query, so it can scan Zebra's non-finalized
state
([Snapshots and height resolution](chain-interface.md#snapshots-and-height-resolution))
and treat a `BlockConflict` there as fatal.

A range that `zallet repair check-witnesses --queue-rescan` queues has
`Verify` priority, so the next `initialize` scans it without the boundary cut;
the cut at the view tip and at the shutdown height still applies
([check-witnesses](../../cli/repair/check-witnesses.md)).

## Fork location

`locate_fork_point(view, db, prev_tip)` returns a wallet block that is on the
view's best chain and from which scanning can resume. It samples heights, so
the result can be below the exact fork point
([`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510)).

1. Build a block locator from the wallet's own block hashes at the heights
   `prev_tip`, `prev_tip − 1`, `prev_tip − 2`, `prev_tip − 4`, and so on while
   above `max(0, prev_tip − 1000)`, then `max(0, prev_tip − 1000)`; heights
   without a wallet hash are skipped. `MAX_LOCATOR_DEPTH` (1000) mirrors
   Zebra's `MAX_BLOCK_REORG_HEIGHT`
   ([`zallet-core/src/components/sync/locator.rs` § `locator_block_heights`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L22)).
2. Ask the view: `find_fork_point(locator)`. A result is the fork point. Sync
   accepts the returned match, which Zebra can resolve against a newer live
   best chain
   ([Snapshot consistency](chain-interface.md#snapshot-consistency)).
3. No result and an empty locator (no wallet hash at any sampled height, for
   example a fresh wallet): the fork point is `prev_tip`, which is not checked
   against the chain.
4. No result otherwise: from `prev_tip`, step back `FORK_SEARCH_STEP` (10)
   blocks, floored at the wallet birthday, and probe: where the wallet has a
   hash, compare it with the view's header hash. The first match is the fork
   point. A probe at the birthday without a match returns
   `WalletDivergedBelowBirthday`
   ([`zallet-core/src/components/sync.rs` § `step_back_to_best_chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L791)).

The rewind then goes through `truncate_to_wallet_checkpoint(target)`
([`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702)):

1. Call `truncate_to_height(target)`, which selects the landing height
   ([Data model](data-model.md#truncate_to_height)).
2. On `RequestedRewindInvalid` with `Some(s)`, log a warning and retry once at
   `s`, which leaves the wallet above the requested fork point. Any other error
   is returned.
3. Resume from the height actually reached and the wallet's hash there; a
   missing hash is an error. `resume_point` warns when the resume is below the
   request, but its only production caller passes the reached height as both
   values, so an ordinary downward snap is silent
   ([`zallet-core/src/components/sync.rs` § `resume_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L670)).

Scanning then restarts from the resume height plus one, by steady state, in
block order. The reorganization handlers resume from the returned height
without comparing it with the requested fork point; only tree recovery checks
that the rewind moved the wallet down. A reorganization appears to the engine
in two ways:

| Path | Detected by | Search starts from |
|---|---|---|
| Live | `fork_point ≠ prev_tip` in an iteration in which the tip changed | `prev_tip` |
| Late | `put_blocks` reports a hash mismatch at height `h`, mapped to `SqliteClientError::BlockConflict(h)` | `h − 1` with the wallet's hash there; no hash there is `WalletDivergedBelowBirthday`, whose `birthday` field then holds `h − 1`, not the account birthday |

Both paths call `status.begin_recovery(resume)` after the truncation has
committed, so the database rewind and the status change are separate steps.
Sources:
[`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824);
[`zallet-core/src/components/sync/error.rs` § `PutBlocksError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L87).
[`truncate_to_height`](data-model.md#truncate_to_height) lists what the
truncation removes and keeps.

## Tree divergence and the recovery ladder

A tree divergence can occur without a reorganization. Zallet builds the block
metadata from the same frontier that it gives to `put_blocks`, so the tree-size
check there cannot expose an incorrect frontier. The write fails only if the
frontier conflicts with stored state
([tree insertion](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137),
[checkpoint insertion](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796)); otherwise it is
committed and surfaces later as a conflict
([`zallet-core/src/components/chain.rs` § `ChainView::tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654)).

"Tree divergence" is the name of a classifier, `is_tree_divergence`, which
accepts every `SyncError::Tree` (including tree query and storage errors such
as `CheckpointPruned`, which a unit test accepts),
`SyncError::Scan(CommitmentTreeConflict)` and
`SyncError::Other` holding `PutBlocksCommitmentTree`, `CommitmentTree` or
`TruncateCommitmentTree`
([`zallet-core/src/components/sync.rs` § `is_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L586)).
`steady_state` classifies only the error returned by an iteration. The fork
search, the truncation and the tree repair inside its handlers propagate their
own errors with `?`, so an error raised during recovery ends the task, whatever
its class.

Only steady state repairs a divergence. Each attempt takes the next depth of
`TREE_RECOVERY_LADDER` (1, 100, 288, 1152, 4608 and 18432 blocks below
`prev_tip`), floors the target at the wallet birthday and rewinds with
`truncate_to_wallet_checkpoint`. It gives up with `WalletTreeDiverged` when the
ladder is exhausted, when the floored target is not below `prev_tip`, or when
the rewind did not move the wallet below `prev_tip`
([`zallet-core/src/components/sync.rs` § `recover_from_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L741)).
The error message tells the operator to run
`zallet repair truncate-wallet <height>` with a height between the birthday
and the last rewind height
([`zallet-core/src/components/sync/error.rs` § `WalletTreeDiverged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L29);
[truncate-wallet](../../cli/repair/truncate-wallet.md)). The attempt counter
resets only when the wallet tip rises above the height of the first
divergence, which prevents a cycle of one-block rewinds; unit tests assert
this
([`zallet-core/src/components/sync.rs` § `TreeRecovery::note_progress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L631);
[`zallet-core/src/components/sync.rs` § `tree_recovery_does_not_reset_below_the_high_water_mark`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1601)).

![Activity diagram of the error branch of steady_state: a retryable error sleeps 200 ms; a BlockConflict at height h locates the fork point from h minus 1, through the block locator and then a 10-block walk to the birthday, rewinds and begins recovery; a tree divergence asks next_depth for a ladder depth, rewinds and begins recovery, or fails with WalletTreeDiverged; any other error ends the task; a note states that an error from a helper inside either handler ends the task.](../diagrams/a6-recovery.svg)

*Figure A6-4. Reorganization and tree recovery in the error branch of
`steady_state`. Any error returned by a helper inside a handler ends the task.
Omits: the retry at the safe rewind height inside
`truncate_to_wallet_checkpoint`, and the live reorganization path, which is in
Figure A6-2.*

## Batch decryption and scanning keys

The batch decryptor is `zcash_client_backend::sync::decryptor`
([`Engine::run`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L354)) with its default
[engine and queue settings](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L23) and
[batch threshold](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L55). The first request after a flush
arms one shared 500 ms deadline, which later requests do not postpone
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `idle_flush_pending`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L417)).
`scan_block` and `scan_blocks` pass the keys returned with a block's results to
`full::scan_block`, so a block is always scanned with the keys that decrypted
it.

The reload closure that Zallet passes to the engine reads every stored account
unified full viewing key that is not null and calls
[`ScanningKeys::from_account_ufvks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L374)
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_unified_full_viewing_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2050);
[`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467)).

The keys are reloaded at engine start and on each `reload_keys` request. A
reload is ordered in the queue: blocks queued earlier use the old keys
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `reload_keys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L271)),
and the reload does not queue them again
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `ReloadKeys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L446)).
Three JSON-RPC methods request a reload [wallet build]. Each awaits admission
of the request to the bounded queue, which can wait under load, and drops the
completion receiver without awaiting the reload itself. A closed queue
produces a warning after the account or key operation has completed:

| Method | Source |
|---|---|
| `z_getnewaccount` | [`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L190) |
| `z_recoveraccounts` | [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L139) |
| `z_importkey` | [`zallet-core/src/components/json_rpc/methods/import_key.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L227) |

`z_importviewingkey` does not receive the decryptor handle and does not
request a reload
([`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80)).
Derived from the source at the baseline: a viewing key imported at run time is
not used to scan blocks until the next reload or restart, while mempool and
enhanced transactions see it at once: `decrypt_and_store_transaction` reads
the viewing keys from the database on every call
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `decrypt_and_store_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L291)).

A failure of the reload closure ends the engine with `Err`, which ends the
batch decryptor task and the process. A block request after the engine has
stopped fails with `BatchDecryptorUnavailable`.

Sprout outputs are not scanned
([`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `process_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L201);
[ADR 0008](../adr/0008-no-sprout.md)).

Zallet samples the transparent receiver map once per scan call
([map construction](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L4277)) and recognizes only
P2PKH and P2SH receipts for mapped addresses, including cached ephemeral
receivers ([script recognition](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/address.rs#L135)).
`full::scan_block` also records the transparent
outputs of a transaction that the wallet funded whose recipient is outside the
wallet
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `detect_wallet_transparent_outputs`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1295)).
Spends of tracked notes and outputs are found by nullifier and outpoint. After
each block, `scan_blocks` adds the notes and outputs recognized in it to the
tracked set, so a spend later in the same batch is found
([`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134);
[`zcash_client_backend 0.26.0` `src/scanning.rs` § `find_transparent_spends`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L1123)).

## Transaction data requests

`data_requests` waits on the signal, takes a snapshot, reads
`transaction_data_requests()` and, if the list is not empty, reads the view
tip and services each request
([`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)).
An error from the snapshot, from `transaction_data_requests` or from the tip
read is fatal. Several signals sent while `data_requests` is busy produce one
later pass
([`Notify`](https://docs.rs/tokio/1.52.3/tokio/sync/struct.Notify.html)). The
task has no height guard; see
[Shutdown height](#shutdown-height).

The signal is sent when steady state starts, after each batch of applied
blocks, after each mempool transaction, and after each history-recovery batch.
Upstream returns no request while the wallet has no chain tip
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1859)).

The wallet learns of a spend by four routes: the block scan, the mempool
stream, enhancement and the spend-search requests below. None depends on
whether the wallet would itself select the output
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `mark_notes_spent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1427)).

![Activity diagram with two independent entry points. The block scan matches the inputs of each block against the tracked outpoints and records matches or keeps unmatched outpoints. The data requests task, woken by a signal, generates requests; with spend-index it asks for the spend status of each queued outpoint and acts on the result, and drops address requests.](../diagrams/p7-spend-detection.svg)

*Figure A6-6. Detection of a spend of a tracked transparent output by the
block scan and by outpoint requests. Omits: the other kinds of transaction data
request; the mempool and enhancement routes; the address path, shown in Figure
A6-7; detection of shielded spends by nullifier.*

| Variant | Build | Service | On error |
|---|---|---|---|
| `GetStatus(txid)` | all | Skip a null transaction ID. `view.get_transaction_status` → `set_transaction_status` | `InvalidData` is fatal; other chain errors are logged and retried at the next wake; a database error is fatal |
| `Enhancement(txid)` | all | Skip a null transaction ID. `view.get_transaction`: found → `decrypt_and_store_transaction(tx, mined_height)`; not found → `set_transaction_status(TxidNotRecognized)`, which upstream treats as completing the enhancement and deletes the enhancement request | As for `GetStatus` |
| `TransactionsInvolvingAddress(r)` | `spend-index` | Ignored | None |
| `TransactionsInvolvingAddress(r)` | without `spend-index` | `service_address_request`: legacy (P2PKH, P2SH) receivers only; compare `get_address_unspent_outpoints` with the wallet's eligible outputs at the address; only if one of them is missing from the chain's set, fetch `get_address_tx_ids` over the range and store each transaction that `get_transaction` returns, skipping the others; then attempt `notify_address_checked(request, end − 1)` | Every error, chain or database, is logged and the request is retried at the next wake; transactions stored before the error stay committed |
| `GetSpendingTx(outpoint)` | `spend-index` | `view.outpoint_spend_status`: `Unspent` → `notify_output_verified_unspent(outpoint, view_tip)`; `SpentBy(txid)` → `get_transaction`: found → `decrypt_and_store_transaction`, not found → nothing, and the request stays outstanding; `SpentSpenderUnknown` → nothing, retried later | Every status query error, including `InvalidData`, is logged; every chain error from `get_transaction` after `SpentBy` is fatal; a database error is fatal |

Sources: [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347);
[`zallet-core/src/components/sync.rs` § `service_address_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1281);
[`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `notify_address_checked`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3396).

Upstream [generates the transparent requests](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3711),
[calculates their ranges](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3889) and
[updates the watermark](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3470)
`max_observed_unspent_height`. For an output without a spends row whose
watermark is unset or below the tip:

- With `spend-index`, the request is a `GetSpendingTx`. The backend learns an
  outpoint and possibly a transaction ID.
- Without it, the request is a `TransactionsInvolvingAddress`, except
  at an ephemeral address or for a post-quantum output. The backend learns an
  address and possibly a height range and transaction IDs. An unmined receipt
  without a watermark is covered only while its expiry height is above the tip.

In both builds, an ephemeral address without a live paying transaction gives
a `TransactionsInvolvingAddress` with no range end. With `spend-index` Zallet
drops these requests and can receive them again on every pass.

![Activity diagram of the address path: the range is computed, the chain's unspent outpoints at the address are compared with the wallet's selected outputs, the history is fetched and stored only on a mismatch, and the final notification can fail or advance the watermarks of every output at the address that has no spend row.](../diagrams/p7-address-request.svg)

*Figure A6-7. Servicing of one `TransactionsInvolvingAddress` request in a
build without `spend-index`. Omits: post-quantum receivers, for which the
function returns at once.*

The comparison in `service_address_request` calls
`get_spendable_transparent_outputs` with `ConfirmationsPolicy::MIN`,
`SpendPurpose::Shielding` and `LockFilter::Unfiltered`
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_spendable_transparent_outputs_for_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2637)).
Derived from source:

- It leaves out outputs worth no more than the marginal fee, known immature
  coinbase, intermediate ephemeral outputs and outputs of addresses imported
  without key material, so a spend of one of them triggers no history fetch.
- It includes unmined receipts, which are absent from the chain's set and
  trigger a fetch without a spend.
- A successful notification raises the watermark of every output at the address
  that has no spends row, including the outputs left out of the comparison
  ([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `update_observed_unspent_heights`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3426)).
- An explicit range end above the view tip is clamped, and the notification
  then fails with `NotificationMismatch`, which is logged and retried
  ([`zallet-core/src/components/sync.rs` § `address_request_bounds`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1257);
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `notify_address_checked`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3396)).

The `spend-index` feature is off by default in `zallet-core`
([`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188)).
The shipped Zebra backend enables it and cannot build the address-query path
([Spend status](chain-interface.md#spend-status)).
Unit tests cover the range calculation of that path
(`address_request_bounds`); no test was found that executes
`service_address_request`.

Zallet fetches again the scanned wallet transactions that are queued for
enhancement, to obtain the memo, the outgoing data and the raw bytes
([request lifecycle](data-model.md#status-and-enhancement-requests)).
Mempool and enhancement transactions use `decrypt_and_store_transaction`,
outside the batch decryptor; a TODO refers to zcash/zallet#477
([candidate keys](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/decrypt.rs#L130),
[transaction decryption](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/decrypt.rs#L170)).

## Mempool

When an iteration reaches its normal fall-through after the block loop,
steady state asks the view for a mempool stream; an error from that request
is returned from the iteration. Each transaction that the stream yields is
passed to `decrypt_and_store_transaction(params, db, tx, None)` and followed
by `notify_one`; [the transaction states](data-model.md#status-and-enhancement-requests)
give the outcome for a transaction that does not involve the wallet.
With no stream (the tip changed since the snapshot, or the backend has none),
the task sleeps
500 ms, after a `yield_now` if the tip changed in this iteration
([`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)).

[The chain interface](chain-interface.md#mempool) describes the Zebra stream.
Derived from the source: a relevant transaction that stays in the mempool
across streams is stored again each time a new stream yields it. The store
updates the existing receipt rows and adds none
([`zcash_client_sqlite 0.24.0` `src/wallet/sapling.rs` § `stmt_upsert_received_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/sapling.rs#L398)).

## Shutdown height

`zallet start` passes `WalletSync::spawn` the shutdown height `D` that the
[consensus compatibility check](chain-interface.md#consensus-compatibility)
returns, if any. `D` is the first height that block scanning excludes
([`zallet-core/src/commands/start.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L174)).

`steps::scan_block` returns `Break(H)` for a block at height `H ≥ D`
([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238)).
`steps::scan_blocks` cuts its range with `clamp_to_boundary`
([`zallet-core/src/components/sync/steps.rs` § `clamp_to_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L92)):

| Range | Result |
|---|---|
| Ends at or below `D` (exclusive end) | Scanned whole |
| Crosses `D` | The part below `D` is committed, then `Break(D)` |
| Starts at or above `D` | `Break(D)` without scanning |
| Has no tree state before its start | Nothing written, `Continue` |

| Caller | On `Break` |
|---|---|
| `initialize`, range scan | Leaves its loop with the tip it has ([`zallet-core/src/components/sync.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L430)) |
| `initialize`, best-effort tip scan | Ignored |
| History recovery | Stops the current range ([`zallet-core/src/components/sync.rs` § `is_break`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1226)) |
| Steady state | Ends the iteration. A view tip at or above `D` gives the same result before any mempool stream is requested ([`zallet-core/src/components/sync.rs` § `shutdown_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1060)) |

At the shutdown height, `steady_state` logs
`warn-init-consensus-divergence-reached` with the height and returns `Ok(())`
([`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L826));
Zallet then stops
([What a task exit means](startup-and-supervision.md#what-a-task-exit-means)).

The guard has these limits:

- Steady state fetches and decodes the block at `D` before `scan_block` checks
  the height. A retryable chain error there takes a new view and repeats; any
  other error ends the task with `Err`
  ([`zallet-core/src/components/sync.rs` § `try_next`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1023),
  [`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483)).
- `initialize` calls `update_chain_tip` before it scans, so the database can
  hold a tip at or above `D`
  ([`zallet-core/src/components/sync.rs` § `update_chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L355)).
- `data_requests` does not receive `D`: it keeps fetching and storing
  individual transactions until it is cancelled
  ([`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)).
- At tip `D − 1` the mempool is still streamed. The Zebra backend parses its
  transactions with `BranchId::for_height(tip + 1)`, the branch of `D`
  ([`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437)).

`D` is process-local and is recomputed at each start
([compatibility result](chain-interface.md#result)).

## Sync status and the sync gate

The status is derived from four signals held in a `watch` channel. Writers
update the signals; `SyncStatusReader::status` derives the status from the
latest signals each time a reader samples them
([`zallet-core/src/components/sync/status.rs` § `SyncSignals::status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59)):

| Signal | Initial value | Written by |
|---|---|---|
| `tip` | 0 | `set_tip`: `initialize` on each pass; steady state when the tip changes |
| `fully_synced` | `None` | `set_fully_synced(block_fully_scanned)`: end of `initialize`; each steady-state iteration that reaches its normal fall-through, before mempool work; each history-recovery batch that returns `Continue` (including one that scanned nothing), not one that returns `Break` |
| `tip_reached` | `false` | `mark_tip_reached`: each steady-state iteration that reaches its normal fall-through; never reset |
| `recovering` | `None` | `begin_recovery(h)` after each committed rewind; `end_recovery` in each steady-state iteration that reaches its normal fall-through |

The derivation: `Recovering { rolled_back_to }` if `recovering` is set;
otherwise `Synced` if `tip_reached` and `tip − fully_synced ≤ lock_threshold`;
otherwise `CatchingUp { fully_synced, tip }`. `lock_threshold` is
`sync.lock_threshold`, default 100; 0 is accepted
([`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921)).
Unit tests assert the derivation, including the exact tolerance boundary
([`zallet-core/src/components/sync/status.rs` § `synced_at_exact_tolerance_boundary_but_not_one_past`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L245)).
The derivation does not test whether history work remains. The fully scanned
height requires every block from the wallet birthday through it to be scanned,
so outstanding history below the boundary keeps it below the boundary. With
the default `lock_threshold` of 100 and a tip that has only risen, that lag
exceeds the threshold and the wallet stays `CatchingUp`. With a larger
`lock_threshold`, or after a reorganization lowered the tip below the one that
set the boundary, a wallet that has reached the tip once can be `Synced` while
history work remains
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `fully_scanned_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3891)).

![State machine of SyncStatus: the channel starts in CatchingUp; CatchingUp becomes Synced when the tip has been reached and the fully scanned height is within lock_threshold of the tip; Synced returns to CatchingUp when the lag exceeds lock_threshold; begin_recovery moves either state to Recovering; end_recovery leaves Recovering for Synced or CatchingUp according to the same guard.](../diagrams/a6-sync-status.svg)

*Figure A6-3. `SyncStatus` as a reader can observe it after the signal writes,
with the result of the wallet-build `ensure_available` in each state. Omits:
the writers of each signal, listed in the table above.*

The sync gate is `SyncStatusReader::ensure_available` [wallet build]
([`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131)).
It samples this status only at entry, so beginning recovery does not cancel an
admitted call. [The sync gate](json-rpc.md#the-sync-gate) lists the gated
methods and the errors. The "N blocks behind" of the `CatchingUp` message is
`tip − fully_synced`, or `tip` when the fully scanned height is `None`.

## Constants

| Name | Value | Meaning | Source |
|---|---|---|---|
| boundary offset in `update_boundary` | 100 | The boundary is `max(boundary, tip − 100)`, with saturating subtraction | [`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282) |
| `REORG_RETRY_BACKOFF` | 200 ms | Wait before taking a new snapshot after `Unavailable` or `ViewExpired` | [`zallet-core/src/components/sync.rs` § `REORG_RETRY_BACKOFF`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L477) |
| `FORK_SEARCH_STEP` | 10 | Step of the fallback fork search | [`zallet-core/src/components/sync.rs` § `FORK_SEARCH_STEP`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L494) |
| `MAX_LOCATOR_DEPTH` | 1000 | Depth of the block locator below `prev_tip` | [`zallet-core/src/components/sync/locator.rs` § `MAX_LOCATOR_DEPTH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L15) |
| `TREE_RECOVERY_LADDER` | 1, 100, 288, 1152, 4608, 18432 | Rewind depths for successive tree-recovery attempts | [`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L557) |
| `TREE_DIVERGENCE_RETRIES` | 5 | Waits by history recovery for a repair | [`zallet-core/src/components/sync.rs` § `TREE_DIVERGENCE_RETRIES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L565) |
| `TREE_DIVERGENCE_BACKOFF` | 1, 2, 5, 15, 30 s | Duration of each of those waits | [`zallet-core/src/components/sync.rs` § `TREE_DIVERGENCE_BACKOFF`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L566) |
| history recovery interval | 30 s, missed ticks delayed | Poll period when no range is below the boundary | [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126) |
| steady-state idle sleep | 500 ms | Pause when no mempool stream is available | [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956) |
| `LONG_LIVED_SYNC_CONNECTIONS` | 4 | Pooled connections held by the sync tasks | [`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139) |
| `sync.recover_batch_size` | 1000 (configurable, greater than 0) | Blocks per history-recovery batch | [`zallet-core/src/config.rs` § `recover_batch_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L913) |
| `sync.lock_threshold` | 100 (configurable, 0 allowed) | Largest lag of the fully scanned height behind the tip that counts as synced | [`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921) |

[The connection pool](data-model.md#the-connection-pool) gives the connections
kept for other work. The boundary offset is defined independently of the
upstream [pruning and lookahead constants](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L216).

## Errors

`SyncError` has seven variants
([`zallet-core/src/components/sync/error.rs` § `SyncError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L11)).
`ChainError` has four: `Unavailable` and `ViewExpired`, which
`is_retryable` accepts, and `InvalidData` and `Backend`
([`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483)).
"Fatal" in the table means that the task returns the error and the supervisor
stops Zallet.

| Error | Steady state | History recovery | `initialize` | Data requests |
|---|---|---|---|---|
| `Chain(Unavailable)` or `Chain(ViewExpired)` returned by an iteration or a scan | Retried after 200 ms | Retried after 200 ms | Retried after 200 ms for a scan; the best-effort tip scan ignores it | Logged for `GetStatus`, `Enhancement`, the `GetSpendingTx` status query and the address service; fatal from `get_transaction` after `SpentBy` |
| The same from `snapshot`, `tip` or a subtree-root fetch outside those reads, or from a helper inside a recovery handler | Fatal in the `BlockConflict` and tree-divergence handlers | Fatal (batch snapshot) | Fatal | Fatal (snapshot, request list, tip) |
| `Chain(InvalidData)` or `Chain(Backend)` | Fatal | Fatal | Fatal | `GetStatus` and `Enhancement`: `InvalidData` fatal, `Backend` logged; `GetSpendingTx` status query: logged; `get_transaction` after `SpentBy`: fatal; address service: logged |
| `Other(BlockConflict)` | Fork search and rewind; an error during them is fatal | Fatal | Fatal | Not produced |
| Tree divergence (as classified by `is_tree_divergence`) | Recovery ladder when returned by an iteration; fatal when raised inside a handler | Five retries of the same batch, then fatal | Fatal | Not classified; see the next rows |
| `Scan` other than `CommitmentTreeConflict` (for example `PrevHashMismatch`) | Fatal | Fatal | Fatal | Not produced |
| `Other` with any other `SqliteClientError`, including `DivergedCheckpoints` | Fatal | Fatal | Fatal | Fatal, except inside the address service, where it is logged |
| `BatchDecryptorUnavailable` | Fatal | Fatal | Fatal | Not produced |
| `WalletDivergedBelowBirthday` | Fatal | Not produced | Not produced | Not produced |
| `WalletTreeDiverged` | Fatal | Not produced | Not produced | Not produced |

Sources: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824);
[`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126);
[`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347).

While Zebra's state reader has no tip, `snapshot` returns `Unavailable`, which
can fail startup
([Snapshots and height resolution](chain-interface.md#snapshots-and-height-resolution)).
A fatal error ends Zallet with a sync-error prefix and the error's own
message: `SyncError::Other` displays the `SqliteClientError`, so
`DivergedCheckpoints` reports the pool and height, and `RequestedRewindInvalid`
the requested and safe heights; neither receives the repair advice of
`WalletTreeDiverged`
([`zallet-core/src/components/sync/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L39)).

The [symptom table](operations-and-diagnosis.md#symptom-table) gives the
operator's response to `WalletTreeDiverged` and `WalletDivergedBelowBirthday`.

## Volatile state

[Shutdown order and timeouts](startup-and-supervision.md#shutdown-order-and-timeouts)
describes how running tasks are aborted. Each `put_blocks` call and each
`truncate_to_height` call commits or rolls back as one database transaction,
independently of the others. Derived from the source at the baseline: blocks
committed earlier in a failed iteration or batch survive; a committed block
survives a failure of the `update_chain_tip` that follows it; and a failure
after some blocks of a steady-state iteration skips that iteration's
`notify_one`, so requests that those blocks added wait for the next signal.

The [state inventory](data-model.md#state-inventory) gives the effect of a
restart on the boundary, the tree recovery progress, the [sync status](../glossary.md#sync-status), the
scanning keys and the set of seen mempool transactions. The engine also holds:

| State | Owner | At restart |
|---|---|---|
| `prev_tip` | Steady state | Set to the view tip read by `initialize`, which can be below the wallet's stored tip, and which may lack block metadata if the best-effort tip scan failed |
| Shutdown height | Steady state, history recovery | Recomputed by the consensus compatibility check |
| History recovery retry count | History recovery | Reset |
| Queued decryptor requests and pending replies | Batch decryptor | Lost |
| `Notify` permit | Shared | Steady state notifies once at start |

## Where the module comments differ from the code

| Comment | Code |
|---|---|
| The module comment says that steady state handles the region "within 100 blocks of the network chain tip" | After a deep rewind it also applies blocks far below the boundary ([One steady-state iteration](#one-steady-state-iteration)) |
| The module comment says that for steady state "any error will cause Zallet to shut down" | Some errors are retried or recovered from ([Errors](#errors)) |
| The module comment says that history recovery "is active whenever there are unscanned blocks in this region" | The task is spawned unconditionally and polls every 30 s when idle |
| The module comment ties the 100-block region to Zebra's non-finalized state | The value is the literal `100` in `update_boundary`; nothing links it to the backend |
| The module comment ends with an untriaged note that Zebra discards the non-finalized tip on restart | Zallet's own handling of a view behind the wallet is the clamp in `select_initial_scan_range`; upstream, `update_chain_tip` leaves the scan queue unchanged when the tip is below the highest scanned block, and `put_blocks` accepts a block whose hash matches the stored one |
| The comments on `initialize` and `recover_history` say that history recovery operates only on finalized chain state | It can read non-finalized state ([The sync boundary and history recovery](#the-sync-boundary-and-history-recovery)) |
| The doc comment on `ChainView::tree_state_as_of` says that a wrong frontier is committed "without complaint" | One that contradicts stored data is rejected in the same write ([Tree divergence](#tree-divergence-and-the-recovery-ladder)) |
| The comment in `truncate_to_wallet_checkpoint` says that the safe-height retry rewinds further than asked | The retry lands above the target ([Fork location](#fork-location)) |
| The comment on `TREE_RECOVERY_LADDER` says the 288 rung mirrors the upstream anchor retention interval (288) | The upstream default is `AnchorBucketInterval::ZIP_318`, 144 reference blocks |
| The comment in `update_subtree_roots` says that Ironwood notes cannot become spendable without the Ironwood subtree roots | A note in the open shard settles from scanned commitments alone (derived from source; the upstream test `spend_received_ironwood_note` receives and spends one) |
| `zallet-core/Cargo.toml` says the wallet emits `SpendsOfTransparentOutput` with `spend-index` | The variant is `GetSpendingTx` |
| The comment on `sync.lock_threshold` says the default matches the boundary used by the [sync engine](../glossary.md#sync-engine) | Both are 100, but they are separate literals |

Sources: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L17);
[`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L554);
[`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1123);
[`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702);
[`zcash_protocol 0.12.1` `src/zip318.rs` § `ZIP_318`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L641);
[`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30);
[`zcash_client_sqlite 0.24.0` `src/wallet/orchard.rs` § `spend_received_ironwood_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/orchard.rs#L1782);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `GetSpendingTx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L1504);
[`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L905).

## Open questions

1. When the node restarts behind the wallet, is replay of the entire
   already-stored same-chain prefix idempotent?
   [Receive path](data-model.md#receive-path) and
   [Commitment tree storage](data-model.md#commitment-tree-storage) give the
   writes whose replay is established.
2. When the safe-height retry leaves the wallet above a requested fork point,
   the reorganization handlers resume from there without comparing the two.
   What the next iterations then do with the stale blocks between the fork
   point and the resume height was not traced.
3. `DivergedCheckpoints` and `RequestedRewindInvalid` without a safe height,
   raised by a truncation, are not routed to tree recovery and stop Zallet
   with their own diagnostic. The rationale is not recorded.
4. With `spend-index`, `TransactionsInvolvingAddress` requests for ephemeral
   addresses are dropped without `notify_address_checked`, so upstream can
   issue them again on later wakes. Whether that is intended is not recorded.
   Coverage of blocks scanned before a receiver was added, or of blocks not
   scanned at all, was not established.
5. Whether leaving `z_sendfromaccount` outside the sync gate, and
   `z_importviewingkey` without a key reload, is intended is not recorded.

## References

- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_protocol`](../references.md#zcash_protocol)
- [`tokio`](../references.md#tokio)
- [Zebra](../references.md#zebra)
