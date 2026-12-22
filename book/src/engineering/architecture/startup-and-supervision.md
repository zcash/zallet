# Startup and supervision

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Everything on this page is derived from the source at the baseline; no process
was started, signalled or timed.

## Process structure

The [launcher](../glossary.md#launcher) `zallet` dispatches the whole invocation to a [backend binary](../glossary.md#backend-binary),
whose `main` boots the wallet application
([`zallet-core/src/lib.rs` § `application::boot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L15)).
`zallet-zebra` is the only backend binary shipped at the baseline.
[Containers](building-blocks.md#containers) describes both executables, and
[`zallet start`](../../cli/start.md) the operator view.

| Stage | Executable | Entry point | Ends with |
|---|---|---|---|
| Dispatch | `zallet` | [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278) | `exec` of the backend binary (Unix) or its exit code (other systems) |
| Boot | `zallet-zebra` | [`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17) | a parsed command and a loaded configuration, or an exit |
| Command | `zallet-zebra` | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268) | `process::exit` with 0 or 1, or a panic |

## Launcher dispatch

![Activity diagram of the launcher: scan the arguments, resolve and read the configuration file, choose the backend name, locate the backend binary and execute it, with the error exits.](../diagrams/a3-launcher.svg)

*Figure A3-1. Launcher dispatch. Shows the decisions of `select_backend`,
`locate_backend_binary` and `dispatch`. Omits the formatting of the error
messages.*

| Step | Behaviour | Source |
|---|---|---|
| Argument scan | Recognises `--datadir`/`-d` and `--config`/`-c` in the forms `--flag value`, `--flag=value`, `-f value`, `-f=value` and `-fvalue`. Scanning stops at a `--` token reached as its own token; a locator flag waiting for a value consumes the following token, even `--`. A later occurrence replaces an earlier one. A token matched as a flag must be UTF-8; a separate value token is taken as an `OsString` and may contain non-UTF-8 bytes. A cluster such as `-vd path` is not recognised. | [`zallet/src/main.rs` § `scan_locator_args`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L83) |
| Configuration path | The [data directory and file](cli-and-config.md#root-options) of the backend binary, resolved again by the launcher. With no home directory and no `--datadir`, no path resolves. | [`zallet/src/main.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L144) |
| Backend name | No path, or a file that cannot be read for any reason: `DEFAULT_BACKEND` (`"zebra"`). A file that does not parse as a TOML table: error. An absent `backend` key: `DEFAULT_BACKEND`. A string: validated. Any other TOML type: error. | [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181); [`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| Name validation | Nonempty, characters `a-z`, `0-9` and `-` only, so a name cannot contain a path separator. The rule duplicates `BackendName` in `zallet-core`. | [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46) |
| Binary location | `zallet-<backend>` plus the platform executable suffix. If `current_exe()` and its parent directory resolve and that directory holds a file of this name, the sibling path is used; otherwise the bare name, which the operating system resolves through `PATH`. A failed execution of the chosen path goes directly to the error report; there is no second attempt. | [`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198) |
| Hand-over (Unix) | `exec` replaces the launcher process. | [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220) |
| Hand-over (other systems) | Runs the backend binary as a child, waits, and forwards its exit code clamped to 0..=255, or 1 if the child has no exit code. | [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L232) |
| Errors | A parse error, an invalid name, a non-string `backend` value, a failed `exec`, or a failure to start or wait for the child prints `error: <message>` to standard error and exits with 1. The execution diagnostic appends the backend names found beside the launcher when that listing succeeds; the listing filters directory entries by the `zallet-` prefix only, without testing file type or executability. | [`zallet/src/main.rs` § `report_spawn_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L244); [`zallet/src/main.rs` § `discover_sibling_backends`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L262) |

When the loaded file names a backend, `after_config` in the backend binary
checks it again (see [Boot](#boot))
([`zallet/src/main.rs` § `CONFIG_FILE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L29)).

## Boot

Boot and the Abscissa lifecycle run in this order for every command that
parses.

| Order | Call | Effect | Failure | Source |
|---|---|---|---|---|
| 1 | `i18n::load_languages` | Selects the localization, so that command-line help is localized. | no returned error; panics through `expect` if the embedded localizations are invalid | [`zallet-core/src/i18n.rs` § `load_languages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L28) |
| 2 | `CHAIN_RUNTIME.set` | Stores the backend as a `&'static dyn ChainRuntime` in a process-wide `OnceLock`. A second registration is ignored. `chain_runtime()` panics if nothing was registered. | none | [`zallet-core/src/application.rs` § `CHAIN_RUNTIME`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L36) |
| 3 | `Cmd::parse_args` | Parses the command line. | the argument parser prints its message and exits: code 2 for a usage error, code 0 for `--help` and `--version`; nothing later runs | [`abscissa_core 0.9.0` `src/command.rs` § `parse_args`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/command.rs#L25) |
| 4 | `ZalletApp::register_components` | Registers the terminal component, Zallet's own tracing component (logs to standard error), and a multi-threaded Tokio runtime with worker threads named `tokio-worker-<n>` and a shutdown timeout `TOKIO_SHUTDOWN_TIMEOUT` = 20 s. | panic if tracing or the runtime cannot be built; a registry error goes to `fatal_error` | [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128) |
| 5 | `EntryPoint::config_path`, `ZalletApp::load_config` | Loads the file or takes the default configuration ([Configuration loading](cli-and-config.md#configuration-loading)). | `fatal_error`, exit 1 | [`zallet-core/src/commands.rs` § `config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L223); [`zallet-core/src/application.rs` § `load_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L88) |
| 6 | `EntryPoint::process_config` | Records the resolved data directory and sets `loaded_from_file`. | no home directory and no `--datadir`: exit 1 | [`zallet-core/src/commands.rs` § `process_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L235) |
| 7 | `ZalletApp::after_config` | Checks the `backend` key against `chain_runtime().backend_name()`, runs the components' `after_config` hooks and stores the configuration. | `err-config-backend-mismatch` or a component error, exit 1 | [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151) |
| 8 | `command.run()` | Runs the command, for `start` the sequence below. | see below | [`abscissa_core 0.9.0` `src/application.rs` § `Application::run`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L47) |
| 9 | `app_cell.shutdown(Shutdown::Graceful)` | Exits with 0. Reached only if the command returned normally. | a component shutdown error goes to `fatal_error` | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L161) |

A returned error in steps 4 to 7 reaches
[`fatal_error`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application/exit.rs#L7),
which reports it on standard error and exits with 1
([Exit codes](operations-and-diagnosis.md#exit-codes)).
Steps 1 to 7 do not open the wallet database, the encryption identity or
`.lock`. A build with the `tokio-console` feature and `tokio_unstable` can
already create its [telemetry recording](crosscutting.md#logging-and-tracing)
during boot
([`zallet-core/src/components/tracing.rs` § `console_subscriber::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L40)).
Boot accepts the implicit default configuration; the settings that the Zebra
backend requires are checked later, by `factory.build`
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73)).

## The `zallet start` sequence

### Dispatch into the backend

`StartCmd::run` calls `run_on_runtime`, which runs one future on the Tokio
runtime through `abscissa_tokio::run`. The future is a biased `select!` of the
signal listener `shutdown()` and the command body. The command body calls
`chain_runtime().run_start()`, which enters
`StartCmd::run_with(&ZebraBackend)` through
[`ChainRuntime`](chain-interface.md#chainruntime)
([`zallet-core/src/commands/start.rs` § `AsyncRunnable for StartCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L239)).

`StartCmd::run_with` takes the datadir lock and holds it in the local `_lock`
until its future completes or is dropped, then calls `run_with_config`
([`zallet-core/src/commands/start.rs` § `StartCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129)).
A lock failure can occur after `lock_datadir` has already restricted the
directory and truncated `.lock`
([Data directory layout](cli-and-config.md#layout);
[`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58)).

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
| 1 | warnings | warnings about [unused and deprecated settings](cli-and-config.md#keys-accepted-with-no-effect) | none | none | not opened |
| 2 | `factory.build(config)` | `(chain, chain_indexer_task_handle)` | backend's error; Zebra: `ErrorKind::Init`, including a missing `[indexer.read_state_service]` or `indexer.validator_address` | none | not opened |
| 3 | `StartupTaskOwner::new` | abort owner holding the chain task | none | none | not opened |
| 4 | `check_consensus_compatibility(&chain)` | `shutdown_height: Option<BlockHeight>` | `ErrorKind::Init` (`err-init-incompatible-consensus`), `ErrorKind::Chain` (snapshot or tip), or the backend's error from `reported_upgrades` | chain task | not opened |
| 5 | `Database::open(config)` | `db` | see [Data model](data-model.md) | chain task | may be created, have its permissions tightened, or be migrated |
| 6 | `KeyStore::new(config, db.clone())` ([wallet build](../glossary.md#wallet-build) only) | `keystore` | `ErrorKind::Init` | chain task | opened |
| 7 | `WalletSync::build_decryptor()` | decryptor handle and engine | none | none | opened |
| 8 | `status::channel(config.sync.lock_threshold())` | [sync status](../glossary.md#sync-status) writer and reader | none | none | opened |
| 9 | `JsonRpc::spawn(...)`, then `task_owner.include` | RPC task | `ErrorKind::Init`: an RPC admission or bind error ([The server](json-rpc.md#the-server), [Authentication](json-rpc.md#1-authentication)) | chain task | opened |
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

The compatibility check of step 4 and the derivation of the [shutdown height](../glossary.md#shutdown-height)
are specified under
[Consensus compatibility](chain-interface.md#consensus-compatibility).

Properties of the order that a test pins:

| Property | Test |
|---|---|
| A backend that cannot be constructed leaves no wallet database behind and does not migrate an existing one. | [`zallet-core/src/commands/start.rs` § `backend_admission_failure_does_not_create_wallet_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L347); [`zallet-core/src/commands/start.rs` § `backend_admission_failure_does_not_migrate_existing_wallet_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L380) |
| A rejected node aborts the backend task before the wallet is touched. | [`zallet-core/src/commands/start.rs` § `consensus_rejection_cancels_admitted_backend_task_before_wallet_initialization`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L442) |
| A late initialization error cancels the chain and RPC tasks. The test puts two pending tasks in a `StartupTaskOwner` and returns a simulated error from its scope; it does not call `WalletSync::spawn`. A separate test calls the real `WalletSync::spawn` with a failing initializer and observes its partial tasks cleaned up. | [`zallet-core/src/commands/start.rs` § `wallet_sync_initialization_error_cancels_chain_and_rpc_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L465) |

#### RPC before sync

With RPC enabled, step 9 binds the listener, then spawns the task that starts
the server loop, before step 10 begins. `WalletSync::spawn` performs the
initial scan before it returns; the decryptor is built separately so that, in
a wallet build, the RPC handler already owns a decryptor handle during that
scan
([`zallet-core/src/components/sync.rs` § `build_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L144)).
The scheduler can first poll the server task after sync initialization has
begun, so the first accepted request has no ordering guarantee relative to the
scan. The gated handlers refuse until sync has caught up
([The sync gate](json-rpc.md#the-sync-gate)).

For an enabled endpoint, `server::spawn` also has effects outside
`StartupTaskOwner`. It starts a detached proving-cache warmer, which no abort
handle owns and which survives a later startup failure. The RPC task owns the
cleanup of the [cookie](json-rpc.md#1-authentication); when a setup step fails
before that task exists, the drop of `CookieGuard` removes the file
([`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `spawn_proving_cache_warmer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L248)).
With no `rpc.bind`, `JsonRpc::spawn` supplies a pending task, so the supervisor
always receives six handles
([`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74)).

#### Sync initialization: connections and partial writes

With the RPC listener already bound, a pool smaller than four connections can
stall startup inside `WalletSync::spawn`, and a pool of exactly four can leave
database-dependent RPC methods waiting after startup
([The connection pool](data-model.md#the-connection-pool)).

Startup has no encompassing wallet transaction: a failed
[`initialize`](sync-engine.md#initialization) can leave earlier wallet writes
committed after startup aborts the chain and RPC tasks
([`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328)).

## Supervised tasks

Zallet shuts down when any supervised task finishes
([`zallet-core/src/components.rs` § `TaskHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L24)).
A `TaskHandle` is a `JoinHandle<Result<(), Error>>`.

| Supervisor parameter | Task name | Spawned by | Normal end | Source |
|---|---|---|---|---|
| `chain_indexer_task_handle` | `"Zebra read-state syncer"` | `ZebraChain::new` | never: `pending()`. The real syncer runs in a separate task owned by `ZebraChain` and is not supervised ([Data sources](chain-interface.md#data-sources)). | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| `rpc_task_handle` | `"JSON-RPC server"`, or `"No JSON-RPC"` | `JsonRpc::spawn` | `"JSON-RPC server"`: `Ok(())` when it observes that the server has stopped. `"No JSON-RPC"`: never (`pending()`). | [`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36); [`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `wallet_sync_steady_state_task_handle` | `"Steady state sync"` | `WalletSync::spawn` | `Ok(())` when the shutdown-height guard is reached; the block at that height is fetched and decoded before the guard, so a failure there ends the task with an error | [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824) |
| `wallet_sync_recover_history_task_handle` | `"Recover history"` | `WalletSync::spawn` | none: loops until an error | [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126) |
| `wallet_sync_batch_decryptor_task_handle` | `"Batch decryptor"` | `WalletSync::spawn` | stays live while [steady-state sync](../glossary.md#steady-state-sync) and [history recovery](../glossary.md#history-recovery) hold decryptor handles; returns `Ok(())` if its queue closes; can return an error while loading keys | [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467); [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `run`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L354) |
| `wallet_sync_data_requests_task_handle` | `"Data requests"` | `WalletSync::spawn` | none | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) |

The table gives Zallet's spawn names, subject to the
[task-name build condition](crosscutting.md#logging-and-tracing).
[Tasks and channels](sync-engine.md#tasks-and-channels) gives the work of the
four sync tasks.

### Task ownership

Tasks are cancelled through abort handles, not through the `JoinHandle`s.

| Owner | Holds | Lifetime | Source |
|---|---|---|---|
| `StartupTaskOwner` | `Vec<AbortHandle>`; its `Drop` aborts each | created after `factory.build`; moved into `supervise_zallet_tasks`, which drops it after a selected inner result, or which drops it during unwinding after a selected `JoinError` | [`zallet-core/src/commands/start.rs` § `StartupTaskOwner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L26) |
| `PendingWalletSyncTasks` | abort handles of the sync tasks spawned so far | inside `WalletSync::spawn`; `transfer_to_caller` empties it just before the return, with no await in between, and the caller registers the four handles before its next await | [`zallet-core/src/components/sync.rs` § `PendingWalletSyncTasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L96) |
| `ZebraChain::_syncer` | `Arc<AbortOnDrop>` around the non-finalized syncer task | aborted when the last clone of `ZebraChain` is dropped | [`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59) |

No task receives a cancellation token. Zallet requests
[aborts](https://docs.rs/tokio/1.52.3/tokio/task/struct.JoinHandle.html#method.abort)
without joining the tasks or awaiting the connection drain of `jsonrpsee`
([`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50)).

Cancelling startup itself (by a signal) can also leave work behind that no
owner holds: while `factory.build` awaits Zebra's read-state initialization,
no supervised handle has been returned, and the initialization task spawned by
`zebra-rpc` is left to runtime shutdown
([`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163)).

## Supervision

After `WalletSync::spawn` returns, `supervise_zallet_tasks` pins its six
handles and takes the result selected by one
[unbiased `select!`](https://docs.rs/tokio/1.52.3/tokio/macro.select.html#fairness)
over them, unless the outer signal branch wins (see [Signals](#signals)). A
task that finishes earlier is observed then
([`zallet-core/src/commands/start.rs` § `pin!`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L63)).

- A selected [`JoinError`](https://docs.rs/tokio/1.52.3/tokio/task/struct.JoinError.html)
  becomes a panic of the supervisor through
  `.expect("unexpected panic in the <task> task")`. No further log line is
  written and `task_owner` is dropped during unwinding.
- A selected inner `Ok(())` or `Err(e)` is logged at info level. The
  supervisor then logs
  `An ongoing Zallet task exited; cancelling the remaining tasks`, drops
  `task_owner`, which aborts the other five, and returns the inner result.

Source:
[`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50).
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
| Steady-state sync returns `Ok(())` | The [shutdown-height guard](sync-engine.md#shutdown-height) was reached; the task logs `warn-init-consensus-divergence-reached`. A fetch or decode failure before the guard that is not retried exits 1 ([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L237)). | `Ok(())` | 0 |
| `"JSON-RPC server"` returns `Ok(())` | The task observed that the server stopped. | `Ok(())` | 0 |
| Any task returns `Err(e)` | An unrecoverable error in that task, for example a sync error that is not retried. | `Err(e)` | 1 |
| Any task panics or is aborted, and its `JoinError` is selected | The supervisor panics in turn. The panic unwinds out of `block_on`, which skips the timed runtime shutdown and Abscissa's exit path. | none | 101, if the drop of the runtime completes (derived from the source; see below) |
| `"Zebra read-state syncer"` or `"No JSON-RPC"` completes | Not reachable: both are `pending()`. | — | — |

Neither workspace sets a `panic` profile option, so a supervisor panic unwinds
past Zallet's 20 s timeout, and exit 101 depends on the
[drop of the runtime](https://docs.rs/tokio/1.52.3/tokio/runtime/struct.Runtime.html#shutdown)
completing
([`abscissa_tokio 0.9.0` `src/lib.rs` § `run`](https://docs.rs/crate/abscissa_tokio/0.9.0/source/src/lib.rs#L115);
[`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)).

## Signals

On Unix, `shutdown()` registers handlers for `SIGINT` and `SIGTERM` and waits
for either; a registration failure panics. On other systems it waits for
Ctrl-C. It logs `Received <signal>, starting shutdown`
([`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289)).
Registration happens inside `run_on_runtime`, after launcher dispatch,
argument parsing and boot; an earlier signal follows the process's existing
disposition. Because the `select!` in `run_on_runtime` is biased toward
`shutdown()`, the handlers are registered before the command future is first
polled.

A command that finishes in the active poll returns its own result. When the
signal branch of the biased
[`select!`](https://docs.rs/tokio/1.52.3/tokio/macro.select.html) is selected,
it drops the command future, and with it `task_owner`, if it exists yet, and
`_lock`, and returns `Ok(())`; the process proceeds to the shutdown below and
exits with 0
([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)).
Zallet does not handle `SIGHUP`.

On regtest, on systems other than Windows, the `stop` RPC method raises
`SIGINT` in the process and so uses the same signal path; a failed raise
returns an internal RPC error. On other networks, and on Windows, `stop`
returns method-not-found
([`zallet-core/src/components/json_rpc/methods/stop.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/stop.rs#L20)).

## Shutdown order and timeouts

For a returned task result, a returned startup error or a selected signal,
shutdown proceeds as follows (derived from the source). A supervisor panic
takes the path described under [What a task exit means](#what-a-task-exit-means).

| Order | Step | Bound | Source |
|---|---|---|---|
| 1 | `task_owner`, if it exists, is dropped: every remaining supervised task is aborted. On a returned task result this happens inside `supervise_zallet_tasks`; on a signal or a startup error it happens when the command future is dropped or returns. A lock or build failure has no owner to drop. | none: the aborts are requested, not awaited | [`zallet-core/src/commands/start.rs` § `StartupTaskOwner`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L26) |
| 2 | `_lock`, if acquired, is dropped: the `fmutex` lock on `.lock` is released. The file stays. | immediate | [`zallet-core/src/commands/start.rs` § `StartCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129) |
| 3 | `block_on` returns; [`runtime.shutdown_timeout`](https://docs.rs/tokio/1.52.3/tokio/runtime/struct.Runtime.html#method.shutdown_timeout) waits for the remaining work. | `TOKIO_SHUTDOWN_TIMEOUT` = 20 s, counted from the return of `block_on` | [`abscissa_tokio 0.9.0` `src/lib.rs` § `run`](https://docs.rs/crate/abscissa_tokio/0.9.0/source/src/lib.rs#L115) |
| 4 | On a returned command error (`Ok(Err(e))`), the Zallet error is printed to standard error with its "tell us" footer, then `APP.shutdown_with_exitcode(Shutdown::Forced, 1)`. On `Ok(Ok(()))`, `StartCmd::run` logs `Shutting down Zallet` and Abscissa calls `shutdown(Shutdown::Graceful)`. | — | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268); [`zallet-core/src/commands/start.rs` § `Runnable for StartCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L245) |
| 5 | Components are shut down and `process::exit` runs with 0 or 1. | — | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown_with_exitcode`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L172) |

If `abscissa_tokio::run` cannot take the runtime from its component, it
returns an Abscissa `FrameworkError` before `block_on`; `run_on_runtime`
prints that error, without the Zallet footer, and takes the forced exit-1 path
directly, skipping steps 1 to 3.

On a signal, the inner `run_with_config` future is dropped before `_lock`, so
the aborts are requested under the lock. In every case the tasks can outlive
the lock, and the 20 s limit gives no end-to-end shutdown deadline (derived
from the source).

## Other commands that construct the backend

Two commands besides `start` call `ChainFactory::build`, through
`ChainRuntime::run_migrate_zcashd_wallet` and
`ChainRuntime::run_import_address`. Neither runs the [consensus compatibility
check](../glossary.md#consensus-compatibility-check), whose only caller outside tests is `run_with_config`. Neither
supervises the chain task.

`migrate-zcashd-wallet` can fail backend admission before it opens the wallet
([Stages](zcashd-migration.md#stages)). `import-address` can fail it after
opening the wallet, with the [effects of `Database::open`](data-model.md#opening-the-database)
already applied, although the comment before its build says that it connects
"before modifying the wallet"; it can also fail after committing the address
([`import-address`](zcashd-migration.md#import-address))
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63);
[`zallet-core/src/commands/import_address.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L33)).

## Open questions

1. The exit status 101 after a supervisor panic was not observed, and the drop
   of the runtime during unwinding has no time bound.
2. After the Zebra non-finalized syncer task terminates, Zallet keeps serving
   the last published non-finalized state
   ([Data sources](chain-interface.md#data-sources)). How long such a state
   persists in practice was not measured.
3. `migrate-zcashd-wallet` and `import-address` read chain data without the
   consensus compatibility check. No rationale was found in the commands, the
   command-line pages of the book or the changelogs.

## References

- [Abscissa](../references.md#abscissa_core)
- [Tokio](../references.md#tokio)
- [`jsonrpsee`](../references.md#jsonrpsee)
- [Zebra](../references.md#zebra)
