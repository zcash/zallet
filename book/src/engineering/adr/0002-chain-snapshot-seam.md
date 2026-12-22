# ADR 0002. The `Chain` and `ChainView` traits are the only seam to the node

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The chain interface](../architecture/chain-interface.md),
[Building blocks](../architecture/building-blocks.md#components-and-interfaces).

## Context

The first chain component wrapped the Zaino indexer as a library
([zcash/zallet#37 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/37)).
The [sync engine](../glossary.md#sync-engine) and the [JSON-RPC](../glossary.md#json-rpc) layer used its
concrete types. The pull request that introduced the traits gives its purpose:
"groundwork for feature-flagging the Zaino dependency and adding an
alternative `zebra-state` + Zebra-RPC backend"
([zcash/zallet#489 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/489)).
In the local history the work lands through merge `986934e` of pull request
#492, which describes itself as a duplicate of #489 made to trigger the
integration tests; its ancestry holds the commits that extract the traits
(`60ec2fb`), make sync generic (`e64bd51`) and make the JSON-RPC layer generic
(`e1abb61`).
The release that moved sync onto the chain index also records that "Chain
queries made by RPC methods now operate against a stable snapshot of the chain
state" (`0.1.0-alpha.4`).

## Decision

`zallet-core` reaches the node only through four traits in
`components::chain`. `Chain` and `ChainView` carry the data operations. A
backend supplies a `ChainFactory`, its `Chain` and its `ChainView`; `zallet-core`
supplies the object-safe `ChainRuntime` for every factory through a blanket
implementation:

| Trait | Role |
|---|---|
| `ChainFactory` | Builds the backend from the configuration. |
| `ChainRuntime` | Object-safe boundary through which commands reach the registered factory. |
| `Chain` | A handle to the source; serves live reads, submission, and `snapshot`. |
| `ChainView` | A [chain view](../glossary.md#chain-view): reads as of the tip that `snapshot` captured. |

The documentation of `ChainView` describes it as "A consistent, reorg-immune
view of the chain as of a fixed tip". Everything downstream of construction
is generic over `C: Chain`. `zallet-core` has no dependency on a node crate
([ADR 0001](0001-backend-per-workspace.md);
[`zallet-core/src/components/chain.rs` § `ChainRuntime for F`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L110)).

## Consequences

Positive:

- A sequence of reads through one view is meant to be mutually consistent, so
  a scan of a block range or a handler that makes several reads sees one
  history. `steps::scan_blocks` collects what one view yields for a batch
  before it queues anything: a stream error discards the batch, and a stream
  that ends cleanly but early yields, and writes, the blocks received so far.
  The scanner does not compare the collected length with the requested range
  (derived from the source at the baseline;
  [The sync engine](../architecture/sync-engine.md#the-sync-boundary-and-history-recovery);
  [`zallet-core/src/components/sync/steps.rs` § `collect_block_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L112)).
- A test double can implement the traits without a node. Pull request #489
  added a `MockChainView` test that "proves the trait is implementable by a
  non-Zaino backend". `MockChainView` and `MockChain` remain in the test
  module at the baseline
  ([`zallet-core/src/components/chain.rs` § `MockChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L931)).
- Failures are a small error type (`Unavailable`, `ViewExpired`,
  `InvalidData`, `Backend`), so the engine decides what to retry without
  knowing the backend. Absence is represented per method: an optional lookup
  returns `Ok(None)`, an unknown transaction status is `TxidNotRecognized`, a
  snapshot of a source with no tip is `Unavailable`, and a tree that cannot be
  read at or after its pool's activation is `Unavailable` rather than an empty
  tree ([The chain interface](../architecture/chain-interface.md#chainview)).

Negative:

- The view contract is stronger than the [Zebra](../glossary.md#zebra) backend delivers. In the
  default Zebra build five view methods consult live sources:
  `find_fork_point`, `get_transaction`, `get_transaction_status` and
  `outpoint_spend_status` are live lookups, and `get_mempool_stream` follows
  the live [mempool](../glossary.md#mempool) by design until the tip changes. A [wallet build](../glossary.md#wallet-build) with
  `zcashd-import` adds `block_height`. The `get_*_subtree_roots` methods
  belong to `Chain`, outside the snapshot contract, and are live
  ([The chain interface](../architecture/chain-interface.md#snapshot-consistency)).
- The scanner derives the tree size it checks from the [frontier](../glossary.md#frontier) the backend
  supplies, so that check cannot detect a substituted frontier. The trait
  documentation therefore requires a backend to supply an empty frontier only where the pool has not activated
  at that height (`empty_tree_is_legitimate`) and reports an unreadable
  required frontier as an error; the Zebra backend substituted an empty
  frontier before `0.1.0-beta.3`
  ([`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610);
  [`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320);
  [`backends/zebra/CHANGELOG.md` § `empty note commitment tree`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L72)).
- Types from the wallet crates (`Transaction`, `BlockHeight`,
  `TransactionStatus`, and others) cross the seam, so a backend must use the
  same versions of those crates as `zallet-core`. The `zallet-core` changelog
  for `0.1.0-beta.2` states this. The rule is enforced by
  [ADR 0011](0011-librustzcash-lockstep.md).
- A view can become unusable after a [reorganization](../glossary.md#reorganization).
  `ViewExpired`, added in `0.1.0-beta.3`, identifies that condition; the
  changelog says sync reacquires a view "only for this precise condition". The
  code also retries `Unavailable`: `is_retryable` accepts both variants, and
  which failures are retried depends on the call site
  ([`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483);
  [The chain interface](../architecture/chain-interface.md#value-and-error-types)).
- Each command that needs the chain adds one `run_*` method to `ChainRuntime`
  and one arm to its blanket implementation.

Neutral:

- `ChainRuntime` erases the concrete type once per chain-dependent command
  body; its documentation states that "type erasure costs one virtual call per
  command invocation". Configuration validation can add one call to
  `backend_name` through the same object
  ([`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)).
- Trait methods return `impl Future + Send` instead of `async fn`, so that the
  generic sync futures can be spawned; streams are `BoxStream` because they
  borrow the view (design notes of pull request #489).

## Alternatives visible in the record

- **Concrete backend types named throughout the wallet.** This was the state
  before pull request #489, which records that the concrete type remained
  named "only at the two construction sites (`start`, `migrate-zcashd-wallet`)".
  The factory trait of [ADR 0001](0001-backend-per-workspace.md) later closed
  those two sites.
- **A single hash for fork search.** Pull request #489 first kept "a
  single-hash signature" for `find_fork_point`. At the baseline the method
  takes a [block locator](../glossary.md#block-locator), built from the
  wallet's own block hashes. The commit that made the change states the reason:
  "matching the locator-based zebra-state FindForkPoint request that the
  upcoming Zebra backend will use"
  ([commit `b796138`](https://github.com/zcash/zallet/commit/b796138857e234a0f7c8a32f8b2f247ee576a880)).

## Evidence

- [zcash/zallet#37 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/37):
  the first chain component.
- [zcash/zallet#489 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/489):
  introduction of the traits, with design notes.
- [Commit `986934e`](https://github.com/zcash/zallet/commit/986934e84de3ff5655a6bfbca4cc9e396d1a9cae):
  merge of pull request #492, the duplicate of #489, with commits
  [`60ec2fb`](https://github.com/zcash/zallet/commit/60ec2fb078cf0171069858fbc4eb1bb3a52e5d73),
  [`e64bd51`](https://github.com/zcash/zallet/commit/e64bd51076353f38f9dbd1af492fb6359bf652ab) and
  [`e1abb61`](https://github.com/zcash/zallet/commit/e1abb61489f3c7c19bf1c964e908cc2949ed78b1).
- [Commit `b796138`](https://github.com/zcash/zallet/commit/b796138857e234a0f7c8a32f8b2f247ee576a880):
  `find_fork_point` takes a locator.
- [`CHANGELOG.md` § `stable snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L1012):
  `0.1.0-alpha.4`.
- [`zallet-core/CHANGELOG.md` § `backend seam`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L128):
  types of the wallet crates cross the seam.
- [`zallet-core/CHANGELOG.md` § `ViewExpired`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L105).
- [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47),
  [`zallet-core/src/components/chain.rs` § `ChainRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L78),
  [`zallet-core/src/components/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L189),
  [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622).

## Open questions for maintainers

1. Is the snapshot contract of `ChainView` the intended contract for every
   method, with the live reads of the Zebra backend a known gap, or should the
   documentation of those methods be weakened?
