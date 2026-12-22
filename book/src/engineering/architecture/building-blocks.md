# Building blocks

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Workspaces and packages

| Package | Workspace | Kind | Internal dependency | Output | Source |
|---|---|---|---|---|---|
| `zallet` | Root | Binary | None | `zallet`, the [launcher](../glossary.md#launcher) | [`Cargo.toml` § `members`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L2), [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278) |
| `zallet-core` | Root | Library | None | Linked into each [backend binary](../glossary.md#backend-binary) | [`zallet-core/src/lib.rs` § `application`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L61) |
| `gen-copyright` | Root | Binary, not published | None | A tool that writes the Debian copyright file for a release | [`tools/gen-copyright/src/main.rs` § `SHIPPED`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/tools/gen-copyright/src/main.rs#L59) |
| `zallet-zebra` | `backends/zebra` | Binary, not published | `zallet-core`, by path | `zallet-zebra`, the backend binary for Zebra | [`backends/zebra/Cargo.toml` § `[workspace]`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L20), [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17) |

The root manifest excludes `backends` from its workspace
([`Cargo.toml` § `exclude`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L3)). The packages follow
[the shared release version](../adr/0012-single-release-version.md#decision)
and [the lockstep rule](dependencies.md#the-lockstep-rule).
The module documentation of `zallet-core` and one workflow comment speak of
three workspaces; the manifests at the baseline define two.

The launcher does not depend on `zallet-core`. It repeats the name of the
configuration file and the syntax rule for a backend name, so that it can find
the `backend` key without linking the wallet
([`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46)).

## Containers

![C4 container diagram: the launcher reads zallet.toml and executes zallet-zebra, which reads and writes wallet.db, reads the encryption identity, reads zebrad's state and calls zebrad over gRPC and JSON-RPC; a JSON-RPC client calls zallet-zebra.](../diagrams/a2-containers.svg)

*Figure A2-1. Containers of the [wallet build](../glossary.md#wallet-build) with `rpc.bind` set. Omits the
lock file, the cookie file and the temporary files, which
[Context and deployment](context.md#deployment) covers, and the internal parts
of `zallet-zebra`, which Figure A2-2 shows.*

`zallet-zebra` is `zallet-core` plus the Zebra implementation of the chain
traits. Its `main` passes a `ZebraBackend` to
`zallet_core::application::boot`, which registers it as the process-wide chain
runtime and starts the application. Every command is implemented in
`zallet-core` and runs inside the backend binary
([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17);
[`zallet-core/src/application.rs` § `boot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L186)).

## Modules of `zallet-core`

| Module | Content | Detail |
|---|---|---|
| `application` | The application object, component registration, the check of the `backend` key, `boot`. | [Startup and supervision](startup-and-supervision.md) |
| `cli` | The argument types of every command. The build script also includes this file. | [Commands and configuration](cli-and-config.md) |
| `commands` | One submodule per command, and the helpers that resolve the data directory, the configuration path and the lock. | [Commands and configuration](cli-and-config.md) |
| `commands::start` | `zallet start`: the start order and the supervision of tasks. | [Startup and supervision](startup-and-supervision.md) |
| `commands::migrate_zcash_conf`, `commands::migrate_zcashd_wallet` | The zcashd importers. | [Importing from zcashd](zcashd-migration.md) |
| `components::chain` | The traits `ChainFactory`, `ChainRuntime`, `Chain` and `ChainView`, their value and error types, and the [consensus compatibility check](../glossary.md#consensus-compatibility-check). | [The chain interface](chain-interface.md) |
| `components::database` | `Database`, the connection pool, `DbConnection`, the Zallet-owned tables and migrations. | [Data model](data-model.md) |
| `components::keystore` | `KeyStore`: encrypted key material and its tables. Wallet build only. | [The keystore](keystore.md) |
| `components::sync` | `WalletSync`: the tasks, the block locator, the scan steps, the status channel. | [The sync engine](sync-engine.md) |
| `components::json_rpc` | `JsonRpc`: the server, authentication, the method traits, the method handlers (most in a file of their own; related methods such as `z_getoperationstatus` and `z_getoperationresult` share one), the payment pipeline, [asynchronous operations](../glossary.md#asynchronous-operation). | [The JSON-RPC interface](json-rpc.md), [Transaction construction](transaction-construction.md) |
| `components::tracing` | The logging subscriber. | [Cross-cutting concerns](crosscutting.md) |
| `config` | The configuration types, the backend name, the generator of the example configuration. | [Commands and configuration](cli-and-config.md) |
| `error` | `Error` and `ErrorKind`. | [Cross-cutting concerns](crosscutting.md) |
| `fs` | File creation with owner-only permissions and atomic publication. | [Cross-cutting concerns](crosscutting.md) |
| `i18n` | The loader for localized messages; the `fl!` macro is defined in `lib.rs`. | [Localization of messages](cli-and-config.md#localization-of-messages) |
| `network` | Network parameters, including regtest activation heights. | [Configuration keys](cli-and-config.md#configuration-keys), [Consensus compatibility](chain-interface.md#consensus-compatibility) |
| `prelude` | Common imports for the crate's modules. | — |
| `build` | Build-time metadata generated by `shadow-rs` into `OUT_DIR`, public. | — |
| `task` | The `spawn!` and `spawn_blocking!` macros. | [Logging and tracing](crosscutting.md#logging-and-tracing), [Concurrency](crosscutting.md#concurrency) |

Sources: [`zallet-core/src/lib.rs` § `components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L64),
[`zallet-core/src/components.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L17),
[`zallet-core/src/commands.rs` § `start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L28).

The backend package has five modules of its own: `chain` (the implementation
of `Chain` and `ChainView`), `chain::reader` (reads from the Zebra state
service), `chain::convert` (conversions between Zebra types and the wallet
crates' types), `chain::rpc` (the client for zebrad's JSON-RPC interface) and
`read_state` (opening of the state service).

The build script of `zallet-core` sets the default build configuration and
generates, among other files, the JSON-RPC reference of this book and the
OpenRPC document; see [Generated artefacts](json-rpc.md#generated-artefacts).

## Components and interfaces

The wallet services that `zallet start` connects are plain Rust types, not
Abscissa components; the module comment describes the framework's dependency
injection as defective. `StartCmd::run_with_config` constructs them
[in order](startup-and-supervision.md#order-of-run_with_config). Application
startup separately registers three Abscissa components: the terminal, Zallet's
own `Tracing` component and the Tokio runtime
([`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128)).

![UML component diagram: StartCmd creates Database, KeyStore, the status channel, WalletSync and JsonRpc and calls ChainFactory; KeyStore, WalletSync and JsonRpc acquire DbHandle values from Database; WalletSync uses SyncStatusWriter and JsonRpc uses SyncStatusReader; WalletSync and JsonRpc require Chain and ChainView from the backend; JsonRpc requires KeyStore and WalletDecryptorHandle and provides Rpc and WalletRpc.](../diagrams/a2-components.svg)

*Figure A2-2. Components of `zallet-core` that `zallet start` connects, with
the interface each provides and requires. Shows construction calls from
`StartCmd` and one representative call per dependency, with the build,
listener and broadcast conditions in brackets. Omits the tracing component,
the other commands, and the task handles that `StartCmd` supervises.*

| Component | Provides | Requires | Source |
|---|---|---|---|
| `ZebraBackend` (in `zallet-zebra`) | `ChainFactory`; through it `Chain` (`ZebraChain`) and `ChainView` (`ZebraChainView`) | zebrad | [`backends/zebra/src/chain.rs` § `ZebraBackend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L135) |
| `Database` | `DbHandle`: a `DbConnection` from the shared [connection pool](data-model.md#the-connection-pool), obtained with `Database::handle` | The database file | [`zallet-core/src/components/database.rs` § `Database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L55), [`zallet-core/src/components/database.rs` § `DbHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L29) |
| `KeyStore` (wallet build) | Storage, decryption and lock state of key material | `Database`; the [encryption identity file](../glossary.md#encryption-identity-file) | [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191) |
| `WalletSync` | `WalletDecryptorHandle`, from `build_decryptor`, through which some account and key methods request a [key reload](sync-engine.md#batch-decryption-and-scanning-keys); the status values it publishes through `SyncStatusWriter`; four task handles | `Database`; `Chain`; the `SyncStatusWriter` half of the channel that `StartCmd` creates with `status::channel` (the reader half goes to `JsonRpc`, for the [sync gate](sync-engine.md#sync-status-and-the-sync-gate)) | [`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160), [`zallet-core/src/components/sync/status.rs` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L158) |
| `JsonRpc` | The method traits `Rpc` and, in the wallet build, `WalletRpc`, served over HTTP when `rpc.bind` is set; one task handle | `Database`; `Chain`; `SyncStatusReader`; in the wallet build `KeyStore` and `WalletDecryptorHandle` | [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74), [`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123), [`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L373) |
| `StartCmd` | The start order and the supervision of the six task handles that the components return ([Supervised tasks](startup-and-supervision.md#supervised-tasks)). | `ChainFactory`, and every component above | [`zallet-core/src/commands/start.rs` § `run_with_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L136) |

`zallet-core` does not depend on the Zebra crates: its configuration types
carry the backend's settings, and code that needs chain data is generic over
`Chain` or `ChainView`. Core still reflects Zebra in the depth of
the block locator ([Fork location](sync-engine.md#fork-location)) and in the
retry of a spend whose spender Zebra's index does not have yet
([Spend status](chain-interface.md#spend-status)).
A blanket implementation of the object-safe trait `ChainRuntime` for every
`ChainFactory` lets commands start without naming the concrete type
([`zallet-core/src/components/chain.rs` § `ChainRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L78)).

## Build configurations and features

The configuration flag `zallet_build` selects the product. Cargo features
select optional capabilities.

### The `zallet_build` flag

| Value | Set by | Effect |
|---|---|---|
| `wallet` | Both build scripts, when no value is given | The complete wallet. |
| `merchant_terminal` | The compiler flag `--cfg zallet_build="merchant_terminal"` | A build with no keystore and no spending: only the method trait `Rpc` is registered. |

Setting both values is a compile error. The build script of `zallet-core`
does not generate the JSON-RPC reference or the OpenRPC document for
`merchant_terminal`, and carries a comment that non-wallet builds need more
work there.
Sources: [`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L45),
[`backends/zebra/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/build.rs#L5),
[`zallet-core/src/lib.rs` § `compile_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L59),
[`zallet-core/build.rs` § `generate_rpc_openrpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L70).

Items that exist only in the wallet build:

| Area | Items | Source |
|---|---|---|
| Components | `components::keystore`; the modules `asyncop`, `fund_source` and `payments` of `components::json_rpc` | [`zallet-core/src/components.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L17), [`zallet-core/src/components/json_rpc.rs` § `payments`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L33) |
| Methods | The trait `WalletRpc` with 27 methods, among them every balance, send, key and account-creation method. The trait `Rpc`, with 18 methods, exists in both builds. | [`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L373) |
| Commands | `generate-encryption-identity`, `init-wallet-encryption`, `generate-mnemonic`, `import-mnemonic`, `export-mnemonic`, `confirm-backup`, and the regtest helper | [`zallet-core/src/cli.rs` § `GenerateEncryptionIdentity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L71) |
| Configuration | The sections `keystore` and `note_management` | [`zallet-core/src/config.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L137) |
| Start | Creation of `KeyStore`; the decryptor handle passed to `JsonRpc` | [`zallet-core/src/commands/start.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L178) |

[The JSON-RPC interface](json-rpc.md) lists the methods of each trait.

### Feature matrix

`zallet-core` enables no feature by default. `zallet-zebra` forwards four
features to it and enables `spend-index` by default.

| Feature | What it adds | Default in `zallet-core` | Default in `zallet-zebra` | Release build | Source |
|---|---|---|---|---|---|
| `spend-index` | `ChainView::outpoint_spend_status`, for recovery by outpoint of transparent spends that block scanning missed. Without it, the trait has the two address queries of [Transaction data requests](sync-engine.md#transaction-data-requests) instead. | Off | On | On | [`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188), [`zallet-core/src/components/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709) |
| `rpc-cli` | The command `zallet rpc`, a JSON-RPC client for a running wallet, with the generated parameter tables and the cookie reader it needs. In the wallet build, `zallet rpc help` answers locally without a running wallet. | Off | Off | On | [`zallet-core/Cargo.toml` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L191), [`zallet-core/src/cli.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L105) |
| `transparent-key-import` | Standalone transparent keys and addresses: the command `import-address`, the working form of `z_importaddress`, and the use of [standalone keys](../glossary.md#standalone-key) when spending. The command and the method also need the wallet build; without the feature, `z_importaddress` exists in the wallet build and returns an error. | Off | Not declared; enabled through `zcashd-import` | On, through `zcashd-import` | [`zallet-core/Cargo.toml` § `transparent-key-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L206), [`zallet-core/src/cli.rs` § `ImportAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L98) |
| `zcashd-import` | The commands `migrate-zcash-conf` and `migrate-zcashd-wallet` (wallet build), the migration-specific keystore operations, `ChainView::block_height` (wallet build) and `transparent-key-import`. Every build reads the derivation metadata of migrated accounts without it ([Dependencies](dependencies.md#zcash-ecosystem-crates)). | Off | Off | On | [`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L212), [`zallet-core/src/cli.rs` § `MigrateZcashdWallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L67) |
| `tokio-console` | A console subscriber for task inspection. The feature makes Cargo compile the `console-subscriber` dependency; the subscriber is installed only when the flag `tokio_unstable` is also set. | Off | Off | Off | [`zallet-core/Cargo.toml` § `tokio-console`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L202), [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39) |

Further sources: [`zallet-core/src/commands/rpc_cli.rs` § `help`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L56),
[`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `transparent-key-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L106),
[`zallet-core/src/components/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L739).

The defaults of the backend are in
[`backends/zebra/Cargo.toml` § `default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62).

`zallet-core` declares its custom cfgs in the `unexpected_cfgs` lint, and CI
lints the reduced-feature combinations [below](#which-builds-exist)
([`zallet-core/Cargo.toml` § `unexpected_cfgs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L221);
[`.github/workflows/lints.yml` § `no features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L39)).

No Zallet manifest enables the `pq-transparent` feature of `zcash_keys`, so no
build can sign a post-quantum transparent spend ([`Cargo.toml` § `zcash_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L136)).

The Zebra backend implements only the `spend-index` form of the transparent
methods of `ChainView`: `backends/zebra/src` contains no
`get_address_unspent_outpoints` or `get_address_tx_ids`. A build of
`zallet-zebra` without default features would therefore not compile. This is
derived from the source and was not attempted.

Three further configuration flags exist.

| Flag | Set by | Effect | Source |
|---|---|---|---|
| `tokio_unstable` | The developer, through compiler flags. No file in the repository sets it. | Named tasks in `spawn!` and `spawn_blocking!`; with `tokio-console`, the console subscriber. | [`zallet-core/src/task.rs` § `tokio_unstable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/task.rs#L15) |
| `zallet_unimplemented` | Nothing in the repository. It is declared and unset in repository builds; a developer can set it through compiler flags. | It encloses the JoinSplit fields of the `getrawtransaction` result, which repository builds therefore do not compile. | [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `zallet_unimplemented`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L145) |
| `outside_buildscript` | The build script of `zallet-core`, for the library. | `cli.rs` always derives Clap's `Parser`; the flag adds the Abscissa `Command` and `Runnable` derives, so that the build script can include `cli.rs` without them. | [`zallet-core/build.rs` § `outside_buildscript`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L42), [`zallet-core/src/cli.rs` § `outside_buildscript`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L53) |

### Which builds exist

Release builds (both container build files and the Nix flake) compile
`zallet-zebra` as the wallet build with `rpc-cli`, `zcashd-import` and the
default `spend-index`, and the launcher with no features
([`Dockerfile.stagex` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile.stagex#L59);
[`Dockerfile` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L83);
[`flake.nix` § `features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/flake.nix#L199)).
No release builds `merchant_terminal`. CI also exercises `merchant_terminal`,
and `zallet-core` with no features and with `transparent-key-import` alone
([CI checks per workspace](../working-on-zallet.md#ci-checks-per-workspace)).

No workflow passes `spend-index` to the tests of the root workspace. The unit
tests of `zallet-core` are therefore compiled with the address-query form of
missed-spend recovery, whereas the released backend uses `spend-index`; the
backend workspace runs only its own tests.

[Working on Zallet](../working-on-zallet.md) gives the build and CI commands and
[where each kind of test belongs](../working-on-zallet.md#where-a-regression-test-belongs).

## Open questions

- Whether `merchant_terminal` remains a supported product is not recorded in
  the repository. It is exercised by one job that is allowed to fail.

## References

- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite) and
  [`zcash_client_backend`](../references.md#zcash_client_backend): the wallet
  crates behind `Database` and `WalletSync`
- [`zebra-state`](../references.md#zebra-state),
  [`zebra-rpc`](../references.md#zebra-rpc) and
  [`zebra-chain`](../references.md#zebra-chain): the crates of the Zebra
  backend
- [`abscissa_core`](../references.md#abscissa_core),
  [`jsonrpsee`](../references.md#jsonrpsee) and
  [`tokio`](../references.md#tokio)
