# Startup and supervision

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page follows one invocation of Zallet from the `zallet` command to a
running wallet: [launcher](../glossary.md#launcher) dispatch, application boot, the exact order of
`zallet start` with its failure branches, the supervised tasks, signals and
shutdown. After reading it an engineer can say, for a failure returned during
startup or operation, which tasks were running, what was written, and with
which exit code the process ends. Argument-parser exits and panics are
described as separate paths. Everything on this page is derived from the
source at the baseline; no process was started, signalled or timed.

## Terminology

The page relies on these glossary entries:
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[data directory](../glossary.md#data-directory),
[datadir lock](../glossary.md#datadir-lock),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[shutdown height](../glossary.md#shutdown-height),
[wallet database](../glossary.md#wallet-database),
[keystore](../glossary.md#keystore),
[JSON-RPC](../glossary.md#json-rpc),
[cookie authentication](../glossary.md#cookie-authentication),
[sync engine](../glossary.md#sync-engine),
[sync status](../glossary.md#sync-status),
[sync gate](../glossary.md#sync-gate),
[batch decryptor](../glossary.md#batch-decryptor),
[steady-state sync](../glossary.md#steady-state-sync),
[history recovery](../glossary.md#history-recovery),
[transaction data request](../glossary.md#transaction-data-request),
[wallet build](../glossary.md#wallet-build),
[Zebra](../glossary.md#zebra),
[Zcash network](../glossary.md#zcash-network),
[reorganization](../glossary.md#reorganization),
[mempool](../glossary.md#mempool),
[sync boundary](../glossary.md#sync-boundary),
[chain tip](../glossary.md#chain-tip),
[non-finalized state](../glossary.md#non-finalized-state).

## Process structure

Zallet ships two executables for one installation. The launcher `zallet`
contains no wallet code. It selects a backend binary and hands the whole
invocation to it. At this tag `zallet-zebra` is the only backend binary
shipped and the default choice; the launcher can dispatch to any valid backend
name a configuration file sets. The backend binary links
`zallet-core`, registers its chain backend and runs the
[Abscissa](../references.md#abscissa_core) application that parses the command
line and runs one command
([`zallet-core/src/lib.rs` § `application::boot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L15)).
The reason for the split, one Cargo workspace per backend, is described on
[Building blocks](building-blocks.md). The operator view of the commands is in
[`zallet start`](../../cli/start.md).

| Stage | Executable | Entry point | Ends with |
|---|---|---|---|
| Dispatch | `zallet` | [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278) | `exec` of the backend binary (Unix) or its exit code (other systems) |
| Boot | `zallet-zebra` | [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17) | a parsed command and a loaded configuration, or an exit |
| Command | `zallet-zebra` | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268) | `process::exit` with 0 or 1, or a panic |

## Launcher dispatch

The launcher reads only what it needs to choose a backend binary. It scans the
arguments for the two options that locate the configuration file, reads the
top-level `backend` key of that file, and executes `zallet-<backend>` with the
unchanged arguments.

![Activity diagram of the launcher: scan the arguments, resolve and read the configuration file, choose the backend name, locate the backend binary and execute it, with the error exits.](../diagrams/a3-launcher.svg)

*Figure A3-1. Launcher dispatch. Shows the decisions of `select_backend`,
`locate_backend_binary` and `dispatch`. Omits the formatting of the error
messages.*

| Step | Behaviour | Source |
|---|---|---|
| Argument scan | Recognises `--datadir`/`-d` and `--config`/`-c` in the forms `--flag value`, `--flag=value`, `-f value`, `-f=value` and `-fvalue`. Scanning stops at a `--` token reached as its own token; a locator flag waiting for a value consumes the following token, even `--`. A later occurrence replaces an earlier one. A token matched as a flag must be UTF-8; a separate value token is taken as an `OsString` and may contain non-UTF-8 bytes. A cluster such as `-vd path` is not recognised. | [`zallet/src/main.rs` § `scan_locator_args`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L83) |
| Configuration path | The data directory is `--datadir` or `.zallet` beneath the home directory that `home::home_dir()` resolves for the operating system. The file is `--config` or `zallet.toml` (`CONFIG_FILE`); a relative path is joined to the data directory. With no home directory and no `--datadir`, no path resolves. | [`zallet/src/main.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L144) |
| Backend name | No path, or a file that cannot be read for any reason: `DEFAULT_BACKEND` (`"zebra"`). A file that does not parse as a TOML table: error. An absent `backend` key: `DEFAULT_BACKEND`. A string: validated. Any other TOML type: error. | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181); [`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| Name validation | Nonempty, characters `a-z`, `0-9` and `-` only, so a name cannot contain a path separator. The rule duplicates `BackendName` in `zallet-core`. | [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46) |
| Binary location | `zallet-<backend>` plus the platform executable suffix. If `current_exe()` and its parent directory resolve and that directory holds a file of this name, the sibling path is used; otherwise the bare name, which the operating system resolves through `PATH`. A failed execution of the chosen path goes directly to the error report; there is no second attempt. | [`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198) |
| Hand-over (Unix) | `exec` replaces the launcher process. Signals, standard streams and the exit code then belong to the backend binary. `exec` returns only on failure. | [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220) |
| Hand-over (other systems) | Runs the backend binary as a child, waits, and forwards its exit code clamped to 0..=255, or 1 if the child has no exit code. | [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L232) |
| Errors | A parse error, an invalid name, a non-string `backend` value, a failed `exec`, or a failure to start or wait for the child prints `error: <message>` to standard error and exits with 1. The execution diagnostic appends the backend names found beside the launcher when that listing succeeds; the listing filters directory entries by the `zallet-` prefix only, without testing file type or executability. | [`zallet/src/main.rs` § `report_spawn_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L244); [`zallet/src/main.rs` § `discover_sibling_backends`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L262) |

The launcher's choice is not authoritative. The backend binary checks the
`backend` key again after loading the configuration (see [Boot](#boot)), so a
scanning gap in the launcher does not normally run a wallet against the wrong
backend
([`zallet/src/main.rs` § `CONFIG_FILE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L29)).

## Boot

`zallet-zebra` calls `application::boot` with its factory `ZebraBackend` and
the languages requested by the desktop environment. Boot and the Abscissa
lifecycle run in this order for every command that parses.

| Order | Call | Effect | Failure | Source |
|---|---|---|---|---|
| 1 | `i18n::load_languages` | Selects the localization, so that command-line help is localized. | no returned error; panics through `expect` if the embedded localizations are invalid | [`zallet-core/src/i18n.rs` § `load_languages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L28) |
| 2 | `CHAIN_RUNTIME.set` | Stores the backend as a `&'static dyn ChainRuntime` in a process-wide `OnceLock`. A second registration is ignored. `chain_runtime()` panics if nothing was registered. | none | [`zallet-core/src/application.rs` § `CHAIN_RUNTIME`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L36) |
| 3 | `Cmd::parse_args` | Parses the command line. | the argument parser prints its message and exits: code 2 for a usage error, code 0 for `--help` and `--version`; nothing later runs | [`abscissa_core 0.9.0` `src/command.rs` § `parse_args`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/command.rs#L25) |
| 4 | `ZalletApp::register_components` | Registers the terminal component, Zallet's own tracing component (logs to standard error), and a multi-threaded Tokio runtime with worker threads named `tokio-worker-<n>` and a shutdown timeout `TOKIO_SHUTDOWN_TIMEOUT` = 20 s. | panic if tracing or the runtime cannot be built; a registry error goes to `fatal_error` | [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128) |
| 5 | `EntryPoint::config_path`, `ZalletApp::load_config` | Returns the path if `--config` was given (even if the file is missing) or if the default file exists; otherwise the default configuration is used. A missing explicit file is a configuration error naming the file (`err-config-file-not-found`); a TOML or deserialization error, including an unknown key in a section that denies unknown fields, is a configuration error naming the file (`err-config-file-invalid`); a failed read is an I/O error that does not add the path. The `[features.deprecated]` and `[features.experimental]` maps accept additional keys. | `fatal_error`, exit 1 | [`zallet-core/src/commands.rs` § `config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L223); [`zallet-core/src/application.rs` § `load_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L88); [`zallet-core/src/config.rs` § `DeprecatedFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L592) |
| 6 | `EntryPoint::process_config` | Resolves the data directory and records it. Sets `loaded_from_file` by calling `config_path()` a second time; for the default path this repeats the existence test, so the flag can differ from the origin of the configuration already loaded if the file appears or disappears in between. | no home directory and no `--datadir`: exit 1 (with an explicit absolute `--config`, `config_path()` also returns `None` in that case, so the default configuration reaches this step) | [`zallet-core/src/commands.rs` § `process_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L235) |
| 7 | `ZalletApp::after_config` | If `loaded_from_file` is set and the configuration sets `backend`, the value must equal `chain_runtime().backend_name()`. An absent key or no file places no constraint. Then runs the components' `after_config` hooks and stores the configuration. | `err-config-backend-mismatch` or a component error, exit 1 | [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151) |
| 8 | `app_cell.set_once`, `command.run()` | Installs the initialized application, then runs the command, for `start` the sequence below. | see below | [`abscissa_core 0.9.0` `src/application.rs` § `Application::run`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L47) |
| 9 | `app_cell.shutdown(Shutdown::Graceful)` | Shuts down the components and calls `process::exit(0)`. Reached only if the command returned normally. | a component shutdown error goes to `fatal_error` | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L161) |

A returned error in steps 4 to 7 reaches `fatal_error`, which prints
`error: <name> fatal error: <error>` to standard error (the `status_err!`
macro adds the `error:` prefix) and exits with 1
([`abscissa_core 0.9.0` `src/application/exit.rs` § `fatal_error`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application/exit.rs#L7);
[`abscissa_core 0.9.0` `src/terminal/status.rs` § `status_err`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/terminal/status.rs#L111)).
Steps 1 to 7 do not open the wallet database, the encryption identity or
`.lock`. A build with the `tokio-console` feature and `tokio_unstable` also
starts the Tokio console subscriber, which can create a recording file named
by its environment configuration
([`zallet-core/src/components/tracing.rs` § `console_subscriber::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L40)).
Boot does not check the backend's required settings: a configuration without
`[indexer.read_state_service]` or `indexer.validator_address`, including the
implicit default configuration, completes boot and fails later in
`factory.build`
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73)).
How the configuration is resolved and validated is described on
[Commands and configuration](cli-and-config.md).

## The `zallet start` sequence

### Dispatch into the backend

`StartCmd::run` calls `run_on_runtime`, which runs one future on the Tokio
runtime through `abscissa_tokio::run`. The future is a biased `select!` of the
signal listener `shutdown()` and the command body. The command body calls
`chain_runtime().run_start()`. The blanket implementation of `ChainRuntime`
for every `ChainFactory` turns that into `StartCmd::run_with(&ZebraBackend)`,
so that the rest of the command is compiled against the concrete chain type
([`zallet-core/src/commands/start.rs` § `AsyncRunnable for StartCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L239);
[`zallet-core/src/components/chain.rs` § `run_start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L115)).
The traits are described on [The chain interface](chain-interface.md).

`StartCmd::run_with` takes the datadir lock and holds it in the local `_lock`
until its future completes or is dropped, then calls `run_with_config`
([`zallet-core/src/commands/start.rs` § `StartCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129)).
`lock_datadir` first sets the data directory to mode `0o700` on Unix, which
fails if the directory does not exist (it is not created), then creates or
truncates `<datadir>/.lock`, then attempts an exclusive non-blocking `fmutex`
lock on it. A lock held by another process gives
`err-init-zallet-already-running`; by then the directory mode and the lockfile
have already been touched
([`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58);
[`zallet-core/src/fs.rs` § `restrict_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L141)).

### Order of `run_with_config`

![Sequence diagram of zallet start: datadir lock, backend construction, consensus compatibility check, database, keystore, decryptor, status channel, RPC server, wallet sync, supervision, with the mutually exclusive error return after each step, the tasks it aborts, and the signal path.](../diagrams/a3-startup.svg)

*Figure A3-2. Startup of `zallet start`. Shows each step of
`StartCmd::run_with_config` and, for each failure, which tasks the drop of
`StartupTaskOwner` aborts, and the signal path that drops the command future.
Omits the internals of the backend construction
(see [The chain interface](chain-interface.md)) and of `WalletSync::spawn`
(see [The sync engine](sync-engine.md)).*

The steps run strictly in this order
([`zallet-core/src/commands/start.rs` § `run_with_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L136)).
Each returned failure in steps 2 to 10 leaves through `?`. From step 3 on, the
return drops `task_owner`, whose `Drop` aborts every task included so far.
Step 11 forwards the supervisor's result, or panics (see
[Supervision](#supervision)).

| Step | Call | Produces | Error on failure | Tasks aborted | Wallet database |
|---|---|---|---|---|---|
| 1 | warnings | `warn-config-unused` for `builder.spend_zeroconf_change`, `builder.tx_expiry_delta`, `external.export_dir`, `external.notify`; `warn-config-deprecated-ignored` for `indexer.db_path` | none | none | not opened |
| 2 | `factory.build(config)` | `(chain, chain_indexer_task_handle)` | backend's error; Zebra: `ErrorKind::Init`, including a missing `[indexer.read_state_service]` or `indexer.validator_address` | none | not opened |
| 3 | `StartupTaskOwner::new` | abort owner holding the chain task | none | none | not opened |
| 4 | `check_consensus_compatibility(&chain)` | `shutdown_height: Option<BlockHeight>` | `ErrorKind::Init` (`err-init-incompatible-consensus`), `ErrorKind::Chain` (snapshot or tip), or the backend's error from `reported_upgrades` | chain task | not opened |
| 5 | `Database::open(config)` | `db` | see [Data model](data-model.md) | chain task | may be created, have its permissions tightened, or be migrated |
| 6 | `KeyStore::new(config, db.clone())` (wallet build only) | `keystore` | `ErrorKind::Init` | chain task | opened |
| 7 | `WalletSync::build_decryptor()` | decryptor handle and engine | none | none | opened |
| 8 | `status::channel(config.sync.lock_threshold())` | sync status writer and reader | none | none | opened |
| 9 | `JsonRpc::spawn(...)`, then `task_owner.include` | RPC task | `ErrorKind::Init`: more than one `rpc.bind`, a refused non-loopback bind, the reserved cookie user name in `rpc.auth`, invalid authorization settings, a bind or server error | chain task | opened |
| 10 | `WalletSync::spawn(...)`, then four `task_owner.include` | four sync tasks | the error of the initial scan or of task setup | chain task and RPC task; `WalletSync::spawn` aborts its own partial tasks | opened; earlier committed writes of the initial scan remain |
| 11 | `supervise_zallet_tasks(task_owner, ...)` | the result of the first observed ready task | see [Supervision](#supervision) | the other five | open until the tasks end |

Sources for the table:
[`zallet-core/src/commands/start.rs` § `factory.build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L168),
[`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517),
[`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66),
[`zallet-core/src/components/keystore.rs` § `new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216),
[`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74),
[`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36),
[`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160).

The consensus compatibility check reads the node's reported upgrades. When
they match Zallet's schedule it returns `None` without reading the tip. On a
mismatch it reads the tip: a mismatch at or below the tip refuses startup, and
otherwise it logs `warn-init-pending-incompatible-consensus` and returns the
earliest future height as the shutdown height
([`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517)).

The order has three consequences, each pinned by a test:

| Property | Test |
|---|---|
| A backend that cannot be constructed leaves no wallet database behind and does not migrate an existing one. | [`zallet-core/src/commands/start.rs` § `backend_admission_failure_does_not_create_wallet_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L347); [`zallet-core/src/commands/start.rs` § `backend_admission_failure_does_not_migrate_existing_wallet_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L380) |
| A rejected node aborts the backend task before the wallet is touched. | [`zallet-core/src/commands/start.rs` § `consensus_rejection_cancels_admitted_backend_task_before_wallet_initialization`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L442) |
| A late initialization error cancels the chain and RPC tasks. The test registers two pending tasks in a `StartupTaskOwner` and returns a simulated error; it does not call `WalletSync::spawn`. A separate test calls the real `WalletSync::spawn` with a failing initializer and observes its partial tasks cleaned up. Production code connects the two at the `?` after `WalletSync::spawn`. | [`zallet-core/src/commands/start.rs` § `wallet_sync_initialization_error_cancels_chain_and_rpc_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L465) |

#### RPC before sync

With RPC enabled, step 9 binds the listener, then spawns the task that starts
the server loop, before step 10 begins. `WalletSync::spawn` performs the
initial scan before it returns; the decryptor is built separately so that, in
a wallet build, the RPC handler already owns a decryptor handle during that
scan
([`zallet-core/src/components/sync.rs` § `build_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L144)).
The scheduler can first poll the server task after sync initialization has
begun, so the first accepted request has no ordering guarantee relative to the
scan. The RPC handler reads the sync status channel: selected wallet methods,
among them `z_getbalances`, `z_getbalanceforaccount`, `z_gettotalbalance`,
`z_listunspent`, `z_getnotescount`, `z_sendmany`, `z_shieldcoinbase`,
`pczt_create` and `pczt_extract`, apply the sync gate and refuse unless the
status is `Synced`. `z_sendfromaccount` applies no such check in this release.
`Synced` requires that steady-state sync has reached the tip once and that the
[fully scanned height](../glossary.md#fully-scanned-height) trails the tip by at most `sync.lock_threshold` blocks
(default 100)
([`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047);
[`zallet-core/src/components/json_rpc/methods.rs` § `z_send_from_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1450);
[`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59);
[`zallet-core/src/config.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921)).
The gated methods are listed on [JSON-RPC](json-rpc.md).

For an enabled endpoint, `server::spawn` also has effects outside
`StartupTaskOwner`. It first starts a detached proving-cache warmer, which no
abort handle owns and which keeps running if a later setup step fails. After
rejecting the reserved cookie user name it replaces `<datadir>/.cookie`, then
binds. The cookie guard removes the file when a later setup step fails or
when the server task ends or is dropped
([`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36);
[`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L22);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `spawn_proving_cache_warmer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L248)).
With no `rpc.bind`, `JsonRpc::spawn` logs a warning and spawns a task named
`"No JSON-RPC"` that never completes, so the supervisor always receives six
handles
([`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74)).

#### Sync initialization: connections and partial writes

`WalletSync::spawn` acquires four pooled database connections in succession
(`LONG_LIVED_SYNC_CONNECTIONS` = 4), one for each sync task, and retains them
for the life of the process. `Database::handle` waits for a connection without
limit. The automatic pool size leaves `MIN_FOREGROUND_CONNECTIONS` = 4 above
that, but an explicit `database.max_connections` is taken literally. With a
value below 4, startup can wait indefinitely inside `WalletSync::spawn`, with
the RPC listener already bound; with exactly 4, sync can start and hold every
connection, leaving database-dependent RPC methods waiting
([`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139);
[`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224);
[`zallet-core/src/components/database/connection.rs` § `pool_with_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L103)).

Startup has no encompassing wallet transaction. The initial scan in
`initialize` writes [subtree roots](../glossary.md#subtree-root), updates the database's chain tip, and scans
ranges through separate operations, each committed on its own; a later
failure leaves the earlier writes in place. A retryable error in a range scan
is retried after `REORG_RETRY_BACKOFF` (200 ms); a retryable error in the
best-effort tip scan is logged and tolerated
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328);
[`zallet-core/src/components/sync.rs` § `REORG_RETRY_BACKOFF`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L477)).

## Supervised tasks

Every supervised task is ongoing: it is expected to run until the process
ends, and Zallet shuts down when any of them finishes
([`zallet-core/src/components.rs` § `TaskHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L24)).
A `TaskHandle` is a `JoinHandle<Result<(), Error>>`.

| Supervisor parameter | Task name | Spawned by | Work | Normal end | Source |
|---|---|---|---|---|---|
| `chain_indexer_task_handle` | `"Zebra read-state syncer"` | `ZebraChain::new` | none: `pending()`. The real syncer runs in a separate task owned by `ZebraChain` and is not supervised. | never | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| `rpc_task_handle` | `"JSON-RPC server"`, or `"No JSON-RPC"` | `JsonRpc::spawn` | serves [JSON-RPC](json-rpc.md) requests | `"JSON-RPC server"`: `Ok(())` when it observes that the server has stopped. `"No JSON-RPC"`: never (`pending()`). | [`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36); [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `wallet_sync_steady_state_task_handle` | `"Steady state sync"` | `WalletSync::spawn` | applies new blocks, handles reorganizations, streams the mempool | `Ok(())` when the shutdown-height guard is reached; the block at that height is fetched and decoded before the guard, so a failure there ends the task with an error | [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824) |
| `wallet_sync_recover_history_task_handle` | `"Recover history"` | `WalletSync::spawn` | scans history below the sync boundary | none: loops until an error | [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126) |
| `wallet_sync_batch_decryptor_task_handle` | `"Batch decryptor"` | `WalletSync::spawn` | decrypts queued blocks in batches | stays live while steady-state sync and history recovery hold decryptor handles; returns `Ok(())` if its queue closes; can return an error while loading keys | [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467); [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `run`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L354) |
| `wallet_sync_data_requests_task_handle` | `"Data requests"` | `WalletSync::spawn` | serves transaction data requests | none | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) |

Task names reach the Tokio task builder only under `cfg(tokio_unstable)`;
otherwise `spawn!` is plain `tokio::spawn`
([`zallet-core/src/task.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/task.rs#L6)).
The four sync tasks are described on [The sync engine](sync-engine.md).

### Task ownership

Cancellation is owned by abort handles, not by the `JoinHandle`s. Dropping a
`JoinHandle` detaches a Tokio task; dropping an owner aborts it.

| Owner | Holds | Lifetime | Source |
|---|---|---|---|
| `StartupTaskOwner` | `Vec<AbortHandle>`; its `Drop` aborts each | created after `factory.build`; moved into `supervise_zallet_tasks`, which drops it after a selected inner result, or which drops it during unwinding after a selected `JoinError` | [`zallet-core/src/commands/start.rs` § `StartupTaskOwner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L26) |
| `PendingWalletSyncTasks` | abort handles of the sync tasks spawned so far | inside `WalletSync::spawn`; `transfer_to_caller` empties it just before the return, with no await in between, and the caller registers the four handles before its next await | [`zallet-core/src/components/sync.rs` § `PendingWalletSyncTasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L96) |
| `ZebraChain::_syncer` | `Arc<AbortOnDrop>` around the non-finalized syncer task | aborted when the last clone of `ZebraChain` is dropped | [`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59) |

No task receives a cancellation token, and the supervisor requests aborts
without joining the aborted tasks. An abort is scheduled: a running async task
observes it when it next yields to the runtime, which an immediately ready
`.await` does not do. Blocking work already started continues until it
returns. `jsonrpsee` has its own connection-drain path for an orderly server
stop, which supervisor teardown does not await
([`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50);
[`tokio 1.52.3` `src/runtime/runtime.rs` § `Runtime`](https://docs.rs/crate/tokio/1.52.3/source/src/runtime/runtime.rs#L97)).

Cancelling startup itself (by a signal) can also leave work behind that no
owner holds: while `factory.build` awaits Zebra's read-state initialization,
no supervised handle has been returned, and the initialization task spawned by
`zebra-rpc` is left to runtime shutdown
([`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163)).

## Supervision

`supervise_zallet_tasks` pins the six handles and waits on all of them in one
unbiased `select!`. It is entered only after `WalletSync::spawn` returns; a
task that finishes earlier is observed then. The first handle that `select!`
observes ready decides the inner result. When several are ready, the branch
polled first wins; Tokio randomizes the starting branch of an unbiased
`select!`, so there is no chronological priority. The outer signal branch can
also win (see [Signals](#signals)).

- A selected `JoinError`, which means the task panicked or was aborted,
  becomes a panic of the supervisor through
  `.expect("unexpected panic in the <task> task")`. No further log line is
  written and `task_owner` is dropped during unwinding.
- A selected inner `Ok(())` or `Err(e)` is logged at info level. The
  supervisor then logs
  `An ongoing Zallet task exited; cancelling the remaining tasks`, drops
  `task_owner`, which aborts the other five, and returns the inner result.

Sources:
[`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50);
[`tokio 1.52.3` `src/macros/select.rs` § `select`](https://docs.rs/crate/tokio/1.52.3/source/src/macros/select.rs#L63).
Two tests pin this: cancelling the supervisor stops every task, and the error
of the selected task is returned
([`zallet-core/src/commands/start.rs` § `cancelling_task_supervision_stops_every_zallet_task`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L486);
[`zallet-core/src/commands/start.rs` § `task_supervision_propagates_the_selected_task_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L533)).

![State machine of a zallet start process: argument parsing, the boot steps, the startup steps inside StartCmd::run_with, the supervising state, the command-future cleanup, the runtime shutdown wait, and the exits with code 0, 1, 2 or a panic, with the guard on every transition.](../diagrams/a3-supervision.svg)

*Figure A3-3. Lifecycle of a `zallet start` process. Each state is named after
the function that runs in it. Omits the boot steps of commands other than
`start` and panics inside individual startup steps.*

### What a task exit means

| Event | Meaning | Result returned | Exit code |
|---|---|---|---|
| Steady-state sync returns `Ok(())` | The chain tip reached the shutdown height and the guard in `steps::scan_block`, or the tip check after the block loop, was reached; the task logs `warn-init-consensus-divergence-reached`. A failure fetching or decoding the block at that height comes first and ends the task with an error (exit 1) ([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L237)). | `Ok(())` | 0 |
| `"JSON-RPC server"` returns `Ok(())` | The task observed that the server stopped. | `Ok(())` | 0 |
| Any task returns `Err(e)` | An unrecoverable error in that task, for example a sync error that is not retried. | `Err(e)` | 1 |
| Any task panics or is aborted, and its `JoinError` is selected | The supervisor panics in turn. The panic unwinds out of `block_on`, which skips the timed runtime shutdown and Abscissa's exit path. | none | 101, if unwinding and the drop of the runtime complete (derived from the source; see below) |
| `"Zebra read-state syncer"` or `"No JSON-RPC"` completes | Not reachable: both are `pending()`. | — | — |

Neither workspace sets a `panic` profile option, so the release build unwinds.
When the supervisor panics, `abscissa_tokio::run` does not reach
`shutdown_timeout`; the runtime is dropped during unwinding, and Tokio's
`Drop` for `Runtime` waits without a bound for spawned work to stop. If that
completes, the panic leaves `main` and the Rust standard library ends the
process with exit status 101
([`abscissa_tokio 0.9.0` `src/lib.rs` § `run`](https://docs.rs/crate/abscissa_tokio/0.9.0/source/src/lib.rs#L115);
[`tokio 1.52.3` `src/runtime/runtime.rs` § `Runtime`](https://docs.rs/crate/tokio/1.52.3/source/src/runtime/runtime.rs#L97);
[`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)).

#### The Zebra non-finalized syncer

The `zebra-rpc` syncer retries on its own when its subscription to Zebra fails
or its stream closes; such failures do not end its task. If the task itself
terminates (for example by a panic), the supervised placeholder does not
report it: the lifecycle task carries a `TODO` for this. Reads then continue to
use the last non-finalized chain the syncer published, whose tip is preferred
when present, and how old that tip is does not by itself end any supervised
task (derived from the source)
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73);
[`zebra-rpc 25.0.0` `src/sync.rs` § `sync`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/sync.rs#L303);
[`zebra-state 22.0.0` `src/service/read/find.rs` § `tip`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/read/find.rs#L53)).

## Signals

On Unix, `shutdown()` registers handlers for `SIGINT` and `SIGTERM` and waits
for either; a registration failure panics. On other systems it waits for
Ctrl-C. It logs `Received <signal>, starting shutdown`
([`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289)).
Registration happens inside `run_on_runtime`, after launcher dispatch,
argument parsing and boot; a signal that arrives earlier follows the process's
existing disposition. Because the `select!` in `run_on_runtime` is biased
toward `shutdown()`, the handlers are registered before the command future is
first polled.

Both branches are polled on the same task. A signal that arrives while the
command future is in the middle of a poll does not interrupt that poll; the
signal branch is checked at the next poll of the outer future, and a command
that completes in the current poll returns its own result. When the signal
branch is selected, `select!` completes with `Ok(())` and drops the command
future. Dropping it drops `task_owner`, if it exists yet, and `_lock`, and the
process proceeds to the shutdown below and exits with 0
([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)).
`SIGHUP` is not handled by Zallet.

On a [Zcash network](../glossary.md#zcash-network) of type regtest, on systems
other than Windows, the `stop` RPC method raises `SIGINT` in the process and
so uses the same signal path; a failed raise returns an internal RPC error. On
other networks, and on Windows, `stop` returns method-not-found
([`zallet-core/src/components/json_rpc/methods/stop.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/stop.rs#L20)).

## Shutdown order and timeouts

For a returned task result, a returned startup error or a selected signal,
shutdown proceeds as follows (derived from the source). A supervisor panic
takes the path described under [What a task exit means](#what-a-task-exit-means).

| Order | Step | Bound | Source |
|---|---|---|---|
| 1 | `task_owner`, if it exists, is dropped: every remaining supervised task is aborted. On a returned task result this happens inside `supervise_zallet_tasks`; on a signal or a startup error it happens when the command future is dropped or returns. A lock or build failure has no owner to drop. | the abort is requested at once; a task stops when it next yields (see [Task ownership](#task-ownership)) | [`zallet-core/src/commands/start.rs` § `StartupTaskOwner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L26) |
| 2 | `_lock`, if acquired, is dropped: the `fmutex` lock on `.lock` is released. The file stays. | immediate | [`zallet-core/src/commands/start.rs` § `StartCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129) |
| 3 | `block_on` returns; `runtime.shutdown_timeout` waits for tasks still running, including detached ones and blocking threads. When the timeout elapses, the remaining work and its threads are left running and the caller continues. | `TOKIO_SHUTDOWN_TIMEOUT` = 20 s, counted from the return of `block_on` | [`abscissa_tokio 0.9.0` `src/lib.rs` § `run`](https://docs.rs/crate/abscissa_tokio/0.9.0/source/src/lib.rs#L115) |
| 4 | On a returned command error (`Ok(Err(e))`), the Zallet error is printed to standard error with its "tell us" footer, then `APP.shutdown_with_exitcode(Shutdown::Forced, 1)`. On `Ok(Ok(()))`, `StartCmd::run` logs `Shutting down Zallet` and Abscissa calls `shutdown(Shutdown::Graceful)`. | — | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268); [`zallet-core/src/commands/start.rs` § `Runnable for StartCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L245) |
| 5 | Components are shut down and `process::exit` runs with 0 or 1. | — | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown_with_exitcode`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L172) |

If `abscissa_tokio::run` cannot take the runtime from its component, it
returns an Abscissa `FrameworkError` before `block_on`; `run_on_runtime`
prints that error, without the Zallet footer, and takes the forced exit-1 path
directly, skipping steps 1 to 3.

When the signal branch drops an active startup, the suspended
`run_with_config` future, created after `_lock`, is dropped before `_lock`, so
`task_owner` requests its aborts before the lock is released (derived from the
source). In every case the aborted tasks can still be running after the lock
is released. Step 3 bounds only the wait of the thread that initiated
shutdown: it gives no deadline from the original failure to the error message
on standard error, nor from the release of the lock to the end of the last
task.

## Other commands that construct the backend

Two commands besides `start` call `ChainFactory::build`, through
`ChainRuntime::run_migrate_zcashd_wallet` and
`ChainRuntime::run_import_address`. Neither runs the consensus compatibility
check, whose only caller outside tests is `run_with_config`. Neither
supervises the chain task.

| Command | Build condition | Order | Source |
|---|---|---|---|
| `migrate-zcashd-wallet` | wallet build, feature `zcashd-import` | datadir lock; without the [beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag), `ErrorKind::Generic` (`migrate-beta-code`) before any backend construction or database open, also with `--no-scan`; `factory.build` (skipped with `--no-scan`); `Database::open`; `KeyStore::new` | [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63) |
| `import-address` | wallet build, feature `transparent-key-import` | datadir lock; `Database::open`; account check; input parsing; `factory.build` (skipped with `--no-rescan`); address import; rescan preparation | [`zallet-core/src/commands/import_address.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L33) |

`import-address` opens the wallet database before it constructs the backend.
`Database::open` can create the file, tighten its permissions, migrate it and
append a version record, so a failed `factory.build` can leave those changes,
although the comment before the build says it connects "before modifying the
wallet". The address import is committed before the rescan preparation, which
reads the chain and can fail; such a failure leaves the address imported
without the requested rewind of the [scan queue](../glossary.md#scan-queue) (derived from the source)
([`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66)).
The import pipeline is described on [Importing from zcashd](zcashd-migration.md).

## Open questions

1. The exit status 101 after a supervisor panic follows from the source and
   the standard library's behaviour for a panic that unwinds out of `main`;
   it was not observed, and the drop of the runtime during unwinding has no
   time bound.
2. After the Zebra non-finalized syncer task terminates, Zallet keeps serving
   the last published non-finalized state. How long such a state persists in
   practice was not measured.
3. `migrate-zcashd-wallet` and `import-address` read chain data without the
   consensus compatibility check. No rationale was found in the commands, the
   command-line pages of the book or the changelogs.

## References

- [Abscissa](../references.md#abscissa_core)
- [Tokio](../references.md#tokio)
- [`jsonrpsee`](../references.md#jsonrpsee)
- [Zebra](../references.md#zebra)
- [`zebra-rpc`](../references.md#zebra-rpc)
- [`zebra-state`](../references.md#zebra-state)
