# Zallet engineering guide

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

This guide describes how Zallet works, for an engineer who knows Rust and is
new to Zallet, and possibly to Zcash. It covers the protocol rules that a
wallet depends on, the architecture of Zallet, and the differences from the
[zcashd](glossary.md#zcashd) wallet that Zallet replaces. This page states the
scope, gives the reading order, lists the pages, and follows one received
[shielded note](glossary.md#shielded-note) from a block to a field of a
balance response.

The guide complements the operator documentation in the rest of this book. It
links to those pages and does not repeat them.

## Scope and baseline

Every statement about code describes Zallet at commit
`60175376b95cbab0cb833b6d3258b236aba390c8` (`main`, four commits after release `v0.1.0-beta.5`), with the
dependency versions in its two lockfiles. [References](references.md#revisions)
lists every pinned source. [Conventions](conventions.md) states the rules that
the pages follow, the citation formats and the diagram notations.

The guide is derived from source. Nothing in it was executed. A behaviour is
described as observed only where a test that asserts it is cited.

Zallet is in beta. Its interfaces and its database can change between
releases; see the [introduction to this book](../README.md).

In scope:

- The parts of the Zcash protocol that determine wallet behaviour: value,
  keys, notes, trees, transactions, fees and upgrades.
- Every component of Zallet, its interfaces, its stored state and its
  behaviour over time.
- The zcashd wallet as a comparison baseline, to the level of a method
  parameter, a configuration option or a stored record.

Out of scope:

- Consensus validation and peer-to-peer networking, which belong to the
  [full node](glossary.md#full-node).
- The internals of the proof systems. The guide treats a
  [zero-knowledge proof](glossary.md#zero-knowledge-proof) at its interface.
- Installation and day-to-day operation, which the
  [user guide](../guide/setup.md) and
  [Operating Zallet](../operations/README.md) cover.

## What the reader can do afterwards

A reader who completes the guide can perform four tasks without help:

1. Trace a received note from a block to a balance.
2. Trace a payment from a [JSON-RPC](glossary.md#json-rpc) request to a
   broadcast transaction.
3. State what survives a [reorganization](glossary.md#reorganization) and a
   process restart.
4. State what happens to a given zcashd wallet capability, option, record or
   key when its owner moves to Zallet.

[A first trace](#a-first-trace) on this page is a short form of the first
task. [End-to-end traces](architecture/end-to-end-traces.md) covers the first
three in full. The [comparison with the zcashd wallet](zcashd-gap/README.md)
covers the fourth.

## A full-node wallet

A full-node wallet holds keys and wallet state, and reads complete chain data
from a full node that it trusts, in place of a remote server that serves
compact data. zcashd combined the node and the wallet in one process. Zallet
is the wallet only. Its node is [zebrad](glossary.md#zebrad), a separate
process on the same host.

![C4 system context: an operator and a JSON-RPC client use Zallet; Zallet reads from zebrad, which connects to the Zcash network; Zallet reads zcashd files on import.](diagrams/readme-context.svg)

*Figure 1. System context. Shows the actors and systems around Zallet and the
interface on each edge. Omits the files inside the [data directory](glossary.md#data-directory) and the
processes inside Zallet, which [Context and deployment](architecture/context.md)
and [Building blocks](architecture/building-blocks.md) show.*

The responsibilities divide as follows.

| Responsibility | Node (zebrad) | Wallet (Zallet) |
|---|---|---|
| Peer-to-peer networking, block and transaction relay | Yes | No |
| Consensus validation, choice of the [best chain](glossary.md#best-chain) | Yes | No. Zallet accepts the chain that the node reports. |
| Storage of blocks and of the global [note commitment trees](glossary.md#note-commitment-tree) | Yes | Reads them through the [chain backend](glossary.md#chain-backend). |
| [Mempool](glossary.md#mempool) | Yes | Reads it. Submits the transactions it creates when `external.broadcast` is true (the default); otherwise it stores them and returns their identifiers. |
| Keys and addresses | No | Yes: the [keystore](glossary.md#keystore) and the [wallet database](glossary.md#wallet-database). |
| Detection of the wallet's notes and outputs | No | Yes: the [sync engine](glossary.md#sync-engine) scans the block ranges the wallet needs, performs [trial decryption](glossary.md#trial-decryption) of their shielded outputs, and matches [transparent outputs](glossary.md#unspent-transaction-output) by [receiver](glossary.md#receiver) and transparent spends by spent [outpoint](glossary.md#outpoint). |
| [Witnesses](glossary.md#witness) for the wallet's notes | No | Yes: a sparse copy of each tree in the wallet database. |
| Balances and transaction history of the wallet's accounts | No. zebrad answers indexed queries about [transparent addresses](glossary.md#transparent-address) that a caller supplies. | Yes. |
| Transaction construction, proving and signing | No | Yes. |
| Agreement on the [network-upgrade](glossary.md#network-upgrade) schedule | No | Yes: the [consensus compatibility check](glossary.md#consensus-compatibility-check) in `zallet start` compares the upgrades that the node reports with the wallet's parameters. It refuses to start on a divergence already active, and stops scanning before a known future one. |

Zallet reaches the node only through the chain backend. In
`v0.1.0-beta.5` one backend exists, for [Zebra](glossary.md#zebra). It reads zebrad's state
database on disk, follows the [chain tip](glossary.md#chain-tip) over zebrad's
indexer gRPC interface, and uses zebrad's JSON-RPC interface for node
information, the mempool and transaction submission.
[The chain interface](architecture/chain-interface.md) describes it.

Sources:
[`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73),
[`zallet-core/src/components/chain.rs` § `Chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L141),
[`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517),
[`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238),
[`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `find_transparent_spends`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L545),
[`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661),
[`zallet-core/src/config.rs` § `broadcast`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L455).

## Reading order

A newcomer reads the pages in this order. The identifiers are those of the
[document map](#document-map).

1. This page.
2. `P1`, then `A1`, `A2` and `A3`: what value is, what the system is, what
   its parts are and how it starts.
3. `P2`, `P7` and `A8`: keys and addresses, the transparent protocol, and the
   keystore.
4. `P3`, `A5`, `A6` and `A7`: notes and trees, the chain interface, the sync
   engine and the data model. After this step the first task is within reach.
5. `P4`, `P5` and `P6`, then `A9` and `A10`: transactions, fees, upgrades,
   the JSON-RPC interface and transaction construction. After this step the
   second task is within reach.
6. `A4`: the end-to-end traces, which combine the pages above and settle the
   third task.
7. `A11` to `A15`: commands, the zcashd importers, cross-cutting concerns,
   operations and dependencies.
8. `G1` to `G6`: the comparison with the zcashd wallet, for the fourth task.
9. The [decision records](adr/README.md), then
   [Working on Zallet](working-on-zallet.md).

The [glossary](glossary.md), [conventions](conventions.md) and
[references](references.md) are lookup targets. Every page links a term to
its glossary entry at first use.

## Document map

![UML package diagram: the README introduces the protocol pages; the architecture pages implement the protocol rules; the comparison and the decision records build on the architecture; the protocol, architecture and comparison pages import the lookup pages.](diagrams/readme-document-map.svg)

*Figure 2. Document map. Shows the packages of the guide, the pages in each
and the dependency between packages; the dotted arrows are the lookup
dependencies of the protocol, architecture and comparison sections. Omits links
between individual pages.*

Each page carries its own status line, which is the authority for its status.
[Conventions](conventions.md#page-template) defines the status values.

### Front matter and lookup

| Page | Content |
|---|---|
| [Introduction](README.md) | This page: scope, reading order, document map, first trace. |
| [Working on Zallet](working-on-zallet.md) | Workspaces, build configurations, tests, contribution rules, "where is" table, guided exercises. |
| [Glossary](glossary.md) | The single definition of every term and acronym. |
| [Conventions](conventions.md) | Page template, style, citation formats, diagram notations. |
| [References](references.md) | Specifications, proposals, crates and software, with pinned revisions. |

### Protocol

| ID | Page | Content |
|---|---|---|
| `P1` | [Overview](protocol/overview.md) | Transparent and shielded value, the pools, what a wallet tracks per pool. |
| `P2` | [Keys and addresses](protocol/keys-and-addresses.md) | Seeds, derivation, [key scopes](glossary.md#key-scope), viewing and [spending authority](glossary.md#spending-key), [unified addresses](glossary.md#unified-address) and keys. |
| `P3` | [Notes, nullifiers and commitment trees](protocol/notes-and-trees.md) | Notes, commitments, nullifiers, trial decryption, trees, anchors, witnesses, checkpoints. |
| `P4` | [Transactions](protocol/transactions.md) | Versions, bundles, identifiers, expiry, [memos](glossary.md#memo), [payment requests](glossary.md#payment-request), partially created transactions. |
| `P5` | [Fees and wallet policy](protocol/fees-and-policy.md) | Fees, [dust](glossary.md#dust), [confirmations](glossary.md#confirmation), change, [privacy policy](glossary.md#privacy-policy), relay rules, and which layer owns each rule. |
| `P6` | [Network upgrades](protocol/network-upgrades.md) | The upgrade mechanism, the upgrades and their activation, node compatibility. |
| `P7` | [The transparent pool](protocol/transparent.md) | Unspent outputs, scripts, address discovery, spend detection, [coinbase maturity](glossary.md#coinbase-maturity). |

### Architecture

| ID | Page | Content |
|---|---|---|
| `A1` | [Context and deployment](architecture/context.md) | Goals, non-goals, constraints, external actors and interfaces, deployment. |
| `A2` | [Building blocks](architecture/building-blocks.md) | Workspaces, crates, modules of `zallet-core`, build configurations and features. |
| `A3` | [Startup and supervision](architecture/startup-and-supervision.md) | [Launcher](glossary.md#launcher) dispatch, boot, start order, task ownership, shutdown. |
| `A4` | [End-to-end traces](architecture/end-to-end-traces.md) | Receive, reorganization and restart, mempool, account creation, the payment paths, import, unlock. |
| `A5` | [The chain interface](architecture/chain-interface.md) | The four chain traits, their types and errors, the Zebra backend. |
| `A6` | [The sync engine](architecture/sync-engine.md) | Tasks, the boundary between them, fork location, tree recovery, scan steps, status. |
| `A7` | [Data model](architecture/data-model.md) | The database layer, the schema by functional group, the query side, migrations, state inventory. |
| `A8` | [The keystore](architecture/keystore.md) | Encryption of key material, lock state, the kinds of key material, the backup gate. |
| `A9` | [The JSON-RPC interface](architecture/json-rpc.md) | Method traits, registration by build, middleware, authentication, errors, [asynchronous operations](glossary.md#asynchronous-operation). |
| `A10` | [Transaction construction](architecture/transaction-construction.md) | Request to proposal to transaction to broadcast; privacy policy; the `pczt_*` methods. |
| `A11` | [Commands and configuration](architecture/cli-and-config.md) | Every command, every configuration section, the data directory. |
| `A12` | [Importing from zcashd](architecture/zcashd-migration.md) | The configuration and wallet importers, stage by stage. |
| `A13` | [Cross-cutting concerns](architecture/crosscutting.md) | Errors, localization, logging, secrets, concurrency rules, testing, trust boundaries. |
| `A14` | [Operations and diagnosis](architecture/operations-and-diagnosis.md) | Status, locks, incomplete scans, backup and restore, repair, upgrade limits. |
| `A15` | [Dependencies](architecture/dependencies.md) | Each ecosystem crate: pinned version, role, users; the [lockstep](glossary.md#lockstep) rule. |

### Comparison with the zcashd wallet

| ID | Page | Content |
|---|---|---|
| `G1` | [Comparison with the zcashd wallet](zcashd-gap/README.md) | Method, classification, counts, principal gaps. |
| `G2` | [The zcashd wallet](zcashd-gap/wallet-architecture.md) | The structure of the zcashd wallet, as the baseline. |
| `G3` | [JSON-RPC methods](zcashd-gap/rpc.md) | Every wallet-relevant zcashd method against Zallet, to parameter and field level. |
| `G4` | [Storage and keys](zcashd-gap/storage-and-keys.md) | Every zcashd wallet store, record and key type against Zallet storage. |
| `G5` | [Behaviour](zcashd-gap/behaviour.md) | Accounts, change, confirmations, selection, fees, rescan, reorganization, notifications. |
| `G6` | [Configuration options](zcashd-gap/config-options.md) | Each zcashd wallet option and its Zallet key and runtime consumer. |

### Decision records

| Page | Content |
|---|---|
| [Architecture decision records](adr/README.md) | The index of the decision records `0001` to `0013`, which give the reconstructed reasons for the principal design choices. Each record is a page of its own, listed in the index. |

## A first trace

This section follows one note from the node to a balance response. Each step
names the code that performs it. The pages named at each step give the detail.

### Setting

- The build is the [wallet build](glossary.md#wallet-build) with the Zebra
  backend, and `rpc.bind` names a listen address. The JSON-RPC server is
  disabled when `rpc.bind` is empty, which is the default.
- The wallet holds one [wallet account](glossary.md#wallet-account). Its
  [sync status](glossary.md#sync-status) is `Synced`, and every block up to
  [block height](glossary.md#block-height) *H* − 1 is scanned: no
  [scan range](glossary.md#scan-range) above the `Scanned` priority remains.
  A `Synced` status alone does not imply this, because it allows the
  [fully scanned height](glossary.md#fully-scanned-height) to trail the tip by
  up to `sync.lock_threshold` blocks.
- The node adds block *H* to the best chain. No reorganization occurs.
- A transaction in block *H*, created by another wallet and not marked as
  trusted, pays *v* [zatoshi](glossary.md#zatoshi) to a shielded address of
  the account. *v* exceeds the [marginal fee](glossary.md#marginal-fee). The
  note is unspent and has no lock.
- A client then calls `z_getbalances` with no argument, after the steady-state
  task has committed block *H* and published its status (step 8). A call
  made while block *H* is being scanned reads the state before it: the
  handler does not wait for the sync engine.

The control flow and the balance mapping are the same for the
[Sapling](glossary.md#sapling-pool), [Orchard](glossary.md#orchard-pool) and
[Ironwood](glossary.md#ironwood-pool) pools. The scanner uses pool-specific
decryption domains, commitments and nullifier derivations, and each pool has
its own tree; the table name and the key in the response differ. Below,
`{pool}` stands for `sapling`, `orchard` or `ironwood`.

Sources:
[`zallet-core/src/config.rs` § `bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L802),
[`zallet-core/src/components/sync/status.rs` § `SyncSignals::status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59),
[`zcash_client_backend 0.26.0` `src/scanning.rs` § `ScanningKeyOps`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L64).

### From the chain view to the database

![Sequence diagram: steady_state_iteration obtains a ChainView from Chain::snapshot and reads the new tip; scan_block obtains the tree state, queues the block on the decryptor, reads the wallet's tracked outputs and receivers, then awaits the decrypted block; DbConnection writes block, transaction, enhancement request, note, tree and scan queue in one transaction; z_getbalances then passes the sync gate and reads the wallet summary.](diagrams/readme-first-trace.svg)

*Figure 3. The first trace. Shows the calls between the steady-state task, the
chain, the [chain view](glossary.md#chain-view), the block scanner, the
[batch decryptor](glossary.md#batch-decryptor) handle, the database
connection, the status channel (writer half for the sync engine, reader half
for the handler) and the JSON-RPC handler, with the preconditions of the query.
Omits the update of
the [sync boundary](glossary.md#sync-boundary), the notification of the data-request task, the later
retrieval of the full transaction and memo, [transparent outputs](glossary.md#unspent-transaction-output), and every
error branch.*

| Step | What happens | Code |
|---|---|---|
| 1 | The steady-state task takes a [chain view](glossary.md#chain-view) and reads its tip. The tip differs from the previous one, so the task publishes the new tip height to the status channel. | [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956) |
| 2 | The task sends a [block locator](glossary.md#block-locator) to the view. The [fork point](glossary.md#fork-point) equals the previous tip, so nothing is rewound. | [`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510) |
| 3 | The task streams the blocks above the previous tip. It receives block *H*. | [`zallet-core/src/components/sync.rs` § `stream_blocks_to_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1019) |
| 4 | `scan_block` reads the tree state as of *H* − 1 from the view. This gives the [frontier](glossary.md#frontier) of each tree before block *H*. | [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238) |
| 5 | `scan_block` queues the block on the [batch decryptor](glossary.md#batch-decryptor), which performs trial decryption with the account's [scanning keys](glossary.md#scanning-keys). One output decrypts. | [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `queue_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L167) |
| 6 | `full::scan_block` builds a `ScannedBlock`: the note, its [note position](glossary.md#note-position) in the tree, its [nullifier](glossary.md#nullifier), and the [note commitments](glossary.md#note-commitment) of the block. | [`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399) |
| 7 | `put_blocks` writes the result in one SQLite transaction; see below. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `put_blocks`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2290) |
| 8 | The task records *H* as the wallet's chain tip, then publishes the [fully scanned height](glossary.md#fully-scanned-height), marks the tip as reached and clears any recovery state. | [`zallet-core/src/components/sync.rs` § `update_chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1045), [`zallet-core/src/components/sync.rs` § `set_fully_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1068) |

Step 7 records the mined note. The transaction contains these writes, in this
order:

| Write | Effect | Code |
|---|---|---|
| `put_block_meta` | A row in `blocks` for height *H*. | [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359) |
| `put_tx_meta` | A row in `transactions` with `mined_height` = *H*. | Same function. |
| `queue_tx_retrieval` | An `Enhancement` [transaction data request](glossary.md#transaction-data-request) for the full transaction, inserted only if the raw transaction is not already stored (for example from the mempool). | Same function; [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `queue_tx_retrieval`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5949) |
| `put_received_note` | An upsert of the row in `{pool}_received_notes` with the value, the position and the nullifier; a [memo](glossary.md#memo) already stored for the note is kept. | Same function. |
| Tree update | The block's commitments are appended to the wallet's copy of each tree; the note's leaf is marked; a [tree checkpoint](glossary.md#tree-checkpoint) at *H* is created in every tree, because *H* lies within `PRUNING_DEPTH` (100) blocks of the tip. | [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L729) |
| `notify_scan_complete` | The [scan queue](glossary.md#scan-queue) records *H* as scanned. `mark_stabilized_notes` then sets `witness_settled_height` on the note row. | [`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `scan_complete`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L606), [`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `mark_stabilized_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L780) |

After the block loop the steady-state task wakes the data-request task, which
later fetches the transaction and stores it with `decrypt_and_store_transaction`
in a transaction of its own. That write fills the memo on the same note row and
does not count the note a second time. A transaction the node does not know
completes the request with a status update; an `InvalidData` chain error ends
the task; other chain errors leave the request for a later wake.
Source: [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347).

[The sync engine](architecture/sync-engine.md) describes steps 1 to 8 with
their error branches. [Data model](architecture/data-model.md) describes the
tables. [Notes, nullifiers and commitment trees](protocol/notes-and-trees.md)
explains positions, checkpoints and witnesses.

### From the database to the response

`z_getbalances` exists only in the wallet build. Its handler performs three
steps.

1. **The [sync gate](glossary.md#sync-gate).** `ensure_synced` reads the
   status channel. While a recovery from a reorganization is in progress the
   status is `Recovering`, whatever the heights. Otherwise it is `Synced` when
   the steady-state task has reached the tip at least once, a fully scanned
   height is known, and the tip is at most `sync.lock_threshold` blocks
   (default 100) above it; in every other case it is `CatchingUp`. Unless the
   status is `Synced`, the method returns an error and reads nothing: code −10
   while catching up, code −2 while recovering.
2. **The summary.** `get_balances::call` maps `minconf` to a
   [confirmations policy](glossary.md#confirmations-policy) and calls
   `get_wallet_summary`. With no `minconf`, the policy is
   `ConfirmationsPolicy::new_symmetrical(1, false)`: the shielded note of the
   trace needs one [confirmation](glossary.md#confirmation). If the scan
   queue is empty, no account exists, or scan progress cannot be estimated,
   there is no summary and the method returns code −28.
3. **The mapping.** For each account and pool the summary holds five values.
   The handler maps them to the response.

Sources:
[`zallet-core/src/components/json_rpc/methods.rs` § `get_balances`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1308),
[`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131),
[`zallet-core/src/components/sync/status.rs` § `SyncSignals::status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59),
[`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921),
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156),
[`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349).

| Value in the summary (`Balance`) | Field of `accounts[i].{pool}` in `z_getbalances` |
|---|---|
| `spendable_value` | `spendable.valueZat` |
| `change_pending_confirmation` + `value_pending_spendability` | `pending.valueZat`, omitted when zero |
| `uneconomic_value` | `dust.valueZat`, omitted when zero |
| `locked_value` | Not reported. The handler sets `locked` to `None`. |

The same three values are added into `accounts[i].total`. The pool object is
omitted when all three are zero.

Sources:
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `opt_balance_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L260),
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `opt_balance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L280),
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L245).

### The rules that decide the field

`get_wallet_snapshot` computes the summary for a transaction that would be
mined in the next block. Its [target height](glossary.md#target-height) is the
wallet's chain tip plus one, here *H* + 1. It classifies each unspent note of
an unexpired transaction by the first rule in this table that applies.

| Order | Rule | Condition | Value in the summary |
|---|---|---|---|
| 1 | Economic value | The note value is at most the marginal fee at the target height. | `uneconomic_value` |
| 2 | Lock | The note is spendable (rule 3) and its `lock_expiry_height` is at or above the target height. | `locked_value` |
| 3 | Spendable | All the conditions of the next table hold. | `spendable_value` |
| 4 | Change | The note is a [change output](glossary.md#change-output) that is unmined or mined above target height − trusted confirmations. | `change_pending_confirmation` |
| 5 | Otherwise | | `value_pending_spendability` |

Source:
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_snapshot`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3016),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `is_spendable`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3169).

A note is spendable when all of these hold.

| Condition | Rule | In the trace | Code |
|---|---|---|---|
| Anchor exists | The policy depth is target height − the trusted confirmations count (`minconf` for `z_getbalances`). Each tree's latest checkpoint at or below the policy depth is a candidate; a tree with none is skipped. At least one candidate must exist, all candidates must give the same height, and every block above that height up to the policy depth must be scanned. The result is the [anchor height](glossary.md#anchor-height); otherwise there is no anchor and no note is spendable. | Policy depth (*H* + 1) − 1 = *H*. Every tree has a checkpoint at *H*. The anchor height is *H*. | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740) |
| Anchor in the note's pool | The note's own pool tree has a checkpoint at the anchor height. | Checkpoint at *H*, created in step 7. | [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `anchor_frontier_available`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L400) |
| Note at or below the anchor | The note's block is at or below the anchor height. | *H* ≤ *H*. | [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `note_spendable_at_anchor_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L494) |
| Scan completeness | `witness_settled_height` (*s*) is set on the note. No range above `Scanned` priority overlaps the [pruning window](glossary.md#pruning-depth) (tip − `PRUNING_DEPTH`, min(tip, policy depth)], with `PRUNING_DEPTH` = 100; the window starts at the tip even when `minconf` moves the policy depth further back. The note's [witness](glossary.md#witness) region (*s*, min(anchor height, end of the note's [shard](glossary.md#shard))] is settled or has no such range. | *s* is set in step 7. The window (*H* − 100, *H*] and the witness region contain no unscanned range, by the assumption of the setting. | [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `AnchorConditions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L426), [`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `prunable_window_fully_scanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L104) |
| Confirmations | The note's mined height is at or below target height − required confirmations. The required count depends on whether the transaction is marked trusted and on the receiving [key scope](glossary.md#key-scope); an ordinary external receipt in a transaction not marked trusted uses the untrusted count. With the symmetric policy of `z_getbalances` both counts are equal. | *H* ≤ (*H* + 1) − 1. | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769) |

In the trace the value *v* exceeds the marginal fee, the note has no lock and
all five conditions hold. The note counts in `spendable_value`. The response
contains *v* in `accounts[i].{pool}.spendable.valueZat` and in
`accounts[i].total.spendable.valueZat`.

Three remarks apply to the rules.

- **Locks.** A [locked output](glossary.md#locked-output) that is economic
  and otherwise spendable is counted in `locked_value`; a locked note that
  fails rule 1 or rule 3 stays in the bucket those rules give it.
  `z_getbalances` and `z_getbalanceforaccount` do not report `locked_value`;
  `z_gettotalbalance` includes it in `private` for shielded notes. No call in
  `zallet-core` requests a lock at the baseline: a search for `LockRequest`
  and `lock_outputs(` finds only the delegation in
  [`zallet-core/src/components/database/connection.rs` § `lock_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L1034).
  The rule therefore affects only a database in which another program set a
  lock. This is derived from the source.
- **`minconf` of zero.** `z_getbalances` maps `minconf` = 0 to the same
  counts as `minconf` = 1. The balance computation passes
  `SpendPurpose::Payment`, for which the zero-confirmation allowance does not
  apply.
- **Other methods.** `z_getbalanceforaccount` reports only `spendable_value`,
  as `pools.{pool}.valueZat`. `z_gettotalbalance` passes the sync gate and
  then requires `include_watchonly` = `true`: an omitted or `false` value
  returns code −1. With `true` it reports the sum of spendable, locked and
  both pending values over the three
  [shielded pools](glossary.md#shielded-pool) as `private`, and the
  transparent totals separately as `transparent`, as
  [ZEC](glossary.md#zec) strings. When there is no summary it reports zero
  totals instead of code −28.

Sources:
[`zcash_client_sqlite 0.24.0` `src/wallet/locking.rs` § `is_locked_at`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L242),
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance::total`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L343),
[`zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs` § `response_for_balance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs#L113),
[`zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L37),
[`zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs` § `total_balance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L71),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `is_spendable`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3169).

[Fees and wallet policy](protocol/fees-and-policy.md) states the confirmations
policy in full. The operator page
[Notes, confirmations, and fees](../concepts/notes.md) gives the short form.

### Exercise

One condition changes: the client calls `z_getbalances` with `minconf` = 10,
immediately after block *H* is scanned. Everything else is as in the trace.

Predict, before reading the answer:

1. The field of `accounts[i].{pool}` that contains *v*.
2. The height of the chain tip at which *v* moves to `spendable`.

**Answer.**

1. `pending.valueZat`. The target height is *H* + 1 and the policy requires 10
   confirmations, so the confirmations condition requires a mined height at
   or below *H* − 9. The note was mined at *H*. The anchor condition fails for
   the same reason: the policy depth is *H* − 9, so the anchor height, if one
   exists, is at most *H* − 9, below the note's block. The note is not
   spendable, so rules 2 and 3 do not apply. It is not a change output, so
   rule 4 does not apply. Rule 5 puts *v* in `value_pending_spendability`,
   which the handler reports in `pending`. The `{pool}` object is present
   because `pending` is not zero; its `spendable.valueZat` is present and
   does not include *v*.
2. *H* + 9, as the wallet's chain tip after `update_chain_tip`. The target
   height is then *H* + 10, and the policy depth is *H* + 10 − 10 = *H*. The
   confirmations condition holds. The checkpoint at *H* is still within
   `PRUNING_DEPTH` of the tip, so the anchor height is *H*, provided that the
   pruning window (*H* − 91, *H*] and the note's witness region remain
   scanned, as in the setting. Blocks *H* + 1 to *H* + 9 lie above the policy
   depth and do not take part in these checks.

The sync gate does not change the answer when the status is `Synced`. It
depends on the distance between the tip and the fully scanned height, not on
`minconf`.

[End-to-end traces](architecture/end-to-end-traces.md) continues with the case
in which block *H* is removed by a reorganization.

## References

- [Conventions](conventions.md) and [Glossary](glossary.md) of this guide.
- [Revisions](references.md#revisions): the pinned Zallet, zcashd,
  specification and dependency revisions.
- [`zcash_client_backend`](references.md#zcash_client_backend) and
  [`zcash_client_sqlite`](references.md#zcash_client_sqlite): the crates
  that hold the scanning logic and the wallet schema cited in the trace.
- [Zebra](references.md#zebra): the full node behind the chain backend.
- [zcashd](references.md#zcashd): the comparison baseline.
- [C4](references.md#c4) and [UML](references.md#uml): the notations of the
  diagrams on this page.
