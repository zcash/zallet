# The chain interface

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## The seam

The rest of the wallet reads chain data only through four traits in
`zallet-core`. Each backend implements them in its own Cargo workspace under
`backends/` and ships as its own [backend binary](../glossary.md#backend-binary)
([`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47)).
The only backend at the baseline is the Zebra backend, `zallet-zebra`.

| Trait | Role | Dispatch | Source |
|---|---|---|---|
| `ChainFactory` | Constructs the backend from the configuration, at most once per command: `migrate-zcashd-wallet --no-scan` and `import-address --no-rescan` skip construction ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `no_scan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L77); [`zallet-core/src/commands/import_address.rs` § `no_rescan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L85)). | static; implemented by a unit struct (`ZebraBackend`) | [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47) |
| `ChainRuntime` | The object-safe boundary through which commands reach the registered backend. A blanket implementation covers every `ChainFactory`, so the concrete `Chain` type never crosses it: the chain-dependent body of a command is dispatched through it once. Configuration checking also calls `backend_name()` through it when the loaded file names a backend ([`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)). | `&'static dyn ChainRuntime` | [`zallet-core/src/components/chain.rs` § `ChainRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L78) |
| `Chain` | A handle to the source. Cheap to clone; clones share the source. Serves reads that are not tied to a tip, submission, and snapshots. | generic parameter `C: Chain` | [`zallet-core/src/components/chain.rs` § `Chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L141) |
| `ChainView` | A [chain view](../glossary.md#chain-view): reads as of the tip that `Chain::snapshot` captured. | associated type `Chain::View` | [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622) |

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

| Method | Input | Output | Error type | Live or snapshot | Source |
|---|---|---|---|---|---|
| `params()` | — | `&Network`: the network this build expects, used for the activation heights of the [consensus compatibility check](../glossary.md#consensus-compatibility-check) | — | — | [`zallet-core/src/components/chain.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L147) |
| `reported_upgrades()` | — | `Vec<ReportedUpgrade>`: the network upgrades the node reports | `Error` (not `ChainError`) | live | [`zallet-core/src/components/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L153) |
| `broadcast_transaction(&Transaction)` | a transaction | `()` | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `broadcast_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L157) |
| `get_sapling_subtree_roots()` | — | `Vec<CommitmentTreeRoot<sapling::Node>>`, in index order | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_sapling_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L163) |
| `get_orchard_subtree_roots()` | — | `Vec<CommitmentTreeRoot<MerkleHashOrchard>>`, in index order | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_orchard_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L168) |
| `get_ironwood_subtree_roots()` | — | `Vec<CommitmentTreeRoot<MerkleHashOrchard>>`, in index order. The trait documentation overstates the need for these roots; see [Where the module comments differ from the code](sync-engine.md#where-the-module-comments-differ-from-the-code) ([`zcash_client_sqlite 0.24.0` `src/wallet/orchard.rs` § `ironwood_received_note_id_carries_the_ironwood_pool`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/orchard.rs#L2537)). | `ChainError` | live | [`zallet-core/src/components/chain.rs` § `get_ironwood_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L179) |
| `snapshot()` | — | `Self::View`. Contract: every read through the view reflects one fixed chain history for the life of the view. | `ChainError` | snapshot | [`zallet-core/src/components/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L189) |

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
| `find_fork_point(&BlockLocator)` | all | the caller's locator | the most recent locator entry on the view's best chain, or `None`. [Steady-state sync](../glossary.md#steady-state-sync) accepts the result as the [fork point](../glossary.md#fork-point) and asserts that its height is at or below the captured tip ([`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510)), so a result above the view's tip panics the task | yes | [`zallet-core/src/components/chain.rs` § `find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L629) |
| `tree_state_as_of(height)` | all | a height | `ChainState` with the final Sapling, Orchard and Ironwood frontiers at `height`, or `None` above the tip. The trait documentation forbids an implementation to substitute a placeholder frontier for one it could not read; an unreadable tree at or after the pool's activation is `Unavailable`. | yes | [`zallet-core/src/components/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654) |
| `get_block_header(height)` | all | a height | `BlockHeader`, or `None` above the tip | yes | [`zallet-core/src/components/chain.rs` § `get_block_header`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L660) |
| `get_block(height)` | all | a height | `Block`, or `None` above the tip | yes | [`zallet-core/src/components/chain.rs` § `get_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L666) |
| `stream_blocks_to_tip(start)` | all | a start height | `BoxStream` (not a future) of `Result<Block, ChainError>` from `start` to the tip, inclusive | yes | [`zallet-core/src/components/chain.rs` § `stream_blocks_to_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L672) |
| `stream_blocks(&Range)` | all | a half-open range | `BoxStream` (not a future) of `Result<Block, ChainError>` over the range | yes | [`zallet-core/src/components/chain.rs` § `stream_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L675) |
| `get_mempool_stream()` | all | — | `None` if the tip already changed; otherwise a stream of `Result<Transaction, ChainError>` that ends cleanly when the tip changes. Acquisition errors are the outer error; consumption errors are stream items. | ends at a tip change | [`zallet-core/src/components/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L684) |
| `get_transaction(TxId)` | all | a transaction ID | `ChainTx`, or `None` if unknown | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L691) |
| `get_transaction_status(TxId)` | all | a transaction ID | `TransactionStatus`: "the current status" | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_transaction_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L697) |
| `outpoint_spend_status(&OutPoint)` | feature `spend-index` | a transparent outpoint | `SpendStatus` "on this view's chain"; see [Spend status](#spend-status) | yes | [`zallet-core/src/components/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709) |
| `get_address_unspent_outpoints(&TransparentAddress)` | not `spend-index` | a transparent address | `Vec<(TxId, u32)>` unspent at the address | yes | [`zallet-core/src/components/chain.rs` § `get_address_unspent_outpoints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L718) |
| `get_address_tx_ids(&TransparentAddress, Range)` | not `spend-index` | an address and a half-open height range | `Vec<TxId>` of transactions involving the address | view-wide contract only | [`zallet-core/src/components/chain.rs` § `get_address_tx_ids`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L727) |
| `block_height(&BlockHash)` | [wallet build](../glossary.md#wallet-build) and feature `zcashd-import` | a block hash | the height if the block is on the view's main chain | yes | [`zallet-core/src/components/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L739) |

Every `ChainView` method returns `ChainError` as its error type.

`put_blocks` cannot validate the frontier through its tree-size check, because
Zallet derives the expected size from the same `ChainState`. The trait
documentation says that a wrong frontier is committed "without complaint"; in
the code, one that contradicts stored data is rejected in the same write, and
only one that contradicts no stored data is committed; it surfaces later as a
conflict
([Tree divergence and the recovery ladder](sync-engine.md#tree-divergence-and-the-recovery-ladder)).

## Value and error types

| Type | Shape | Contract | Source |
|---|---|---|---|
| `ChainBlock` | `{ height: BlockHeight, hash: BlockHash }`, `Copy`, `PartialEq` | a block's height and hash | [`zallet-core/src/components/chain.rs` § `ChainBlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L747) |
| `BlockLocator` | `Vec<BlockHash>`, highest height first | `from_blocks` is public and panics unless heights strictly decrease; an empty locator is valid. The only production builder is `build_block_locator`; see [Fork location](sync-engine.md#fork-location). | [`zallet-core/src/components/chain.rs` § `BlockLocator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L772); [`zallet-core/src/components/sync/locator.rs` § `build_block_locator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L42) |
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

The treatment of a variant depends on the call site; see
[Errors](sync-engine.md#errors) on the [sync engine](../glossary.md#sync-engine) page.
`From<ChainError> for Error` wraps the error in `ErrorKind::Chain`
([`zallet-core/src/components/chain/error.rs` § `From<ChainError>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L76)).

## How the sync engine uses a view

Sync takes a new view per attempt or wake, and reads the subtree roots outside
any view: see [Initialization](sync-engine.md#initialization),
[steady-state sync](sync-engine.md#one-steady-state-iteration),
[history recovery](sync-engine.md#the-sync-boundary-and-history-recovery) and
[transaction data requests](sync-engine.md#transaction-data-requests).

RPC methods take snapshots to choose wallet birthdays and to look up
transactions; `broadcast_transaction` is called only by the payment path
([Transaction construction](transaction-construction.md)).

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
`ErrorKind::Init`; some configurations that the wallet accepts panic instead
(step 5)
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73);
[`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163)).

| Order | Step | Failure |
|---|---|---|
| 1 | `config.consensus.network()` | invalid `regtest_nuparams` |
| 2 | require `[indexer.read_state_service]` | "the zebra-state backend requires an [indexer.read_state_service] config section" |
| 3 | require `indexer.validator_address` | "indexer.validator_address is required" |
| 4 | `ValidatorRpcClient::new`: cookie authentication if `validator_cookie_path` is set, otherwise Basic with `validator_user` and `validator_password` (empty if unset). No connection is made. | none in practice |
| 5 | `network_to_zebra`: Mainnet and Testnet map to Zebra's; regtest builds a Zebra regtest network from Zallet's activation heights (see below) | no returned error; some heights panic (see below) |
| 6 | resolve `grpc_address` and take the first address | `ResolveGrpcAddress` |
| 7 | read the on-disk database format version under `zebra_state_path`, resolved against the data directory. It can accept an existing directory without a version file, so opening the database can still fail in step 8 ([`zebra-state 22.0.0` `src/config.rs` § `database_format_version_at_path`](https://docs.rs/crate/zebra-state/22.0.0/source/src/config.rs#L447)) | `DatabaseVersion`, `DatabaseMissing` |
| 8 | `init_read_state_with_syncer`: open zebrad's database read-only as a RocksDB secondary, create the `ReadStateService`, connect the gRPC transport, over plaintext HTTP, to zebrad's indexer service ([`zebra-rpc 25.0.0` `src/sync.rs` § `Endpoint::from_shared`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L256)) and spawn `TrustedChainSync`; its subscriptions run in background tasks and can fail after `build` returns | `Init` |
| 9 | wrap the syncer task in `Arc<AbortOnDrop>` and spawn the lifecycle task `"Zebra read-state syncer"`, which is `pending()` and does not monitor the syncer | none |

On regtest, `network_to_zebra` passes `before_overwinter: Some(1)` and
Zallet's optional height for each of Overwinter to NU8. With a
`regtest_nuparams` that is empty or ends before Canopy, Zallet leaves the
remaining upgrades unscheduled while Zebra's builder schedules them up to
Canopy; with an empty list it activates them at height 1 (derived from the
source at the baseline)
([`backends/zebra/src/read_state.rs` § `network_to_zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L110);
[`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `for_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L465)).

Zebra rejects a regtest height of 0 (`InvalidHeightZero`) or above
`Height::MAX` (2,147,483,647), both of which Zallet's parser accepts.
`Network::new_regtest` calls `expect` on that result, so such a
`regtest_nuparams` panics in step 5 (derived from the source at the baseline)
([`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `InvalidHeightZero`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L765);
[`zebra-chain 20.0.0` `src/parameters/network.rs` § `new_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network.rs#L187)).

The validator JSON-RPC endpoint is first contacted by `reported_upgrades`
during the consensus compatibility check, not during `build`. A successful
`build` therefore establishes the configuration, the database version and a
gRPC connection, not that the syncer or JSON-RPC endpoint is serving.

### Data sources

![Component diagram of the Zebra backend: ZebraChain and ZebraChainView call ReadStateChainReader, which sends ReadRequests to an in-process ReadStateService over a RocksDB secondary of zebrad's database and the latest non-finalized state, which TrustedChainSync publishes from zebrad's indexer gRPC; a separate finalized-tip updater runs until the first parseable streamed block; ValidatorRpcClient calls zebrad's JSON-RPC.](../diagrams/a5-zebra-backend.svg)

*Figure A5-2. Components of the Zebra backend and the calls between them.
Omits the type conversions in `convert.rs`, the per-request construction of
the HTTP client, and the chain-tip channels.*

The in-process read-state service answers each request from its finalized
database, from its copy of the non-finalized chains, or from both; the backend
does not choose. zebrad's JSON-RPC interface supplies the upgrade list,
mempool membership, mempool transaction bytes and transaction submission.

| Source | Requests or methods | Used by | Source |
|---|---|---|---|
| Finalized state: zebrad's RocksDB opened with `open_cf_descriptors_as_secondary` at `<zebra_state_path>/state/v<major>/<network>`, with a temporary secondary directory | every `ReadRequest`, for heights in the finalized region | all `ReadStateChainReader` methods | [`zebra-state 22.0.0` `src/service/finalized_state/disk_db.rs` § `open_cf_descriptors_as_secondary`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/disk_db.rs#L1088) |
| Non-finalized state: the `NonFinalizedState` that `TrustedChainSync` publishes from the gRPC method `non_finalized_state_change`, retained side chains included. Each subscription request carries the tip hashes of all non-finalized chains held locally | every `ReadRequest` that reads the best chain or any chain | all `ReadStateChainReader` methods | [`zebra-rpc 25.0.0` `src/sync.rs` § `subscribe_to_non_finalized_state_change`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L573); [`zebra-rpc 25.0.0` `src/sync.rs` § `update_channels`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L622) |
| Finalized tip updater: a separate task that follows the gRPC method `chain_tip_change` until the syncer receives its first parseable streamed block | — | the `Tip` request before the first non-finalized block | [`zebra-rpc 25.0.0` `src/sync.rs` § `update_finalized_chain_tip`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L94) |
| Validator JSON-RPC (plain HTTP to `validator_address`, Basic or cookie authentication, cookie file re-read on every request) | `getblockchaininfo` | `Chain::reported_upgrades` | [`backends/zebra/src/chain/rpc.rs` § `get_blockchain_info`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L117) |
| | `getrawmempool` | `get_mempool_stream`, `get_transaction`, `get_transaction_status` | [`backends/zebra/src/chain/rpc.rs` § `get_raw_mempool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L125) |
| | `getrawtransaction(txid, 0)` | `get_mempool_stream`, and `get_transaction` for a transaction found only in the mempool | [`backends/zebra/src/chain/rpc.rs` § `get_raw_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L133) |
| | `sendrawtransaction(hex)` | `Chain::broadcast_transaction` | [`backends/zebra/src/chain/rpc.rs` § `send_raw_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L105) |

Each `ChainReader` method issues one `ReadRequest`.

[`zebra-state 22.0.0` `src/request.rs` § `ReadRequest`](https://docs.rs/crate/zebra-state/22.0.0/source/src/request.rs#L1304)
documents the scope of each request.

| `ChainReader` method | `ReadRequest` |
|---|---|
| `tip` | `Tip` |
| `best_chain_block_hash` | `BestChainBlockHash(height)` |
| `raw_block_by_hash` | `AnyChainBlock(Hash)` |
| `block_header_by_hash` | `BlockHeader(Hash)`; any error becomes `None` |
| `sapling_tree_bytes`, `orchard_tree_bytes`, `ironwood_tree_bytes` | `SaplingTree(Hash)`, `OrchardTree(Hash)`, `IronwoodTree(Hash)` |
| `find_fork_point` | `FindForkPoint { known_blocks }`; more than `MAX_BLOCK_LOCATOR_LENGTH` = 101 hashes is an error |
| `transaction` | `Transaction(txid)` |
| `side_chain_transaction` | `AnyChainTransaction(txid)`, `Side` results only |
| `*_subtree_roots` | `SaplingSubtrees`, `OrchardSubtrees`, `IronwoodSubtrees` from index 0, no limit |
| `is_unspent` (feature `spend-index`) | `UnspentBestChainUtxo(outpoint)` |
| `spending_transaction` (feature `spend-index`) | `SpendingTransactionId(Spend)`, which exists only with zebra-state's `indexer` feature |

The reader trait is
[`backends/zebra/src/chain/reader.rs` § `ChainReader`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L42).
Every reader method maps a service error to `ChainError::Backend`, except
`block_header_by_hash`, which maps any error to `None` because zebra-state
reports an unknown hash as an error. An unexpected response variant is
`unreachable!`
([`backends/zebra/src/chain/reader.rs` § `block_header_by_hash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L172)).

The field comment on `TrustedChainSync` says that its non-finalized state
"currently only contains the best chain"
([`zebra-rpc 25.0.0` `src/sync.rs` § `TrustedChainSync`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L77));
the code also holds and publishes side chains, so the side-chain branches of
`get_transaction` and `get_transaction_status` are reachable.

The syncer re-subscribes after `STREAM_RESTART_DELAY` (1 s) when a stream ends,
fails or carries a malformed message, without a delay after
`STREAM_MESSAGE_TIMEOUT` (10 min) without a message, and after a delay of its own
when a subscription or a commit fails
([`zebra-rpc 25.0.0` `src/sync.rs` § `sync`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L303)).
It fetches missing blocks with `get_block` only when its non-finalized state is
empty and the streamed block does not extend the finalized tip of the secondary
([`zebra-rpc 25.0.0` `src/sync.rs` § `try_commit`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L434)).
If the syncer task itself terminates, the read-state service keeps answering
from the last published `NonFinalizedState`, whose tip takes precedence over the
finalized tip
([`zebra-state 22.0.0` `src/service/read/find.rs` § `tip`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/read/find.rs#L53)),
and its readiness check does not inspect the syncer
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

A tree that is present and empty is accepted at any height, also after the
activation of its pool
([`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610)).
Below NU6.3, `zebra-state` reports an empty Ironwood tree for a finalized
height rather than no tree, so the backend also receives the empty frontier as
decoded bytes
([`zebra-state 22.0.0` `src/service/finalized_state/zebra_db/shielded.rs` § `ironwood_tree_by_height`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/zebra_db/shielded.rs#L517)).
The backend tests cover an absent tree before, at and above activation and on
a non-finalized view; none decodes a present, serialized empty tree
([`backends/zebra/src/chain.rs` § `tree_state_as_of_supplies_an_empty_tree_before_activation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L859);
[`backends/zebra/src/chain.rs` § `tree_state_as_of_rejects_a_missing_tree_after_activation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L880)).

The block streams call `get_block` once per height. They end cleanly after the
last height or at the first `None`, and end after yielding an error item when
`get_block` fails
([`backends/zebra/src/chain.rs` § `stream_blocks_inner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L286)).
`stream_blocks(range)` converts the half-open range to the inclusive end
`range.end − 1`, so `stream_blocks(0..0)` yields block 0
([`zcash_protocol 0.12.1` `src/consensus.rs` § `Sub<u32> for BlockHeight`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L196);
derived from the source at the baseline)
([`backends/zebra/src/chain.rs` § `stream_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L430)).

### Mempool

`get_mempool_stream` reads the live tip; a read error is the outer error, and
a missing tip or a tip hash that differs from the view's gives `None`.
Otherwise the stream passes `BranchId::for_height(params, tip + 1)` to
`Transaction::read`
([`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `from_bytes`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2632)). Each
time it is polled, the stream first yields any transaction buffered from the
previous poll, so a tip change is observed only once the buffer is empty. It
then waits for the next one-second tick and reads the live tip: a changed or
missing tip, or a failed read, ends the stream. Otherwise it calls
`getrawmempool` (a failure is logged and retried at the next tick) and, for
each transaction ID not yet in its seen set, adds the ID to the set, then calls
`getrawtransaction`, decodes the hex and parses. A failure of any of these
three steps is logged with `warn!` and the transaction is skipped for the rest
of that stream, because its ID is already in the seen set; a new stream
starts with an empty set. The stream never yields an error item, although the
trait documentation makes consumption errors stream items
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
  reported with its height and time, zero confirmations (the subtraction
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

Submission is evaluated under the relay policy of the deployed node.

### Spend status

The Zebra backend uses the `spend-index` variant of the transparent reads and
does not compile without that feature
([Feature matrix](building-blocks.md#feature-matrix)).
`outpoint_spend_status` asks `UnspentBestChainUtxo`; if the output is
unspent the answer is `Unspent`. Otherwise it asks `SpendingTransactionId`, a
separate live request: `Some` gives `SpentBy`, `None` gives
`SpentSpenderUnknown`, because the spend index may not have caught up (issue
ZcashFoundation/zebra#10806 in the code comment)
([`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590)).
An outpoint that never existed, or whose output is unmined or was reorganized
out, misses both requests and also gives `SpentSpenderUnknown`; the
data-requests task then leaves the request queued
([Transaction data requests](sync-engine.md#transaction-data-requests)).

### Snapshot consistency

In the default Zebra build five view methods consult live sources:
`find_fork_point`, `get_mempool_stream`, `get_transaction`,
`get_transaction_status` and `outpoint_spend_status`. A wallet build with
`zcashd-import` adds `block_height`
([`backends/zebra/Cargo.toml` § `default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62)).

| Method | Zebra source | Pinned to the view's tip | Source |
|---|---|---|---|
| `tip` | the captured value | yes, without `resolve` | [`backends/zebra/src/chain.rs` § `tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L309) |
| `tree_state_as_of`, `get_block_header`, `get_block`, `stream_blocks_to_tip`, `stream_blocks` | `resolve`, then reads by hash | heights are pinned; for the outcomes after a reorganization see [Snapshots and height resolution](#snapshots-and-height-resolution) | [`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250) |
| `find_fork_point` | `FindForkPoint` | no: the live best chain, with no bound at the view's tip; the cache is not used | [`backends/zebra/src/chain.rs` § `find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L313) |
| `get_mempool_stream` | live `Tip`, JSON-RPC | ends at the first poll, after the buffer drains, that finds the live tip changed, missing or unreadable | [`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437) |
| `get_transaction` | `Transaction`, `AnyChainTransaction`, JSON-RPC | mixed: only `block_hash` of a best-chain result is pinned; see [Transactions and submission](#transactions-and-submission) | [`backends/zebra/src/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L522) |
| `get_transaction_status` | `Transaction`, `AnyChainTransaction`, `getrawmempool` | no | [`backends/zebra/src/chain.rs` § `get_transaction_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L570) |
| `outpoint_spend_status` | `UnspentBestChainUtxo`, `SpendingTransactionId` | no | [`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590) |
| `block_height` | `BlockHeader(Hash)` | no | [`backends/zebra/src/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L607) |
| `Chain::get_*_subtree_roots` | `*Subtrees` | not a view method: live | [`backends/zebra/src/chain.rs` § `get_sapling_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L186) |

## Consensus compatibility

`check_consensus_compatibility` compares the network upgrades that the node
reports with those this build expects. `zallet start` runs it once, after
`build` and before the wallet database is opened;
[other commands that construct the backend](startup-and-supervision.md#other-commands-that-construct-the-backend)
do not run it
([`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517)).

![Activity diagram of check_consensus_compatibility: reported_upgrades, which can fail; detect_incompatibilities over the union of branch IDs; return Ok(None) if none; otherwise read the tip, which can fail; classify; and either return the Init error or return Ok(Some(D)) as the shutdown height.](../diagrams/p6-compatibility.svg)

*Figure A5-4. The consensus compatibility check. Shows its reads, its three
results and its error exits. Omits the comparison of one branch, which is the
table under [Comparison](#comparison).*

### Upgrade schedules

**Zallet.** Zallet defines no branch ID, and no activation height for Mainnet
or Testnet; it takes them from `zcash_protocol` 0.12.1
([`zcash_protocol 0.12.1` `src/consensus.rs` § `TryFrom<u32> for BranchId`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L817)).
Regtest heights come from
[`consensus.regtest_nuparams`](cli-and-config.md#configuration-keys).
`NETWORK_UPGRADES` lists the twelve upgrades that the check examines,
Overwinter to NU8; it excludes Sprout (branch ID 0)
([`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22)).
`zcash_protocol` defines `NuTachyon` only under
`cfg(zcash_unstable = "nutachyon")`, which Zallet does not set. For NU5 the
pinned crate gives the branch ID `0xC2D6D0B4`
([`zcash_protocol 0.12.1` `src/consensus.rs` § `BranchId::Nu5`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L828);
[ZIP 252](https://zips.z.cash/zip-0252#specification)).

**The node.** The Zebra `reported_upgrades` reads only the `upgrades` map of
`getblockchaininfo`, whose keys are hexadecimal branch IDs; a key that does
not parse is `ErrorKind::Init`. Any error of `reported_upgrades`, from client
setup, the call or decoding, ends the check
([`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154)).

On regtest the node's heights are configured in zebrad, not in Zallet. The
divergence described under [Construction](#construction) applies to them too:
with a `regtest_nuparams` that is empty or ends before Canopy, the check finds
the remaining upgrades up to Canopy scheduled by the node only (derived from the
source at the baseline)
([`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `new_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L1314)).

### Comparison

`detect_incompatibilities` examines the union of the branch IDs that the node
reports and those of `NETWORK_UPGRADES`, each once, in ascending numeric order
([`zallet-core/src/components/chain.rs` § `detect_incompatibilities`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L347)).
For each branch, `branch_incompatibility` compares two heights:

- **Node.** The reported `activation_height` when the status is `Active` or
  `Pending`; absent when the status is `Disabled` or the branch is not
  reported.
- **Expected.** `scheduled_activation_height`: the minimum activation height
  of that upgrade and of every later one in `NETWORK_UPGRADES`, or absent if
  none has a height. Sprout takes the minimum over the whole list
  ([`zallet-core/src/components/chain.rs` § `scheduled_activation_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L390)).

| Branch ID recognized | Expected | Node | Result | Divergence height |
|---|---|---|---|---|
| yes | `e` | `n = e` | compatible | — |
| yes | `e` | `n ≠ e` | `ActivationHeightMismatch` | `min(e, n)` |
| yes | `e` | absent | `ActivationHeightMismatch` | `e` |
| yes | absent | `n` | `ActivationHeightMismatch` | `n` |
| yes | absent | absent | compatible | — |
| no | — | `n` | `UnknownUpgrade` | `n` |
| no | — | absent | compatible | — |

Source: [`zallet-core/src/components/chain.rs` § `branch_incompatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L421).

### Result

| Condition | Log | Return value |
|---|---|---|
| No incompatibility | "Backing full node consensus rules are compatible with this Zallet build" | `Ok(None)`, without reading the tip |
| `snapshot` or `tip` fails | — | `ErrorKind::Chain`, without classifying |
| `Decision::Diverged`: a divergence height is at or below the tip | "Backing full node follows incompatible consensus rules: …" | `ErrorKind::Init`, `err-init-incompatible-consensus`, listing the diverged upgrades only; `zallet start` exits with 1 |
| `Decision::Pending`: every divergence height is above the tip | `warn-init-pending-incompatible-consensus`, listing every incompatibility | `Ok(Some(D))`, where `D` is the earliest divergence height; it becomes the [shutdown height](../glossary.md#shutdown-height) ([The sync engine](sync-engine.md)) |

Sources: [`zallet-core/src/components/chain.rs` § `classify`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L486);
[`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517).

In the Zebra backend the tip is that of the local read-state service, a read
separate from the JSON-RPC upgrade report, so the two can reflect different
progress. The snapshot fails when the read state has no tip yet
([`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204)).

Both messages describe an upgrade in one of two forms, where `<side>` is
`activates it at height <h>` or `does not schedule it`
([`zallet-core/src/components/chain.rs` § `describe`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L309)):

| Incompatibility | Form |
|---|---|
| `UnknownUpgrade` | `<name> (branch ID <8 hex>, unrecognized, activates at height <n>)` |
| `ActivationHeightMismatch` | `<name> (branch ID <8 hex>): full node <side>, but this Zallet build <side>` |

The name is the node's if it reported the branch, otherwise the `BranchId`
debug name.

### Test coverage

Unit tests cover matching, mismatched, disabled, unknown and omitted upgrades,
the classification, and the three results of the check. A property test
asserts that a regtest network with every upgrade at one height is compatible
with a node that reports the same heights. The two comparison rows for a
recognized branch that this build does not schedule have no direct assertion;
that case is tested through `scheduled_activation_height` alone
([`zallet-core/src/components/chain.rs` § `recognized_upgrade_with_mismatched_height_is_flagged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1135);
[`zallet-core/src/components/chain.rs` § `coincident_regtest_activations_are_compatible`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1424);
[`zallet-core/src/components/chain.rs` § `check_defers_shutdown_when_the_only_incompatibility_is_pending`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1558);
[`zallet-core/src/components/chain.rs` § `branch_with_no_scheduled_upgrade_is_unscheduled`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1396)).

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
No test here runs the Zebra backend against a live zebrad
([ADR 0010](../adr/0010-stack-tests-in-integration-tests.md)).

## Adding a backend

1. Create a Cargo workspace under `backends/<name>/` with a binary
   `zallet-<name>` that calls `zallet_core::application::boot(&Factory,
   languages)`
   ([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17)).
   Copy the build script that sets the default `zallet_build`
   ([`backends/zebra/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/build.rs#L5)).
2. Implement `ChainFactory` with `NAME = "<name>"`. The trait requires
   `Send + Sync + 'static`, and `build` returns a future that is `Send`.
   The Zebra backend offers no model for a task that reports loss of service: its
   lifecycle task never ends and does not monitor the syncer.
3. Implement `Chain` and `ChainView`, both `Clone + Send + Sync + 'static`,
   including the methods behind the `spend-index`, `zallet_build` and
   `zcashd-import` conditions that the binary's features enable. The async
   methods return `Send` futures; the two block stream methods return a
   `BoxStream` directly. The absence, snapshot and error contracts are those of
   the tables under [Traits](#traits) and
   [Value and error types](#value-and-error-types).
4. Register the new workspace and package explicitly in the three scripts below
   and in CI, none of which discovers a new directory under `backends/`, and keep
   its wallet crates in [lockstep](dependencies.md#the-lockstep-rule)
   ([`utils/check-lockstep.sh` § `LOCKFILES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L19);
   [`utils/sync-lockfiles.sh` § `DIRS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/sync-lockfiles.sh#L32);
   [`utils/bump-version.sh` § `PACKAGES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L34)).
5. Install the binary where the [launcher](../glossary.md#launcher) can find it
   ([Launcher dispatch](startup-and-supervision.md#launcher-dispatch)).

The workspace layout is described on [Building blocks](building-blocks.md).

## Open questions

1. Whether the fixed-history contract of `Chain::snapshot` is meant to cover
   transaction lookups, which read live sources in the Zebra backend
   ([Snapshot consistency](#snapshot-consistency)), was not established.
2. How the supervisor should observe a termination of `TrustedChainSync` is not
   settled: the lifecycle task is `pending()` with a `TODO`. Whether the pinned
   `zebra-rpc` offers a way other than the join handle was not established.
3. `MAX_REORG_DEPTH` is a literal 1000 rather than an import of zebra-state's
   constant, so a change in Zebra would not propagate.
4. `validator_cookie_path` is used as given, while `zebra_state_path` is
   resolved against the data directory. The rationale is not recorded.
5. The consensus compatibility check compares activation heights but not the
   node's network; it relies on the backend being built for the configured
   network. Whether a network comparison is intended is not recorded.

## References

- [Zebra](../references.md#zebra)
- [`zebra-chain`](../references.md#zebra-chain)
- [`zebra-consensus`](../references.md#zebra-consensus)
- [`zebra-rpc`](../references.md#zebra-rpc)
- [`zebra-state`](../references.md#zebra-state)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zcash_primitives`](../references.md#zcash_primitives)
- [`zcash_protocol`](../references.md#zcash_protocol)

