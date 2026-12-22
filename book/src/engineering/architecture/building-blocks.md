# Building blocks

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page lists the static parts of Zallet: the Cargo workspaces, the
packages and binaries, the modules of `zallet-core`, and the components that
`zallet start` connects. It then states what each build configuration and
feature includes, and which combinations are tested and shipped. After reading
it, an engineer can locate the module that owns a behaviour and tell whether a
given item is compiled into a given build.

## Terminology

This page relies on these glossary entries:
[launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[backend name](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[lockstep](../glossary.md#lockstep),
[wallet build](../glossary.md#wallet-build),
[merchant terminal build](../glossary.md#merchant-terminal-build),
[wallet database](../glossary.md#wallet-database),
[extension tables](../glossary.md#extension-tables),
[keystore](../glossary.md#keystore),
[sync engine](../glossary.md#sync-engine),
[sync status](../glossary.md#sync-status),
[batch decryptor](../glossary.md#batch-decryptor),
[chain view](../glossary.md#chain-view),
[JSON-RPC](../glossary.md#json-rpc),
[asynchronous operation](../glossary.md#asynchronous-operation),
[spend index](../glossary.md#spend-index),
[standalone key](../glossary.md#standalone-key),
[zcashd wallet migration](../glossary.md#zcashd-wallet-migration),
[OpenRPC](../glossary.md#openrpc),
[data directory](../glossary.md#data-directory),
[encryption identity file](../glossary.md#encryption-identity-file),
[cookie file](../glossary.md#cookie-authentication),
[connection pool](../glossary.md#connection-pool),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[block locator](../glossary.md#block-locator),
[legacy seed](../glossary.md#legacy-seed),
[activation height](../glossary.md#activation-height),
[regtest](../glossary.md#zcash-network),
[zebrad](../glossary.md#zebrad),
[Zebra](../glossary.md#zebra),
[zcashd](../glossary.md#zcashd).

## Workspaces and packages

The repository holds two Cargo workspaces. Each has its own lockfile.

| Package | Workspace | Kind | Internal dependency | Output | Source |
|---|---|---|---|---|---|
| `zallet` | Root | Binary | None | `zallet`, the launcher | [`Cargo.toml` § `members`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L2), [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278) |
| `zallet-core` | Root | Library | None | Linked into each backend binary | [`zallet-core/src/lib.rs` § `application`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L61) |
| `gen-copyright` | Root | Binary, not published | None | A tool that writes the Debian copyright file for a release | [`tools/gen-copyright/src/main.rs` § `SHIPPED`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/tools/gen-copyright/src/main.rs#L59) |
| `zallet-zebra` | `backends/zebra` | Binary, not published | `zallet-core`, by path | `zallet-zebra`, the backend binary for Zebra | [`backends/zebra/Cargo.toml` § `[workspace]`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L20), [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17) |

The three shipped packages (`zallet`, `zallet-core`, `zallet-zebra`) carry the
same version, `0.1.0-beta.5`.

The root workspace excludes `backends`, so that each backend resolves its
`zebra-*` crates in its own workspace and their versions can move
independently. The comment in the backend manifest gives the reason as the
`links = "rocksdb"` declaration of `librocksdb-sys`: Cargo admits only one
package that links a given native library in a resolution graph, so two
`zebra-state` versions that require different `librocksdb-sys` versions cannot
share one.
Source: [`backends/zebra/Cargo.toml` § `[workspace]`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L20). The module
documentation of `zallet-core` and one workflow comment speak of three
workspaces. The manifests at the baseline define two.

The launcher does not depend on `zallet-core`. Its only dependencies are
`home` and `toml`. It repeats the name of the configuration file and the
syntax rule for a backend name, so that it can find the `backend` key without
linking the wallet.
Source: [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46).

Because two lockfiles could resolve the wallet crates differently, the script
`utils/check-lockstep.sh` compares them. For each crate in its
`WALLET_CRATES` list, `rusqlite`, and each crate patched in a manifest other
than the `zebra-*` crates, it compares the complete set of (version, source)
pairs to which the crate resolves in every lockfile that contains it, and
fails when the sets differ; a difference of source alone fails. The entry
`CHAIN_SOURCE_ONLY` exempts the backend-only `zcash_encoding 0.5.*` that
`zebra-chain` pulls in. The script separately fails when the three shipped
packages carry different versions.
[Dependencies](dependencies.md) lists the crates and states the rule in full.
[Working on Zallet](../working-on-zallet.md) gives the procedure for a
dependency change.
Sources: [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35),
[`utils/check-lockstep.sh` § `CHAIN_SOURCE_ONLY`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L68),
[`utils/check-lockstep.sh` § `resolved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L91).

## Containers

![C4 container diagram: the launcher reads zallet.toml and executes zallet-zebra, which reads and writes wallet.db, reads the encryption identity, reads zebrad's state and calls zebrad over gRPC and JSON-RPC; a JSON-RPC client calls zallet-zebra.](../diagrams/a2-containers.svg)

*Figure A2-1. Containers of the wallet build with `rpc.bind` set. Shows the
two Zallet binaries, the three stores they use, and zebrad with its state; the
launcher `exec`s the backend on Unix and starts it as a child elsewhere. Omits the lock file, the cookie file and the
temporary files, which [Context and deployment](context.md#deployment)
lists, and the internal parts of `zallet-zebra`, which Figure A2-2 shows.*

On Unix the launcher `exec`s `zallet-zebra`, which is then the only Zallet
process; on other platforms the launcher waits beside it as a parent process.
`zallet-zebra` is `zallet-core` plus the Zebra implementation of the chain
traits. `main` passes a
`ZebraBackend` to `zallet_core::application::boot`, which registers it as the
process-wide chain runtime and starts the application. Every command compiled into the build is therefore implemented in
`zallet-core` and runs inside the backend binary.
Sources: [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17),
[`zallet-core/src/application.rs` § `boot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L186).

## Modules of `zallet-core`

| Module | Content | Detail |
|---|---|---|
| `application` | The application object, component registration, the check of the `backend` key, `boot`. | [Startup and supervision](startup-and-supervision.md) |
| `cli` | The argument types of every command. The build script also includes this file. | [Commands and configuration](cli-and-config.md) |
| `commands` | One submodule per command, and the helpers that resolve the data directory, the configuration path and the lock. | [Commands and configuration](cli-and-config.md) |
| `commands::start` | `zallet start`: the start order and the supervision of tasks. | [Startup and supervision](startup-and-supervision.md) |
| `commands::migrate_zcash_conf`, `commands::migrate_zcashd_wallet` | The zcashd importers. | [Importing from zcashd](zcashd-migration.md) |
| `components::chain` | The traits `ChainFactory`, `ChainRuntime`, `Chain` and `ChainView`, their value and error types, and the consensus compatibility check. | [The chain interface](chain-interface.md) |
| `components::database` | `Database`, the connection pool, `DbConnection`, the Zallet-owned tables and migrations. | [Data model](data-model.md) |
| `components::keystore` | `KeyStore`: encrypted key material and its tables. Wallet build only. | [The keystore](keystore.md) |
| `components::sync` | `WalletSync`: the tasks, the block locator, the scan steps, the status channel. | [The sync engine](sync-engine.md) |
| `components::json_rpc` | `JsonRpc`: the server, authentication, the method traits, the method handlers (most in a file of their own; related methods such as `z_getoperationstatus` and `z_getoperationresult` share one), the payment pipeline, asynchronous operations. | [The JSON-RPC interface](json-rpc.md), [Transaction construction](transaction-construction.md) |
| `components::tracing` | The logging subscriber. | [Cross-cutting concerns](crosscutting.md) |
| `config` | The configuration types, the backend name, the generator of the example configuration. | [Commands and configuration](cli-and-config.md) |
| `error` | `Error` and `ErrorKind`. | [Cross-cutting concerns](crosscutting.md) |
| `fs` | File creation with owner-only permissions and atomic publication. | [Cross-cutting concerns](crosscutting.md) |
| `i18n` | The loader for localized messages; the `fl!` macro is defined in `lib.rs`. | [Cross-cutting concerns](crosscutting.md) |
| `network` | Network parameters, including regtest activation heights. | [Network upgrades](../protocol/network-upgrades.md) |
| `prelude` | Common imports for the crate's modules. | — |
| `build` | Build-time metadata generated by `shadow-rs` into `OUT_DIR`, public. | — |
| `task` | The `spawn!` and `spawn_blocking!` macros. | [Startup and supervision](startup-and-supervision.md) |

Sources: [`zallet-core/src/lib.rs` § `components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L64),
[`zallet-core/src/components.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L17),
[`zallet-core/src/commands.rs` § `start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L28).

The backend package has five modules of its own: `chain` (the implementation
of `Chain` and `ChainView`), `chain::reader` (reads from the Zebra state
service), `chain::convert` (conversions between Zebra types and the wallet
crates' types), `chain::rpc` (the client for zebrad's JSON-RPC interface) and
`read_state` (opening of the state service).

`zallet-core` also has a build script. It sets the default build
configuration and generates under `OUT_DIR`, among other files, the JSON-RPC
reference of this book and the OpenRPC document from the documentation
comments of the method traits. The book includes a checked-in copy of the
reference; the test `book_rpc_reference` fails when the copy differs from the
generated file, and overwrites it when `ZALLET_BLESS` is set.
[The JSON-RPC interface](json-rpc.md) describes that pipeline.
Sources: [`zallet-core/build.rs` § `generate_rpc_book_reference`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L175),
[`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16),
[`zallet-core/src/components/json_rpc/methods/get_operation.rs` § `result`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L38).

## Components and interfaces

The wallet services that `zallet start` connects are plain Rust types, not
components of the application framework. The module comment gives the reason:
it describes the framework's dependency injection as defective.
`StartCmd::run_with_config` constructs them in order and passes each one what
it requires. Application startup separately registers three framework
components: the terminal, Zallet's own `Tracing` component and the Tokio
runtime.
Source: [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128).

![UML component diagram: StartCmd creates Database, KeyStore, the status channel, WalletSync and JsonRpc and calls ChainFactory; KeyStore, WalletSync and JsonRpc acquire DbHandle values from Database; WalletSync uses SyncStatusWriter and JsonRpc uses SyncStatusReader; WalletSync and JsonRpc require Chain and ChainView from the backend; JsonRpc requires KeyStore and WalletDecryptorHandle and provides Rpc and WalletRpc.](../diagrams/a2-components.svg)

*Figure A2-2. Components of `zallet-core` that `zallet start` connects, with
the interface each provides and requires. Shows construction calls from
`StartCmd` and one representative call per dependency, with the build,
listener and broadcast conditions in brackets. Omits the tracing component,
the other commands, and the task handles that `StartCmd` supervises.*

| Component | Provides | Requires | Source |
|---|---|---|---|
| `ZebraBackend` (in `zallet-zebra`) | `ChainFactory`; through it `Chain` (`ZebraChain`) and `ChainView` (`ZebraChainView`) | zebrad | [`backends/zebra/src/chain.rs` § `ZebraBackend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L135) |
| `Database` | `DbHandle`: a pooled `DbConnection`, obtained with `Database::handle` | The database file | [`zallet-core/src/components/database.rs` § `Database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L55), [`zallet-core/src/components/database.rs` § `DbHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L29) |
| `KeyStore` (wallet build) | Storage, decryption and lock state of key material | `Database`; the encryption identity file | [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191) |
| `WalletSync` | `WalletDecryptorHandle`, from `build_decryptor`; the status values it publishes through `SyncStatusWriter`; four task handles | `Database`; `Chain`; the `SyncStatusWriter` half of the channel that `StartCmd` creates with `status::channel` (the reader half goes to `JsonRpc`) | [`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160), [`zallet-core/src/components/sync/status.rs` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L158) |
| `JsonRpc` | The method traits `Rpc` and, in the wallet build, `WalletRpc`, served over HTTP when `rpc.bind` is set; one task handle | `Database`; `Chain`; `SyncStatusReader`; in the wallet build `KeyStore` and `WalletDecryptorHandle` | [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74), [`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123), [`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L373) |
| `StartCmd` | The start order and the supervision of the six task handles that the components return. The Zebra backend's handle runs `pending()`: `ZebraChain` owns the actual read-state syncer and aborts it when its last clone drops, and a failure of the syncer is not reported through the supervised handle. With `rpc.bind` empty, the JSON-RPC handle is also a `pending()` placeholder. | `ChainFactory`, and every component above | [`zallet-core/src/commands/start.rs` § `run_with_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L136), [`backends/zebra/src/chain.rs` § `AbortOnDrop`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L117) |

Three properties of this structure matter elsewhere in the guide.

- **One seam to the node.** `zallet-core` does not depend on the Zebra
  crates. Its configuration types carry the backend's settings, and code that
  needs chain data is generic over `Chain` or `ChainView`. Some algorithms
  still reflect Zebra's limits: the [block locator](../glossary.md#block-locator)
  mirrors Zebra's sampling and its 1000-block [reorganization](../glossary.md#reorganization) depth
  (`MAX_LOCATOR_DEPTH`), and the sync engine retries a spend whose spender
  Zebra's spend index has not yet recorded.
  Sources: [`zallet-core/src/components/sync/locator.rs` § `MAX_LOCATOR_DEPTH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L15),
  [`zallet-core/src/components/sync.rs` § `SpentSpenderUnknown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1451). A
  blanket implementation of the object-safe trait `ChainRuntime` for every
  `ChainFactory` lets commands start without naming the concrete type.
  Source: [`zallet-core/src/components/chain.rs` § `ChainRuntime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L78).
- **One database, shared.** The keystore, the sync engine and the method
  handlers each take connections from the same pool and use the same file.
  The sync engine holds four connections for the life of the process, and
  `Database::handle` waits for a free connection without a time limit. An explicit
  `database.max_connections` below four can stall sync as it starts, and
  four leaves no connection for other work; code that holds one pooled handle while it awaits a second
  acquisition, directly or through the keystore, can deadlock (derived from
  source). [Data model](data-model.md#the-connection-pool) gives the pool
  sizes.
  Sources: [`zallet-core/src/components/sync.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L180),
  [`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224).
- **Two channels between sync and JSON-RPC.** `StartCmd` creates the status
  channel and gives its writer to the sync engine and its reader to the
  JSON-RPC component. Nine balance and spend handlers call `ensure_synced`,
  which refuses them unless the [sync status](../glossary.md#sync-status) is
  `Synced`; that status accepts a lag of up to `sync.lock_threshold` blocks.
  `z_sendfromaccount` does not call the gate at the baseline. New-account
  creation (`z_getnewaccount`), account recovery (`z_recoveraccounts`) and
  [spending-key](../glossary.md#spending-key) import (`z_importkey`) ask the batch decryptor to reload its
  keys; they check that the request was accepted and do not wait for the
  reload to complete. `z_importviewingkey` does not request a reload.
  Sources: [`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047),
  [`zallet-core/src/components/json_rpc/methods.rs` § `z_send_from_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1450),
  [`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L190),
  [`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80).

## Build configurations and features

Two mechanisms select what is compiled. The configuration flag `zallet_build`
selects the product. Cargo features select optional capabilities. A statement
in this guide about an item that depends on either names the condition.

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
| `spend-index` | `ChainView::outpoint_spend_status`, used to discover and recover transparent spends that block scanning missed, by [outpoint](../glossary.md#outpoint). Without it the trait has `get_address_unspent_outpoints` and `get_address_tx_ids`, and missed spends are found by address queries. In both configurations block scanning matches transaction inputs against the wallet's tracked outpoints. See [The transparent pool](../protocol/transparent.md). | Off | On | On | [`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188), [`zallet-core/src/components/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709) |
| `rpc-cli` | The command `zallet rpc`, a JSON-RPC client for a running wallet, with the generated parameter tables and the cookie reader it needs. In the wallet build, `zallet rpc help` answers locally without a running wallet. | Off | Off | On | [`zallet-core/Cargo.toml` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L191), [`zallet-core/src/cli.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L105) |
| `transparent-key-import` | Standalone transparent keys and addresses: the command `import-address`, the working form of `z_importaddress`, and the use of standalone keys when spending. The command and the method also need the wallet build; without the feature, `z_importaddress` exists in the wallet build and returns an error. | Off | Not declared; enabled through `zcashd-import` | On, through `zcashd-import` | [`zallet-core/Cargo.toml` § `transparent-key-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L206), [`zallet-core/src/cli.rs` § `ImportAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L98) |
| `zcashd-import` | The commands `migrate-zcash-conf` and `migrate-zcashd-wallet` (wallet build), the migration-specific keystore operations, and, in the wallet build only, `ChainView::block_height`. Other legacy-seed and standalone-key operations of the keystore compile in the wallet build without it, and every build reads the legacy derivation metadata of a migrated account, because `zcash_client_sqlite` always has the feature `zcashd-compat` ([`zallet-core/Cargo.toml` § `zcashd-compat`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L131)). It enables `transparent-key-import`. | Off | Off | On | [`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L212), [`zallet-core/src/cli.rs` § `MigrateZcashdWallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L67) |
| `tokio-console` | A console subscriber for task inspection. The feature makes Cargo compile the `console-subscriber` dependency; the subscriber is installed only when the flag `tokio_unstable` is also set. | Off | Off | Off | [`zallet-core/Cargo.toml` § `tokio-console`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L202), [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39) |

Further sources: [`zallet-core/src/components/sync.rs` § `GetSpendingTx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1427),
[`zallet-core/src/components/sync/steps.rs` § `SpendIdentifiers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L279),
[`zallet-core/src/commands/rpc_cli.rs` § `help`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L56),
[`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `transparent-key-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L106),
[`zallet-core/src/components/chain.rs` § `block_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L739).

The defaults of the backend are in
[`backends/zebra/Cargo.toml` § `default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62).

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

| Build | `zallet_build` | Features of `zallet-zebra` | Source |
|---|---|---|---|
| Release (both container build files, the Nix flake) | `wallet` | `rpc-cli`, `zcashd-import`, and the default `spend-index`. The launcher is built with no features. | [`Dockerfile.stagex` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile.stagex#L59), [`Dockerfile` § `rpc-cli`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Dockerfile#L83), [`flake.nix` § `features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/flake.nix#L199) |
| Required test job | `wallet` | `zcashd-import`, `rpc-cli`, `tokio-console`, in each workspace. In the backend workspace the default `spend-index` is added. | [`.github/workflows/ci.yml` § `tokio-console`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L59) |
| Platform test job, macOS and Windows entries | `wallet` | Root workspace only, with the same three features, using the pinned lockfile. The job has `continue-on-error`. | [`.github/workflows/ci.yml` § `macOS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L125) |
| Platform test job, Linux entry | `merchant_terminal` | Root workspace only, with the same three features. The job has `continue-on-error`. | [`.github/workflows/ci.yml` § `merchant_terminal`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L137) |
| Latest-stable build job | `wallet` | The current stable toolchain, with both lockfiles removed so dependencies resolve afresh. Builds (does not test) the root workspace with the same three features on Linux, macOS and Windows, and the backend workspace on Linux only. | [`.github/workflows/ci.yml` § `build-latest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L159) |
| Lint job, extra steps | `wallet` | `zallet-core` with no features, and with `transparent-key-import` alone. | [`.github/workflows/lints.yml` § `transparent-key-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L57) |

Two consequences follow from this table. They are derived from the workflow
files and the manifests.

- No workflow passes `spend-index` to the tests of the root workspace. The
  unit tests of `zallet-core` therefore run with the address-query path for
  missed transparent spends, while the shipped `zallet-zebra` uses the
  per-outpoint path. The backend workspace compiles `zallet-core` with
  `spend-index`, and runs the backend's own tests. The launcher does no
  scanning.
- `merchant_terminal` is not built for any release.

[Working on Zallet](../working-on-zallet.md) gives the commands for each
configuration and describes the test targets.

## Open questions

- Whether `merchant_terminal` remains a supported product is not recorded in
  the repository. It is exercised by one job that is allowed to fail.
- `zallet-core` declares a dependency on `tonic` with the comment
  "lightwalletd (temporary)". No use of it was found in `zallet-core/src` or
  `backends/zebra/src`.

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
- [C4](../references.md#c4), [UML](../references.md#uml) and
  [arc42](../references.md#arc42), section 5
