# The chain interface

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page specifies the seam between the wallet and its source of chain data:
the traits `ChainFactory`, `ChainRuntime`, `Chain` and `ChainView`, their
value and error types, and the contract of every method. It then describes the
[Zebra](../glossary.md#zebra) backend, including which read is served from which source and how far
each read is actually pinned to its snapshot. After reading it an engineer can
call the interface correctly, predict its behaviour across a tip change, and
implement another backend.

## Terminology

The page relies on these glossary entries:
[chain backend](../glossary.md#chain-backend),
[chain view](../glossary.md#chain-view),
[chain tip](../glossary.md#chain-tip),
[best chain](../glossary.md#best-chain),
[reorganization](../glossary.md#reorganization),
[full node](../glossary.md#full-node),
[zebrad](../glossary.md#zebrad),
[read-state service](../glossary.md#read-state-service),
[finalized state](../glossary.md#finalized-state),
[non-finalized state](../glossary.md#non-finalized-state),
[mempool](../glossary.md#mempool),
[fork point](../glossary.md#fork-point),
[block locator](../glossary.md#block-locator),
[treestate](../glossary.md#treestate),
[note commitment tree](../glossary.md#note-commitment-tree),
[frontier](../glossary.md#frontier),
[subtree root](../glossary.md#subtree-root),
[spend index](../glossary.md#spend-index),
[unspent transaction output](../glossary.md#unspent-transaction-output),
[transaction ID](../glossary.md#transaction-id),
[network upgrade](../glossary.md#network-upgrade),
[consensus branch ID](../glossary.md#consensus-branch-id),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[backend binary](../glossary.md#backend-binary),
[sync engine](../glossary.md#sync-engine),
[JSON-RPC](../glossary.md#json-rpc),
[cookie authentication](../glossary.md#cookie-authentication),
[activation height](../glossary.md#activation-height),
[Sapling pool](../glossary.md#sapling-pool),
[Orchard pool](../glossary.md#orchard-pool),
[transparent address](../glossary.md#transparent-address),
[wallet build](../glossary.md#wallet-build),
[scan range](../glossary.md#scan-range),
[steady-state sync](../glossary.md#steady-state-sync),
[history recovery](../glossary.md#history-recovery),
[transaction data request](../glossary.md#transaction-data-request),
[wallet birthday](../glossary.md#wallet-birthday),
[Zcash network](../glossary.md#zcash-network),
[data directory](../glossary.md#data-directory),
[wallet database](../glossary.md#wallet-database),
[launcher](../glossary.md#launcher).

## The seam

The rest of the wallet reads chain data only through four traits in
`zallet-core`. Each backend implements them in its own Cargo workspace under
`backends/` and ships as its own backend binary
([`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47)).
The only backend at the baseline is the Zebra backend, `zallet-zebra`.

| Trait | Role | Dispatch | Source |
|---|---|---|---|
| `ChainFactory` | Constructs the backend from the configuration, at most once per command: `migrate-zcashd-wallet --no-scan` and `import-address --no-rescan` skip construction ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `no_scan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L77); [`zallet-core/src/commands/import_address.rs` § `no_rescan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L85)). | static; implemented by a unit struct (`ZebraBackend`) | [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47) |
| `ChainRuntime` | The object-safe boundary through which commands reach the registered backend. A blanket implementation covers every `ChainFactory`, so the concrete `Chain` type never crosses it: the chain-dependent body of a command is dispatched through it once. Configuration checking also calls `backend_name()` through it when the loaded file names a backend ([`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)). | `&'static dyn ChainRuntime` | [`zallet-core/src/components/chain.rs` § `ChainRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L78) |
| `Chain` | A handle to the source. Cheap to clone; clones share the source. Serves reads that are not tied to a tip, submission, and snapshots. | generic parameter `C: Chain` | [`zallet-core/src/components/chain.rs` § `Chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L141) |
| `ChainView` | A chain view: reads as of the tip that `Chain::snapshot` captured. | associated type `Chain::View` | [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622) |

![Class diagram of the chain seam: the four traits as interfaces, the Zebra backend types that implement them, the internal ChainReader trait, and the value and error types the traits return.](../diagrams/a5-traits.svg)

*Figure A5-1. Traits and types of the chain interface. Shows the method names
of the four public traits with their success values, the error type of each
trait, the Zebra implementations, and the internal `ChainReader` trait as a
collapsed dependency (its requests are in the table under
[Data sources](#data-sources)). Omits the trait bounds (listed under
[Adding a backend](#adding-a-backend)), the test doubles, and the types of
`zcash_primitives` and `zcash_client_backend` (`Block`, `BlockHeader`,
`Transaction`, `ChainState`, `CommitmentTreeRoot`, `TransactionStatus`).*

How the registered backend is reached at startup is described on
[Startup and supervision](startup-and-supervision.md).

## Traits

### `ChainFactory`

| Item | Contract | Source |
|---|---|---|
| `type Chain: Chain` | The backend handle the factory constructs. | [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47) |
| `const NAME: &'static str` | The backend name, as written in the configuration's top-level `backend` key. Nonempty, `a-z`, `0-9` and `-` only; by convention the binary is `zallet-<NAME>`. Zebra: `"zebra"`. | [`zallet-core/src/components/chain.rs` § `NAME`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L56) |
| `build(&self, &ZalletConfig) -> impl Future<Output = Result<(Self::Chain, TaskHandle), Error>> + Send` | The trait documentation obliges a factory to return `Ok` only when discovery found every service and capability the complete `Chain` contract needs, and to reject a partial composition with an initialization error. The guarantee covers the shape of the composition, not later availability; individual reads can still fail. Consensus compatibility is checked separately, after `build`. `start` supervises the returned `TaskHandle` as an ongoing task; the import commands hold it without supervision. What the Zebra factory actually checks is listed under [Construction](#construction). | [`zallet-core/src/components/chain.rs` § `build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L67) |

### `ChainRuntime`

| Method | Build condition | Blanket implementation calls | Source |
|---|---|---|---|
| `backend_name()` | all | `F::NAME` | [`zallet-core/src/components/chain.rs` § `backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L111) |
| `run_start()` | all | `StartCmd::run_with(self)` | [`zallet-core/src/components/chain.rs` § `run_start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L115) |
| `run_migrate_zcashd_wallet(cmd)` | `zallet_build = "wallet"` and feature `zcashd-import` | `MigrateZcashdWalletCmd::run_with(self)` | [`zallet-core/src/components/chain.rs` § `run_migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L121) |
| `run_import_address(cmd)` | `zallet_build = "wallet"` and feature `transparent-key-import` | `ImportAddressCmd::run_with(self)` | [`zallet-core/src/components/chain.rs` § `run_import_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L130) |

The three `run_*` methods return a `BoxFuture<Result<(), Error>>`. A command that needs the
chain therefore adds one method here and one blanket arm.

### `Chain`

"Live" in the last column means that the result reflects the source at the
time of the call, not a captured tip.

| Method | Input | Output | Error type | Tip | Source |
|---|---|---|---|---|---|
| `params()` | — | `&Network`: the network this build expects, used for the activation heights of the consensus compatibility check | — | — | [`zallet-core/src/components/chain.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L147) |
| `reported_upgrades()` | — | `Vec<ReportedUpgrade>`: the network upgrades the node reports | `Error` (not `ChainError`) | live | [`zallet-core/src/components/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L153) |
| `broadcast_transaction(&Transaction)` | a transaction | `()` | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `broadcast_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L157) |
| `get_sapling_subtree_roots()` | — | `Vec<CommitmentTreeRoot<sapling::Node>>`, in index order | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_sapling_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L163) |
| `get_orchard_subtree_roots()` | — | `Vec<CommitmentTreeRoot<MerkleHashOrchard>>`, in index order | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_orchard_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L168) |
| `get_ironwood_subtree_roots()` | — | `Vec<CommitmentTreeRoot<MerkleHashOrchard>>`, in index order. The [Ironwood pool](../glossary.md#ironwood-pool) shares the Orchard node type. The trait documentation says that without these roots received Ironwood notes stay pending; scanning also builds the tree from frontiers and block commitments, and an upstream test selects scanned Ironwood notes as spendable with no subtree roots inserted, so the roots matter where the wallet lacks the tree data for a [witness](../glossary.md#witness) ([`zcash_client_sqlite 0.24.0` `src/wallet/orchard.rs` § `ironwood_received_note_id_carries_the_ironwood_pool`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/orchard.rs#L2537)). | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_ironwood_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L179) |
| `snapshot()` | — | `Self::View`. Contract: every read through the view reflects one fixed chain history for the life of the view. | `ChainError` | captures the tip | [`zallet-core/src/components/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L189) |

### `ChainView`

The trait documents a view as "a consistent, reorg-immune view of the chain as
of a fixed tip" and states that "a sequence of reads through one `ChainView` is
mutually consistent"; that view-wide contract covers every method. A method
that returns `Option` reports an absent item as `Ok(None)`. Other methods have
their own representation of absence: an unknown transaction status is
`TxidNotRecognized`, a stream ends, an address query returns an empty
collection, and a snapshot of a source with no tip is `Unavailable`. The column
"Pinned (trait)" states what the method documentation adds to the view-wide
contract; what the Zebra backend delivers is in
[Snapshot consistency](#snapshot-consistency)
([`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622)).

| Method | Build condition | Input | Output | Pinned (trait) | Source |
|---|---|---|---|---|---|
| `tip()` | all | — | `ChainBlock` of the view | yes | [`zallet-core/src/components/chain.rs` § `ChainView::tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L624) |
| `find_fork_point(&BlockLocator)` | all | the caller's locator | the most recent locator entry on the view's best chain, or `None`. Steady-state sync accepts the result as the fork point and asserts that its height is at or below the captured tip ([`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510)), so a result above the view's tip panics the task | yes | [`zallet-core/src/components/chain.rs` § `find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L629) |
| `tree_state_as_of(height)` | all | a height | `ChainState` with the final Sapling, Orchard and Ironwood frontiers at `height`, or `None` above the tip. MUST NOT substitute a placeholder frontier for one it could not read; an unreadable tree at or after the pool's activation is `Unavailable`. | yes | [`zallet-core/src/components/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654) |
| `get_block_header(height)` | all | a height | `BlockHeader`, or `None` above the tip | yes | [`zallet-core/src/components/chain.rs` § `get_block_header`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L660) |
| `get_block(height)` | all | a height | `Block`, or `None` above the tip | yes | [`zallet-core/src/components/chain.rs` § `get_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L666) |
| `stream_blocks_to_tip(start)` | all | a start height | `BoxStream` (not a future) of `Result<Block, ChainError>` from `start` to the tip, inclusive | yes | [`zallet-core/src/components/chain.rs` § `stream_blocks_to_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L672) |
| `stream_blocks(&Range)` | all | a half-open range | `BoxStream` (not a future) of `Result<Block, ChainError>` over the range | yes | [`zallet-core/src/components/chain.rs` § `stream_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L675) |
| `get_mempool_stream()` | all | — | `None` if the tip already changed; otherwise a stream of `Result<Transaction, ChainError>` that ends cleanly when the tip changes. Acquisition errors are the outer error; consumption errors are stream items. | ends at a tip change | [`zallet-core/src/components/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L684) |
| `get_transaction(TxId)` | all | a transaction ID | `ChainTx`, or `None` if unknown | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L691) |
| `get_transaction_status(TxId)` | all | a transaction ID | `TransactionStatus`: "the current status" | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_transaction_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L697) |
| `outpoint_spend_status(&OutPoint)` | feature `spend-index` | a transparent [outpoint](../glossary.md#outpoint) | `SpendStatus` "on this view's chain". Presence in the node's set of unspent transaction outputs establishes that the output is unspent; absence alone does not establish a spend, since an unmined or reorganized-out output is also absent. The Zebra backend reports a miss as spent and asks the spend index for the spender; a miss in both yields `SpentSpenderUnknown` ([`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590)). | yes | [`zallet-core/src/components/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709) |
| `get_address_unspent_outpoints(&TransparentAddress)` | not `spend-index` | a transparent address | `Vec<(TxId, u32)>` unspent at the address | yes | [`zallet-core/src/components/chain.rs` § `get_address_unspent_outpoints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L718) |
| `get_address_tx_ids(&TransparentAddress, Range)` | not `spend-index` | an address and a half-open height range | `Vec<TxId>` of transactions involving the address | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_address_tx_ids`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L727) |
| `block_height(&BlockHash)` | wallet build and feature `zcashd-import` | a block hash | the height if the block is on the view's main chain | yes | [`zallet-core/src/components/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L739) |

Every `ChainView` method returns `ChainError` as its error type. The key words
MUST NOT in the `tree_state_as_of` row is to be interpreted as described in
[BCP 14](../references.md#bcp-14); its subject is every implementation of the
trait. The rationale given in the trait documentation is that the tree-size
check in `put_blocks` cannot validate the frontier, because Zallet derives the
expected size from the same `ChainState`
([`zallet-core/src/components/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654)).
The documentation then overstates the consequence: it says that a wrong
frontier is committed "without complaint", but the same `put_blocks` write
inserts the frontier into the [shard](../glossary.md#shard) tree and adds a checkpoint, and both reject
a frontier that contradicts stored data. A wrong frontier that no stored data
contradicts is committed and surfaces later as a conflict
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `update_tree`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137);
[`shardtree 0.8.2` `src/lib.rs` § `insert_frontier_nodes`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L727)).
[Tree divergence and the recovery ladder](sync-engine.md#tree-divergence-and-the-recovery-ladder)
describes the checks.

## Value and error types

| Type | Shape | Contract | Source |
|---|---|---|---|
| `ChainBlock` | `{ height: BlockHeight, hash: BlockHash }`, `Copy`, `PartialEq` | a block's height and hash | [`zallet-core/src/components/chain.rs` § `ChainBlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L747) |
| `BlockLocator` | `Vec<BlockHash>`, highest height first | `from_blocks` is public and panics unless heights strictly decrease; an empty locator is valid. The only production builder is `build_block_locator`, which samples the wallet tip, exponentially spaced offsets below it and the floor `max(0, tip − MAX_LOCATOR_DEPTH)` (1000), keeping only the heights for which the wallet has a hash. | [`zallet-core/src/components/chain.rs` § `BlockLocator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L772); [`zallet-core/src/components/sync/locator.rs` § `build_block_locator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L42) |
| `ChainTx` | `inner`, `raw`, `block_hash`, `mined_height`, `block_time`, each metadata field optional | three documented states: mined on the best chain (all `Some`), mined on a side chain (only `block_hash`), in the mempool (all `None`). The Zebra backend can return other combinations; see [Transactions and submission](#transactions-and-submission) | [`zallet-core/src/components/chain.rs` § `ChainTx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L810) |
| `SpendStatus` (feature `spend-index`) | `Unspent`, `SpentBy(TxId)`, `SpentSpenderUnknown` | on `SpentSpenderUnknown` the caller retries later instead of concluding that the output is unspent | [`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873) |
| `ReportedUpgrade` | `branch_id: u32`, `name: String`, `activation_height: u32`, `status: UpgradeStatus` | backend-neutral form of one upgrade the node reports; the name is diagnostic only; the height is ignored when the status is `Disabled` | [`zallet-core/src/components/chain.rs` § `ReportedUpgrade`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L214) |
| `UpgradeStatus` | `Active`, `Pending`, `Disabled`; deserialized from the lowercase strings | the node's view of the upgrade | [`zallet-core/src/components/chain.rs` § `UpgradeStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L200) |
| `TreePool` | `Sapling`, `Orchard`, `Ironwood`, activated by Sapling, NU5 and NU6.3 | `empty_tree_is_legitimate(params, pool, height)` is true when the activating upgrade is not scheduled or `height` is below it: only then may a missing tree be read as the empty tree | [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610) |

`ChainError` is `#[non_exhaustive]`. Each variant wraps a boxed source and has
a snake-case constructor: `unavailable`, `view_expired`, `invalid_data` and
`backend`
([`zallet-core/src/components/chain/error.rs` § `ChainError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L13)).

| Variant | Meaning | `Display` prefix |
|---|---|---|
| `Unavailable` | transient: transport failure, a backend still syncing, a full queue | `chain source unavailable: ` |
| `ViewExpired` | the view was invalidated during a read, usually because a non-finalized block was reorganized away; the caller takes a new snapshot | `chain view expired: ` |
| `InvalidData` | undecodable data or a broken invariant; a bug, corruption or a version mismatch | `chain source returned invalid data: ` |
| `Backend` | backend failure with no finer classification | `chain backend error: ` |

How the sync engine treats each variant depends on the call site. The
predicate `is_retryable` accepts `SyncError::Chain(Unavailable | ViewExpired)`;
the scan loops of `initialize`, steady-state sync and history recovery catch
such an error from a scan, wait `REORG_RETRY_BACKOFF` = 200 ms and take a new
snapshot, and the best-effort tip scan of `initialize` logs it and continues
([`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483)).
A steady-state iteration's own `snapshot` and `tip` errors take the same retry,
but the same variants are fatal from the subtree-root fetch, from the
snapshot and tip of `initialize`, history recovery and the data-requests task,
and from a helper inside a steady-state recovery handler. `InvalidData` and `Backend` are fatal in the scan paths.
The transaction data requests treat errors per request kind: `GetStatus` and
`Enhancement` stop on `InvalidData` and log any other error, the spend-status
query and the address service log every error, and the spender lookup after
`SpentBy` propagates every error; a logged request stays queued for a later
notification. The full table is under [Errors](sync-engine.md#errors) on the
sync engine page.
`From<ChainError> for Error` wraps the error in `ErrorKind::Chain`
([`zallet-core/src/components/chain/error.rs` § `From<ChainError>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L76)).

## How the sync engine uses a view

Each sync task takes a new snapshot for each scan attempt or wake and does the
reads of that attempt through it (see [The sync engine](sync-engine.md)). The
reads in the table are conditional paths, not a fixed sequence.

| Task | When a snapshot is taken | Reads through it | Source |
|---|---|---|---|
| `initialize` | each attempt of its loop, after `update_subtree_roots` has read the subtree roots outside any view | `tip`; then, with a selected range, `tree_state_as_of` and `stream_blocks` for that range; with no range, a tip above 0 and no wallet metadata at the tip, `get_block` and `tree_state_as_of` for the tip block | [`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328) |
| steady-state sync | each iteration | `tip`; only if the tip changed, `find_fork_point` (and `get_block_header` in the fallback walk), `stream_blocks_to_tip` and `tree_state_as_of` per block; then `get_mempool_stream` until the tip changes | [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956) |
| history recovery | each batch attempt; none while it waits for a range | `tree_state_as_of` and `stream_blocks` for one batch. A stream error discards the batch; a stream that ends cleanly but early yields the blocks received so far, which are written | [`zallet-core/src/components/sync/steps.rs` § `collect_block_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L112) |
| transaction data requests | each wake | `tip` when requests exist; `get_transaction_status`, `get_transaction`, and with `spend-index` `outpoint_spend_status`, without it `get_address_unspent_outpoints` and `get_address_tx_ids` | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) |

Neither block stream consumer checks that the stream reached the requested
end: steady-state sync proceeds to `mark_tip_reached` after a stream that ends
early, and `steps::scan_blocks`, used by `initialize` and history recovery,
writes the prefix it received (derived from the
source at the baseline; see
[One steady-state iteration](sync-engine.md#one-steady-state-iteration)).

`Chain::get_*_subtree_roots` are called by `steps::update_subtree_roots`,
outside any view. RPC methods take snapshots to choose wallet birthdays and to
look up transactions; `broadcast_transaction` is called only by the payment
path ([Transaction construction](transaction-construction.md)).

## The Zebra backend

`zallet-zebra` reads [zebrad](../references.md#zebra)'s state directly.
`ZebraBackend` is a unit struct with `NAME = "zebra"`; its `build` calls
`ZebraChain::new`
([`backends/zebra/src/chain.rs` § `ZebraBackend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L135)).
The backend requires a zebrad built with its non-default `indexer` feature
([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17)).
The operator setup is in [Setup](../../guide/setup.md).

### Construction

`ZebraChain::new` runs these steps. Every returned failure is
`ErrorKind::Init`; one configuration accepted by the wallet panics instead
(step 5)
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73);
[`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163)).

| Order | Step | Failure |
|---|---|---|
| 1 | `config.consensus.network()` | invalid `regtest_nuparams` |
| 2 | require `[indexer.read_state_service]` | "the zebra-state backend requires an [indexer.read_state_service] config section" |
| 3 | require `indexer.validator_address` | "indexer.validator_address is required" |
| 4 | `ValidatorRpcClient::new`: cookie authentication if `validator_cookie_path` is set, otherwise Basic with `validator_user` and `validator_password` (empty if unset). No connection is made. | none in practice |
| 5 | `network_to_zebra`: Mainnet and Testnet map to Zebra's; regtest copies every configured activation height into a Zebra regtest network, whose builder fills omitted heights before NU5 with its regtest defaults | no returned error. The wallet accepts an activation at height 0, which Zebra's regtest parameter builder rejects with `InvalidHeightZero`; `Network::new_regtest` calls `expect` on that result, so such a `regtest_nuparams` panics here (derived from the source at the baseline) ([`backends/zebra/src/read_state.rs` § `network_to_zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L110); [`zebra-chain 20.0.0` `src/parameters/network.rs` § `new_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network.rs#L187)) |
| 6 | resolve `grpc_address` and take the first address | `ResolveGrpcAddress` |
| 7 | read the on-disk database format version under `zebra_state_path`, resolved against the data directory. `DatabaseMissing` means that neither a version file nor the database path exists; an existing directory without a version file is assigned version `<major>.0.0` and passes, so passing this check does not establish that the path holds an openable database ([`zebra-state 22.0.0` `src/config.rs` § `database_format_version_at_path`](https://docs.rs/crate/zebra-state/22.0.0/source/src/config.rs#L447)) | `DatabaseVersion`, `DatabaseMissing` |
| 8 | `init_read_state_with_syncer`: open zebrad's database read-only as a RocksDB secondary, create the `ReadStateService`, connect the gRPC transport to zebrad's indexer service and spawn `TrustedChainSync`; its subscriptions run in background tasks and can fail after `build` returns | `Init` |
| 9 | wrap the syncer task in `Arc<AbortOnDrop>` and spawn the lifecycle task `"Zebra read-state syncer"`, which is `pending()` and does not monitor the syncer | none |

The validator JSON-RPC endpoint is first contacted by `reported_upgrades`
during the consensus compatibility check, not during `build`. The Zebra
factory's admission therefore establishes the configuration, the database
version and a gRPC connection, not that the syncer or JSON-RPC endpoint is
serving.

### Data sources

![Component diagram of the Zebra backend: ZebraChain and ZebraChainView call ReadStateChainReader, which sends ReadRequests to an in-process ReadStateService over a RocksDB secondary of zebrad's database and the latest non-finalized state, which TrustedChainSync publishes from zebrad's indexer gRPC; a separate finalized-tip updater runs until the first streamed block; ValidatorRpcClient calls zebrad's JSON-RPC.](../diagrams/a5-zebra-backend.svg)

*Figure A5-2. Components of the Zebra backend and the calls between them.
Omits the type conversions in `convert.rs`, the per-request construction of
the HTTP client, and the chain-tip channels.*

Mined blocks, headers, trees, subtree roots, mined and side-chain
transactions, unspent outputs and spend-index entries come from one
in-process read-state service. It answers each request from its finalized
database, a RocksDB secondary of zebrad's database, from its copy of the
non-finalized chains, or from both, and some lookups stop at the first store
that answers; the backend does not choose. zebrad's JSON-RPC interface supplies
the upgrade list, mempool membership, mempool transaction bytes and
transaction submission.

| Source | Requests or methods | Used by | Source |
|---|---|---|---|
| Finalized state: zebrad's RocksDB opened with `open_cf_descriptors_as_secondary` at `<zebra_state_path>/state/v<major>/<network>`, with a temporary secondary directory | every `ReadRequest`, for heights in the finalized region | all `ReadStateChainReader` methods | [`zebra-state 22.0.0` `src/service/finalized_state/disk_db.rs` § `open_cf_descriptors_as_secondary`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/disk_db.rs#L1088) |
| Non-finalized state: the latest `NonFinalizedState` in a `watch` channel, which readers borrow or clone and which can skip intermediate publications. `TrustedChainSync` subscribes to the gRPC method `non_finalized_state_change`, passing the tip of every chain it holds, commits each streamed block to the best chain or to a side chain, and publishes a clone of the whole state, side chains included, after each commit. Only when its non-finalized state is empty and a streamed block does not build on the secondary's finalized tip does it call `get_block` to bridge the gap | every `ReadRequest` that reads the best chain or any chain | all `ReadStateChainReader` methods | [`zebra-rpc 25.0.0` `src/sync.rs` § `subscribe_to_non_finalized_state_change`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L573); [`zebra-rpc 25.0.0` `src/sync.rs` § `update_channels`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L622); [`zebra-rpc 25.0.0` `src/sync.rs` § `fill_finalized_gap`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L484) |
| Finalized tip updater: a separate task, started with the syncer, that subscribes to the gRPC method `chain_tip_change`, catches the secondary up with the primary and publishes the finalized tip, until the syncer receives its first parseable streamed block | — | the `Tip` request before the first non-finalized block | [`zebra-rpc 25.0.0` `src/sync.rs` § `update_finalized_chain_tip`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L94) |
| Validator JSON-RPC (plain HTTP to `validator_address`, Basic or cookie authentication, cookie file re-read on every request) | `getblockchaininfo` | `Chain::reported_upgrades` | [`backends/zebra/src/chain/rpc.rs` § `get_blockchain_info`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L117) |
| | `getrawmempool` | `get_mempool_stream`, `get_transaction`, `get_transaction_status` | [`backends/zebra/src/chain/rpc.rs` § `get_raw_mempool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L125) |
| | `getrawtransaction(txid, 0)` | `get_mempool_stream`, and `get_transaction` for a transaction found only in the mempool | [`backends/zebra/src/chain/rpc.rs` § `get_raw_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L133) |
| | `sendrawtransaction(hex)` | `Chain::broadcast_transaction` | [`backends/zebra/src/chain/rpc.rs` § `send_raw_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L105) |

Each `ChainReader` method issues one `ReadRequest`. The chain scope below is
the one zebra-state applies.

| `ChainReader` method | `ReadRequest` | Chain scope in zebra-state | Source |
|---|---|---|---|
| `tip` | `Tip` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::Tip`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1881) |
| `best_chain_block_hash` | `BestChainBlockHash(height)` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::BestChainBlockHash`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2248) |
| `raw_block_by_hash` | `AnyChainBlock(Hash)` | every non-finalized chain and the database | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::AnyChainBlock`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1925) |
| `block_header_by_hash` | `BlockHeader(Hash)`; any error becomes `None` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::BlockHeader`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1953) |
| `sapling_tree_bytes`, `orchard_tree_bytes`, `ironwood_tree_bytes` | `SaplingTree(Hash)`, `OrchardTree(Hash)`, `IronwoodTree(Hash)` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::SaplingTree`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2068) |
| `find_fork_point` | `FindForkPoint { known_blocks }`; more than `MAX_BLOCK_LOCATOR_LENGTH` = 101 hashes is an error | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::FindForkPoint`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2046) |
| `transaction` | `Transaction(txid)` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::Transaction`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1960) |
| `side_chain_transaction` | `AnyChainTransaction(txid)`, `Side` results only | every non-finalized chain and the database | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::AnyChainTransaction`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1964) |
| `*_subtree_roots` | `SaplingSubtrees`, `OrchardSubtrees`, `IronwoodSubtrees` from index 0, no limit | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::SaplingSubtrees`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2104) |
| `is_unspent` (feature `spend-index`) | `UnspentBestChainUtxo(outpoint)` | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::UnspentBestChainUtxo`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2005) |
| `spending_transaction` (feature `spend-index`) | `SpendingTransactionId(Spend)`, which exists only with zebra-state's `indexer` feature | best chain | [`zebra-state 22.0.0` `src/service.rs` § `ReadRequest::SpendingTransactionId`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L2001) |

The reader trait is
[`backends/zebra/src/chain/reader.rs` § `ChainReader`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L42).
Every reader method maps a service error to `ChainError::Backend`, except
`block_header_by_hash`, which maps any error to `None` because zebra-state
reports an unknown hash as an error. An unexpected response variant is
`unreachable!`
([`backends/zebra/src/chain/reader.rs` § `block_header_by_hash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L172)).

A failed subscription, a stream that ends, times out or carries a malformed
message, and a failed commit all return the syncer to its loop, which
re-subscribes after a delay
([`zebra-rpc 25.0.0` `src/sync.rs` § `sync`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L303)).
If the syncer task itself terminates, the read-state service keeps answering
from the last published `NonFinalizedState`, and its readiness check does not
inspect the syncer
([`zebra-state 22.0.0` `src/service.rs` § `latest_non_finalized_state`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L1367)).
Zallet holds the syncer's join handle only in `AbortOnDrop`, which aborts the
task when the last `ZebraChain` clone is dropped, and never forwards its result
to the supervisor; reads after a termination can therefore serve stale state
without an error (derived from the source at the baseline)
([`backends/zebra/src/read_state.rs` § `AbortOnDrop`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L141)).

### Snapshots and height resolution

`ZebraChain::snapshot` reads the live tip `(H, hash)`; with no tip it returns
`Unavailable("the chain state has no tip yet")`. The view records the tip, a
[finalized floor](../glossary.md#finalized-floor) of `H − MAX_REORG_DEPTH` (saturating), where
`MAX_REORG_DEPTH` = 1000 mirrors zebra-state's `MAX_BLOCK_REORG_HEIGHT`, and a
cache `{H: hash}`
([`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204);
[`backends/zebra/src/chain.rs` § `MAX_REORG_DEPTH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L55)).
Every height-based read first calls `resolve(height)`
([`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250)):

| Height | Resolution |
|---|---|
| above the view's tip | `None` |
| at or below the finalized floor | `BestChainBlockHash(height)`, a read by height of data that no longer changes |
| in the cache | the cached hash |
| otherwise | walk down from the lowest cached height above it through `block_header_by_hash(..).previous_block_hash`, caching each step; a header that is no longer on the best chain gives `ViewExpired("pinned block reorged away during resolve")` |

`resolve` returns a cached hash without checking that the block is still
available. The block and header reads then fetch `AnyChainBlock(Hash)`, which
also finds blocks on retained side chains, so a block whose hash is cached
stays readable after a reorganization for as long as Zebra keeps its chain. If
the block is gone, `get_block` and `get_block_header` return `Ok(None)` rather
than `ViewExpired`, and a block stream ends cleanly at that height
([`backends/zebra/src/chain.rs` § `get_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L416)).
`ViewExpired` arises from an uncached walk through a header that is no longer
on the best chain, and from a missing non-finalized tree.

![Sequence diagram of a snapshot read across a tip change: snapshot captures the tip, zebrad streams replacement blocks, the syncer commits them and publishes the non-finalized state, the steady-state block stream calls get_block, whose resolve walks block headers; it either fetches and decodes the block or returns ViewExpired, after which steady-state sync waits 200 ms and takes a new snapshot.](../diagrams/a5-snapshot-read.svg)

*Figure A5-3. A read through a Zebra view across a tip change, for an uncached
height `h` with `floor < h < H`. Shows the hash walk of `resolve`, the success
and `ViewExpired` outcomes, and the retry. Omits the finalized-region path,
which reads by height, the read of a cached hash whose block is gone (which
returns `Ok(None)`), and the decode errors.*

`tree_state_as_of(h)` resolves `h`, reads the three tree encodings by hash and
parses them; a parse failure is `InvalidData`. A missing tree is handled by
region
([`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320)):

| Region of `h` | Pool active at `h` | Result |
|---|---|---|
| finalized | no (`empty_tree_is_legitimate`) | the empty frontier |
| finalized | yes | `Unavailable` ("refusing to substitute an empty frontier") |
| non-finalized | either | `ViewExpired` ("pinned … treestate reorged away") |

The block streams call `get_block` once per height. They end cleanly after the
last height or at the first `None`, and end after yielding an error item when
`get_block` fails
([`backends/zebra/src/chain.rs` § `stream_blocks_inner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L286)).
`stream_blocks(range)` converts the half-open range to the inclusive end
`range.end − 1`; `BlockHeight` subtraction saturates, so an empty range
`0..0` yields block 0 (derived from the source at the baseline)
([`backends/zebra/src/chain.rs` § `stream_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L430)).

### Mempool

`get_mempool_stream` reads the live tip; a read error is the outer error, and
a missing tip or a tip hash that differs from the view's gives `None`.
Otherwise the stream passes `BranchId::for_height(params, tip + 1)`, the branch
of the next block, as the branch-ID argument of `Transaction::read`; the parser
uses that argument only for
[transaction versions](../glossary.md#transaction-version) before V5, which
encode no branch ID. Each
time it is polled, the stream first yields any transaction buffered from the
previous poll, so a tip change is observed only once the buffer is empty. It
then waits for the next one-second tick and reads the live tip: a changed or
missing tip, or a failed read, ends the stream. Otherwise it calls
`getrawmempool` (a failure is logged and retried at the next tick) and, for
each transaction ID not yet in its seen set, adds the ID to the set, then calls
`getrawtransaction`, decodes the hex and parses. A failure of any of these
three steps is logged with `warn!` and the transaction is skipped for the rest
of that stream, because its ID is already in the seen set; a new stream
starts with an empty set. The stream never yields an error item
([`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437)).
The gRPC method `mempool_change` is not used.

### Transactions and submission

`get_transaction` tries three sources in order
([`backends/zebra/src/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L522)):

| Order | Source | Height used for the branch-ID argument | `ChainTx` metadata |
|---|---|---|---|
| 1 | `Transaction(txid)` on the live best chain | the mined height | `block_hash = resolve(mined_height)`, `mined_height`, `block_time` |
| 2 | `AnyChainTransaction(txid)`, `Side` results only | `tip + 1` | `block_hash` only |
| 3 | `getrawmempool`; if listed, `getrawtransaction` | `tip + 1` | none |

The transaction and its height and time in row 1 come from the live best
chain, while `block_hash` comes separately from the view's `resolve`. Two
results therefore fall outside the three documented `ChainTx` states, both
derived from the source at the baseline: a transaction mined above the view's
tip has `mined_height = Some(h)` and `block_hash = None`; and after a
reorganization that replaced the block at a height the view has cached, a
transaction mined in the replacement block carries the cached hash of the old
block. Nothing checks that the block named by `block_hash` contains the
transaction
([`backends/zebra/src/chain/reader.rs` § `transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L254)).

The callers consume these fields as follows (derived from the source at the
baseline):

- `getrawtransaction` rejects an explicit `blockhash` that differs from
  `block_hash`. Without one, a transaction mined above the view's tip is
  reported with its height and time, zero [confirmations](../glossary.md#confirmation) (the subtraction
  saturates) and no block hash. With an explicit `blockhash` equal to the
  `block_hash` of a side-chain result, it calls `mined_height().expect(..)`,
  which panics because a side-chain result has no mined height
  ([`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L554)).
- The sync engine's enhancement and spender lookup pass `mined_height` to
  `decrypt_and_store_transaction` and do not consult `block_hash`
  ([`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)).

`get_transaction_status` checks the best chain, then side chains, then mempool
membership through `getrawmempool` only; it fetches no transaction bytes and
resolves no hash. It returns `Mined(height)`, `NotInMainChain` for a
side-chain hit or a mempool hit, or `TxidNotRecognized`
([`backends/zebra/src/chain.rs` § `get_transaction_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L570)).
`broadcast_transaction` serializes the transaction and calls
`sendrawtransaction`; any failure is `ChainError::Backend` and the returned
transaction ID is discarded
([`backends/zebra/src/chain.rs` § `broadcast_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L176)).

### Spend status

The Zebra backend implements only the `spend-index` variant of the transparent
reads, and its manifest enables `spend-index` by default; it has no
implementation of `get_address_unspent_outpoints` or `get_address_tx_ids`,
which `ChainView` requires without `spend-index`, so the Zebra backend does
not compile without that feature (derived from the source at the baseline).
`outpoint_spend_status` asks `UnspentBestChainUtxo`; if the output is
unspent the answer is `Unspent`. Otherwise it asks `SpendingTransactionId`, a
separate live request: `Some` gives `SpentBy`, `None` gives
`SpentSpenderUnknown`, because the spend index may not have caught up
([`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590)).
An outpoint that never existed misses both requests and also gives
`SpentSpenderUnknown`, so the answer alone does not establish that an
arbitrary outpoint exists; for an output the wallet knows, the data-requests
task leaves the request queued.
Transparent spend detection is described on
[The transparent pool](../protocol/transparent.md).

### Snapshot consistency

The `Chain::snapshot` contract promises one fixed history for every read. In
the Zebra view `tip` returns the captured value and the height-based reads go
through `resolve`; `get_transaction` uses `resolve` for one field only; the
other methods read live sources (derived from the source cited in each row).
In the default Zebra build five view methods consult live sources:
`find_fork_point`, `get_mempool_stream`, `get_transaction`,
`get_transaction_status` and `outpoint_spend_status`. A wallet build with
`zcashd-import` adds `block_height`
([`backends/zebra/Cargo.toml` § `default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62)).

| Method | Zebra source | Pinned to the view's tip | Source |
|---|---|---|---|
| `tip` | the captured value | yes, without `resolve` | [`backends/zebra/src/chain.rs` § `tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L309) |
| `tree_state_as_of`, `get_block_header`, `get_block`, `stream_blocks_to_tip`, `stream_blocks` | `resolve`, then reads by hash | heights are pinned. An uncached walk through a header no longer on the best chain, or a missing non-finalized tree, gives `ViewExpired`; a cached hash whose block is gone gives `Ok(None)` from the block and header reads, and a block stream ends cleanly | [`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250) |
| `find_fork_point` | `FindForkPoint` | no: the live best chain, with no bound at the view's tip; the cache is not used | [`backends/zebra/src/chain.rs` § `find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L313) |
| `get_mempool_stream` | live `Tip`, JSON-RPC | ends at the first poll, after the buffer drains, that finds the live tip changed, missing or unreadable | [`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437) |
| `get_transaction` | `Transaction`, `AnyChainTransaction`, JSON-RPC | mixed: only `block_hash` of a best-chain result is pinned; see [Transactions and submission](#transactions-and-submission) | [`backends/zebra/src/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L522) |
| `get_transaction_status` | `Transaction`, `AnyChainTransaction`, `getrawmempool` | no | [`backends/zebra/src/chain.rs` § `get_transaction_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L570) |
| `outpoint_spend_status` | `UnspentBestChainUtxo`, `SpendingTransactionId` | no | [`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590) |
| `block_height` | `BlockHeader(Hash)` | no | [`backends/zebra/src/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L607) |
| `Chain::get_*_subtree_roots` | `*Subtrees` | not a view method: live | [`backends/zebra/src/chain.rs` § `get_sapling_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L186) |

A pinned height in the finalized region keeps its block identity, because the
floor is `max(0, H − 1000)` and Zebra does not reorganize below that depth;
the data at that height can still be unavailable, which the tree read reports
as `Unavailable`.

## Consensus compatibility

`Chain::params` and `Chain::reported_upgrades` exist for the consensus
compatibility check, which runs once at startup between `build` and the
opening of the wallet database. The Zebra `reported_upgrades` parses the
`upgrades` map of `getblockchaininfo`, whose keys are eight-digit hexadecimal
branch IDs; a key that does not parse is `ErrorKind::Init`
([`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154)).
The algorithm is specified on [Network upgrades](../protocol/network-upgrades.md).

## Test doubles

| Double | Build | Behaviour | Source |
|---|---|---|---|
| `MockChain` | `cfg(test)` in `zallet-core` | Mainnet parameters; a fixed upgrade list (`MockChain::reporting(upgrades, tip)`); a tip shared by clones, which `set_tip` moves for later snapshots only; an optional async hook run inside every view's `tree_state_as_of` (`before_tree_state`). Submission and subtree roots return `Backend`. | [`zallet-core/src/components/chain.rs` § `MockChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1451) |
| `MockChainView` | `cfg(test)` in `zallet-core` | Stores the tip it is given (`MockChain::snapshot` supplies an all-zero hash; a unit test constructs one with `[7; 32]`); `find_fork_point` returns the tip only if the locator contains it; `tree_state_as_of` returns an empty `ChainState` only at the tip; blocks, mempool and transactions absent; `outpoint_spend_status` is `Unspent`. | [`zallet-core/src/components/chain.rs` § `MockChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L931) |
| sync `MockChainView` | `cfg(test)` in `sync.rs` | A header map and a `find_fork_point` that always returns `None`, for the fork-search fallback. | [`zallet-core/src/components/sync.rs` § `MockChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L2097) |
| `MockChainReader` | `cfg(test)` in `zallet-zebra` | A linear chain with hash `[h as u8; 32]` at height `h`, distinct only below 256, and a header-call counter; tests the cache of `resolve` and the three `tree_state_as_of` regions. | [`backends/zebra/src/chain.rs` § `MockChainReader`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L679) |

The startup tests use two factories, `AdmissionRejectingFactory` and
`ConsensusIncompatibleFactory`
([`zallet-core/src/commands/start.rs` § `AdmissionRejectingFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L286)),
and the application tests implement `ChainRuntime` directly with
`NoopRuntime`
([`zallet-core/src/application.rs` § `NoopRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L209)).
No test runs the Zebra backend against a live zebrad inside this repository;
stack tests live in the [integration tests](../references.md#integration-tests).

## Adding a backend

The following list is derived from the shape of the Zebra backend; no other
backend exists at the baseline to confirm it.

1. Create a Cargo workspace under `backends/<name>/` with a binary
   `zallet-<name>` that calls `zallet_core::application::boot(&Factory,
   languages)`
   ([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17)).
   Copy the build script that sets the default `zallet_build`
   ([`backends/zebra/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/build.rs#L5)).
2. Implement `ChainFactory` with `NAME = "<name>"`. The trait requires
   `Send + Sync + 'static`, and `build` returns a future that is `Send`.
   `build` rejects an incomplete composition with `ErrorKind::Init`. The
   Zebra lifecycle task never ends and does not monitor the syncer, so the
   Zebra backend offers no model for a task that reports loss of service.
3. Implement `Chain` and `ChainView`, both `Clone + Send + Sync + 'static`,
   including the methods behind the `spend-index`, `zallet_build` and
   `zcashd-import` conditions that the binary's features enable. The async
   methods return `Send` futures; the two block stream methods return a
   `BoxStream` directly. Report an absent item as `Ok(None)` where the method
   returns `Option`, and keep each other method's representation of absence
   (see [`ChainView`](#chainview)). Use `ViewExpired` for a read the snapshot
   can no longer serve and `Unavailable` for a transient failure; these are
   the variants the scan loops retry, and other call sites treat them
   differently (see [Value and error types](#value-and-error-types)). Return
   from `find_fork_point` only a block at or below the view's tip; never
   return a placeholder frontier.
4. Keep the wallet crates at the same versions as the other workspaces. The
   [lockstep](../glossary.md#lockstep) checker, the lockfile sync helper and
   the version bump script list each workspace's manifest, lockfile and
   shipped package explicitly, and CI names each workspace in its build and
   test steps; a new directory under `backends/` is not discovered, so it
   must be added to each of them
   ([`utils/check-lockstep.sh` § `LOCKFILES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L19);
   [`utils/sync-lockfiles.sh` § `DIRS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/sync-lockfiles.sh#L32);
   [`utils/bump-version.sh` § `PACKAGES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L34)).
5. Install the binary beside `zallet`. The launcher dispatches to it when the
   configuration sets `backend = "<name>"`; the binary refuses a configuration
   that names another backend.

The workspace layout is described on [Building blocks](building-blocks.md).

## Open questions

1. The `Chain::snapshot` documentation promises that every read reflects one
   fixed history, but five Zebra view methods in the default build read live
   sources (see [Snapshot consistency](#snapshot-consistency)), and
   `get_transaction` can return metadata from two different blocks. Whether
   the design intends the view-wide contract to cover transaction lookups was
   not established.
2. The `ChainView::get_mempool_stream` documentation says consumption errors
   are stream items; the Zebra stream logs and skips them.
3. The field comment on `TrustedChainSync` says its non-finalized state
   "currently only contains the best chain"
   ([`zebra-rpc 25.0.0` `src/sync.rs` § `TrustedChainSync`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L77)),
   while its code commits side-chain blocks and publishes every chain it holds
   (see [Data sources](#data-sources)). The comment appears to be out of date;
   the side-chain branches of `get_transaction` and `get_transaction_status`
   are reachable.
4. A termination of `TrustedChainSync` is not reported to the supervisor (the
   lifecycle task is `pending()` with a `TODO`), and reads continue from the
   last published state. Whether the pinned `zebra-rpc` offers a way to
   observe that termination, other than the join handle, was not established.
5. `MAX_REORG_DEPTH` is a literal 1000 rather than an import of zebra-state's
   constant, so a change in Zebra would not propagate.
6. `validator_cookie_path` is used as given, while `zebra_state_path` is
   resolved against the data directory. The rationale is not recorded.

## References

- [Zebra](../references.md#zebra)
- [`zebra-state`](../references.md#zebra-state)
- [`zebra-rpc`](../references.md#zebra-rpc)
- [`zebra-chain`](../references.md#zebra-chain)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zcash_primitives`](../references.md#zcash_primitives)
- [`jsonrpsee`](../references.md#jsonrpsee)
- [BCP 14](../references.md#bcp-14)
