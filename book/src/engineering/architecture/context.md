# Context and deployment

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Goals

| Goal | Source |
|---|---|
| Zallet is a full-node Zcash wallet, built as a replacement for the zcashd wallet. | [Introduction to this book](../../README.md) |
| The wallet is a separate process from the node. zebrad provides the node. | [Migrating from `zcashd`](../../zcashd/README.md) |
| The supported settings of a zcashd configuration and the supported records of a zcashd wallet can be imported. The importers report only part of the material they do not translate; some migrated settings have no effect at runtime. | The `migrate-zcash-conf` and `migrate-zcashd-wallet` commands; see [Importing from zcashd](zcashd-migration.md). [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `db_dump`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L132); [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| Key material is encrypted at rest and stored in the same SQLite database as the wallet data, so that one consistent database snapshot holds both. [Backup](operations-and-diagnosis.md#backup) lists what else a restore needs. | [`zallet-core/src/components/keystore.rs`, module documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L11); [Backup and restore](../../guide/backup.md); [Threat model](../../security/threat-model.md) |
| The [chain source](../glossary.md#chain-backend) is replaceable. Each backend is a separate binary that supplies the chain traits; the rest of the wallet is shared. | [`zallet-core/src/lib.rs`, crate documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L11); [`zallet-core/src/components/chain.rs` § `ChainFactory`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L47) |
| Integrators reach the wallet through a JSON-RPC interface that keeps zcashd method names where a method is ported. | [JSON-RPC methods](../../rpc/README.md); [comparison of methods](../zcashd-gap/rpc.md) |

The rationale behind these goals, where it is recorded, is in the
[decision records](../adr/README.md).

## Non-goals

| Non-goal | Source |
|---|---|
| Zallet is not a Rust library. `zallet-core` exists to be linked into the backend binaries. | [`zallet-core/src/lib.rs`, crate documentation](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L3) |
| Zallet does not validate consensus rules and does not connect to the peer-to-peer network. It accepts the chain that its node reports, after one compatibility check at start. It computes no chain value pool balance; only the node enforces [ZIP 209](https://zips.z.cash/zip-0209). | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| The JSON-RPC interface has no transport encryption. The server is built with `http_only()`. | [`zallet-core/src/components/json_rpc/server.rs` § `http_only`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L103); [`zallet-core/src/config.rs` § `bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L802) |
| The wallet database as a whole is not encrypted. Only key material is. Transaction history, addresses and viewing keys are stored in the clear. | [Threat model](../../security/threat-model.md#plaintext-transaction-history-and-viewing-keys) |
| Defence against an attacker who can write to the data directory, and against physical or side-channel attacks, is out of scope. | [Threat model](../../security/threat-model.md#out-of-scope) |
| Zallet has no Sprout support and builds no Sprout transfer. | [Migrating from `zcashd`](../../zcashd/README.md#what-is-not-migrated); [ADR 0008](../adr/0008-no-sprout.md) |
| Zallet creates no coinbase transaction. It decodes them, including the v7 coinbase bundle. | [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `Coinbase::encode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L764) |
| Zallet has no code for memo bundles ([ZIP 231](https://zips.z.cash/zip-0231), Draft). | — |

## Constraints

| Constraint | Source |
|---|---|
| The Zebra backend opens zebrad's state database from the local file system, so zebrad and Zallet run on the same host. | [`zallet-core/src/config.rs` § `zebra_state_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L673) |
| The Zebra backend follows the tip over zebrad's indexer gRPC interface, which exists only in a zebrad built with its `indexer` feature; a default zebrad build is not sufficient. | [`zallet-core/src/config.rs` § `grpc_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L664) |
| The Zebra backend requires an existing state database of format version 30, written by a stable zebrad release, 8.0.0 or later; the 8.0.0 release candidates are excluded, although they write the same format. | [`backends/zebra/CHANGELOG.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md); [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163); [`zebra-state 22.0.0` `src/constants.rs` § `DATABASE_FORMAT_VERSION`](https://docs.rs/crate/zebra-state/22.0.0/source/src/constants.rs#L37) |
| Node and wallet agree on the network-upgrade schedule. `zallet start` checks this before it opens the wallet database, and a node that activates an upgrade unknown to the wallet stops the wallet. | [Consensus compatibility](chain-interface.md#consensus-compatibility) |
| Zallet takes its NU8 schedule from the pinned `zcash_protocol` ([Upgrade schedules](chain-interface.md#upgrade-schedules)) and from NU8 follows ZIPs that are Draft; [Protocol references](../protocol-references.md) links them. | [`zcash_protocol 0.12.1` `src/consensus.rs` § `activation_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L371) |
| At most one command that holds the datadir lock uses the data directory at a time. `backup` takes no lock. | [Command table](cli-and-config.md#command-table) |
| At most one JSON-RPC listen address. A non-loopback address is refused unless `rpc.allow_insecure_remote_bind` is set. | [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| The database records its network and the version of Zallet that last opened it; `Database::open` refuses another network or too old a version. | [Opening the database](data-model.md#opening-the-database) |
| Supported platforms are stated as tiers. Release artifacts are static Linux binaries. | [Platform support](../../guide/platform-support.md) |
| Beta status. A breaking change can require the wallet to be recreated. | [Introduction to this book](../../README.md) |

The toolchain, `unsafe` and lockfile policies are in
[Working on Zallet](../working-on-zallet.md#prerequisites-and-toolchain),
[Unsafe code](crosscutting.md#unsafe-code) and
[The lockstep rule](dependencies.md#the-lockstep-rule).

## External actors and interfaces

![C4 system context: an operator and a JSON-RPC client use Zallet; Zallet reads from zebrad, which connects to the Zcash network; Zallet reads zcashd files on import.](../diagrams/readme-context.svg)

*Figure A1-1. System context. Omits the files and processes inside the Zallet
boundary, which Figure A1-2 shows.*

| Actor or system | Direction | Interface | Selected by | Code |
|---|---|---|---|---|
| Operator | To Zallet | The `zallet` command line. [Commands and configuration](cli-and-config.md) lists every command. | Arguments; `--datadir`, `--config` | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181) |
| Operator | To Zallet | The configuration file. The [launcher](../glossary.md#launcher) reads only its `backend` key; the [backend binary](../glossary.md#backend-binary) then loads the whole file. A missing file at the default path is accepted, for commands that need no configuration. | `<datadir>/zallet.toml`, or `--config` | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181); [`zallet-core/src/commands.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L115) |
| Operator | To Zallet | The signals `SIGINT` and `SIGTERM` on Unix, and Ctrl-C elsewhere, which end the process. | | [`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289) |
| Operator | From Zallet | Command results on standard output (for example the TOML that `add-rpc-user` prints); log lines and error messages on standard error. | | [`zallet-core/src/components/tracing.rs` § `stderr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L27); [`zallet-core/src/commands/add_rpc_user.rs` § `println`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/add_rpc_user.rs#L36) |
| JSON-RPC client | To Zallet | JSON-RPC over plaintext HTTP, with HTTP Basic authentication using configured credentials or those of the cookie file. Only when `rpc.bind` is set. [The JSON-RPC interface](json-rpc.md) describes it. | `rpc.bind`, `rpc.auth` | [`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36) |
| zebrad | From Zallet | The state database on disk, opened as a read-only RocksDB secondary instance. It serves the finalized state. | `indexer.read_state_service.zebra_state_path` | [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163) |
| zebrad | From Zallet | The indexer gRPC interface, over plaintext HTTP/2. It supplies the non-finalized state. The client is in the `zebra-rpc` crate. | `indexer.read_state_service.grpc_address` | [`zebra-rpc 25.0.0` `src/sync.rs` § `init_read_state_with_syncer`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L650) |
| zebrad | From Zallet | JSON-RPC over HTTP, with HTTP Basic authentication using configured credentials or those of zebrad's cookie file. Four methods: `getblockchaininfo`, `getrawmempool`, `getrawtransaction`, `sendrawtransaction`. | `indexer.validator_address`, `indexer.validator_user`, `indexer.validator_password`, `indexer.validator_cookie_path` | [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L44) |
| zcashd files | From Zallet | `zcash.conf` and `wallet.dat`, read each time one of the two import commands runs. These exist in the [wallet build](../glossary.md#wallet-build) with the `zcashd-import` feature. | Command arguments | [Importing from zcashd](zcashd-migration.md) |
| `db_dump` | Started by Zallet | `migrate-zcashd-wallet` starts `db_dump` to read `wallet.dat`; [Stages](zcashd-migration.md#stages), "Locate and dump", gives how it is found. | `--zcashd-install-dir` | [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `db_dump`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L132) |
| age plugin | Started by Zallet | An identity file that names an age plugin identity makes the [keystore](../glossary.md#keystore) start the plugin's helper binary to decrypt. | `keystore.encryption_identity` | [`zallet-core/src/components/keystore.rs` § `with_callbacks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L271); [`age 0.12.1` `src/plugin.rs` § `connect`](https://docs.rs/crate/age/0.12.1/source/src/plugin.rs#L253) |
| Zcash network | None | Zallet has no connection to peers. zebrad relays the transactions that Zallet submits. | | |

Zallet does not contact zebrad's JSON-RPC interface while it builds the
backend. In `zallet start`, the first call is `getblockchaininfo`, made by the
[consensus compatibility check](../glossary.md#consensus-compatibility-check)
([`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154)).
[Data sources](chain-interface.md#data-sources) states which read uses which
of the three zebrad interfaces.

## Deployment

![UML deployment diagram: on the wallet host the launcher executes zallet-zebra, which uses the files of the data directory, a temporary directory, zebrad's state directory, zebrad's cookie file and two zebrad listeners; a JSON-RPC client connects to rpc.bind.](../diagrams/a1-deployment.svg)

*Figure A1-2. Deployment on one Unix host with the Zebra backend and the
default file layout. Bracketed conditions mark the listener, cookie and
credential file that exist only when configured. Omits the console listener,
transient files, backup files, and the files that other commands read or
write.*

### Processes

| Process | Role | Source |
|---|---|---|
| `zallet` | The launcher. On Unix it is replaced by the backend, which keeps the process identifier; elsewhere it waits for the backend as its child. | [Launcher dispatch](startup-and-supervision.md#launcher-dispatch) |
| `zallet-zebra` | The backend binary. It contains the commands compiled for its build, the [sync engine](../glossary.md#sync-engine), the JSON-RPC server and, in the wallet build, the keystore. | [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17) |
| `zebrad` | The full node, started separately. | [Wallet setup](../../guide/setup.md) |

### Files of the data directory

[Layout](cli-and-config.md#layout) lists each file with its creator and its
permissions. [Backup](operations-and-diagnosis.md#backup) states which files a
backup needs.

### Files outside the data directory

| File | Access | Selected by | Source |
|---|---|---|---|
| zebrad's state directory, `<zebra_state_path>/state/v30/<network>` | Read-only. zebrad is the only writer. A relative path is resolved against the data directory. | `indexer.read_state_service.zebra_state_path` | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| A temporary directory named `zebra-secondary_state-v<version>-<network>-…` | Used by the RocksDB secondary instance of `zebra-state`. It can remain after an abrupt termination or a failed cleanup. | The system temporary directory | [`zebra-state 22.0.0` `src/service/finalized_state/disk_db.rs` § `secondary_dir`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/disk_db.rs#L1072); [`tempfile 3.27.0` `src/dir/mod.rs` § `drop`](https://docs.rs/crate/tempfile/3.27.0/source/src/dir/mod.rs#L499) |
| zebrad's cookie file | Read on every JSON-RPC call to zebrad when configured. The path is used as given. | `indexer.validator_cookie_path` | [`backends/zebra/src/chain/rpc.rs` § `build_client`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L73) |

### Sockets

| Socket | Role of Zallet | Address | Protocol | Source |
|---|---|---|---|---|
| Zallet JSON-RPC | Listens | `rpc.bind`; one address; no listener if empty; loopback unless `rpc.allow_insecure_remote_bind` | JSON-RPC over HTTP, no transport encryption | [`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45) |
| zebrad JSON-RPC | Connects | `indexer.validator_address` | JSON-RPC over HTTP | [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L52) |
| zebrad indexer | Connects | `indexer.read_state_service.grpc_address`, equal to zebrad's `[rpc] indexer_listen_addr` | gRPC over HTTP/2, no transport encryption | [`zebra-rpc 25.0.0` `src/sync.rs` § `from_shared`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L256) |
| Tokio console | Listens, only in a build with the [`tokio-console` feature and `tokio_unstable`](building-blocks.md#build-configurations-and-features); no release build has them | `127.0.0.1:6669`, or the value of the environment variable `TOKIO_CONSOLE_BIND` | That of `console-subscriber` | [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39); [`console-subscriber 0.5.0` `src/builder.rs` § `TOKIO_CONSOLE_BIND`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/builder.rs#L327); [`console-subscriber 0.5.0` `src/lib.rs` § `DEFAULT_PORT`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/lib.rs#L910) |

`ZebraChain::new` returns an initialization error if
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
