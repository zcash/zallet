# Dependencies

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Two workspaces, two lockfiles

| Workspace | Manifest | Lockfile |
|---|---|---|
| Root | [`Cargo.toml` § `workspace`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L1) | `Cargo.lock` |
| Zebra backend | [`backends/zebra/Cargo.toml` § `zebra-state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L51) | `backends/zebra/Cargo.lock` |

[Workspaces and packages](building-blocks.md#workspaces-and-packages) lists the
members. The backend has its own lockfile so that its Zebra crates can move
independently; [ADR 0001](../adr/0001-backend-per-workspace.md#context) gives
the `rocksdb` constraint behind it
([`backends/zebra/Cargo.toml` § `librocksdb-sys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L17)).
The [launcher](../glossary.md#launcher) depends only on `home` and `toml`, so building it alone does not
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

"Same" means the backend lockfile resolves the identical version. "[Lockstep](../glossary.md#lockstep)"
marks a crate that `check-lockstep.sh` [compares](#the-lockstep-rule).

| Crate | Root | Backend | Lockstep | Zallet-specific configuration | Used in Zallet by |
|---|---|---|---|---|---|
| [`zcash_client_backend`](../references.md#zcash_client_backend) | 0.26.0 | same | yes | — | `components/sync`, `components/chain`, `components/database/connection`, `components/json_rpc` (payments, [fund sources](../glossary.md#fund-source), most methods), `commands/repair`, `commands/migrate_zcashd_wallet`, the backend's `chain` and `chain/reader` |
| [`zcash_client_sqlite`](../references.md#zcash_client_sqlite) | 0.24.0 | same | yes | `zallet-core` always enables its feature `zcashd-compat`, which reads the derivation metadata of accounts migrated from `zcashd` ([`zallet-core/Cargo.toml` § `zcashd-compat`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L131)) | `components/database`, [keystore](../glossary.md#keystore) migrations, `components/sync`, the JSON-RPC methods, the migration commands |
| [`zcash_keys`](../references.md#zcash_keys) | 0.18.1 | same | yes | — | keystore, address methods, payments |
| [`zcash_primitives`](../references.md#zcash_primitives) | 0.32.1 | same | yes | in the backend build, `zebra-rpc` enables its feature `non-standard-fees`; Zallet constructs no non-standard fee rule ([`backends/zebra/Cargo.toml` § `zebra-rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L50)) | payments, `pczt_*` methods, raw transaction methods |
| [`zcash_protocol`](../references.md#zcash_protocol) | 0.12.1 | same | yes | feature `local-consensus`, for local network parameters | network handling, value conversions |
| [`zcash_address`](../references.md#zcash_address) | 0.15.1 | same | yes | — | recipient parsing in payments, TEX address conversion (`convert_tex`); `validateaddress` uses the `zcash_keys` codec instead |
| [`zcash_transparent`](../references.md#zcash_transparent) | 0.13.1 | same | yes | — | transparent change checks, transparent key import |
| [`zcash_proofs`](../references.md#zcash_proofs) | 0.32.0 | same | yes | Sapling parameters from `LocalTxProver::bundled` | `z_sendmany`, `z_shieldcoinbase`, `pczt_prove` |
| [`zcash_script`](../references.md#zcash_script) | 0.7.1 | same | yes | — | raw transaction decoding |
| [`zcash_note_encryption`](../references.md#zcash_note_encryption) | 0.5.1 | same | yes | — | transaction decryption paths |
| [`zcash_encoding`](../references.md#zcash_encoding) | 0.6.0 | 0.5.1 and 0.6.0 | yes, with the 0.5 exception | — | RPC byte encodings (`ReverseHex` transaction IDs, `CompactSize` in message verification); `zcash_client_sqlite` also uses them for persisted formats |
| `zcash_spec` | 0.2.1 | same | yes | — | a direct `zallet-core` dependency, used by `z_viewtransaction` ([`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `PrfExpand`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L46)) |
| `equihash`, `f4jumble` | 0.3.1, 0.1.2 | same | yes | — | not used directly |
| `zcash_history` | absent | 0.6.0 | yes (absent from root) | reached through `zebra-chain` | not used directly |
| `zcash_pool_migration` | 0.3.0 | same | yes | reached through `zcash_client_sqlite` | not used directly at the baseline |
| [`zip321`](../references.md#zip321) | 0.11.0 | same | yes | — | payment methods |
| [`orchard`](../references.md#orchard) | 0.17.0 | same | yes | — | payments, PCZT signing, key derivation |
| [`sapling-crypto`](../references.md#sapling-crypto) | 0.10.0 | same | yes | — | payments, key export |
| [`pczt`](../references.md#pczt) | 0.11.0 | same | yes | — | the `pczt_*` methods, and `z_sendfromaccount` ([`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L97)) |
| [`zip32`](../references.md#zip32) | 0.3.0 | same | no | — | keystore, account methods |
| [`shardtree`](../references.md#shardtree), [`incrementalmerkletree`](../references.md#incrementalmerkletree) | 0.8.2, 0.9.2 | same | no | — | `components/sync`, `components/database/connection`, `components/sync/error` |
| [`zewif`](../references.md#zewif), [`zewif-zcashd`](../references.md#zewif-zcashd) | =1.0.0-rc.3, =0.1.0-rc.9 | same | no | — | `components/keystore/zewif`, `commands/migrate_zcashd_wallet` (feature `zcashd-import`, which also enables the optional crates `which` and `bech32`: [`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L212)) |
| [`zebra-chain`](../references.md#zebra-chain) | absent | 20.0.0 | no | — | backend `chain/convert` |
| [`zebra-state`](../references.md#zebra-state) | absent | 22.0.0 (feature `indexer`) | no | opened read-only as a secondary | backend `read_state`, `chain/reader` |
| [`zebra-rpc`](../references.md#zebra-rpc) | absent | 25.0.0 | no | — | backend `read_state` |

## Principal third-party crates

| Crate | Version (both lockfiles unless noted) | Zallet-specific note | Used in Zallet by |
|---|---|---|---|
| [`age`](../references.md#age-crate) | 0.12.1 | also provides `age::secrecy` (0.10.3) | keystore, `generate-encryption-identity`, `init-wallet-encryption`, `walletpassphrase`, `zallet rpc` |
| `bip0039` | 0.14.2 | — | mnemonic generation and seed derivation, in `generate-mnemonic`, the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration) and the keystore ([`zallet-core/src/components/keystore.rs` § `to_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L645)) |
| `bip32` | 0.6.0 (`zallet-core` pins 0.6 to match `zcash_transparent`) | — | `pczt_common` only: `encode_key_scope` reads a transparent key scope through `bip32::ChildNumber` ([`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `encode_key_scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L80)) |
| `secp256k1` | 0.33.1 | — | transparent key import, PCZT signing |
| `secrecy` | 0.8.0 and 0.10.3 | see [Secrets](crosscutting.md#secrets) | keystore, configuration, authorization |
| [`rusqlite`](../references.md#rusqlite), `libsqlite3-sys` | 0.37.0, 0.35.0 | `rusqlite` is in lockstep through `EXTRA_CRATES`; `libsqlite3-sys` is not checked and happens to resolve identically in both lockfiles | database, keystore, [extension tables](../glossary.md#extension-tables) |
| [`schemerz`](../references.md#schemerz), `schemerz-rusqlite` | 0.3.0, 0.371.0 | — | database and keystore migrations |
| `deadpool`, `deadpool-sqlite` | 0.12.3, 0.12.1 | — | `components/database` |
| [`jsonrpsee`](../references.md#jsonrpsee) | 0.24.11 | — | `components/json_rpc`, `zallet rpc` |
| `tower`, `hyper` | 0.4.13 and 0.5.3, 1.10.1 | — | JSON-RPC authorization and compatibility layers |
| [`abscissa_core`](../references.md#abscissa_core), `abscissa_tokio` | 0.9.0 | — | `application`, `commands`, the components of `zallet-core` |
| [`tokio`](../references.md#tokio) | 1.52.3 | — | asynchronous work in `zallet-core` and the backend |
| `clap` | 4.6.1 | the `--version` string is the package version (`CARGO_PKG_VERSION`) | `cli` |
| `i18n-embed`, `i18n-embed-fl` | 0.16.0, 0.10.1 | — | `i18n` and many user-facing messages; some messages are literal strings |
| `tracing`, `tracing-subscriber` | 0.1.44, 0.3.23 | — | `components/tracing`, startup, sync and RPC handling |
| `fmutex` | 0.3.0 | the [datadir lock](cli-and-config.md#command-table) | `commands::lock_datadir` |
| `shadow-rs` | 1.7.0 | build metadata (`crate::build`): package version and description, commit hash, clean-tree flag | `zallet-core/build.rs`; the database version record ([`zallet-core/src/components/database.rs` § `COMMIT_HASH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L152)), the OpenRPC document, the example configuration's `as_of_version` |
| `schemars` | 1.2.1 (backend also 0.9.0) | OpenRPC schemas | `components/json_rpc` |
| `halo2_proofs`, `bellman`, `groth16` | 0.4.0 / 0.4.2, 0.15.0, 0.2.0 / 0.2.2 | transitive | not used directly |
| `rocksdb`, `librocksdb-sys` | backend only: `rocksdb` 0.24.0 from crates.io; `librocksdb-sys` 0.17.3+10.4.2 from git revision `0442de85` through `[patch.crates-io]` | dependency path `zebra-state` → `rocksdb` → `librocksdb-sys` | not used directly |
| `proptest`, `trycmd` | 1.11.0 (root only), 1.2.1 | property tests, command-line golden tests | tests |
| `tonic` | 0.14.6 | gRPC; also reached through `zebra-rpc` and the `lightwalletd-tonic-tls-webpki-roots` feature of `zcash_client_backend` | a direct dependency of `zallet-core`, declared under "lightwalletd (temporary)" in the root manifest, with no `tonic` path in `zallet-core/src` or `backends/zebra/src` ([`Cargo.toml` § `tonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L176)) |

The proving crates that differ between the two lockfiles are outside the
lockstep set. The root workspace declares `bip32 = "0.2"` in
`[workspace.dependencies]`, which no member uses.

## The lockstep rule

Every [backend binary](../glossary.md#backend-binary) opens the same wallet database, so `AGENTS.md` requires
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

| Step | Wallet-stack crate | Other crate |
|---|---|---|
| 1 | For a crate declared directly, apply the identical version requirement to every manifest that declares it (the root `Cargo.toml` and `backends/zebra/Cargo.toml`; for example `zcash_client_sqlite` is declared at the root and reaches the backend only through `zallet-core`). For a transitive crate such as `zip321`, update the dependency that selects it. | Edit the manifest that declares it. |
| 2 | Run `utils/sync-lockfiles.sh`; never hand-edit one lockfile. | Update the lockfile of each affected workspace; run `utils/check-lockstep.sh`. |
| 3 | Read the upstream changelog for schema migrations: `zcash_client_sqlite` owns the wallet schema. Check them against Zallet's [database upgrade path](data-model.md#opening-the-database), including a migration that needs a seed, which fails initialization at the baseline ([`zallet-core/src/components/database.rs` § `SeedRequired`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L135)). | Check whether the crate's types cross a Zallet contract. |
| 4 | Run `cargo vet` in each workspace. Audit facts are shared (the backend's `supply-chain/audits.toml` is a symlink to the root's); exemptions, trusted entries and policies go in each workspace's own `config.toml` as needed ([`RELEASE.md` § `cargo vet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md#L103); [`.github/workflows/audits.yml` § `audits.toml`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L21)). | same |
| 5 | Build, lint and test both workspaces with the CI features (see [Working on Zallet](../working-on-zallet.md)). | same |
| 6 | Add changelog entries for every audience the change reaches. | same |

For a change of the shipped packages' version, use `utils/bump-version.sh`,
which has a `--dry-run` mode ([ADR 0012](../adr/0012-single-release-version.md#decision);
[`utils/bump-version.sh` § `bump-version.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L5)).

### Dependency audit rules

A change to a pinned external artefact, such as the Debian package pins of
`Dockerfile` and the base-image digests of `Dockerfile` and
`Dockerfile.stagex`, follows
[`AGENTS.md` § `Auditing Dependency Version Bumps`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L240).

## Supply-chain controls

| Control | What it checks | Where | Source |
|---|---|---|---|
| `cargo vet` | the third-party crates of each workspace; the backend policy sets `audit-as-crates-io = false` for the git-sourced `librocksdb-sys` ([`backends/zebra/supply-chain/config.toml` § `librocksdb-sys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/supply-chain/config.toml#L28)). CI runs `cargo vet fmt`, then `cargo vet --locked`, then checks that the per-workspace `config.toml` and `imports.lock` are formatted | `supply-chain/` and `backends/zebra/supply-chain/` (shared `audits.toml`; per-workspace `config.toml` and `imports.lock`) | [`.github/workflows/audits.yml` § `cargo vet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L54) |
| `cargo deny check licenses` | licences: `Apache-2.0` or `MIT`, with named per-crate exceptions; all features, development dependencies excluded, six target triples | `deny.toml`, run for `.` and `backends/zebra` | [`deny.toml` § `licenses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/deny.toml#L15); [`.github/workflows/audits.yml` § `cargo-deny`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L65) |
| Lockstep | [the wallet stack across the workspaces](#the-lockstep-rule) | `utils/check-lockstep.sh` | [The lockstep rule](#the-lockstep-rule) |
| Lockfile drift | the required test job runs `utils/sync-lockfiles.sh` and fails on `git diff --exit-code`, and checks again for a clean tree at its end; its `cargo test` invocations do not pass `--locked`. The release build uses `cargo install --frozen`. The [latest-dependencies job](../working-on-zallet.md#ci-checks-per-workspace) builds without the lockfiles | `ci.yml`, `Dockerfile.stagex` | [`.github/workflows/ci.yml` § `sync-lockfiles.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L53); [`Dockerfile.stagex` § `frozen`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile.stagex#L55) |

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

## References

- [librustzcash](../references.md#librustzcash)
- [Zebra](../references.md#zebra)
- The crate entries in [References § Crates](../references.md#crates)
- [`RELEASE.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md)
- [Supply-chain security](../../slsa/slsa.md)
