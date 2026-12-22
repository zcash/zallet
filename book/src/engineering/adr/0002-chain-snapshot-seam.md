# ADR 0002. The `Chain` and `ChainView` traits are the only seam to the node

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The chain interface](../architecture/chain-interface.md),
[Building blocks](../architecture/building-blocks.md#components-and-interfaces).

## Context

The first chain component wrapped the Zaino indexer as a library
([zcash/zallet#37 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/37)).
The [sync engine](../glossary.md#sync-engine) and the JSON-RPC layer used its
concrete types. The pull request that introduced the traits gives its purpose:
"groundwork for feature-flagging the Zaino dependency and adding an
alternative `zebra-state` + Zebra-RPC backend"
([zcash/zallet#489 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/489)).
Since `0.1.0-alpha.4`, "Chain queries made by RPC methods now operate against a
stable snapshot of the chain state"
([`CHANGELOG.md` § `stable snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L1012)).

## Decision

`zallet-core` reaches the node only through four traits in
`components::chain`. Backends supply `ChainFactory`, `Chain` and `ChainView`;
`zallet-core` supplies the blanket `ChainRuntime` implementation and consumes a
fixed-tip [chain view](../glossary.md#chain-view). `zallet-core` has no
dependency on a node crate
([The chain interface](../architecture/chain-interface.md#traits);
[ADR 0001](0001-backend-per-workspace.md);
[`zallet-core/src/components/chain.rs` § `ChainRuntime for F`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L110)).

## Consequences

Positive:

- One snapshot supplies each scan batch
  ([The chain interface](../architecture/chain-interface.md#how-the-sync-engine-uses-a-view);
  [`zallet-core/src/components/sync/steps.rs` § `collect_block_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L112)).
- A test double can implement the traits without a node. Pull request #489
  added a `MockChainView` test that "proves the trait is implementable by a
  non-Zaino backend". `MockChainView` and `MockChain` remain in the test
  module at the baseline
  ([`zallet-core/src/components/chain.rs` § `MockChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L931)).
- Failures are a small error type, so the engine decides what to retry without
  knowing the backend
  ([The chain interface](../architecture/chain-interface.md#value-and-error-types)).

Negative:

- The Zebra implementation has live-read exceptions to the view contract
  ([The chain interface](../architecture/chain-interface.md#snapshot-consistency)),
  and before `0.1.0-beta.3` it could substitute an empty frontier
  ([`backends/zebra/CHANGELOG.md` § `empty note commitment tree`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L72)).
- The seam exposes wallet-crate types, which binds a backend to the versions
  that `zallet-core` uses ([ADR 0011](0011-librustzcash-lockstep.md);
  [Dependencies](../architecture/dependencies.md#the-lockstep-rule)).
- Retry policy distinguishes `ViewExpired`, added in `0.1.0-beta.3`, and
  `Unavailable` by call site. The changelog says that sync reacquires a view
  "only for this precise condition", `ViewExpired`; the code also retries
  `Unavailable`
  ([`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483);
  [The chain interface](../architecture/chain-interface.md#value-and-error-types)).
- Each chain-dependent command adds a `ChainRuntime` entry point
  ([The chain interface](../architecture/chain-interface.md#chainruntime)).

Neutral:

- Trait methods return `impl Future + Send` instead of `async fn`, so that the
  generic sync futures can be spawned; streams are `BoxStream` because they
  borrow the view (design notes of pull request #489).

## Alternatives visible in the record

- **Concrete backend types named throughout the wallet.** This was the state
  before pull request #489, which records that the concrete type remained
  named "only at the two construction sites (`start`, `migrate-zcashd-wallet`)".
  `ChainFactory`, added as groundwork for the workspace split of
  [ADR 0001](0001-backend-per-workspace.md), later closed those two sites
  ([commit `5b0b59a`](https://github.com/zcash/zallet/commit/5b0b59a7a3dfce7d6453a3809fb8565f82965e3d)).
- **A single hash for fork search.** Commit `b796138` replaced the single hash
  that pull request #489 kept for `find_fork_point` with the locator required
  by Zebra's `FindForkPoint` request
  ([commit `b796138`](https://github.com/zcash/zallet/commit/b796138857e234a0f7c8a32f8b2f247ee576a880);
  [The sync engine](../architecture/sync-engine.md#fork-location)).

## Evidence

- [zcash/zallet#37 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/37):
  the first chain component.
- [zcash/zallet#489 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/489):
  introduction of the traits, with design notes.
- [Commit `986934e`](https://github.com/zcash/zallet/commit/986934e84de3ff5655a6bfbca4cc9e396d1a9cae):
  merge of pull request #492, the duplicate of #489, with the commits that
  extract the traits ([`60ec2fb`](https://github.com/zcash/zallet/commit/60ec2fb078cf0171069858fbc4eb1bb3a52e5d73)),
  make sync generic ([`e64bd51`](https://github.com/zcash/zallet/commit/e64bd51076353f38f9dbd1af492fb6359bf652ab))
  and make the JSON-RPC layer generic
  ([`e1abb61`](https://github.com/zcash/zallet/commit/e1abb61489f3c7c19bf1c964e908cc2949ed78b1)).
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
