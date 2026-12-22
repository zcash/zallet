# Context and deployment

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page states what Zallet is for, what it leaves to other systems, and the
constraints it works under. It lists every external actor and interface, and
every process, file and socket of a deployment. After reading it, an engineer
can name what Zallet talks to and which configuration key selects each
endpoint.

## Terminology

This page relies on these glossary entries:
[full node](../glossary.md#full-node),
[zebrad](../glossary.md#zebrad),
[Zebra](../glossary.md#zebra),
[zcashd](../glossary.md#zcashd),
[launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[data directory](../glossary.md#data-directory),
[datadir lock](../glossary.md#datadir-lock),
[wallet database](../glossary.md#wallet-database),
[keystore](../glossary.md#keystore),
[encryption identity file](../glossary.md#encryption-identity-file),
[age encryption](../glossary.md#age-encryption),
[age identity](../glossary.md#age-identity),
[sync engine](../glossary.md#sync-engine),
[JSON-RPC](../glossary.md#json-rpc),
[cookie authentication](../glossary.md#cookie-authentication),
[bind policy](../glossary.md#bind-policy),
[read-state service](../glossary.md#read-state-service),
[finalized state](../glossary.md#finalized-state),
[non-finalized state](../glossary.md#non-finalized-state),
[mempool](../glossary.md#mempool),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[wallet build](../glossary.md#wallet-build),
[lockstep](../glossary.md#lockstep),
[Zcash network](../glossary.md#zcash-network).

## Goals

| Goal | Source |
|---|---|
| Zallet is a full-node Zcash wallet, built as a replacement for the zcashd wallet. | [Introduction to this book](../../README.md) |
| The wallet is a separate process from the node. zebrad provides the node. | [Migrating from `zcashd`](../../zcashd/README.md) |
| The supported settings of a zcashd configuration and the supported records of a zcashd wallet can be imported. The importers report material they do not translate; some migrated settings have no effect at runtime. | The `migrate-zcash-conf` and `migrate-zcashd-wallet` commands; see [Importing from zcashd](zcashd-migration.md). [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `db_dump`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L132); [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| Key material is encrypted at rest and stored in the same SQLite database as the wallet data, so that one consistent database snapshot holds both. Restoring spending access also needs the age identity, which `zallet backup` does not copy, and its passphrase if it has one. For a migrated wallet, the original `wallet.dat` can hold material that migration skipped. | [`zallet-core/src/components/keystore.rs`, module documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L11); [`zallet-core/src/commands/backup.rs` § `encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L155); [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `print_backup_reminder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1117); [Backup and restore](../../guide/backup.md); [Threat model](../../security/threat-model.md) |
| The chain source is replaceable. Each backend is a separate binary that supplies the chain traits; the rest of the wallet is shared. | [`zallet-core/src/lib.rs`, crate documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L11); [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47) |
| Integrators reach the wallet through a JSON-RPC interface that keeps zcashd method names where a method is ported. | [JSON-RPC methods](../../rpc/README.md); [comparison of methods](../zcashd-gap/rpc.md) |

The rationale behind these goals, where it is recorded, is in the
[decision records](../adr/README.md).

## Non-goals

| Non-goal | Source |
|---|---|
| Zallet is not a Rust library. `zallet-core` exists to be linked into the backend binaries. | [`zallet-core/src/lib.rs`, crate documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L3) |
| Zallet does not validate consensus rules and does not connect to the peer-to-peer network. It accepts the chain that its node reports, after one compatibility check at start. | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| The JSON-RPC interface has no transport encryption. The server is built with `http_only()`. | [`zallet-core/src/components/json_rpc/server.rs` § `http_only`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L103); [`zallet-core/src/config.rs` § `bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L802) |
| The wallet database as a whole is not encrypted. Only key material is. Transaction history, addresses and viewing keys are stored in the clear. | [Threat model](../../security/threat-model.md#plaintext-transaction-history-and-viewing-keys) |
| Defence against an attacker who can write to the data directory, and against physical or side-channel attacks, is out of scope. | [Threat model](../../security/threat-model.md#out-of-scope) |
| The [Sprout pool](../glossary.md#sprout-pool) is not supported. | [Migrating from `zcashd`](../../zcashd/README.md#what-is-not-migrated) |

## Constraints

| Constraint | Consequence | Source |
|---|---|---|
| Rust 1.95, edition 2024. The toolchain file pins 1.95.0. | Local builds and the required CI jobs use that toolchain; one CI job also builds with the current stable release. | [`Cargo.toml` § `rust-version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L12) |
| `unsafe` code is forbidden in `zallet-core` on every platform except Windows. On Windows it is denied by default, with scoped exceptions in the file-system module and in the Windows test of the cookie file's access control list. | New code cannot use `unsafe`. | [`zallet-core/src/lib.rs` § `unsafe_code`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L48); [`zallet-core/src/components/json_rpc/server/cookie.rs` § `unsafe_code`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L192) |
| Two Cargo workspaces with two lockfiles. `utils/check-lockstep.sh` requires the shared wallet crates to resolve to the same versions and sources in both, with listed backend-only exceptions. | A change to the shared wallet stack must keep both lockfiles in agreement; a dependency private to one workspace changes only its lockfile. See [Building blocks](building-blocks.md#workspaces-and-packages). | [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35) |
| The Zebra backend opens zebrad's state database from the local file system. | zebrad and Zallet run on the same host. | [`zallet-core/src/config.rs` § `zebra_state_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L673) |
| The Zebra backend follows the tip over zebrad's indexer gRPC interface, which exists only in a zebrad built with its `indexer` feature. | A default zebrad build is not sufficient. | [`zallet-core/src/config.rs` § `grpc_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L664) |
| The backend refuses to start when no state database of the format that its `zebra-state` version reads exists at the configured path. `zebra-state` 22.0.0 reads format version 30. The format is necessary but does not identify a compatible node: the backend's changelog for this release requires a stable zebrad 8.0.0 or later and excludes the 8.0.0 release candidates, which also write format 30. | zebrad and Zallet are upgraded together. [`backends/zebra/CHANGELOG.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md) states the supported versions. | [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163); [`zebra-state 22.0.0` `src/constants.rs` § `DATABASE_FORMAT_VERSION`](https://docs.rs/crate/zebra-state/22.0.0/source/src/constants.rs#L37) |
| Node and wallet agree on the [network-upgrade](../glossary.md#network-upgrade) schedule. `zallet start` compares the [branch identifiers](../glossary.md#consensus-branch-id) and [activation heights](../glossary.md#activation-height) that the node reports with the wallet's parameters, before it opens the wallet database. It refuses to start on a mismatch that is already active; a mismatch still in the future sets the height at which scanning stops. Other commands that build the backend do not run this check. | A node that activates an upgrade unknown to the wallet stops the wallet; see [Network upgrades](../protocol/network-upgrades.md). | [`zallet-core/src/commands/start.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L174); [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| At most one command that holds `.lock` uses the data directory at a time. `start` and the other locking commands take a nonblocking exclusive lock and need the directory to exist. `backup` takes no lock and can run alongside `start`; `example-config` and `generate-encryption-identity` also take none, and the latter can create a fresh directory. | A locking command fails at once while `zallet start` runs. | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58); [`zallet-core/src/commands/backup.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L101); [`zallet-core/src/commands/generate_encryption_identity.rs` § `create_private_dir_all`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L56) |
| At most one JSON-RPC listen address. A non-loopback address is refused unless `rpc.allow_insecure_remote_bind` is set. | Remote access needs a tunnel or an explicit override. | [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| The database records the network and the version of Zallet that last opened it. `Database::open` refuses a database of another network or of a version older than `MIN_COMPATIBLE_ZALLET_VERSION` (`0.1.0-alpha.4`). | See [Data model](data-model.md). | [`zallet-core/src/components/database.rs` § `MIN_COMPATIBLE_ZALLET_VERSION`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L39) |
| Supported platforms are stated as tiers. Release artifacts are static Linux binaries. | See [Platform support](../../guide/platform-support.md). | That page. |
| Beta status. A breaking change can require the wallet to be recreated. | Interfaces described in this guide can change. | [Introduction to this book](../../README.md) |

## External actors and interfaces

![C4 system context: an operator and a JSON-RPC client use Zallet; Zallet reads from zebrad, which connects to the Zcash network; Zallet reads zcashd files on import.](../diagrams/readme-context.svg)

*Figure A1-1. System context. Shows the actors and systems around Zallet and
the interface on each edge. Omits the files and processes inside the Zallet
boundary, which Figure A1-2 shows. The same figure appears in the
[introduction](../README.md#a-full-node-wallet).*

| Actor or system | Direction | Interface | Selected by | Code |
|---|---|---|---|---|
| Operator | To Zallet | The `zallet` command line. [Commands and configuration](cli-and-config.md) lists every command. | Arguments; `--datadir`, `--config` | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181) |
| Operator | To Zallet | The configuration file. The launcher reads only its `backend` key; the backend binary then loads the whole file. A missing file at the default path is accepted, for commands that need no configuration. | `<datadir>/zallet.toml`, or `--config` | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181); [`zallet-core/src/commands.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L115) |
| Operator | To Zallet | The signals `SIGINT` and `SIGTERM` on Unix, and Ctrl-C elsewhere, which end the process. | | [`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289) |
| Operator | From Zallet | Command results on standard output (for example the TOML that `add-rpc-user` prints); log lines and error messages on standard error. | | [`zallet-core/src/components/tracing.rs` § `stderr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L27); [`zallet-core/src/commands/add_rpc_user.rs` § `println`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/add_rpc_user.rs#L36) |
| JSON-RPC client | To Zallet | JSON-RPC over plaintext HTTP, with HTTP Basic authentication using configured credentials or those of the cookie file. Only when `rpc.bind` is set. [The JSON-RPC interface](json-rpc.md) describes it. | `rpc.bind`, `rpc.auth` | [`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36) |
| zebrad | From Zallet | The state database on disk, opened as a read-only RocksDB secondary instance. It serves the finalized state. | `indexer.read_state_service.zebra_state_path` | [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163) |
| zebrad | From Zallet | The indexer gRPC interface, over plaintext HTTP/2. It supplies the non-finalized state. The client is in the `zebra-rpc` crate. | `indexer.read_state_service.grpc_address` | [`zebra-rpc 25.0.0` `src/sync.rs` § `init_read_state_with_syncer`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L650) |
| zebrad | From Zallet | JSON-RPC over HTTP, with HTTP Basic authentication using configured credentials or those of zebrad's cookie file. Four methods: `getblockchaininfo`, `getrawmempool`, `getrawtransaction`, `sendrawtransaction`. | `indexer.validator_address`, `indexer.validator_user`, `indexer.validator_password`, `indexer.validator_cookie_path` | [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L44) |
| zcashd files | From Zallet | `zcash.conf` and `wallet.dat`, read each time one of the two import commands runs. These exist in the wallet build with the `zcashd-import` feature. | Command arguments | [Importing from zcashd](zcashd-migration.md) |
| `db_dump` | Started by Zallet | `migrate-zcashd-wallet` runs the [Berkeley DB](../glossary.md#berkeley-db) `db_dump` utility as a child process to read `wallet.dat`: the copy vendored by `zewif-zcashd`, one found on `PATH`, or the one under `--zcashd-install-dir`. | `--zcashd-install-dir` | [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `db_dump`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L132); [`zewif-zcashd 0.1.0-rc.9` `src/bdb_dump.rs` § `from_file_with_path`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/bdb_dump.rs#L68) |
| age plugin | Started by Zallet | An identity file that names an [age](../glossary.md#age-encryption) plugin identity makes the keystore start the plugin's helper binary to decrypt. | `keystore.encryption_identity` | [`zallet-core/src/components/keystore.rs` § `with_callbacks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L271); [`age 0.12.1` `src/plugin.rs` § `connect`](https://docs.rs/crate/age/0.12.1/source/src/plugin.rs#L253) |
| Zcash network | None | Zallet has no connection to peers. zebrad relays the transactions that Zallet submits. | | |

Zallet does not contact zebrad's JSON-RPC interface while it builds the
backend. In `zallet start`, the first call is `getblockchaininfo`, made by
the consensus compatibility check. Other commands that build the backend,
such as `import-address` without `--no-rescan`, skip that check.
Source: [`zallet-core/src/commands/import_address.rs` § `build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L88).
[The chain interface](chain-interface.md) describes which read uses which of
the three zebrad interfaces.
[`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154).

## Deployment

![UML deployment diagram: on the wallet host the launcher executes zallet-zebra, which uses the files of the data directory, a temporary directory, zebrad's state directory, zebrad's cookie file and two zebrad listeners; a JSON-RPC client connects to rpc.bind.](../diagrams/a1-deployment.svg)

*Figure A1-2. Deployment on one Unix host with the Zebra backend and the
default file layout. Shows the processes, the files of the data directory, the
other files that the backend reads, and the configuration key behind each
connection; bracketed conditions mark the listener, cookie and credential file
that exist only when configured. The `database.wallet`, `keystore.encryption_identity`
and `--config` settings can move the files, and on other platforms the launcher
runs the backend as a child instead of `exec`. Omits the console listener, transient
files (listed below), backup files, and the files that other commands read or
write.*

### Processes

| Process | Role | Source |
|---|---|---|
| `zallet` | The launcher. It reads the `backend` key of the configuration file (default `zebra`) and executes `zallet-<backend>`, taken from its own directory if present there and otherwise from `PATH`. On Unix it `exec`s the backend, which keeps the process identifier. Elsewhere it starts the backend as a child, waits for it, and exits with the child's code clamped to 0–255, or with failure when the child reports no code. | [`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198), [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220) |
| `zallet-zebra` | The backend binary. On Unix it is the only Zallet process once the launcher has `exec`ed it; elsewhere the launcher waits beside it. It contains the commands compiled for its build, the sync engine, the JSON-RPC server and, in the wallet build, the keystore. It refuses a configuration file whose `backend` key names another backend. | [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17), [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151) |
| `zebrad` | The full node. It is not part of Zallet and is started separately. | [Wallet setup](../../guide/setup.md) |

[Startup and supervision](startup-and-supervision.md) describes the launcher
dispatch and the tasks inside `zallet-zebra`.

### Files of the data directory

The data directory is the `--datadir` argument, or `$HOME/.zallet`. `start`
and the other locking commands require it to exist; `generate-encryption-identity`
can create it. On Unix, `lock_datadir` sets its mode to `0700`, and
`generate-encryption-identity` creates it with that mode.

| File | Content | Written by | Mode on Unix | Source |
|---|---|---|---|---|
| `zallet.toml` | Configuration. | The operator, `example-config`, `migrate-zcash-conf`. | Process default | [`zallet-core/src/commands.rs` § `CONFIG_FILE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L55) |
| `.lock` | Empty. The target of the exclusive advisory lock. It is created by each locking command and never deleted. | `lock_datadir` | Process default | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |
| `wallet.db` | The SQLite wallet database: chain data that concerns the wallet, accounts, transactions, and the age-encrypted key material. The path can be changed with `database.wallet`. | `Database::open`, the sync engine, the keystore, and the commands and JSON-RPC handlers that use the database | `0600`, set before each open | [`zallet-core/src/components/database.rs` § `Database::open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66), [`zallet-core/src/config.rs` § `wallet_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L417) |
| `encryption-identity.txt` | The age identity that decrypts the key material. `KeyStore::new` reads it and fails if it is absent. The path can be changed with `keystore.encryption_identity`. Wallet build only. | `generate-encryption-identity`, or the operator | `0600` when Zallet creates it | [`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216), [`zallet-core/src/config.rs` § `encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L711) |
| `.cookie` | The credential `__cookie__:<random>` for the JSON-RPC interface. When `rpc.bind` is set, startup writes it before binding, replacing any file left by an earlier process. When the server task ends normally, `CookieGuard` attempts to delete it and logs a failure. A crash or a failed deletion leaves a stale file, and a later start with `rpc.bind` empty does not touch it. | `generate_cookie` | `0600` | [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44); [`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L22) |

Transient files in the same directory: `.cookie.tmp` while the cookie is
written, and a temporary sibling of the identity file while
`generate-encryption-identity` writes it. SQLite creates its journal file next
to `wallet.db` during a write; the comment in `Database::open` states that the
journal takes the permissions of the database file.

The mode constants are `OWNER_ONLY_FILE_MODE` and `OWNER_ONLY_DIR_MODE`:
[`zallet-core/src/fs.rs` § `OWNER_ONLY_FILE_MODE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L21).
[Commands and configuration](cli-and-config.md) lists what each command
creates. [Operations and diagnosis](operations-and-diagnosis.md) states which
files a backup needs. The operator pages
[Wallet encryption](../../concepts/encryption.md) and
[Backup and restore](../../guide/backup.md) give the procedures.

### Files outside the data directory

| File | Access | Selected by | Source |
|---|---|---|---|
| zebrad's state directory, `<zebra_state_path>/state/v30/<network>` | Read-only. zebrad is the only writer. A relative path is resolved against the data directory. | `indexer.read_state_service.zebra_state_path` | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| A temporary directory named `zebra-secondary_state-v<version>-<network>-…` | Created by `zebra-state` for the files of the RocksDB secondary instance and held in an `Arc<TempDir>`. When the last owner drops it, `tempfile` attempts removal and ignores a deletion error. A process killed without unwinding skips that destructor and leaves the directory. | The system temporary directory | [`zebra-state 22.0.0` `src/service/finalized_state/disk_db.rs` § `secondary_dir`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/disk_db.rs#L1072); [`tempfile 3.27.0` `src/dir/mod.rs` § `drop`](https://docs.rs/crate/tempfile/3.27.0/source/src/dir/mod.rs#L499) |
| zebrad's cookie file | Read on every JSON-RPC call to zebrad when configured. The path is used as given. | `indexer.validator_cookie_path` | [`backends/zebra/src/chain/rpc.rs` § `build_client`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L73) |

### Sockets

| Socket | Role of Zallet | Address | Protocol | Source |
|---|---|---|---|---|
| Zallet JSON-RPC | Listens | `rpc.bind`; one address; loopback unless `rpc.allow_insecure_remote_bind` | JSON-RPC over HTTP, no transport encryption | [`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45) |
| zebrad JSON-RPC | Connects | `indexer.validator_address` | JSON-RPC over HTTP | [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L52) |
| zebrad indexer | Connects | `indexer.read_state_service.grpc_address`, equal to zebrad's `[rpc] indexer_listen_addr` | gRPC over HTTP/2, no transport encryption | [`zebra-rpc 25.0.0` `src/sync.rs` § `from_shared`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L256) |

With `rpc.bind` empty, the wallet JSON-RPC server does not start. A build
with the `tokio-console` feature and the `tokio_unstable` configuration flag
also starts a console subscriber, which listens on `127.0.0.1:6669` unless the
environment variable `TOKIO_CONSOLE_BIND` names another address; no release
build sets them. See
[Building blocks](building-blocks.md#build-configurations-and-features).
Sources: [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39);
[`console-subscriber 0.5.0` `src/builder.rs` § `TOKIO_CONSOLE_BIND`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/builder.rs#L327);
[`console-subscriber 0.5.0` `src/lib.rs` § `DEFAULT_PORT`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/lib.rs#L910).

The `[indexer]` section and its `validator_address` key are both required by
the Zebra backend. `ZebraChain::new` returns an initialization error when
`[indexer.read_state_service]` or `indexer.validator_address` is missing.

## Open questions

- The operator page [Wallet setup](../../guide/setup.md) states that the
  backend uses JSON-RPC only for the mempool and for transaction submission.
  At the baseline the backend also calls `getblockchaininfo` at each start.

## References

- [Zebra](../references.md#zebra)
- [zcashd](../references.md#zcashd)
- [`zebra-state`](../references.md#zebra-state) and
  [`zebra-rpc`](../references.md#zebra-rpc)
- [age](../references.md#age)
- [JSON-RPC](../references.md#json-rpc)
- [C4](../references.md#c4), [UML](../references.md#uml) and
  [arc42](../references.md#arc42), sections 1 to 3 and 7
