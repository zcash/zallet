# Working on Zallet

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Prerequisites and toolchain

| Item | Value at the baseline | Source |
|---|---|---|
| Rust | 1.95.0, with `clippy` and `rustfmt`, pinned by `rust-toolchain.toml`; this is also the minimum supported Rust version tested in CI | [`rust-toolchain.toml` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/rust-toolchain.toml#L2) |
| C toolchain | `clang`, `libclang-dev`, `llvm-dev` (for `bindgen` and the `*-sys` crates such as `librocksdb-sys`) | [`Dockerfile` § `clang`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L49) |
| Protocol buffers compiler | the Docker build installs `protobuf-compiler` and sets `PROTOC=/usr/bin/protoc`; without `protoc`, the build script of `zebra-rpc` has a fallback | [`Dockerfile` § `PROTOC`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L57); [`zebra-rpc 25.0.0` `build.rs` § `build_or_copy_proto_set`](https://docs.rs/crate/zebra-rpc/25.0.0/source/build.rs#L58) |
| Other | `pkg-config`, a C compiler (`build-essential`) | [`Dockerfile` § `pkg-config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L53) |
| Shell | Bash 4 or later for `utils/check-lockstep.sh`, which uses `mapfile` and associative arrays | [`utils/check-lockstep.sh` § `mapfile`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L126) |
| Optional | `cargo-vet`, `cargo-deny`, a beta toolchain for the advisory clippy run, `trycmd` overwrite mode | see [CI checks](#ci-checks-per-workspace) and, for overwrite mode, [Adding a configuration key](#adding-a-configuration-key) |

The package names above are the Debian `bookworm` pins of the `Dockerfile`.
`flake.nix` lists the equivalent Nix inputs (`protobuf`, `llvmPackages.clang`,
`pkg-config`) and sets `PROTOC` and `LIBCLANG_PATH`
([`flake.nix` § `nativeBuildInputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/flake.nix#L133)).

## Building both workspaces

Cargo commands run in both workspaces: at the root and with
`--manifest-path backends/zebra/Cargo.toml`
([Architecture decision record (ADR) 0001](adr/0001-backend-per-workspace.md)).
The [lockstep](glossary.md#lockstep) scripts run once, from the root.

```bash
cargo build --bin zallet
cargo build --manifest-path backends/zebra/Cargo.toml --bin zallet-zebra
```

The [launcher](glossary.md#launcher) executes the [backend binary](glossary.md#backend-binary)
`zallet-<backend>`, looked up first beside its own
executable and then on `PATH`
([Startup and supervision](architecture/startup-and-supervision.md#launcher-dispatch)).
With Cargo's default target directories the two workspaces build into
separate `target` directories, so the backend binary is copied beside `zallet`
or both are put on `PATH` (the release build in `Dockerfile.stagex` instead
shares one `CARGO_TARGET_DIR`)
([`AGENTS.md` § `Build the launcher`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L190)).

The default build is the [wallet build](glossary.md#wallet-build). The
[merchant terminal build](glossary.md#merchant-terminal-build) needs
`RUSTFLAGS='--cfg zallet_build="merchant_terminal"'`.

## CI checks per workspace

The Cargo checks of the required jobs, with the arguments CI passes:

| Check | Root workspace | `backends/zebra` | Source |
|---|---|---|---|
| [Lockstep](glossary.md#lockstep) | `utils/check-lockstep.sh`, then `utils/sync-lockfiles.sh` followed by `git diff --exit-code` | (same run) | [`.github/workflows/ci.yml` § `check-lockstep.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L45) |
| Tests | `cargo test --workspace --features zcashd-import,rpc-cli,tokio-console` | `cargo test --manifest-path backends/zebra/Cargo.toml --features zcashd-import,rpc-cli,tokio-console` | [`.github/workflows/ci.yml` § `cargo test`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L55) |
| Clippy | `cargo clippy --workspace --features zcashd-import,rpc-cli,tokio-console --all-targets -- -D warnings`; `cargo clippy --package zallet-core --all-targets -- -D warnings`; `cargo clippy --package zallet-core --features transparent-key-import --all-targets -- -D warnings` | `cargo clippy --manifest-path backends/zebra/Cargo.toml --features zcashd-import,rpc-cli,tokio-console --all-targets -- -D warnings` | [`.github/workflows/lints.yml` § `clippy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L18) |
| Format | `cargo fmt --all -- --check` | `cargo fmt --manifest-path backends/zebra/Cargo.toml -- --check` | [`.github/workflows/lints.yml` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L133) |
| Intra-doc links | `cargo doc --all --document-private-items`; `zallet-core` denies `rustdoc::broken_intra_doc_links` in its crate root | `cargo doc --manifest-path backends/zebra/Cargo.toml --document-private-items` | [`.github/workflows/lints.yml` § `doc-links`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L112); [`zallet-core/src/lib.rs` § `broken_intra_doc_links`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L50) |
| Supply chain | `cargo vet fmt`, `cargo vet --locked`, then `git diff --exit-code -- supply-chain/config.toml supply-chain/imports.lock`; `cargo deny check licenses` | same, in `backends/zebra` | [`.github/workflows/audits.yml` § `cargo-vet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/audits.yml#L26) |
| Latest dependencies | lockfiles deleted, `cargo build --workspace --all-targets` with the three features on stable Rust; no tests run | same, Linux only | [`.github/workflows/ci.yml` § `build-latest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L159) |

The required jobs also run checks outside this table: a launcher dispatch
smoke test that builds both binaries and checks `backend` key dispatch, a
final clean-tree check (`git diff --exit-code`), Hadolint on both Dockerfiles
and ShellCheck
([`.github/workflows/ci.yml` § `Launcher dispatch smoke test`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L67);
[`.github/workflows/lints.yml` § `required-lints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L173)).

Advisory, non-blocking jobs: root-workspace tests on macOS and Windows and in
the merchant terminal build (`test-msrv`), and clippy on the beta toolchain
(`clippy-beta`). The command list in `AGENTS.md` omits the features. Local
checks use the CI features: without them, the code behind `zcashd-import`,
`rpc-cli` and `tokio-console` and the `trycmd` golden tests do not run
([`backends/zebra/Cargo.toml` § `required-features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L24)).
[Building blocks](architecture/building-blocks.md#feature-matrix) lists the
features, and [Which builds exist](architecture/building-blocks.md#which-builds-exist)
the configurations that no job tests.

## Running against regtest or testnet

The repository documents a same-machine setup only, and the Zebra backend is
Linux-only
([`book/src/guide/platform-support.md` § `Linux-only`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/platform-support.md#L43)).
[Context and deployment](architecture/context.md#constraints) states what the
backend requires of the node and its state database. With no compatible
database at `zebra_state_path`, startup fails rather than creating an empty one
([`backends/zebra/src/read_state.rs` § `DatabaseMissing`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L203)).

- [Reading chain state from a local zebrad](../guide/setup.md#reading-chain-state-from-a-local-zebrad)
  gives the settings of both programs.
- [Initialize the wallet encryption](../guide/setup.md#initialize-the-wallet-encryption)
  starts the sequence for a fresh wallet; the import of a zcashd wallet follows
  [the migration guide](../zcashd/README.md) instead.
- [Consensus compatibility](architecture/chain-interface.md#consensus-compatibility)
  gives the effect of a mismatch between the activation heights of the node and
  `regtest_nuparams`.
- [Beta acknowledgement flags](architecture/cli-and-config.md#beta-acknowledgement-flags)
  lists the commands that need one.

On regtest, the hidden wallet-build command
`zallet regtest generate-account-and-miner-address` creates an account and
prints a transparent address to configure as the node's miner address
([`zallet-core/src/cli.rs` § `GenerateAccountAndMinerAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L458)).
It runs before `start`, because it takes the data directory lock that `start`
holds and requires a wallet with no recorded chain height. It also requires
exactly one seed (from `generate-mnemonic` or `import-mnemonic`), a [confirmed
backup](glossary.md#backup-confirmation) when `keystore.require_backup` is set; it then
unlocks the [keystore](glossary.md#keystore) on the terminal to decrypt the
seed
([`zallet-core/src/commands/regtest/generate_account_and_miner_address.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/regtest/generate_account_and_miner_address.rs#L25)).
A full regtest stack with mining is what `zcash/integration-tests` provides;
the repository has no script of its own for it.

## Where is X

| Looking for | Location |
|---|---|
| Process start, component order | `zallet-core/src/commands/start.rs`; [Startup and supervision](architecture/startup-and-supervision.md) |
| Command-line definition | `zallet-core/src/cli.rs` |
| Configuration types and defaults | `zallet-core/src/config.rs` (`ZalletConfig`, `field_defaults`) |
| Example configuration golden file | `backends/zebra/tests/cmd/example_config.out/zallet.toml` |
| JSON-RPC trait and dispatch | `zallet-core/src/components/json_rpc/methods.rs`; most methods have their own module in `methods/`, and some share one (`z_getoperationstatus` and `z_getoperationresult` are both in `methods/get_operation.rs`) |
| Payment construction and policy | `zallet-core/src/components/json_rpc/payments.rs`, `fund_source.rs` |
| [Legacy error codes](glossary.md#legacy-error-code) | `zallet-core/src/components/json_rpc/server/error.rs` |
| [Keystore](glossary.md#keystore) | `zallet-core/src/components/keystore.rs` and `keystore/` |
| Database access, pool, write lock | `zallet-core/src/components/database.rs`, `database/connection.rs` |
| Zallet-owned schema migrations | `zallet-core/src/components/database/ext/migrations/`, `zallet-core/src/components/keystore/db/migrations/` (wallet build only) |
| [Sync engine](glossary.md#sync-engine) and [sync gate](glossary.md#sync-gate) | `zallet-core/src/components/sync.rs`, `sync/status.rs` |
| Chain seam (`Chain`, `ChainView`) | `zallet-core/src/components/chain.rs` |
| Zebra backend | `backends/zebra/src/chain.rs`, `chain/`, `read_state.rs` |
| Localized messages | `zallet-core/i18n/en-US/zallet_core.ftl` |
| Owner-only file creation | `zallet-core/src/fs.rs` |
| Generated method reference | `book/src/rpc/methods.md`, checked by `zallet-core/tests/book_rpc_reference.rs` |
| Lockstep and version scripts | `utils/check-lockstep.sh`, `utils/sync-lockfiles.sh`, `utils/bump-version.sh` |
| Changelogs | `CHANGELOG.md`, `zallet-core/CHANGELOG.md`, `backends/zebra/CHANGELOG.md` |

## Contribution rules

`AGENTS.md` and `CONTRIBUTING.md` are the authority. The table locates each
rule.

| Rule | Source |
|---|---|
| Contribution gate: a contributor without write access to the repository opens a pull request only after a team member has acknowledged the work in an issue, and the pull request references an issue that it closes. | [`AGENTS.md` § `CONTRIBUTION GATE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L8); [`CONTRIBUTING.md` § `Pull Requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L288); [`AGENTS.md` § `MUST reference`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L49) |
| AI disclosure: `Co-Authored-By:` metadata in commits, issues, pull requests and comments names the AI system, and the human contributor remains the sole responsible author. | [`AGENTS.md` § `AI Disclosure`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L72); [`CONTRIBUTING.md` § `Co-Authored-By`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L306) |
| Commit history: no work-in-progress commits, and every commit passes clippy and adds no warning of `cargo +beta clippy --tests --all-features --all-targets`; `CONTRIBUTING.md` lists the exceptions. | [`AGENTS.md` § `Commit History`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L351); [`CONTRIBUTING.md` § `work in progress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L255) |
| Changelog entries: routed by audience among three files, in the commit that makes the change ([ADR 0013](adr/0013-changelogs-by-audience.md)). | [`AGENTS.md` § `CHANGELOG`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L365); [`CONTRIBUTING.md` § `Changelog Entries`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L387) |
| Database write atomicity: an operation with more than one write follows the questions, the [primitives](architecture/data-model.md#primitives) and the test evidence that `AGENTS.md` requires. | [`AGENTS.md` § `Database Write Atomicity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L275) |
| No magic numbers, in production code and in tests; constants exported by the `librustzcash` crates are reused. | [`AGENTS.md` § `Never use magic numbers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L153) |
| Testing scope: no test here stands up a chain; [ADR 0010](adr/0010-stack-tests-in-integration-tests.md) covers the paired tests and the [`ZIT-Revision:`](glossary.md#zit-revision) line. | [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203) |

![Activity diagram: list every contract the change alters and apply each matching branch in turn. JSON-RPC method or response shape: update the handler, response type and trait rustdoc; regenerate methods.md if the rustdoc changed; edit rpc_status.md by hand if registration or status changed; root changelog entry if callers can observe it. Configuration key: edit config.rs and field_defaults, regenerate the example configuration golden file from the repository root, root changelog entry. Chain seam: update ZebraChain and the test mocks, a zallet-core changelog entry for a public Rust API change, a backend changelog entry only if chain-source requirements, format or backend configuration change. Lockstep dependency: align direct requirements or update the crate selecting a transitive one, sync the lockfiles, run cargo vet in both workspaces, check all three changelogs. Several writes that must land together: choose conn.transaction(), transactionally or transactionally_with_extension and add a failure-path test. Then, if stack coverage is needed, pair with integration-tests (ZIT-Revision for same-repository pull requests); add or update the test of the changed contract; run cargo fmt check without features, and clippy and test in both workspaces with the CI features.](diagrams/working-change-impact.svg)

*Figure W-1. From a changed contract to the affected workspaces, tests,
changelogs and documentation. The branches are cumulative, not exclusive.
Omits: the merchant terminal build, translation of messages,
`bump-version.sh` for release bumps, and changes to the operator-facing book
pages.*

## Adding a configuration key

A new optional key, here in the `[sync]` section, changes these files:

1. The field, with rustdoc, in `SyncSection`
   ([`zallet-core/src/config.rs` § `SyncSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L888)),
   and an accessor that applies the default; the no-magic-numbers rule asks for
   a documented `const` when the default's meaning is not obvious. A section
   that exists only in the wallet build is gated with
   `#[cfg(zallet_build = "wallet")]`. The existing default of `lock_threshold`
   is a literal in its accessor
   ([`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921)).
2. An entry in `field_defaults`, from which the example configuration is
   generated; a missing entry panics with "need to update field_defaults with
   changes to ZalletConfig"
   ([`zallet-core/src/config.rs` § `need to update field_defaults`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L1112)).
3. The golden file `backends/zebra/tests/cmd/example_config.out/zallet.toml`,
   refreshed from the repository root with
   `TRYCMD=overwrite cargo test --manifest-path backends/zebra/Cargo.toml --features zcashd-import --test cli_tests`.
   The test runs every case in `tests/cmd/*.toml`, so overwrite mode can
   rewrite other goldens too; inspect every changed file. In a golden, the
   literal `...` is the wildcard for variable output
   ([`backends/zebra/tests/cmd/example_config.toml` § `...`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cmd/example_config.toml#L7);
   [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3);
   [`trycmd 1.2.1` `src/cases.rs` § `parse_mode`](https://docs.rs/crate/trycmd/1.2.1/source/src/cases.rs#L232)).
   The operator book includes that file, so the
   [configuration reference](../config/README.md) updates with it.
4. The code that reads the key, unit tests for parsing or defaulting in
   `config.rs` and for the behaviour where the key is consumed, and an entry
   under `## [Unreleased]` in the root changelog, because configuration
   options are part of its surface
   ([`CHANGELOG.md` § `Unreleased`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L27)).
5. If the key has a `zcash.conf` equivalent, the mapping in
   `migrate_zcash_conf` and its `trycmd` cases
   ([`zallet-core/src/commands/migrate_zcash_conf.rs` § `build_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L466)).

## Where a regression test belongs

| Change | Location | Source |
|---|---|---|
| Parameter parsing in a JSON-RPC method | an inline unit test in the method's module | [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203) |
| A write of several statements to the wallet database, [extension tables](glossary.md#extension-tables) included | a unit test that forces a failure inside the transaction and asserts nothing persisted | [`AGENTS.md` § `Test evidence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L342) |
| A handler that reads key material from the [keystore](glossary.md#keystore) while holding a database handle | the one-connection handler test in `methods/tests.rs` if the path is reachable without a chain or funds; otherwise the paired integration suite ([Concurrency](architecture/crosscutting.md#concurrency)) | [`zallet-core/src/components/json_rpc/methods/tests.rs` § `Saturated-pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L1) |
| The output of `zallet example-config` | the `trycmd` golden file in `backends/zebra/tests/cmd/` | [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3) |
| Rustdoc of a JSON-RPC method | regenerate `book/src/rpc/methods.md` with `ZALLET_BLESS=1 cargo test -p zallet-core --test book_rpc_reference` | [`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16) |
| Detection of a mined transaction | the pure decision as a unit test if it can be extracted; the end-to-end case in the paired integration suite | [`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140) |

## References

- [Integration tests](references.md#integration-tests)
- [Zebra](references.md#zebra)
- [librustzcash](references.md#librustzcash)
- [`AGENTS.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md)
- [`CONTRIBUTING.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md)
