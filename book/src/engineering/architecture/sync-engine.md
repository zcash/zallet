# The sync engine

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes how the [sync engine](../glossary.md#sync-engine) keeps
the [wallet database](../glossary.md#wallet-database) in step with the
[chain view](../glossary.md#chain-view) of the backing
[full node](../glossary.md#full-node): its tasks and channels, the work done at
startup and on every new block, the handling of
[reorganizations](../glossary.md#reorganization) and of
[tree divergence](../glossary.md#tree-divergence), and the
[sync status](../glossary.md#sync-status) that gates wallet methods. After
reading it, an engineer can predict what the engine does on a given chain
event, which error stops the process, and which state survives a restart.

## Terminology

The page relies on these glossary entries:
[batch decryptor](../glossary.md#batch-decryptor),
[best chain](../glossary.md#best-chain),
[block locator](../glossary.md#block-locator),
[block height](../glossary.md#block-height),
[chain backend](../glossary.md#chain-backend),
[chain tip](../glossary.md#chain-tip),
[connection pool](../glossary.md#connection-pool),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[ephemeral address](../glossary.md#ephemeral-address),
[finalized state](../glossary.md#finalized-state),
[fork point](../glossary.md#fork-point),
[frontier](../glossary.md#frontier),
[fully scanned height](../glossary.md#fully-scanned-height),
[history recovery](../glossary.md#history-recovery),
[Ironwood pool](../glossary.md#ironwood-pool),
[JSON-RPC](../glossary.md#json-rpc),
[keystore](../glossary.md#keystore),
[legacy error code](../glossary.md#legacy-error-code),
[lock threshold](../glossary.md#lock-threshold),
[memo](../glossary.md#memo),
[mempool](../glossary.md#mempool),
[merchant terminal build](../glossary.md#merchant-terminal-build),
[non-finalized state](../glossary.md#non-finalized-state),
[note commitment tree](../glossary.md#note-commitment-tree),
[nullifier](../glossary.md#nullifier),
[Orchard pool](../glossary.md#orchard-pool),
[pay-to-public-key-hash address](../glossary.md#pay-to-public-key-hash-address),
[pay-to-script-hash address](../glossary.md#pay-to-script-hash-address),
[pruning depth](../glossary.md#pruning-depth),
[receiver](../glossary.md#receiver),
[safe mode](../glossary.md#safe-mode),
[Sapling pool](../glossary.md#sapling-pool),
[scan queue](../glossary.md#scan-queue),
[scan range](../glossary.md#scan-range),
[scanning keys](../glossary.md#scanning-keys),
[shard](../glossary.md#shard),
[shielded note](../glossary.md#shielded-note),
[shutdown height](../glossary.md#shutdown-height),
[spend index](../glossary.md#spend-index),
[steady-state sync](../glossary.md#steady-state-sync),
[subtree root](../glossary.md#subtree-root),
[sync boundary](../glossary.md#sync-boundary),
[sync gate](../glossary.md#sync-gate),
[transaction data request](../glossary.md#transaction-data-request),
[transaction ID](../glossary.md#transaction-id),
[tree checkpoint](../glossary.md#tree-checkpoint),
[tree recovery ladder](../glossary.md#tree-recovery-ladder),
[trial decryption](../glossary.md#trial-decryption),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[unspent transaction output](../glossary.md#unspent-transaction-output),
[wallet account](../glossary.md#wallet-account),
[wallet birthday](../glossary.md#wallet-birthday),
[wallet build](../glossary.md#wallet-build),
[wallet rewind](../glossary.md#wallet-rewind),
[Zebra](../glossary.md#zebra).

The protocol objects that the engine maintains (notes, nullifiers, trees,
checkpoints) are described in
[Notes, nullifiers and commitment trees](../protocol/notes-and-trees.md). The
chain interface that the engine reads is described in
[The chain interface](chain-interface.md), and the tables it writes in
[The data model](data-model.md).

## Overview

The engine lives in `zallet-core/src/components/sync.rs` and its submodules.
It is compiled in both the wallet build and the merchant terminal build: the
module declaration carries no build condition
([`zallet-core/src/components.rs` § `sync`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L13)).
Both builds run the engine and publish its status. The JSON-RPC integration
that is specific to the wallet build is the sync gate on wallet methods and the
decryptor handle that those methods use to request a key reload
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
[`zcash_client_backend`](../references.md#zcash_client_backend) wallet traits
(`WalletRead`, `WalletWrite`, `WalletCommitmentTrees`), called on Zallet's
`DbConnection`, which forwards them to the
[`zcash_client_sqlite`](../references.md#zcash_client_sqlite) `WalletDb`; the
engine owns no table of its own.

`WalletSync` is an empty struct with two associated functions:
`build_decryptor`, which builds the batch decryptor so that the JSON-RPC server
can receive a handle before the initial scan, and `spawn`, which runs the
initialization and starts the tasks
([`zallet-core/src/components/sync.rs` § `WalletSync::build_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L144)).
`zallet start` calls them in this order: consensus compatibility check (which
yields the shutdown height), database open, keystore [wallet build],
`build_decryptor`, `status::channel(sync.lock_threshold)`, `JsonRpc::spawn`,
`WalletSync::spawn`
([`zallet-core/src/commands/start.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L173)).
[Startup and supervision](startup-and-supervision.md) describes the whole
sequence.

## Tasks and channels

`WalletSync::spawn` performs these steps, in order
([`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160)):

1. Acquire a pooled database connection and spawn the "Batch decryptor" task.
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
from the chain view (see the task table), the short-lived reply tasks that the
decryptor engine spawns, and the supervisor.*

| Task (spawn name) | Function | Work | Ends |
|---|---|---|---|
| Batch decryptor | `batch_decryptor` | Runs the upstream decryptor engine; reloads scanning keys on request | `Ok` when every handle is dropped; `Err` when a key reload fails |
| Steady state sync | `steady_state` | Applies blocks above the wallet tip, handles reorganizations and tree divergence, streams the mempool | `Ok` when the shutdown-height guard is reached; `Err` on an unrecovered error, including a failure to fetch or decode the block at the shutdown height, which precedes the guard |
| Recover history | `recover_history` | Scans scan-queue ranges below the boundary in batches | Only with `Err` |
| Data requests | `data_requests` | Services the wallet's transaction data requests | Only with `Err` |

Sources: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824),
[`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126),
[`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347),
[`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467).

The objects shared between the tasks:

| Object | Type | Writers | Readers |
|---|---|---|---|
| Decryptor queue | `WalletDecryptorHandle`, a bounded `mpsc` queue of 1000 requests with a `oneshot` reply per request | `initialize`, steady state and history recovery (`queue_block`); the JSON-RPC methods `z_getnewaccount`, `z_recoveraccounts` and `z_importkey` (`reload_keys`) [wallet build] | Batch decryptor |
| Boundary | `Arc<AtomicU32>` | Steady state, with `try_update(SeqCst)` to the maximum of the old and new values | History recovery, with `load(Acquire)` |
| Data-request signal | `Arc<Notify>` | Steady state and history recovery (`notify_one`) | Data requests (`notified`) |
| Status channel | `SyncStatusWriter` over a `tokio::sync::watch` channel | `initialize`, steady state, history recovery | JSON-RPC server (`SyncStatusReader`) |

Each long-lived task holds one connection of the connection pool for the life
of the process. `LONG_LIVED_SYNC_CONNECTIONS` (4) records that count; the
count is not checked by the compiler. With automatic sizing, the pool size is
at least that count plus `MIN_FOREGROUND_CONNECTIONS` (4), so that JSON-RPC
methods are not starved. An explicit `database.max_connections` is passed to
`pool_with_size` as is, without that floor: a value of 4 leaves no connection
for other work once the sync tasks hold theirs, and a smaller value can stall
`WalletSync::spawn` itself
([`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139);
[`zallet-core/src/components/database/connection.rs` § `with_foreground_headroom`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L86);
[`zallet-core/src/components/database.rs` § `max_connections`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L97)).

`zallet start` enters supervision only after `WalletSync::spawn` returns; an
error from `initialize` fails the command before any supervision. The
supervisor then selects over the chain indexer task, the JSON-RPC task and the
four sync tasks. The first task to finish, with `Ok` or `Err`, ends the process
with that task's result; a panic in a task propagates through the `expect` on
its join result. An external shutdown signal, selected first by the outer
`biased` select, can cancel the command instead
([`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50);
[`zallet-core/src/commands.rs` § `biased`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L271)).
Every sync task is therefore essential: an error that a task does not handle
stops Zallet.

## Initialization

`initialize` runs inside `spawn`, after `JsonRpc::spawn` has returned, on the
connection that steady state later uses. With a configured `rpc.bind`, the
endpoint is bound and its serving task spawned by then; with an empty bind
list no server is started
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74)).

1. `steps::update_subtree_roots` fetches the Sapling subtree roots from the
   `Chain` and inserts them from index 0, then does the same for Orchard, then
   for Ironwood. Each insert is its own database transaction, so a failure on
   a later pool leaves the earlier pools updated; the next start fetches every
   list from index 0 again. Any error, including `Unavailable`, fails startup.
   This bulk import, which also records the end height of each completed
   shard, runs only here. Between starts, `put_blocks` stores the shards that
   scanning fills, with their root hashes, in the wallet's tree; their end
   heights are recorded at the next start
   ([`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30);
   [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `put_orchard_subtree_roots`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3987);
   [`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `put_shard_roots`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1204)).
2. Loop:
   1. Take a snapshot and read its tip; an error is fatal.
   2. `update_chain_tip(tip)` on the wallet, then `status.set_tip(tip)`.
   3. Starting boundary = `max(0, tip − 100)` (height subtraction saturates).
   4. Choose a range with `select_initial_scan_range` from
      `suggest_scan_ranges()`: each range is first cut to end at `tip + 1`
      (ranges wholly above the tip are dropped); a `Verify` range is kept
      whole; a range of priority `Historic` or higher is cut to start at the
      boundary; lower priorities are skipped; the first survivor wins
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

The initial scan therefore covers `Verify` ranges and the ranges from the
boundary through the tip, inclusive (101 heights when the tip is at least
100). History below the boundary is left to history recovery.

Derived from the source at the baseline: when the best-effort tip scan fails
with a retryable error, `initialize` still returns the snapshot tip, and steady
state starts with it as `prev_tip` although no block metadata was committed
for it. Steady state applies blocks only when the view tip changes, so an
unchanged node tip does not cause that block to be scanned again, and
`getwalletstatus` cannot report a wallet tip until it is
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L416)).

The upstream `update_chain_tip` decides which ranges exist. It does nothing
below Sapling activation or when the new tip is below the highest scanned
block. Otherwise it writes up to two ranges
([`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `update_chain_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L1009)):

| Range | Condition | Priority and extent |
|---|---|---|
| Shard range | Shard metadata exists and the lowest last-shard end height among the pools is below the new tip | `ChainTip`, from that height (or the birthday, if higher) to the tip |
| Tip entry | No block scanned, no birthday (no account) | `Ignored`, from Sapling activation to the tip |
| Tip entry | No block scanned, a birthday | `Historic`, from the birthday to the tip |
| Tip entry | Blocks scanned, no shard range | `Historic`, above the highest scanned block |
| Tip entry | Blocks scanned, highest scanned block above the stable height (`tip − PRUNING_DEPTH`) | `ChainTip`, above the highest scanned block |
| Tip entry | Blocks scanned, highest scanned block at or below the stable height | `Verify`, at most `VERIFY_LOOKAHEAD` blocks above the highest scanned block and capped at the stable height; empty when the highest scanned block is the stable height |

It then calls `mark_anchor_priority_window`, which, when the wallet has a
birthday, gives `Anchor` priority to the ranges in the window from
`max(tip − PRUNING_DEPTH + 1, birthday)` to the tip whose priority is above
`Scanned` and below `Anchor`; `Ignored`, `Scanned` and `Verify` ranges keep
their priority
([`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `mark_anchor_priority_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L185)).
[The data model](data-model.md) describes the scan queue.

Derived from the source at the baseline: a wallet with no account has no
birthday, so the fully scanned height is `None` and the status stays
`CatchingUp`. Its scan queue is not only an `Ignored` range: after
`update_subtree_roots` has stored shard metadata, `update_chain_tip` also
writes a `ChainTip` shard range, which `ChainTip` priority keeps over
`Ignored`. `initialize` can therefore select and scan blocks with no keys.
The tip-only fallback runs only when no range is selected, the tip is above 0
and the wallet has no metadata at the tip
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `fully_scanned_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3891)).

## One steady-state iteration

Steady state starts with `prev_tip` set to the tip that `initialize` returned
and calls `notify_one` once so that requests left from a previous run are
served. It then repeats `steady_state_iteration`
([`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)).

![Activity diagram of one steady-state iteration: snapshot and tip; if the tip changed, raise the boundary, publish the tip, locate the fork point, rewind if the fork point differs from prev_tip, then scan each block to the tip and notify the data-requests task; stop at the shutdown height; publish the fully scanned height, mark the tip reached and end recovery; then stream the mempool or sleep 500 ms.](../diagrams/a6-steady-state.svg)

*Figure A6-2. One steady-state iteration with its guards and assertions.
Omits: the error branch, shown in Figure A6-4, and the logging.*

Notes on the iteration:

- "Tip changed" compares both height and hash (`ChainBlock` derives
  `PartialEq`).
- Blocks are applied one at a time, each in its own `put_blocks` transaction,
  followed by `update_chain_tip(height)` in a separate transaction, and only
  then is `prev_tip` advanced. That call does not lower the wallet's
  scan-queue tip (the highest range end minus one), which can already be
  ahead of the applied block: set by `initialize` from the node tip, by a
  previous run, or by `store_decrypted_tx`, which extends it to a mined
  transaction's height
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712);
  [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2901)).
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
- Three assertions guard the iteration: the fork point is at or below the view
  tip, a reorganization fork point is below `prev_tip`, and each streamed block
  is at `prev_tip + 1`. A failed assertion panics the task; the panic does not
  reach the error branch of `steady_state`.
- `set_fully_synced`, `mark_tip_reached` and `end_recovery` run when the
  iteration reaches its normal fall-through after the block loop and the
  shutdown-height check, whether the tip changed or not. They run before the
  mempool stream is acquired; an error returned earlier in the iteration skips
  them.
- An established Zebra mempool stream ends when the tip changes; see
  [Mempool](#mempool).
- `steady_state` resets the tree recovery counter after an iteration only once
  the wallet tip rises above the height at which the divergence was first
  seen.

Sources: [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956);
[`zallet-core/src/components/sync.rs` § `TreeRecovery::note_progress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L631).

[End-to-end traces](end-to-end-traces.md) follows one received note through
this iteration to a balance.

## The sync boundary and history recovery

The boundary is `max(boundary, tip − 100)`, where the subtraction saturates at
0. `initialize` sets it to `max(0, tip − 100)`, and only steady state raises
it, so it never decreases while the process runs
([`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282)).

History recovery
([`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126)):

1. Load the boundary. Take the first range of `suggest_scan_ranges()`
   (highest priority first, then highest end) that survives being cut to end
   below the boundary (the boundary block itself belongs to the initial scan).
   If none survives, wait for the next 30-second tick and repeat.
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

The waits give a repair that steady state starts on its own, from an error in
its own iteration, time to happen. Derived from the source at the baseline: a
divergence that only history recovery meets can exhaust the five retries and
stop the process without steady state attempting a rewind.

`steps::scan_blocks` first cuts the range to end below the shutdown height,
returning `Break` without scanning if nothing remains. It then collects the
predecessor tree state and the blocks of the range from one snapshot before it
queues anything for decryption, so a stream error such as `ViewExpired`
discards the whole batch; a stream that ends cleanly but early yields the
blocks received so far. It writes them with one `put_blocks` call, in one
database transaction, and returns `Break` if it cut the range at the shutdown
height. When the view has no tree state at `start − 1` (the predecessor is
above the view tip), the range is skipped with `Continue`
([`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134)).
A range that returns `Continue` without progress is selected again at once:
history recovery waits for the 30-second tick only when no range survives.

History recovery treats a `BlockConflict` as fatal: its comment states that it
operates on finalized chain state and does not handle reorganizations. It
selects work by the boundary alone and makes no finality query. The Zebra
backend serves a height by height only at or below `tip − 1000`
(`MAX_REORG_DEPTH`) of the captured view, and above that reads by hash from
the non-finalized chain, so a history batch between those heights uses
non-finalized state
([`backends/zebra/src/chain.rs` § `MAX_REORG_DEPTH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L55)).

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
2. Ask the view: `find_fork_point(locator)`. A result is the fork point: the
   highest locator entry on the best chain. The `ChainView` contract specifies
   the view's best chain. The Zebra backend sends `FindForkPoint` to its state
   service without the view's captured hash, and the service answers from its
   best chain at the time of the request, which a concurrent tip change can make
   differ from the captured view
   ([`backends/zebra/src/chain.rs` § `find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L313);
   [`zebra-state 22.0.0` `src/service/read/find.rs` § `find_fork_point`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/read/find.rs#L600)).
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

1. `truncate_to_height(target)`. Upstream selects the highest height at or
   below the target that every pool tree can be truncated to and that has a
   stored block
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574)).
2. When no such height exists, upstream returns
   `RequestedRewindInvalid { safe_rewind_height }` with the minimum shared
   checkpoint height, which is then necessarily above the target. On
   `Some(s)`, Zallet logs a warning and truncates to `s`; any other error is
   returned. The code comment calls this rewinding further than asked; derived
   from the source at the baseline, the wallet instead stays above the
   requested height.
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
committed, so the database rewind and the status change are separate steps. A
gated JSON-RPC method checks the status once, at entry; one admitted before
`begin_recovery` continues while the recovery runs. Sources:
[`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824);
[`zallet-core/src/components/sync/error.rs` § `PutBlocksError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L87).
What the truncation removes and keeps is listed in
[The data model](data-model.md); in brief, scan-queue ranges, blocks and tree
state above the height are removed, transactions above it are marked unmined,
and received and sent notes are kept.

## Tree divergence and the recovery ladder

A tree divergence means that the wallet's note commitment tree disagrees with
the chain data, which can happen without a reorganization. The tree-size check
in `put_blocks` is circular in Zallet's usage, because the block metadata is
built from the same frontier that the chain view returns, so a wrong frontier
passes it
([`zallet-core/src/components/chain.rs` § `ChainView::tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654)).
The frontier is then inserted into the shard tree, which merges it with the
stored shard and checks it against the tree cap, and a checkpoint is added,
which is checked against a stored checkpoint of the same height. A wrong
frontier that contradicts stored data is therefore rejected in the same
write; one that no stored data contradicts is committed and surfaces later as
a conflict
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `update_tree`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137);
[`shardtree 0.8.2` `src/lib.rs` § `insert_frontier_nodes`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L727);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796)).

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
([`zallet-core/src/components/sync.rs` § `tree_recovery_does_not_reset_below_the_high_water_mark`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1601)).

![Activity diagram of the error branch of steady_state: a retryable error sleeps 200 ms; a BlockConflict at height h locates the fork point from h minus 1, through the block locator and then a 10-block walk to the birthday, rewinds and begins recovery; a tree divergence asks next_depth for a ladder depth, rewinds and begins recovery, or fails with WalletTreeDiverged; any other error ends the task; a note states that an error from a helper inside either handler ends the task.](../diagrams/a6-recovery.svg)

*Figure A6-4. Reorganization and tree recovery in the error branch of
`steady_state`. Any error returned by a helper inside a handler ends the task.
Omits: the retry at the safe rewind height inside
`truncate_to_wallet_checkpoint`, and the live reorganization path, which is in
Figure A6-2.*

## Batch decryption and scanning keys

The batch decryptor is `zcash_client_backend::sync::decryptor` with its
default settings: queue of 1000 requests and batch threshold of 200 outputs
per pool. The first request after a flush arms one shared 500 ms deadline;
later requests do not postpone it. A pool's batch runs earlier when it reaches
the threshold, and a key reload flushes pending work at once
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `idle_flush_pending`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L417);
[`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `DEFAULT_QUEUE_SIZE`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L23);
[`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `DEFAULT_BATCH_SIZE_THRESHOLD`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L55)).
For each queued block the engine runs trial decryption of every Sapling output
and every Orchard and Ironwood action with the current scanning keys on the
global thread pool, and answers the request with the results and the keys it
used
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `Engine::run`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L354)).
`scan_block` and `scan_blocks` pass those keys to `full::scan_block`, so a block
is always scanned with the keys that decrypted it.

The scanning keys are built by the reload closure that Zallet passes to
`Engine::run`: it reads every stored account unified full viewing key that is
not null and calls `ScanningKeys::from_account_ufvks`, which derives keys for
the pool components present in each key. The same Orchard keys serve both the
Orchard and the Ironwood pool
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_unified_full_viewing_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2050);
[`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467);
[`zcash_client_backend 0.26.0` `src/scanning.rs` § `ScanningKeys::from_account_ufvks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L374)).

The keys are reloaded at engine start and on each `reload_keys` request. A
reload is ordered in the queue: blocks queued earlier use the old keys
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `reload_keys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L271)).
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
enhanced transactions see it at once, because `decrypt_and_store_transaction`
reads the viewing keys from the database on every call
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `decrypt_and_store_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L291)).

A failure of the reload closure ends the engine with `Err`, which ends the
batch decryptor task and the process. A block request after the engine has
stopped fails with `BatchDecryptorUnavailable`.

Transparent outputs are not decrypted. `scan_blocks` and `scan_block` read the
wallet's transparent receiver map once per call; `full::scan_block` matches
legacy transparent outputs with a recognizable address against it, and also
records transparent outputs of a transaction that the wallet funded whose
recipient is outside the wallet
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `detect_wallet_transparent_outputs`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1295));
spends of tracked outputs and notes are found by [outpoint](../glossary.md#outpoint) and nullifier in
`full::scan_block`
([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238)).
[Transparent value](../protocol/transparent.md) describes transparent spend
detection.

## Transaction data requests

`data_requests` waits on the signal, takes a snapshot, reads
`transaction_data_requests()` and, if the list is not empty, reads the view
tip and services each request
([`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)).
An error from the snapshot, from `transaction_data_requests` or from the tip
read is fatal. `Notify` keeps at most one permit, so signals sent while the
task is busy coalesce into one wake. The task is spawned without the shutdown
height: unlike block scanning and steady-state mempool ingestion, it has no
height guard and runs until it is cancelled.

The signal is sent when steady state starts, after each batch of applied
blocks, after each mempool transaction, and after each history-recovery batch.
Upstream returns no request while the wallet has no chain tip
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1859)).

| Variant | Build | Service | On error |
|---|---|---|---|
| `GetStatus(txid)` | all | Skip a null transaction ID. `view.get_transaction_status` → `set_transaction_status` | `InvalidData` is fatal; other chain errors are logged and retried at the next wake; a database error is fatal |
| `Enhancement(txid)` | all | Skip a null transaction ID. `view.get_transaction`: found → `decrypt_and_store_transaction(tx, mined_height)`; not found → `set_transaction_status(TxidNotRecognized)`, which upstream treats as completing the enhancement and deletes the enhancement request | As for `GetStatus` |
| `TransactionsInvolvingAddress(r)` | `spend-index` | Ignored | None |
| `TransactionsInvolvingAddress(r)` | without `spend-index` | `service_address_request`: legacy (P2PKH, P2SH) receivers only; compare `get_address_unspent_outpoints` with the wallet's eligible outputs at the address (the spendable-output query, which still filters by value, [confirmations](../glossary.md#confirmation) and [coinbase maturity](../glossary.md#coinbase-maturity) with `LockFilter::Unfiltered`); only if one of them is missing from the chain's set, fetch `get_address_tx_ids` over the range and store each transaction that `get_transaction` returns, skipping the others; then attempt `notify_address_checked(request, end − 1)`, which upstream rejects when an explicit range end was clamped to the view tip | Every error, chain or database, is logged and the request is retried at the next wake; transactions stored before the error stay committed |
| `GetSpendingTx(outpoint)` | `spend-index` | `view.outpoint_spend_status`: `Unspent` → `notify_output_verified_unspent(outpoint, view_tip)`; `SpentBy(txid)` → `get_transaction`: found → `decrypt_and_store_transaction`, not found → nothing, and the request stays outstanding; `SpentSpenderUnknown` → nothing, retried later | Every status query error, including `InvalidData`, is logged; every chain error from `get_transaction` after `SpentBy` is fatal; a database error is fatal |

Sources: [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347);
[`zallet-core/src/components/sync.rs` § `service_address_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1281);
[`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `notify_address_checked`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3396).

The `spend-index` feature is off by default in `zallet-core` and forwards to
`zcash_client_sqlite/spend-index`; the Zebra backend package enables it by
default
([`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188);
[`backends/zebra/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62)).
The Zebra backend implements `outpoint_spend_status`, which reads spentness
from the node's set of unspent transaction outputs and the spender from its
spend index, and does not implement the two address methods
([`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590)).
The shipped Zebra build therefore does not compile the path without
`spend-index`. Unit tests cover its range calculation
(`address_request_bounds`); no test was found that executes
`service_address_request`.

Every wallet transaction that a block scan finds is queued for enhancement by
upstream `put_blocks` unless its raw bytes are already stored, so the data
requests task fetches it again by transaction ID to store the memo, the
outgoing data and the raw transaction
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359)).
Mempool and enhancement transactions go through
`decrypt_and_store_transaction`, not through the batch decryptor; a TODO
refers to zcash/zallet#477.

## Mempool

When an iteration reaches its normal fall-through after the block loop,
steady state asks the view for a mempool stream; an error from that request
is returned from the iteration. Each transaction that the stream yields is
passed to `decrypt_and_store_transaction(params, db, tx, None)` and followed
by `notify_one`. Upstream stores a transaction only when it involves the
wallet; for an unrelated transaction it writes no transaction row and only
deletes any retrieval request for it
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L988)).
With no stream (the tip changed since the snapshot, or the backend has none),
the task sleeps
500 ms, after a `yield_now` if the tip changed in this iteration
([`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)).
No mempool stream is read once the view tip is at or above the shutdown
height.

The Zebra backend returns no stream when the node tip already differs from
the view's; an error reading that tip is returned. An established stream
first yields the transactions buffered from its last poll, then waits for the
next one-second tick and reads the node tip: a changed hash, a missing tip or
a failed read ends the stream cleanly. Otherwise it lists the mempool (a
failed list is retried at the next tick) and, for each transaction ID not yet
in the stream's seen set, adds it to the set before fetching and decoding it.
A failed fetch or decode skips the transaction and leaves its ID in the set,
so that stream does not attempt it again. The seen set lasts for one stream;
a new stream starts with an empty set, possibly at the same tip, and polling
can miss intermediate tips
([`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437)).
Derived from the source: a relevant transaction that stays in the mempool
across streams is stored again each time a new stream yields it.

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
Because `end_recovery` and `mark_tip_reached` run on the fall-through of the
block loop, a block stream that ends early also clears `Recovering` and sets
`tip_reached` (see [One steady-state iteration](#one-steady-state-iteration)).

![State machine of SyncStatus: the channel starts in CatchingUp; CatchingUp becomes Synced when the tip has been reached and the fully scanned height is within lock_threshold of the tip; Synced returns to CatchingUp when the lag exceeds lock_threshold; begin_recovery moves either state to Recovering; end_recovery leaves Recovering for Synced or CatchingUp according to the same guard.](../diagrams/a6-sync-status.svg)

*Figure A6-3. `SyncStatus` as a reader can observe it after the signal writes,
with the result of the wallet-build `ensure_available` in each state. Omits:
the writers of each signal, listed in the table above.*

The sync gate is `SyncStatusReader::ensure_available` [wallet build]
([`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131)):

| Status | Result |
|---|---|
| `Synced` | `Ok` |
| `CatchingUp` | Legacy error code −10 (`ClientInInitialDownload`), "Wallet is still catching up (N blocks behind the chain tip)…", where N is `tip − fully_synced`, or `tip` when the fully scanned height is `None` |
| `Recovering` | Legacy error code −2 (`ForbiddenBySafeMode`), "Wallet is recovering from a chain reorganization (rolled back to H)…" |

These wallet methods call `ensure_synced`, which calls `ensure_available`, once,
before any other work; a method admitted before a rewind begins runs to
completion
([`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047)):
`z_getbalances`, `z_getbalanceforaccount`, `z_gettotalbalance`,
`z_listunspent`, `z_getnotescount`, `z_sendmany`, `z_shieldcoinbase`,
`pczt_create` and `pczt_extract`. No other method is gated; in particular
`z_sendfromaccount` is not. `getwalletstatus`, available in both builds,
reports `locked = true` whenever the status is not `Synced`
([`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L116)).
[The JSON-RPC interface](json-rpc.md) describes the error codes.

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
| `MIN_FOREGROUND_CONNECTIONS` | 4 | Pooled connections kept for other work under automatic pool sizing; not applied to an explicit `database.max_connections` | [`zallet-core/src/components/database/connection.rs` § `MIN_FOREGROUND_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L64) |
| `sync.recover_batch_size` | 1000 (configurable, greater than 0) | Blocks per history-recovery batch | [`zallet-core/src/config.rs` § `recover_batch_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L913) |
| `sync.lock_threshold` | 100 (configurable, 0 allowed) | Largest lag of the fully scanned height behind the tip that counts as synced | [`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921) |
| `DEFAULT_QUEUE_SIZE` (upstream) | 1000 | Capacity of the decryptor queue | [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `DEFAULT_QUEUE_SIZE`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L23) |
| `DEFAULT_BATCH_START_DELAY` (upstream) | 500 ms | Shared flush deadline armed by the first request after a flush | [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `DEFAULT_BATCH_START_DELAY`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L27) |
| `DEFAULT_BATCH_SIZE_THRESHOLD` (upstream) | 200 | Outputs per pool that trigger a batch run | [`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `DEFAULT_BATCH_SIZE_THRESHOLD`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L55) |
| `PRUNING_DEPTH` (upstream) | 100 | Depth of per-block tree checkpoints; the `Anchor` window | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `PRUNING_DEPTH`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L216) |
| `VERIFY_LOOKAHEAD` (upstream) | 10 | Maximum length of the `Verify` range queued by `update_chain_tip`; the range is capped at the stable height and can be empty | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `VERIFY_LOOKAHEAD`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L219) |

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

The Zebra backend's `snapshot` returns `Unavailable` when its state reader has
no tip yet, so that condition is fatal wherever the table marks a `snapshot`
error fatal
([`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204)).
A fatal error ends Zallet with a sync-error prefix and the error's own
message: `SyncError::Other` displays the `SqliteClientError`, so
`DivergedCheckpoints` reports the pool and height, and `RequestedRewindInvalid`
the requested and safe heights; neither receives the repair advice of
`WalletTreeDiverged`
([`zallet-core/src/components/sync/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L39)).

Steady state also returns `Ok(())` when it reaches the shutdown height. The
block at that height is streamed, and so fetched and decoded, before
`steps::scan_block` checks the guard, so an error there ends the task with
`Err` instead
([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L237)). The
supervisor treats that as the end of an essential task and stops Zallet,
after the warning `warn-init-consensus-divergence-reached`.
[Operations and diagnosis](operations-and-diagnosis.md) covers the operator's
response to each fatal error.

## Volatile state

When a supervised task finishes, the supervisor requests the abort of the
remaining tasks and does not join them; there is no drain. A running task
observes the abort when it next yields; synchronous database work, such as
`put_blocks` inside `block_in_place`, can finish first. Each `put_blocks` call
and each `truncate_to_height` call commits or rolls back as one database
transaction, independently of the others. Derived from the source at the
baseline: blocks committed earlier in a failed iteration or batch survive; a
committed block survives a failure of the `update_chain_tip` that follows it;
a failure after some blocks of a steady-state iteration skips that
iteration's `notify_one`, so requests that those blocks added wait for the
next signal; and a startup subtree-root import that fails on a later pool
keeps the earlier pools' roots. The following state lives only in memory and
is rebuilt at the next start.

| State | Owner | At restart |
|---|---|---|
| `prev_tip` | Steady state | Set to the view tip read by `initialize`, which can be below the wallet's stored tip, and which may lack block metadata if the best-effort tip scan failed |
| Boundary | Steady state, history recovery | `max(0, tip − 100)` from the new tip |
| `TreeRecovery { attempts, high_water }` | Steady state | Reset: the ladder starts again at 1 |
| History recovery retry count | History recovery | Reset |
| `SyncSignals` | Status channel | `tip = 0`, `fully_synced = None`, `tip_reached = false`, `recovering = None`: `CatchingUp`, even for a wallet that was `Recovering` |
| Decryptor queue, scanning keys, batch runners | Batch decryptor | A new empty queue; keys reloaded from the viewing keys in the database; new runners. Queued requests and pending replies are lost |
| `Notify` permit | Shared | Steady state notifies once at start |
| Set of seen mempool transactions | Zebra backend stream | Empty |

The durable state that the engine reads back (blocks, trees and checkpoints,
scan queue, transactions, notes, the retrieval queue) is listed with the
effect of a reorganization, a restart and `repair truncate-wallet` in
[The data model](data-model.md).

## Where the module comments differ from the code

| Comment | Code |
|---|---|
| The module comment says that steady state handles the region "within 100 blocks of the network chain tip" | Steady state applies the streamed blocks above `prev_tip`, including blocks far below the boundary after a deep rewind |
| The module comment says that for steady state "any error will cause Zallet to shut down" | Steady state retries `Unavailable` and `ViewExpired`, recovers from `BlockConflict` and from tree divergence |
| The module comment says that history recovery "is active whenever there are unscanned blocks in this region" | The task is spawned unconditionally and polls every 30 s when idle |
| The module comment ties the 100-block region to Zebra's non-finalized state | The value is the literal `100` in `update_boundary`; nothing links it to the backend |
| The module comment ends with an untriaged note that Zebra discards the non-finalized tip on restart | Zallet's own handling of a view behind the wallet is the clamp in `select_initial_scan_range`; upstream, `update_chain_tip` leaves the scan queue unchanged when the tip is below the highest scanned block, and `put_blocks` accepts a block whose hash matches the stored one |
| The comments on `initialize` and `recover_history` say that history recovery operates only on finalized chain state | History recovery selects by the boundary alone; the Zebra backend reads by hash from non-finalized state above `tip − 1000` |
| The doc comment on `ChainView::tree_state_as_of` says that a wrong frontier is committed "without complaint" | Shard-tree insertion and checkpoint storage reject a frontier that contradicts stored data in the same write |
| The comment in `truncate_to_wallet_checkpoint` says that the safe-height retry rewinds further than asked | The safe height is returned only when no height at or below the target qualifies, so the retry lands above the target |
| The comment on `TREE_RECOVERY_LADDER` says the 288 rung mirrors the upstream anchor retention interval (288) | The upstream default is `AnchorBucketInterval::ZIP_318`, 144 reference blocks |
| `zallet-core/Cargo.toml` says the wallet emits `SpendsOfTransparentOutput` with `spend-index` | The variant is `GetSpendingTx` |
| The comment on `sync.lock_threshold` says the default matches the boundary used by the sync engine | Both are 100, but they are separate literals |

Sources: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L17);
[`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L554);
[`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1123);
[`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702);
[`zcash_protocol 0.12.1` `src/zip318.rs` § `ZIP_318`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L641);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `GetSpendingTx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L1504);
[`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L905).

## Open questions

1. When the chain view is behind the wallet's stored tip at startup (for
   example after the node lost its non-finalized state), steady state starts
   from the lower view tip and later applies blocks over heights that the
   wallet already holds. A replayed block with the stored hash passes the
   hash check and goes through the regular write path: block metadata and
   received notes with their positions are upserted, and an identical
   checkpoint is accepted, while a different checkpoint is a conflict
   ([`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796)).
   Whether every other write in that path leaves the wallet unchanged was not
   established.
2. When the safe-height retry leaves the wallet above a requested fork point,
   the reorganization handlers resume from there without comparing the two.
   What the next iterations then do with the stale blocks between the fork
   point and the resume height was not traced.
3. `DivergedCheckpoints` and `RequestedRewindInvalid` without a safe height,
   raised by a truncation, are not routed to tree recovery and stop Zallet
   with their own diagnostic. The rationale is not recorded.
4. With `spend-index`, `TransactionsInvolvingAddress` requests for ephemeral
   addresses are dropped without `notify_address_checked`, so upstream can
   issue them again on later wakes. A scanned legacy output that pays an
   ephemeral receiver already in the receiver map read for that scan is
   recognized: the map includes cached ephemeral receivers
   ([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_receiver_accounts`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L4277)).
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
