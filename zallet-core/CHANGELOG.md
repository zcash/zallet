# zallet-core Changelog

All notable changes to the **`zallet-core` public Rust API** are documented in
this file. It is written for people building against the crate, in particular
those implementing a chain backend against the `Chain` and `ChainView` seam.

Changes to the wallet's own user interface — the JSON-RPC methods, the CLI, the
configuration file, the wallet database, and the release artifacts — are in the
[repository-root changelog](../CHANGELOG.md), regardless of which crate
implements them. Most user-visible behaviour is implemented here, so that file is
usually the one to read for what a release does.

All packages in the repository move in release lockstep and share one version
number. This file begins at 0.1.0-beta.2, the first release after `zallet-core`
gained its own changelog; earlier history for the whole project is in the
root changelog.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Prior to the 1.0.0 release, no Semantic Versioning is followed; all releases
should be considered breaking changes.

## [Unreleased]


### Added

- `components::chain::stream_blocks_ahead`, which a chain backend can use to
  implement `ChainView::stream_blocks`. It reads several blocks at the same time.
- `components::chain::ChainError::Rejected` and `ChainError::rejected`, for a
  transaction that the backing node explicitly refused under the rules it
  applies. It does not mean that the transaction can never be mined.

### Changed

- `Chain::broadcast_transaction` must now report such a refusal as
  `ChainError::Rejected`, and must not use that variant for an ambiguous
  failure, such as a timeout or a reason that the backend does not recognize.
- `zallet-core` now requires `serde_json` 1.0.157 or later. Earlier versions let a
  nested JSON value overflow the stack (RUSTSEC-2026-0650). A backend with an older
  version in its lockfile must update it.

## [0.1.0-beta.6] - 2026-12-30

### Changed

- `config::IndexerSection::validator_password` is now an
  `Option<secrecy::SecretString>` instead of an `Option<String>`. Its `Debug`
  output is redacted and the password is zeroized on drop. A backend reads it
  with `secrecy::ExposeSecret`.
- Without the `spend-index` feature, a `ChainView` that lists a transaction in
  an address's history but returns `None` for it from `get_transaction` now
  causes a `ChainError::InvalidData` error, which stops the data-requests task.
  Previously the transaction was skipped.

## [0.1.0-beta.5] - 2026-12-17

### Changed

- Migrated to the librustzcash NU8 release cohort: `zcash_protocol` 0.12,
  `zcash_address` 0.15, `zcash_transparent` 0.13, `zcash_primitives` and
  `zcash_proofs` 0.32, `zcash_keys` 0.18, `zcash_encoding` 0.6 and
  `zcash_script` 0.7, together with `orchard` 0.17 and `sapling-crypto` 0.10,
  and the wallet crates built on them: `zcash_client_backend` 0.26,
  `zcash_client_sqlite` 0.24, `pczt` 0.11, `zcash_pool_migration` 0.3 and
  `zip321` 0.11. A backend workspace must resolve the same versions
  (`utils/check-lockstep.sh`).
- `Network::from_type` returns `Result<Network, ActivationOrderError>` and
  `ConsensusSection::network` returns `Result<Network, Error>`. A regtest
  schedule that activates a network upgrade below the height of an earlier one
  is now an error.

### Fixed

- A backend that enables `transparent-key-import` without `zcashd-import` now
  gets `z_sendmany` and `z_shieldcoinbase` spends signed with the standalone
  transparent keys in the keystore, matching `signmessage` (#1001). Such a
  build previously could not spend from an imported transparent address.
  Backends that enable `zcashd-import` are unaffected.

## [0.1.0-beta.4] - 2026-11-01

### Changed

- Migrated to the librustzcash NU7 release cohort: `zcash_protocol` 0.11,
  `zcash_address` 0.14, `zcash_transparent` 0.11, `zcash_primitives` and
  `zcash_proofs` 0.31, `zcash_keys` 0.17, `pczt` 0.10, `zcash_client_backend`
  0.25 and `zcash_client_sqlite` 0.23, together with `orchard` 0.16,
  `sapling-crypto` 0.9, `incrementalmerkletree` 0.9, `shardtree` 0.8 and
  `zip32` 0.3. These replace
  the `[patch.crates-io]` git pin of the 0.30 cohort. A backend workspace must
  resolve the same versions so that every lockfile resolves the cohort
  identically.
- `NU7` is no longer gated behind `cfg(zcash_unstable = "nu7")`: the regtest
  `LocalNetwork` and the recognized network-upgrade set always include it.

### Removed

- `ZalletConfig::indexer_db_path`.

## [0.1.0-beta.3] - 2026-08-24

### Added

- `ChainRuntime::run_import_address` (in wallet builds with the
  `transparent-key-import` feature), running the chain-dependent body of the
  new `zallet import-address` CLI command. Backend crates receive it through
  the blanket impl over `ChainFactory` and need no changes.
- `components::chain::TreePool` and `components::chain::empty_tree_is_legitimate`,
  for backends implementing `ChainView::tree_state_as_of`. Together they answer
  whether a validator reporting *no* note commitment tree for a pool at a given
  height legitimately means the empty tree (the pool has not activated yet) or is
  a read failure that must be surfaced.

  Backends must not substitute a placeholder frontier for one they could not
  read. `ChainView::tree_state_as_of`'s documentation now spells out why: the
  frontiers it returns are the wallet's only protection against note commitment
  tree corruption, because `put_blocks`' apparent validation of them is circular
  in Zallet's usage — the scanned block's final tree size is derived from the
  same chain state the check compares it against. A wrong frontier is therefore
  committed without complaint and only surfaces later as an unrecoverable
  `shardtree` conflict.

### Changed

- Migrated to `zcash_client_backend`/`zcash_client_sqlite` 0.24.0-rc.7 /
  0.22.0-rc.7 (as of rc.5, output-locking — `lock_outputs`, `unlock_output`,
  `clear_locked_outputs`, `get_locked_outputs` — is extracted off `WalletWrite`
  into a new `OutputLockStore` supertrait; internal `DbConnection` now
  implements `OutputLockStore` directly, alongside its existing `WalletRead`,
  `InputSource`, `WalletWrite`, and `WalletCommitmentTrees` impls). The
  wallet-critical librustzcash crates are temporarily consumed via a
  `[patch.crates-io]` git pin (see the workspace `Cargo.toml`) that adds
  `WalletWrite::import_standalone_transparent_address`
  (zcash/librustzcash#2941); a backend workspace must carry the same patch
  so the cohort resolves to a single source.
- Chain backends can now report `ChainError::ViewExpired` when a fixed-history
  view has been invalidated. Wallet sync reacquires a view only for this
  precise condition instead of conflating it with general source
  unavailability.
- `ChainView::get_mempool_stream` now yields fallible transaction items.
  Steady-state sync propagates an item error instead of treating that item as
  ordinary stream completion. Existing backend error classification is unchanged.

### Removed

- `config::KeyStoreSection::require_backup`, the accessor that resolved the
  option's default. The default now depends on `consensus.network` (it is off on
  regtest), which a section cannot see, so resolving it moved to a crate-internal
  method on `ZalletConfig`. The `keystore.require_backup` field itself is
  unchanged and still public.

## [0.1.0-beta.2] - 2026-07-28

### Changed

- Migrated to the librustzcash 0.24.0-rc.4 cohort: `zcash_client_backend`
  0.24.0-rc.4, `zcash_client_sqlite` 0.22.0-rc.4, `zcash_primitives` 0.30,
  `zcash_proofs` 0.30, `zcash_keys` 0.16, and `zcash_transparent` 0.10. Types
  from these crates appear directly in the backend seam — `Chain` and
  `ChainView` exchange `Transaction`, `BlockHeight`, `TransparentAddress`, and
  `TransactionStatus` — and types from two semver-incompatible versions of a
  crate do not unify, so a backend implementation must move to the same versions
  in lockstep.
- Returning `ChainError::InvalidData` from a `Chain` implementation while
  servicing a transaction data request now aborts sync, whereas
  `ChainError::Unavailable` and `ChainError::Backend` are logged and the request
  retried on a later iteration. Previously a failure of any kind shut the wallet
  down, so the distinction between the variants had no observable effect on the
  caller. An implementation should reserve `InvalidData` for responses that
  cannot become valid by retrying.
