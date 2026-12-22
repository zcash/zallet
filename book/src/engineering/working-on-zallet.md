# Working on Zallet

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

This page is the practical companion to the architecture pages: how to build
and check both workspaces, how to run Zallet against a local
[Zebra](glossary.md#zebra) node, where to find things, which contribution rules
the repository states, and five exercises with answer keys. Requirement words
follow [BCP 14](references.md#bcp-14) where the repository states a
requirement, and each such rule links to its source in `AGENTS.md` or
`CONTRIBUTING.md` at the baseline.

## Prerequisites and toolchain

| Item | Value at the baseline | Source |
|---|---|---|
| Rust | 1.95.0, with `clippy` and `rustfmt`, pinned by `rust-toolchain.toml`; this is also the minimum supported Rust version tested in CI | [`rust-toolchain.toml` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/rust-toolchain.toml#L2) |
| C toolchain | `clang`, `libclang-dev`, `llvm-dev` (for `bindgen` and the `*-sys` crates such as `librocksdb-sys`) | [`Dockerfile` § `clang`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L49) |
| Protocol buffers compiler | `protobuf-compiler`; the Docker build sets `PROTOC=/usr/bin/protoc`. The build script of `zebra-rpc` uses `protoc` when `PROTOC` or `PATH` provides it, and otherwise copies the generated bindings checked into the crate | [`Dockerfile` § `PROTOC`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L57); [`zebra-rpc 25.0.0` `build.rs` § `build_or_copy_proto_set`](https://docs.rs/crate/zebra-rpc/25.0.0/source/build.rs#L58) |
| Other | `pkg-config`, a C compiler (`build-essential`) | [`Dockerfile` § `pkg-config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L53) |
| Shell | Bash 4 or later for `utils/check-lockstep.sh`, which uses `mapfile` and associative arrays | [`utils/check-lockstep.sh` § `mapfile`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L126) |
| Optional | `cargo-vet`, `cargo-deny`, a beta toolchain for the advisory clippy run, `trycmd` overwrite mode | see [CI checks](#ci-checks-per-workspace) |

The package names above are the Debian `bookworm` pins of the `Dockerfile`.
`flake.nix` lists the equivalent Nix inputs (`protobuf`, `llvmPackages.clang`,
`pkg-config`) and sets `PROTOC` and `LIBCLANG_PATH`
([`flake.nix` § `nativeBuildInputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/flake.nix#L133)).

## Building both workspaces

Zallet has two Cargo workspaces with separate lockfiles: the root ([launcher](glossary.md#launcher) and
`zallet-core`) and `backends/zebra` (the [backend binary](glossary.md#backend-binary)
`zallet-zebra`). Build, lint and test commands run once per workspace, root
first and then with `--manifest-path backends/zebra/Cargo.toml`; the
[lockstep](glossary.md#lockstep) scripts run once and cover both lockfiles. See
[Dependencies](architecture/dependencies.md#two-workspaces-two-lockfiles) for
why.

```bash
cargo build --bin zallet
cargo build --manifest-path backends/zebra/Cargo.toml --bin zallet-zebra
```

The [launcher](glossary.md#launcher) `zallet` executes `zallet-<backend>`,
looked up first beside its own executable and then on `PATH`
([`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198)).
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
(`clippy-beta`). The command list in `AGENTS.md` omits the features; a local
run without them skips the code behind `zcashd-import`, `rpc-cli` and
`tokio-console`, and the `trycmd` [golden tests](glossary.md#golden-file-test), which require `zcashd-import`
([`backends/zebra/Cargo.toml` § `required-features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L24)).
Enabling `tokio-console` compiles the console code, but its instrumentation is
active only when the build also sets `--cfg tokio_unstable`
([`zallet-core/src/components/tracing.rs` § `tokio_unstable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39)).
No CI job enables `spend-index` for the `zallet-core` unit tests (see
[Cross-cutting concerns](architecture/crosscutting.md#how-ci-runs-them)).

## Running against regtest or testnet

The repository documents a same-machine setup only. The
[chain backend](glossary.md#chain-backend) of `zallet-zebra` reads the
[zebrad](glossary.md#zebrad) state database directly and follows the
[non-finalized state](glossary.md#non-finalized-state) over the indexer gRPC
interface. The Zebra backend is Linux-only
([`book/src/guide/platform-support.md` § `Linux-only`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/platform-support.md#L43)).
At the baseline it requires a populated `zebrad` state cache in on-disk format
v30, written by Zebra 8.0.0 or later and not by the 8.0.0 release candidates;
with no compatible database at `zebra_state_path`, startup fails rather than
creating an empty one
([`backends/zebra/src/read_state.rs` § `DatabaseMissing`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L203);
[`backends/zebra/CHANGELOG.md` § `v30.0.0`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L30)).
The steps:

1. Build `zebrad` with the `indexer` feature and set `indexer_listen_addr` in
   its `[rpc]` section
   ([`book/src/guide/setup.md` § `indexer_listen_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/setup.md#L96)).
2. In `zallet.toml`, set `[indexer] validator_address` and its credentials,
   and `[indexer.read_state_service]` with `grpc_address` and
   `zebra_state_path`
   ([`book/src/guide/setup.md` § `read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/setup.md#L105)).
3. Choose the [Zcash network](glossary.md#zcash-network) in
   `[consensus]`. For regtest, set `regtest_nuparams` to the node's
   [activation heights](glossary.md#activation-height)
   ([`book/src/guide/setup.md` § `regtest_nuparams`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/setup.md#L133)).
   The [consensus compatibility check](glossary.md#consensus-compatibility-check)
   classifies each divergence against the node's current tip: if one has
   already taken effect, Zallet refuses to start; if all lie in the future,
   it warns, starts, and the [sync engine](glossary.md#sync-engine) stops and shuts Zallet down when the
   chain reaches the earliest divergence height, unless fetching or decoding
   the block at that height fails first, which ends Zallet with an error
   ([`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517);
   [`zallet-core/src/commands/start.rs` § `shutdown_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L174)).
4. For a fresh wallet, run `generate-encryption-identity`,
   `init-wallet-encryption` and `generate-mnemonic`, then `start`, as the
   [setup guide](../guide/setup.md) describes
   ([`book/src/guide/setup.md` § `generate-encryption-identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/guide/setup.md#L143)).
   None of these four commands takes the
   [beta acknowledgement flag](glossary.md#beta-acknowledgement-flag), which
   only `example-config`, `migrate-zcash-conf` and `migrate-zcashd-wallet`
   accept
   ([`zallet-core/src/cli.rs` § `InitWalletEncryptionCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L272)).
   When importing a `zcashd` wallet, follow the migration sequence of the
   setup guide and skip `generate-mnemonic`.

On regtest, the hidden wallet-build command
`zallet regtest generate-account-and-miner-address` creates an account and
prints a [transparent address](glossary.md#transparent-address) to configure as the node's miner address
([`zallet-core/src/cli.rs` § `GenerateAccountAndMinerAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L458)).
It runs before `start`, because it takes the [data directory](glossary.md#data-directory) lock that `start`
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
| [JSON-RPC](glossary.md#json-rpc) trait and dispatch | `zallet-core/src/components/json_rpc/methods.rs`; most methods have their own module in `methods/`, and some share one (`z_getoperationstatus` and `z_getoperationresult` are both in `methods/get_operation.rs`) |
| Payment construction and policy | `zallet-core/src/components/json_rpc/payments.rs`, `fund_source.rs` |
| [Legacy error codes](glossary.md#legacy-error-code) | `zallet-core/src/components/json_rpc/server/error.rs` |
| [Keystore](glossary.md#keystore) | `zallet-core/src/components/keystore.rs` and `keystore/` |
| Database access, pool, write lock | `zallet-core/src/components/database.rs`, `database/connection.rs` |
| Zallet-owned [schema migrations](glossary.md#schema-migration) | `zallet-core/src/components/database/ext/migrations/`, `zallet-core/src/components/keystore/db/migrations/` (wallet build only) |
| [Sync engine](glossary.md#sync-engine) and [sync gate](glossary.md#sync-gate) | `zallet-core/src/components/sync.rs`, `sync/status.rs` |
| Chain seam (`Chain`, `ChainView`) | `zallet-core/src/components/chain.rs` |
| Zebra backend | `backends/zebra/src/chain.rs`, `chain/`, `read_state.rs` |
| Localized messages | `zallet-core/i18n/en-US/zallet_core.ftl` |
| Owner-only file creation | `zallet-core/src/fs.rs` |
| Generated method reference | `book/src/rpc/methods.md`, checked by `zallet-core/tests/book_rpc_reference.rs` |
| Lockstep and version scripts | `utils/check-lockstep.sh`, `utils/sync-lockfiles.sh`, `utils/bump-version.sh` |
| Changelogs | `CHANGELOG.md`, `zallet-core/CHANGELOG.md`, `backends/zebra/CHANGELOG.md` |

## Contribution rules

The rules below are quoted in substance from the repository at the baseline.

| Rule | Source |
|---|---|
| A contributor who is not a maintainer MUST NOT open a pull request until a Zallet team member has acknowledged the proposed work in an issue; an issue with no team response does not satisfy the gate. A maintainer with write access is exempt. | [`AGENTS.md` § `CONTRIBUTION GATE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L8); [`CONTRIBUTING.md` § `Pull Requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L288) |
| A pull request MUST reference one or more issues that it closes. | [`AGENTS.md` § `MUST reference`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L49) |
| If artificial-intelligence tools were used for a commit, the commit message MUST carry `Co-Authored-By:` metadata naming the tool; the same applies to issues, pull requests and comments. The contributor remains the sole responsible author. | [`AGENTS.md` § `AI Disclosure`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L72); [`CONTRIBUTING.md` § `Co-Authored-By`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L306) |
| A branch MUST NOT contain work-in-progress commits. Each commit MUST pass `cargo clippy --all-targets -- -D warnings` and MUST NOT introduce new warnings from `cargo +beta clippy --tests --all-features --all-targets`. `CONTRIBUTING.md` allows two exceptions to the first rule: a clearly documented partial commit making the essential change to a public API or core semantics, and a failing regression-test commit that precedes its fix. The first of these is also exempt from the clippy rules. | [`AGENTS.md` § `Commit History`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L351); [`CONTRIBUTING.md` § `work in progress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L255) |
| A changelog entry is REQUIRED for any change to the root changelog's surface (JSON-RPC methods and shapes, CLI, configuration options, [wallet database](glossary.md#wallet-database) format, release artefacts) and for any bug fix or semantic change. It is routed by audience among the three files; a change serving two audiences gets a separately worded entry in each. An entry MUST NOT describe implementation details and MUST be in the same commit as the change. | [`AGENTS.md` § `CHANGELOG`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L365); [`CONTRIBUTING.md` § `Changelog Entries`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L387) |
| Writes that must be atomic happen in one transaction (`conn.transaction()` for [extension tables](glossary.md#extension-tables) only, `WalletDb::transactionally_with_extension` for both, `WalletDb::transactionally` for several trait calls). For an operation with more than one write, the pull request answers the four atomicity questions (write count, which writes must land together, retry, read paths). One-shot guards run inside the transaction on the same connection; asynchronous work happens before the transaction opens, and validity checks hoisted out of it are rechecked inside; every fallible call inside the closure propagates with `?` so that an error rolls back. A change to such a write MUST come with a unit test that fails inside the transaction and shows nothing persisted. | [`AGENTS.md` § `Database Write Atomicity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L275) |
| No magic numbers: a literal whose meaning is not obvious gets a documented `const`, and constants exported by the `librustzcash` crates are reused. This applies to tests as well. | [`AGENTS.md` § `Never use magic numbers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L153) |
| Tests in this repository are in-process: unit tests, property tests, the command-line acceptance and `trycmd` golden tests of `backends/zebra/tests/`, and the generated-book checks of `zallet-core/tests/`. A test that stands up a chain, mines, or sends end to end belongs in `zcash/integration-tests`. A pull request from a branch of this repository selects its paired test branch with a `ZIT-Revision: <branch>` line; for a fork, the dispatch waits for maintainer approval and ignores that line. | [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203); [`.github/workflows/integration.yml` § `Not honoured for a fork`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L131) |

![Activity diagram: list every contract the change alters and apply each matching branch in turn. JSON-RPC method or response shape: update the handler, response type and trait rustdoc; regenerate methods.md if the rustdoc changed; edit rpc_status.md by hand if registration or status changed; root changelog entry if callers can observe it. Configuration key: edit config.rs and field_defaults, regenerate the example configuration golden file from the repository root, root changelog entry. Chain seam: update ZebraChain and the test mocks, a zallet-core changelog entry for a public Rust API change, a backend changelog entry only if chain-source requirements, format or backend configuration change. Lockstep dependency: align direct requirements or update the crate selecting a transitive one, sync the lockfiles, run cargo vet in both workspaces, check all three changelogs. Several writes that must land together: choose conn.transaction(), transactionally or transactionally_with_extension and add a failure-path test. Then, if stack coverage is needed, pair with integration-tests (ZIT-Revision for same-repository pull requests); add or update the test of the changed contract; run cargo fmt check without features, and clippy and test in both workspaces with the CI features.](diagrams/working-change-impact.svg)

*Figure W-1. From a changed contract to the affected workspaces, tests,
changelogs and documentation. The branches are cumulative, not exclusive.
Omits: the merchant terminal build, translation of messages,
`bump-version.sh` for release bumps, and changes to the operator-facing book
pages.*

## Exercises

Each exercise has an answer key that cites the code at the baseline.

### Exercise 1. From a balance field to SQL

Trace the `spendable` value of the `orchard` pool in the response of
`z_getbalances` down to the SQL that computes it. Name the condition a note
must meet to count as spendable and the threshold below which value is
reported as [dust](glossary.md#dust).

<details>
<summary>Answer key</summary>

1. The wire method `z_getbalances` is registered on the Rust trait method
   `WalletRpc::get_balances`
   ([`zallet-core/src/components/json_rpc/methods.rs` § `z_getbalances`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L511)).
2. Its implementation calls the [sync gate](glossary.md#sync-gate)
   (`self.general.ensure_synced()`) and then `get_balances::call`
   ([`zallet-core/src/components/json_rpc/methods.rs` § `get_balances`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1308)).
3. `call` turns `minconf` into a
   [confirmations policy](glossary.md#confirmations-policy) with
   `ConfirmationsPolicy::new_symmetrical`: an omitted `minconf` means one
   [confirmation](glossary.md#confirmation), and `minconf = 0` is approximated by one confirmation with
   zero-confirmation [shielding](glossary.md#shielding) allowed. It then asks the wallet for a summary;
   no summary yields legacy code -28, "Wallet sync required"
   ([`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156)).
4. Each pool's balance goes through `opt_balance_from`: spendable is
   `spendable_value`, pending is `change_pending_confirmation` plus
   `value_pending_spendability`, dust is `uneconomic_value`. The response
   always sets `locked` to `None`, and a pool whose three values are all zero
   is omitted
   ([`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `opt_balance_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L260)).
5. `DbConnection::get_wallet_summary` forwards under the read lock
   ([`zallet-core/src/components/database/connection.rs` § `get_wallet_summary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L373))
   to `zcash_client_sqlite`, whose `get_wallet_summary`
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349))
   calls `get_wallet_snapshot`
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_snapshot`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3016)).
   That function selects the unexpired, unspent notes of the per-pool
   `received_notes` table and assigns each to one bucket, in this order
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3112)):
   - dust (`uneconomic_value`): value at most the
     [ZIP 317](https://zips.z.cash/zip-0317) [marginal fee](glossary.md#marginal-fee)
     at the [target height](glossary.md#target-height), which
     `zip317::marginal_fee` gives as 5,000 [zatoshis](glossary.md#zatoshi) before the network's fee
     reduction height and 1,000 zatoshis from it
     ([`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `marginal_fee`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L75));
   - locked: spendable (below) but locked at the target height;
   - spendable (`spendable_value`): spendable at the anchor (the note's
     [witness](glossary.md#witness) and [shard](glossary.md#shard) state, scan coverage and anchor availability, per
     `note_spendable_at_anchor_condition`) and with its
     [confirmations](glossary.md#confirmation) met;
   - otherwise pending, as change awaiting confirmation or value awaiting
     spendability.

   An otherwise spendable locked note therefore does not count toward
   `spendable`, and `z_getbalances` does not report the locked bucket. No
   Zallet code writes [output locks](glossary.md#locked-output), so that bucket is zero unless another
   client wrote locks into the database (derived from the source at the
   baseline; see the [data model page](architecture/data-model.md)). ZIP 317 revisions 0 and 1 have
   status Active, revision 2 Proposed and revision 3 Draft.

</details>

### Exercise 2. Why a spend is refused during sync

A client calls `z_sendmany` shortly after `zallet start` and receives error
code -10. Explain the code path, the condition under which the sync gate lets
the call through, and the configuration key that moves that condition.

<details>
<summary>Answer key</summary>

1. `RpcImpl::ensure_synced` calls `SyncStatusReader::ensure_available`
   ([`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047)).
   The wallet implementation reaches it as `self.general.ensure_synced()`.
   Nine methods call it first: `z_getbalances`, `z_getbalanceforaccount`,
   `z_gettotalbalance`, `z_listunspent`, `z_getnotescount`, `z_sendmany`,
   `z_shieldcoinbase`, `pczt_create` and `pczt_extract`.
2. `ensure_available` maps `CatchingUp` to `ClientInInitialDownload` (-10)
   and `Recovering` to `ForbiddenBySafeMode` (-2)
   ([`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131)).
   The mapping is observed in the unit test
   `ensure_available_maps_each_state_to_its_error_code`
   ([`zallet-core/src/components/sync/status.rs` § `ensure_available_maps_each_state_to_its_error_code`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L291)).
3. A recovery in progress takes precedence (`Recovering`). Otherwise the
   status is `Synced` only when [steady-state sync](glossary.md#steady-state-sync) has reached the tip at
   least once since this process started (`tip_reached` starts false in
   `status::channel`), a [fully scanned height](glossary.md#fully-scanned-height) is known, and the tip minus
   that height is at most the tolerance
   ([`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59);
   [`zallet-core/src/components/sync/status.rs` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L158)).
   Passing the gate lets `z_sendmany` proceed to its other checks: queue
   capacity, proposal construction, and later key decryption, any of which
   can still fail
   ([`zallet-core/src/components/json_rpc/methods.rs` § `check_capacity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1435)).
4. The tolerance is `sync.lock_threshold`, default 100 blocks, passed to
   `status::channel` at start
   ([`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921);
   [`zallet-core/src/commands/start.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L186)).
   The [lock threshold](glossary.md#lock-threshold) default is a literal in
   the accessor, not a named constant.

</details>

### Exercise 3. Adding a configuration key

List every file that changes when a new optional key is added to the
`[sync]` section, and the command that refreshes the golden file.

<details>
<summary>Answer key</summary>

1. The field, with rustdoc, in `SyncSection`
   ([`zallet-core/src/config.rs` § `SyncSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L888)),
   and an accessor that applies the default; the no-magic-numbers rule asks
   for a documented `const` when the default's meaning is not obvious. A
   section that exists only in the wallet
   build is gated with `#[cfg(zallet_build = "wallet")]`.
2. An entry in `field_defaults`, from which the example configuration is
   generated; a missing entry panics with "need to update field_defaults with
   changes to ZalletConfig"
   ([`zallet-core/src/config.rs` § `need to update field_defaults`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L1112)).
3. The golden file `backends/zebra/tests/cmd/example_config.out/zallet.toml`,
   refreshed from the repository root with
   `TRYCMD=overwrite cargo test --manifest-path backends/zebra/Cargo.toml --features zcashd-import --test cli_tests`.
   The test runs every case in `tests/cmd/*.toml`, so overwrite mode can
   rewrite other goldens too; inspect every changed file
   ([`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3);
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

</details>

### Exercise 4. Which pools a send may spend

`z_sendmany` is called with a [unified address](glossary.md#unified-address) as `fromaddress` whose only
shielded [receiver](glossary.md#receiver) is [Orchard](glossary.md#orchard-pool). Which pools may the transaction spend from, and
where is that decided? What changes for a transparent `fromaddress`?

<details>
<summary>Answer key</summary>

1. `z_sendmany` first matches `fromaddress` against `ANY_TADDR`, which
   selects the legacy [transparent pool](glossary.md#transparent-pool); otherwise it decodes the address,
   resolves its account, and derives the
   [spend policy](glossary.md#spend-policy) with `spend_policy_for`
   ([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L124)).
2. `spend_policy_for` gives a unified address the [Sapling pool](glossary.md#sapling-pool) if it has a
   Sapling receiver and the [Orchard pool](glossary.md#orchard-pool) and the
   [Ironwood pool](glossary.md#ironwood-pool) if it has an Orchard receiver,
   so the answer is Orchard and Ironwood. A transparent receiver in a unified
   address does not permit transparent spending. A bare transparent address
   permits no [shielded pool](glossary.md#shielded-pool) and only that
   address's non-coinbase [transparent outputs](glossary.md#unspent-transaction-output)
   ([`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230)).
3. Transparent change is permitted exactly when the policy can spend
   transparent funds; the change strategy separately emits transparent
   change only when the transaction's flows are fully transparent
   ([`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271)).
   The policy is passed to `propose_and_check`, which builds the
   [transaction proposal](glossary.md#transaction-proposal); the
   [privacy policy](glossary.md#privacy-policy) is enforced on the result
   ([`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284);
   [`zallet-core/src/components/json_rpc/payments.rs` § `enforce_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L769)).
4. The transparent case is observed in the property test
   `transparent_source_spends_only_that_address_and_no_shielded_pool`
   ([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `transparent_source_spends_only_that_address_and_no_shielded_pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L408)).
   `z_sendfromaccount` uses a different source,
   `FundSource::spend_policy`
   ([`zallet-core/src/components/json_rpc/fund_source.rs` § `spend_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L107)).

</details>

### Exercise 5. Where a regression test belongs

For each change, name where its regression test belongs: (a) a parameter
parsing fix in a JSON-RPC method; (b) a two-statement write to the
[extension tables](glossary.md#extension-tables); (c) a handler that now reads
key material from the [keystore](glossary.md#keystore) while holding a
database handle; (d) a new line in `zallet example-config` output; (e) a
rustdoc change on a JSON-RPC method; (f) a fix to how a mined transaction is
detected.

<details>
<summary>Answer key</summary>

| Case | Location | Source |
|---|---|---|
| (a) | an inline unit test in the method's module | [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203) |
| (b) | a unit test that forces a failure inside the transaction and asserts nothing persisted | [`AGENTS.md` § `Test evidence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L342) |
| (c) | the fix releases the pooled connection before calling a keystore method that acquires its own. If the path is reachable without a chain or funds, a saturated-pool test in `methods/tests.rs` on a pool of one connection; if it needs a funded chain, stack-level coverage in `zcash/integration-tests` that forces a small pool | [`zallet-core/src/components/json_rpc/methods/tests.rs` § `Saturated-pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L1) |
| (d) | the `trycmd` golden file in `backends/zebra/tests/cmd/` | [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3) |
| (e) | regenerate `book/src/rpc/methods.md` with `ZALLET_BLESS=1 cargo test -p zallet-core --test book_rpc_reference` | [`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16) |
| (f) | the pure decision as a unit test if it can be extracted; the end-to-end case in `zcash/integration-tests`, selected for a same-repository pull request with a `ZIT-Revision: <branch>` line (ignored for forks) | [`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140) |

</details>

## References

- [BCP 14](references.md#bcp-14)
- [Integration tests](references.md#integration-tests)
- [Zebra](references.md#zebra)
- [librustzcash](references.md#librustzcash)
- [`zcash_client_sqlite`](references.md#zcash_client_sqlite)
- [ZIP 317](https://zips.z.cash/zip-0317), original text Active
- [`AGENTS.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md)
- [`CONTRIBUTING.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md)
