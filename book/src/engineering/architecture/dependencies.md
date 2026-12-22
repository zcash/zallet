# Dependencies

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page lists the crates Zallet is built from, with the version each
lockfile pins, the role of each crate, the Zallet modules that use it, and the
part of its interface an engineer most often needs. It states the [lockstep](../glossary.md#lockstep)
rule that keeps the wallet stack identical across the two lockfiles, the
procedure for bumping a dependency, and the supply-chain controls that gate a
change. Release artefacts are summarised with links to the release process.

## Terminology

This page relies on these glossary entries:
[lockstep](../glossary.md#lockstep),
[launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[Zebra](../glossary.md#zebra),
[zebrad](../glossary.md#zebrad),
[zcashd](../glossary.md#zcashd),
[read-state service](../glossary.md#read-state-service),
[wallet database](../glossary.md#wallet-database),
[schema migration](../glossary.md#schema-migration),
[extension tables](../glossary.md#extension-tables),
[keystore](../glossary.md#keystore),
[age encryption](../glossary.md#age-encryption),
[JSON-RPC](../glossary.md#json-rpc),
[partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction),
[transaction proposal](../glossary.md#transaction-proposal),
[confirmations policy](../glossary.md#confirmations-policy),
[unified spending key](../glossary.md#unified-spending-key),
[seed fingerprint](../glossary.md#seed-fingerprint),
[note commitment tree](../glossary.md#note-commitment-tree),
[Zcash Wallet Interchange Format](../glossary.md#zcash-wallet-interchange-format),
[zcashd wallet migration](../glossary.md#zcashd-wallet-migration),
[network upgrade](../glossary.md#network-upgrade),
[Orchard pool](../glossary.md#orchard-pool),
[Ironwood pool](../glossary.md#ironwood-pool),
[Sapling pool](../glossary.md#sapling-pool),
[spend index](../glossary.md#spend-index),
[wallet build](../glossary.md#wallet-build),
[Zcash Improvement Proposal](../glossary.md#zcash-improvement-proposal).

## Two workspaces, two lockfiles

Zallet is built from two Cargo workspaces.

| Workspace | Manifest | Lockfile | Members | Ships |
|---|---|---|---|---|
| Root | [`Cargo.toml` § `workspace`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L1) | `Cargo.lock` | `zallet-core`, `zallet` (the launcher), `tools/gen-copyright` | the `zallet` binary |
| Zebra backend | [`backends/zebra/Cargo.toml` § `zebra-state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L51) | `backends/zebra/Cargo.lock` | `zallet-zebra`, with `zallet-core` as a path dependency | the `zallet-zebra` binary |

The backend is outside the root workspace so that the Zebra crates can move
independently. `librocksdb-sys` declares `links = "rocksdb"`, so one
resolution graph holds at most one `librocksdb-sys`; `zebra-state` reaches it
through `rocksdb`, so two `zebra-state` versions that need different
`librocksdb-sys` resolutions cannot share a graph
([`backends/zebra/Cargo.toml` § `librocksdb-sys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L17)).
The launcher depends only on `home` and `toml`, so building it alone does not
compile `zallet-core`. Workspace-wide CI commands compile `zallet-core` once
against each lockfile, and the shipped `zallet-zebra` links the copy resolved
by the backend lockfile.

![Package diagram: the zallet-zebra package depends on zallet-core and on the Zebra crates zebra-state, zebra-rpc and zebra-chain; zallet-core depends directly on the wallet engine (zcash_client_sqlite, zcash_client_backend), on zcash_keys and pczt, on zcash_primitives, and on infrastructure crates (abscissa_core, jsonrpsee, age, rusqlite); zip321 is reached through zcash_client_backend, not declared by zallet-core; the protocol crates (zcash_primitives, orchard, sapling-crypto, zcash_transparent, zcash_protocol) sit at the bottom and zebra-chain also depends on zcash_primitives. The launcher zallet has no Zcash dependency.](../diagrams/a15-layers.svg)

*Figure A15-1. Dependency layers from the Zallet packages down to the protocol
crates and the Zebra crates. Arrows show selected direct dependencies declared
in the manifests; the arrow to Infrastructure groups four direct dependencies.
Omits: `zcash_address`, `zcash_proofs`, `zcash_script`, `shardtree`, `zip32`,
`zewif`, most infrastructure crates, and many within-layer and cross-layer
edges (for example `zallet-zebra` to `zcash_client_backend` and to
`zcash_primitives`, and `zallet-core` to the protocol crates).*

## Zcash-ecosystem crates

The versions come from the two lockfiles at the baseline. "Same" means the
backend lockfile resolves the identical version. "Lockstep" marks a crate that
`check-lockstep.sh` compares across the lockfiles (see
[The lockstep rule](#the-lockstep-rule) for what the comparison accepts).

| Crate | Root | Backend | Lockstep | Role | Used in Zallet by |
|---|---|---|---|---|---|
| [`zcash_client_backend`](../references.md#zcash_client_backend) | 0.26.0 | same | yes | wallet logic independent of storage: data-access traits, scanning, proposals, transaction creation | `components/sync`, `components/chain`, `components/database/connection`, `components/json_rpc` (payments, [fund sources](../glossary.md#fund-source), most methods), `commands/repair`, `commands/migrate_zcashd_wallet`, the backend's `chain` and `chain/reader` |
| [`zcash_client_sqlite`](../references.md#zcash_client_sqlite) | 0.24.0 | same | yes | SQLite implementation of those traits; owns the wallet schema and its migrations. `zallet-core` always enables its feature `zcashd-compat`, which reads the derivation metadata of accounts migrated from `zcashd` ([`zallet-core/Cargo.toml` § `zcashd-compat`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L131)) | `components/database`, keystore migrations, `components/sync`, the JSON-RPC methods, the migration commands |
| [`zcash_keys`](../references.md#zcash_keys) | 0.18.1 | same | yes | unified keys and addresses, encodings | keystore, address methods, payments |
| [`zcash_primitives`](../references.md#zcash_primitives) | 0.32.1 | same | yes | transaction types and builders, fee rules | payments, `pczt_*` methods, raw transaction methods |
| [`zcash_protocol`](../references.md#zcash_protocol) | 0.12.1 | same | yes | consensus parameters, network upgrades, values, [memos](../glossary.md#memo); `zallet-core` enables feature `local-consensus` for local network parameters | network handling, value conversions |
| [`zcash_address`](../references.md#zcash_address) | 0.15.1 | same | yes | parsing and encoding of every address kind | recipient parsing in payments, [TEX address](../glossary.md#tex-address) conversion (`convert_tex`); `validateaddress` uses the `zcash_keys` codec instead |
| [`zcash_transparent`](../references.md#zcash_transparent) | 0.13.1 | same | yes | transparent keys, addresses, inputs and outputs | transparent change checks, transparent key import |
| [`zcash_proofs`](../references.md#zcash_proofs) | 0.32.0 | same | yes | Sapling proving parameters (`LocalTxProver::bundled`) | `z_sendmany`, `z_shieldcoinbase`, `pczt_prove` |
| [`zcash_script`](../references.md#zcash_script) | 0.7.1 | same | yes | transparent script decoding | raw transaction decoding |
| [`zcash_note_encryption`](../references.md#zcash_note_encryption) | 0.5.1 | same | yes | note encryption shared by the [shielded protocols](../glossary.md#shielded-protocol) | transaction decryption paths |
| [`zcash_encoding`](../references.md#zcash_encoding) | 0.6.0 | 0.5.1 and 0.6.0 | yes, with the 0.5 exception | binary encoding helpers | RPC byte encodings (`ReverseHex` [transaction IDs](../glossary.md#transaction-id), `CompactSize` in message verification); `zcash_client_sqlite` also uses them for persisted formats |
| `zcash_spec` | 0.2.1 | same | yes | protocol key-derivation helpers (`PrfExpand`) | a direct `zallet-core` dependency, used by `z_viewtransaction` ([`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `PrfExpand`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L46)) |
| `equihash`, `f4jumble` | 0.3.1, 0.1.2 | same | yes | transitive protocol helpers | not used directly |
| `zcash_history` | absent | 0.6.0 | yes (absent from root) | history tree for `zebra-chain` | not used directly |
| `zcash_pool_migration` | 0.3.0 | same | yes | pool migration engine used by `zcash_client_sqlite` | not used directly at the baseline |
| [`zip321`](../references.md#zip321) | 0.11.0 | same | yes | [payment request](../glossary.md#payment-request) parsing | payment methods |
| [`orchard`](../references.md#orchard) | 0.17.0 | same | yes | the Orchard and Ironwood protocols | payments, PCZT signing, key derivation |
| [`sapling-crypto`](../references.md#sapling-crypto) | 0.10.0 | same | yes | the Sapling protocol | payments, key export |
| [`pczt`](../references.md#pczt) | 0.11.0 | same | yes | PCZT format and roles | the `pczt_*` methods, and `z_sendfromaccount`, which drives a PCZT through the same create, prove, sign and extract pipeline ([`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L97)) |
| [`zip32`](../references.md#zip32) | 0.3.0 | same | no | hierarchical key derivation types, `SeedFingerprint` | keystore, account methods |
| [`shardtree`](../references.md#shardtree), [`incrementalmerkletree`](../references.md#incrementalmerkletree) | 0.8.2, 0.9.2 | same | no | note commitment trees with checkpoints | `components/sync`, `components/database/connection`, `components/sync/error` |
| [`zewif`](../references.md#zewif), [`zewif-zcashd`](../references.md#zewif-zcashd) | =1.0.0-rc.3, =0.1.0-rc.9 | same | no | interchange format and the `wallet.dat` parser | `components/keystore/zewif`, `commands/migrate_zcashd_wallet` (feature `zcashd-import`) |
| [`zebra-chain`](../references.md#zebra-chain) | absent | 20.0.0 | no | Zebra's chain types and network parameters | backend `chain/convert` |
| [`zebra-state`](../references.md#zebra-state) | absent | 22.0.0 (feature `indexer`) | no | Zebra's state service, opened read-only as a secondary | backend `read_state`, `chain/reader` |
| [`zebra-rpc`](../references.md#zebra-rpc) | absent | 25.0.0 | no | the indexer client and the trusted-chain syncer | backend `read_state` |

### What an engineer most often needs

| Need | Item | Citation |
|---|---|---|
| Read wallet state | `WalletRead` | [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletRead`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2446) |
| Write wallet state | `WalletWrite`, `put_blocks` | [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletWrite`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4232) |
| Select inputs | `InputSource` | [`zcash_client_backend 0.26.0` `src/data_api.rs` § `InputSource`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2065) |
| Note commitment trees | `WalletCommitmentTrees` | [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletCommitmentTrees`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L5213) |
| Propose a payment | `propose_transfer` | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_transfer`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L883) |
| Build transactions | `create_proposed_transactions`, `create_pczt_from_proposal` | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `create_proposed_transactions`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2140) |
| [Confirmation](../glossary.md#confirmation) depths | `ConfirmationsPolicy` | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ConfirmationsPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L481) |
| Scan a block | `scan_block` | [`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399) |
| Atomic writes | `WalletDb::transactionally`, `transactionally_with_extension` | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L773) |
| Balances in SQL | `get_wallet_summary`, `get_wallet_snapshot` | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349) |
| Schema migrations | `WalletMigrator` | [`zcash_client_sqlite 0.24.0` `src/wallet/init.rs` § `WalletMigrator`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init.rs#L499) |
| Keys from a seed | `UnifiedSpendingKey::from_seed` | [`zcash_keys 0.18.1` `src/keys.rs` § `from_seed`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L293) |
| Seed identity | `SeedFingerprint` | [`zip32 0.3.0` `src/fingerprint.rs` § `SeedFingerprint`](https://docs.rs/crate/zip32/0.3.0/source/src/fingerprint.rs#L23) |
| Network upgrades and [branch IDs](../glossary.md#consensus-branch-id) | `NetworkUpgrade`, `BranchId` | [`zcash_protocol 0.12.1` `src/consensus.rs` § `NetworkUpgrade`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L459) |
| Address parsing | `ZcashAddress` | [`zcash_address 0.15.1` `src/lib.rs` § `ZcashAddress`](https://docs.rs/crate/zcash_address/0.15.1/source/src/lib.rs#L181) |
| PCZT | `Pczt` and `src/roles/` | [`pczt 0.11.0` `src/lib.rs` § `Pczt`](https://docs.rs/crate/pczt/0.11.0/source/src/lib.rs#L344) |
| Zebra state | `ReadStateService` | [`zebra-state 22.0.0` `src/service.rs` § `ReadStateService`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L231) |

## Principal third-party crates

| Crate | Version (both lockfiles unless noted) | Role | Used in Zallet by |
|---|---|---|---|
| [`age`](../references.md#age-crate) | 0.12.1 | encryption of key material at rest; also provides `age::secrecy` (0.10.3) | keystore, `generate-encryption-identity`, `init-wallet-encryption`, `walletpassphrase`, `zallet rpc` |
| `bip0039` | 0.14.2 | [mnemonic phrases](../glossary.md#mnemonic-phrase) | keystore, account creation |
| `bip32` | 0.6.0 (`zallet-core` pins 0.6 to match `zcash_transparent`) | transparent child numbers | `pczt_common` only |
| `secp256k1` | 0.33.1 | transparent signatures | transparent key import, PCZT signing |
| `secrecy` | 0.8.0 and 0.10.3 | secret wrappers with zeroization (see [Cross-cutting concerns](crosscutting.md#secrets)) | keystore, configuration, authorization |
| [`rusqlite`](../references.md#rusqlite), `libsqlite3-sys` | 0.37.0, 0.35.0 | SQLite bindings; `rusqlite` is in lockstep through `EXTRA_CRATES`, while `libsqlite3-sys` is not checked and happens to resolve identically in both lockfiles | database, keystore, extension tables |
| [`schemerz`](../references.md#schemerz), `schemerz-rusqlite` | 0.3.0, 0.371.0 | migration ordering by dependency graph | database and keystore migrations |
| `deadpool`, `deadpool-sqlite` | 0.12.3, 0.12.1 | the [connection pool](../glossary.md#connection-pool) | `components/database` |
| [`jsonrpsee`](../references.md#jsonrpsee) | 0.24.11 | JSON-RPC server, client and macros | `components/json_rpc`, `zallet rpc` |
| `tower`, `hyper` | 0.4.13 and 0.5.3, 1.10.1 | HTTP middleware and server | JSON-RPC authorization and compatibility layers |
| [`abscissa_core`](../references.md#abscissa_core), `abscissa_tokio` | 0.9.0 | application framework: commands, configuration, components, shutdown | `application`, `commands`, the components of `zallet-core` (the launcher depends only on `home` and `toml`) |
| [`tokio`](../references.md#tokio) | 1.52.3 | asynchronous runtime | asynchronous work in `zallet-core` and the backend |
| `clap` | 4.6.1 | command-line parsing; the `--version` string is the package version (`CARGO_PKG_VERSION`) | `cli` |
| `i18n-embed`, `i18n-embed-fl` | 0.16.0, 0.10.1 | Fluent localization and the `fl!` macro | `i18n` and many user-facing messages; some messages are literal strings |
| `tracing`, `tracing-subscriber` | 0.1.44, 0.3.23 | logging | `components/tracing`, startup, sync and RPC handling |
| `fmutex` | 0.3.0 | the [data directory](../glossary.md#data-directory) lock | `commands::lock_datadir` |
| `shadow-rs` | 1.7.0 | build metadata (`crate::build`): package version and description, commit hash, clean-tree flag | `zallet-core/build.rs`; the database version record ([`zallet-core/src/components/database.rs` § `COMMIT_HASH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L152)), the [OpenRPC](../glossary.md#openrpc) document, the example configuration's `as_of_version` |
| `schemars` | 1.2.1 (backend also 0.9.0) | JSON schemas for [OpenRPC](../glossary.md#openrpc) | `components/json_rpc` |
| `halo2_proofs`, `bellman`, `groth16` | 0.4.0 / 0.4.2, 0.15.0, 0.2.0 / 0.2.2 | proving systems, transitive | not used directly |
| `rocksdb`, `librocksdb-sys` | backend only: `rocksdb` 0.24.0 from crates.io; `librocksdb-sys` 0.17.3+10.4.2 from git revision `0442de85` through `[patch.crates-io]` | storage under `zebra-state` | not used directly |
| `proptest`, `trycmd` | 1.11.0 (root only), 1.2.1 | property tests, command-line [golden tests](../glossary.md#golden-file-test) | tests |
| `tonic` | 0.14.6 | gRPC; also reached through `zebra-rpc` and the `lightwalletd-tonic-tls-webpki-roots` feature of `zcash_client_backend` | a direct dependency of `zallet-core`, declared under "lightwalletd (temporary)" in the root manifest, with no `tonic` path in `zallet-core/src` ([`Cargo.toml` § `tonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L176)) |

The proving crates resolve to different versions in the two lockfiles
(`halo2_proofs` 0.4.0 against 0.4.2, `groth16` 0.2.0 against 0.2.2). They are
not in the lockstep set. The root workspace declares `bip32 = "0.2"` in
`[workspace.dependencies]`, which no member uses.

## The lockstep rule

Every backend binary opens the same wallet database, so `AGENTS.md` requires
the wallet stack to resolve to one identical version across every lockfile
([`AGENTS.md` § `check-lockstep.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L127)).
`utils/check-lockstep.sh` checks three sets:

| Set | Contents | Source |
|---|---|---|
| Shipped packages | `zallet`, `zallet-core` and `zallet-zebra` carry one version | [`utils/check-lockstep.sh` § `PACKAGES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L23) |
| Wallet crates | 20 crates, from `equihash` to `zip321` | [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35) |
| Extra crates | `rusqlite`, plus every `[patch.crates-io]` name in the manifests except the `zebra-*` crates (at the baseline, `librocksdb-sys`) | [`utils/check-lockstep.sh` § `EXTRA_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L62) |

For each crate of the second and third sets, the script collects from every
lockfile the full set of `(version, source)` pairs the crate resolves to.
Several versions in one lockfile are allowed provided the sets match. The
check fails only when two lockfiles in which the crate is present hold
different sets. A lockfile that lacks the crate is not compared, so a crate
present in only one lockfile, or in none, passes; the latter prints a note
([`utils/check-lockstep.sh` § `resolved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L91);
[`utils/check-lockstep.sh` § `LOCKSTEP VIOLATION`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L144)).
`zcash_history` and `librocksdb-sys`, present only in the backend lockfile,
pass on that basis.

One exception is coded: `zcash_encoding 0.5.x` entries are removed from the
set of any lockfile before comparison, which lets the backend carry the
`zcash_encoding 0.5` required by `zcash_history 0.6.0` under `zebra-chain`
([`utils/check-lockstep.sh` § `CHAIN_SOURCE_ONLY`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L68)).
`utils/sync-lockfiles.sh` runs `cargo metadata` in each workspace to
reconcile the lockfiles and then runs the check
([`utils/sync-lockfiles.sh` § `cargo metadata`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/sync-lockfiles.sh#L33)).
CI runs the check and fails if the sync script changes a lockfile
([`.github/workflows/ci.yml` § `check-lockstep.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L45)).

## Bumping a dependency

The procedure, derived from `AGENTS.md`, `RELEASE.md` and the scripts at the
baseline:

| Step | Wallet-stack crate | Other crate |
|---|---|---|
| 1 | For a crate declared directly, apply the identical version requirement to every manifest that declares it (the root `Cargo.toml` and `backends/zebra/Cargo.toml`; for example `zcash_client_sqlite` is declared at the root and reaches the backend only through `zallet-core`). For a transitive crate such as `zip321`, update the dependency that selects it. | Edit the manifest that declares it. |
| 2 | Run `utils/sync-lockfiles.sh`; never hand-edit one lockfile. | Update the lockfile of each affected workspace; run `utils/check-lockstep.sh`. |
| 3 | Read the upstream changelog for schema migrations: `zcash_client_sqlite` owns the wallet schema. On the next open of a compatible existing database, `Database::open` applies pending migrations; a migration that needs a seed fails initialization at the baseline ([`zallet-core/src/components/database.rs` § `SeedRequired`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L135)). Check the upgrade path of existing wallets before accepting the bump. See the [data model page](data-model.md). | Check whether the crate's types cross a Zallet contract. |
| 4 | Run `cargo vet` in each workspace. Audit facts are shared (the backend's `supply-chain/audits.toml` is a symlink to the root's); exemptions, trusted entries and policies go in each workspace's own `config.toml` as needed ([`RELEASE.md` § `cargo vet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md#L103); [`.github/workflows/audits.yml` § `audits.toml`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L21)). | same |
| 5 | Build, lint and test both workspaces with the CI features (see [Working on Zallet](../working-on-zallet.md)). | same |
| 6 | Add changelog entries for every audience the change reaches. | same |

The three shipped packages are bumped together by `utils/bump-version.sh`,
which also updates the version-bearing `trycmd` goldens, the book prose and the
changelog headings, and has a `--dry-run` mode
([`utils/bump-version.sh` § `bump-version.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L5)).

### Dependency audit rules

`AGENTS.md` treats a change to any pinned external artefact as a supply-chain
change: in particular the Debian apt package pins of `Dockerfile` and the
digest-pinned base images of `Dockerfile` and `Dockerfile.stagex`. A pin MUST
NOT be bumped merely because the build went red, and an agent bumping a pin
MUST read the actual diff, link the upstream discussion, state the impact on
Zallet, confirm that the new pin resolves against the digest-pinned base, and
keep the bump minimal. If the diff is not benign or cannot be established,
the agent stops and says so in the pull request rather than merging an
unaudited version
([`AGENTS.md` § `Auditing Dependency Version Bumps`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L240);
[BCP 14](../references.md#bcp-14)).

## Supply-chain controls

| Control | What it checks | Where | Source |
|---|---|---|---|
| `cargo vet` | each third-party crate of the workspace's graph meets the workspace's criteria through an audit, an exemption or a trusted entry; workspace members are not third-party, and the backend policy sets `audit-as-crates-io = false` for the git-sourced `librocksdb-sys` ([`backends/zebra/supply-chain/config.toml` § `librocksdb-sys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/supply-chain/config.toml#L28)). CI runs `cargo vet fmt`, then `cargo vet --locked`, then checks that the per-workspace `config.toml` and `imports.lock` are formatted | `supply-chain/` and `backends/zebra/supply-chain/` (shared `audits.toml`; per-workspace `config.toml` and `imports.lock`) | [`.github/workflows/audits.yml` § `cargo vet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L54) |
| `cargo deny check licenses` | licences: `Apache-2.0` or `MIT`, with named per-crate exceptions; all features, development dependencies excluded, six target triples | `deny.toml`, run for `.` and `backends/zebra` | [`deny.toml` § `licenses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/deny.toml#L15); [`.github/workflows/audits.yml` § `cargo-deny`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L65) |
| Lockstep | the comparison described in [The lockstep rule](#the-lockstep-rule) | `utils/check-lockstep.sh` | above |
| Lockfile drift | the required test job runs `utils/sync-lockfiles.sh` and fails on `git diff --exit-code`, and checks again for a clean tree at its end; its `cargo test` invocations do not pass `--locked`. The release build uses `cargo install --frozen`. `build-latest` deletes both lockfiles and compiles all targets (it runs no tests) to detect breakage from new semver-compatible releases | `ci.yml`, `Dockerfile.stagex` | [`.github/workflows/ci.yml` § `sync-lockfiles.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L53); [`.github/workflows/ci.yml` § `build-latest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L159); [`Dockerfile.stagex` § `frozen`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile.stagex#L55) |

The `cargo deny` job checks licences only; advisories, bans and sources are
not checked at the baseline.

## Release artefacts

A tag push matching `v*.*.*` triggers `release.yml`, and a manual dispatch
can rerun it for an existing tag. The `set_env` job lets publication proceed
only when the tag has the form `vX.Y.Z`, optionally followed by `-alpha`,
`-beta` or `-rc` and a number; any other matching tag runs the workflow
without releasing
([`.github/workflows/release.yml` § `should_run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/release.yml#L77);
[`RELEASE.md` § `Automated release pipeline`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md#L155)).

| Artefact | Built by | Signature or attestation | Published at |
|---|---|---|---|
| amd64 container image | StageX (full-source bootstrapped) | Cosign signature and `SPDX` `SBOM` attestation on the per-architecture digest | Docker Hub, by digest |
| arm64 container image | Nix | same | Docker Hub, by digest |
| multi-arch image index | the `manifest` job | `SLSA` provenance on the index digest | `docker.io/zodlinc/zallet` |
| tarball and `.deb` per architecture, holding `zallet` and `zallet-zebra` | assembled from per-architecture build exports (the export stage of `Dockerfile.stagex` for amd64, the Nix outputs for arm64), not from the pushed image | `GPG` detached signature, build-provenance attestation (`.intoto.jsonl`), provenance JSON, `SPDX` `SBOM` | GitHub Release (the `publish` job) |
| `APT` repository (bullseye, bookworm) | `aptly`, in the `apt_publish` job | signed index | `apt.z.cash` |

Sources:
[`.github/workflows/build-and-push-docker-hub.yaml` § `cosign sign`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/build-and-push-docker-hub.yaml#L312);
[`.github/workflows/build-arm64-nix.yml` § `cosign attest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/build-arm64-nix.yml#L245);
[`.github/workflows/release.yml` § `attest-build-provenance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/release.yml#L181);
[`.github/workflows/binaries-and-deb-release.yml` § `intoto`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/binaries-and-deb-release.yml#L761);
[`.github/workflows/binaries-and-deb-release.yml` § `apt_publish`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/binaries-and-deb-release.yml#L815).
`RELEASE.md` describes the binaries as extracted from the image; the
workflows take them from the build exports.

The release procedure is in [`RELEASE.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md)
and the provenance model in [the `SLSA` page](../../slsa/slsa.md).

## Open questions

- `zallet-core`'s unit tests run against the root lockfile, which resolves
  different proving-crate versions from the backend lockfile that ships.
  Whether the proving crates are meant to be outside the lockstep set is not
  recorded.
- `tonic` is declared as a temporary `lightwalletd` dependency of
  `zallet-core` with no use in its source.

## References

- [BCP 14](../references.md#bcp-14)
- [librustzcash](../references.md#librustzcash)
- [Zebra](../references.md#zebra)
- The crate entries in [References § Crates](../references.md#crates)
- [`RELEASE.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md)
- [Supply-chain security](../../slsa/slsa.md)
