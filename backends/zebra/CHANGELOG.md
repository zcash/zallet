# zallet-zebra Changelog

All notable changes specific to the **`zallet-zebra` binary** are documented in
this file. This backend reads a local `zebrad`'s state directly, so its changes
are mostly about which `zebrad` it interoperates with and how. It is written for
operators running this backend.

Changes to the wallet's user interface — the JSON-RPC methods, the CLI, the
configuration file, the wallet database, and the release artifacts — are in the
[repository-root changelog](../../CHANGELOG.md), and apply to this backend too.

All packages in the repository move in release lockstep and share one version
number. This file begins at 0.1.0-beta.2, the first release after `zallet-zebra`
gained its own changelog; earlier history for the whole project is in the root
changelog.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Prior to the 1.0.0 release, no Semantic Versioning is followed; all releases
should be considered breaking changes.

## [Unreleased]

## [0.1.0-beta.7] - 2027-01-02

## [0.1.0-beta.6] - 2026-12-30

## [0.1.0-beta.5] - 2026-12-17

### Changed

- Now built against the Zebra 8.0.0 crates (`zebra-state` 22, `zebra-rpc` 25
  and `zebra-chain` 20), up from the Zebra 7.0.0 crates. They follow NU8 on
  Mainnet (height 3,685,000) and Testnet (height 4,726,000).

  This backend now requires the on-disk state format **v30.0.0**, so the
  `zebrad` writing the cache must be Zebra 8.0.0 or later. Do not use the
  8.0.0 release candidates: they also write v30, but they do not activate NU8
  on Mainnet, and 8.0.0-rc.0 computes a different ZIP 248 authorizing digest
  for v7 transactions. Upgrade `zebrad` and `zallet-zebra` together: `zebrad` 8
  moves an existing v29 cache to v30 automatically on first start, without a
  resync, and this backend cannot read a v29 cache. Keep a backup of the v29
  cache if you may need to roll back.
- On regtest, the NU8 activation height from `regtest_nuparams` is passed to
  Zebra's read-state parameters.

## [0.1.0-beta.4] - 2026-11-01

### Changed

- Now built against the Zebra 7.0.0 crates — `zebra-state` 16 (with the
  `indexer` feature), `zebra-rpc` 19 and `zebra-chain` 15 — up from
  `zebra-state` 12 and `zebra-rpc` 15.

  This backend now requires the on-disk state format **v29.0.0**, so the
  `zebrad` writing the cache must be Zebra 7.0.0 or later. Zebra 7.0.0-rc.0
  also writes v29 and follows NU7 on Testnet (height 4,465,026), but not on
  Mainnet, so run 7.0.0 or later before Mainnet reaches the NU7 activation
  height (3,543,405). Upgrade `zebrad` and
  `zallet-zebra` together: `zebrad` 7 moves an existing v28 cache to v29
  automatically on first start, without a resync, and this backend cannot read
  a v28 cache. Keep a backup of the v28 cache if you may need to roll back. As
  before, `zebrad` must be built with the `indexer` feature and configured with
  an `indexer_listen_addr`; see the [setup guide](../../book/src/guide/setup.md).

### Fixed

- On regtest, an NU7 activation height configured in `regtest_nuparams` is now
  passed to the state reader. It was previously dropped, so the wallet treated
  NU7 as active while the reader interpreted the `zebrad` state as if NU7 never
  activated.

## [0.1.0-beta.3] - 2026-08-24

### Fixed

- The chain view no longer substitutes an empty note commitment tree when
  `zebrad` reports no treestate for a finalized block at or after the pool's
  activation height. Previously any such read — for Sapling, Orchard, or
  Ironwood — was silently treated as "this pool is not active yet, so its tree
  is empty".

  That placeholder frontier was then committed to the wallet's note commitment
  tree. Nothing catches it: `put_blocks` appears to validate the chain state it
  is handed, but the scanned block's final tree size is itself derived from that
  chain state, so the check is circular and a wrong frontier of any size passes.
  The damage only surfaced later, when a correct frontier disagreed with what
  had been stored, as an `Insert(Conflict(..))` from `shardtree` — reported as
  `PutBlocksCommitmentTree`. Because `put_blocks` is transactional, the failing
  write rolled back and every subsequent start hit the same conflict, leaving
  the wallet crash-looping until it was manually rewound with
  `zallet repair truncate-wallet`.

  `zebrad` treats a missing post-activation tree as an invariant violation
  rather than an empty tree, but only on its by-height lookup path; this backend
  reads by block hash, which resolves the hash to a height first and reports no
  tree if that resolution fails, bypassing the check. Such reads are now
  reported as a transient chain error, so sync retries instead of corrupting the
  wallet. Reads below a pool's activation height, where an absent tree genuinely
  means the empty tree, are unaffected.

- Wallet scans now discard and reacquire a fixed chain view when a pinned block,
  Sapling tree, Orchard tree, or Ironwood tree has reorged away.

## [0.1.0-beta.2] - 2026-07-28

### Changed

- Now built against `zebra-state` 12 (with the `indexer` feature) and
  `zebra-rpc` 15, up from `zebra-state` 10 and `zebra-rpc` 11, matching the
  Zebra cohort that builds against `zcash_primitives` 0.30.

  The on-disk state format this backend requires is **unchanged** at version
  28.0.0, so an existing `zebrad` state cache is still readable and does not
  need to be resynced. As before, the `zebrad` writing that cache must be built
  with the `indexer` feature and configured with an `indexer_listen_addr`; see
  the [setup guide](../../book/src/guide/setup.md) for the full requirements.
