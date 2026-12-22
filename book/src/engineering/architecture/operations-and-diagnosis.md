# Operations and diagnosis

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes what an engineer observes when Zallet runs or fails: the
status surfaces, the locks, node compatibility failures, incomplete scans,
exit codes, backup, restore, the repair commands, and the limits on upgrading
and downgrading the [wallet database](../glossary.md#wallet-database). It ends with a symptom table that maps
each message to its cause, its remedy and its source. The operator procedures
are in [Operating Zallet](../../operations/README.md),
[Backup and restore](../../guide/backup.md),
[Troubleshooting](../../troubleshooting.md) and the
[repair tools](../../cli/repair/README.md); this page explains the code behind
them.

## Terminology

[Sync engine](../glossary.md#sync-engine),
[sync status](../glossary.md#sync-status),
[sync gate](../glossary.md#sync-gate),
[lock threshold](../glossary.md#lock-threshold),
[fully scanned height](../glossary.md#fully-scanned-height),
[chain tip](../glossary.md#chain-tip),
[history recovery](../glossary.md#history-recovery),
[scan queue](../glossary.md#scan-queue),
[scan range](../glossary.md#scan-range),
[reorganization](../glossary.md#reorganization),
[tree divergence](../glossary.md#tree-divergence),
[tree recovery ladder](../glossary.md#tree-recovery-ladder),
[wallet rewind](../glossary.md#wallet-rewind),
[wallet birthday](../glossary.md#wallet-birthday),
[witness](../glossary.md#witness),
[note commitment tree](../glossary.md#note-commitment-tree),
[datadir lock](../glossary.md#datadir-lock),
[keystore lock](../glossary.md#keystore-lock),
[data directory](../glossary.md#data-directory),
[wallet database](../glossary.md#wallet-database),
[encryption identity file](../glossary.md#encryption-identity-file),
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[backup confirmation](../glossary.md#backup-confirmation),
[standalone key](../glossary.md#standalone-key),
[legacy seed](../glossary.md#legacy-seed),
[view-only account](../glossary.md#view-only-account),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[shutdown height](../glossary.md#shutdown-height),
[schema migration](../glossary.md#schema-migration),
[JSON-RPC](../glossary.md#json-rpc),
[legacy error code](../glossary.md#legacy-error-code),
[full node](../glossary.md#full-node),
[zebrad](../glossary.md#zebrad),
[Zcash network](../glossary.md#zcash-network).

## Status surfaces

Sync state has two surfaces: the `getwalletstatus` method and the error codes
of the gated methods, both on the JSON-RPC interface, and the log on stderr.
Other states have their own methods: `getwalletinfo` reports the
[keystore lock](../glossary.md#keystore-lock) in `unlocked_until`, and
`z_getoperationstatus` and `z_getoperationresult` report the outcome of an
[asynchronous operation](../glossary.md#asynchronous-operation);
`z_getoperationresult` removes the completed entries it returns. The default
build has no metrics endpoint and no status file. A build with the
`tokio-console` feature and `--cfg tokio_unstable` serves Tokio runtime
telemetry through `console_subscriber`
([`zallet-core/src/components/json_rpc/methods/get_wallet_info.rs` § `unlocked_until`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_info.rs#L113),
[`zallet-core/src/components/json_rpc/methods.rs` § `z_getoperationresult`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L421),
[`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L40)).

### `getwalletstatus`

`getwalletstatus` exists in both builds. It reads the node tip from a fresh
[chain snapshot](../glossary.md#chain-view) and the wallet's state from the database, and takes `locked`
from the sync engine's status channel
([`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L96)).

| Field | Meaning | Source in code | Absent when |
|---|---|---|---|
| `node_tip` `{blockhash, height}` | The tip of the backend's chain snapshot. With the [Zebra](../glossary.md#zebra) backend this is the [read-state service](../glossary.md#read-state-service)'s tip, which can lag zebrad. | `chain.snapshot().tip()` | Never absent. If the chain cannot be read, the method fails with `InWarmup` (-28). |
| `wallet_tip` `{blockhash, height}` | The wallet's known chain height, `MAX(block_range_end) - 1` over the `scan_queue` table, with the block metadata stored at exactly that height. | `chain_height`, `block_metadata` | The wallet has no known chain height, or no block metadata at that height (lower scanned blocks are not used instead). Then `fully_synced_height` and `sync_work_remaining` are absent too. |
| `fully_synced_height` | The [fully scanned height](../glossary.md#fully-scanned-height). | `block_fully_scanned` | Nothing is fully scanned: no account or birthday, or a recovered wallet that is still scanning the region near the tip. |
| `sync_work_remaining` `{unscanned_blocks, progress{numerator, denominator}}` | Blocks in suggested scan ranges, and scan progress plus recovery progress. | `suggest_scan_ranges`, `get_wallet_summary(ConfirmationsPolicy::MIN)` | No unscanned blocks and progress complete, or no wallet summary. |
| `locked` | `true` unless the [sync status](../glossary.md#sync-status) is `Synced`. | `SyncStatusReader::status` | Never absent. |

Source:
[`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `status_data`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L131),
[`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `sync_work_remaining`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L176),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712),
[`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204).

The backend snapshot, the database and the status channel are read one after
another, so one response can straddle a sync update.

`locked` predicts the [sync gate](../glossary.md#sync-gate) on the nine gated
methods listed below. It does not show whether a spend will succeed or whether
the [keystore](../glossary.md#keystore) is unlocked; those checks are separate. Outstanding scan work can
coexist with `locked: false`, because `Synced` tolerates a lag up to
`sync.lock_threshold`; a locked wallet can omit `sync_work_remaining` or have a
fully scanned height equal to the node tip (the channel starts locked).
`wallet_tip` can equal `node_tip` while `locked` is `true`, because the status
compares the fully scanned height, not the wallet tip, with the node tip. This
happens while [history recovery](../glossary.md#history-recovery) backfills
below the [sync boundary](../glossary.md#sync-boundary).

### Sync gate

The status is derived from four signals that the sync tasks write: the
observed tip, the fully scanned height, whether [steady-state sync](../glossary.md#steady-state-sync) has reached
the tip once, and a recovery marker. `Recovering` takes priority. Otherwise
the status is `Synced` only when the tip has been reached once and
`tip - fully_scanned <= sync.lock_threshold` (default 100); else it is
`CatchingUp`. The channel starts in `CatchingUp` at every start
([`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59),
[`zallet-core/src/components/sync/status.rs` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L158)).
[Sync engine](sync-engine.md) describes who writes each signal.

The [sync gate](../glossary.md#sync-gate) applies to nine methods of the
[wallet build](../glossary.md#wallet-build), which call `ensure_synced` first: `z_getbalances`,
`z_getbalanceforaccount`, `z_gettotalbalance`, `z_listunspent`,
`z_getnotescount`, `z_sendmany`, `z_shieldcoinbase`, `pczt_create` and
`pczt_extract`. `z_sendfromaccount` and `pczt_sign` do not call it
([`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047),
[`zallet-core/src/components/json_rpc/methods.rs` § `z_send_from_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1450)).

| Status | [Legacy error code](../glossary.md#legacy-error-code) | Message | Source |
|---|---|---|---|
| `CatchingUp` | `ClientInInitialDownload`, -10 | "Wallet is still catching up ({behind} blocks behind the chain tip); balance and spend operations are unavailable until it is synced" | [`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L126) |
| `Recovering` | `ForbiddenBySafeMode`, -2 | "Wallet is recovering from a chain reorganization (rolled back to {h}); balance and spend operations are unavailable until it has resynced" | same |

A separate [warm-up error](../glossary.md#rpc-warm-up), `InWarmup` (-28), has
causes that depend on the method:

| Method | Message | Cause | Source |
|---|---|---|---|
| `z_getbalances`, `z_getbalanceforaccount` | "Wallet sync required" | `get_wallet_summary` returns `None`. A summary needs a known chain height, a [wallet birthday](../glossary.md#wallet-birthday) (an account) and scan progress. | [`get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173) |
| `z_getnotescount`, `z_getnewaccount`, `z_recoveraccounts` | "Wallet sync required" | The wallet has no known chain height (`chain_height` returns `None`). A wallet with no account can already have one. | [`recover_accounts.rs` § `chain_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L76) |
| `z_getnewaccount` | "Wallet has scanned block {scanned}, past birthday {b} chosen from chain tip {tip}; retry once the node has caught up with the wallet" | The wallet scanned past the chosen birthday on every attempt. | [`get_new_account.rs` § `ScannedPastBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L179) |
| `getwalletstatus` | the backend's error text | The chain snapshot or its tip cannot be read. | [`get_wallet_status.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L105) |

([`zallet-core/src/components/json_rpc/server/error.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L39),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349))

### Logs

- Logging is `tracing` with one formatting layer that writes to stderr. There
  is no log file and no rotation; only the telemetry recording described below
  writes to a file.
- The filter is an `EnvFilter` read from `RUST_LOG` (`EnvFilter::DEFAULT_ENV`)
  with the default directive `INFO`; an invalid directive is dropped rather
  than rejected (`from_env_lossy`). The `-v/--verbose` option has no effect.
- `LogTracer` forwards events of the `log` crate, used by dependencies, into
  the same subscriber.
- Colour escape codes are written unless the colour choice is `Never`. The
  application always passes `Auto`, which the component maps to colour on, so
  stderr carries escape codes even when it is not a terminal (derived from the
  source; not observed).
- With the `tokio-console` feature and `--cfg tokio_unstable`, a
  `console_subscriber` layer is added. It reads its settings from the
  environment, so `TOKIO_CONSOLE_RECORD_PATH` makes it record telemetry to
  that file
  ([`zallet-core/src/components/tracing.rs` § `console_subscriber::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L40);
  [`console-subscriber 0.5.0` `src/builder.rs` § `spawn`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/builder.rs#L775)).

Source:
[`zallet-core/src/components/tracing.rs` § `Tracing::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L15),
[`tracing-subscriber 0.3.23` `src/filter/env/mod.rs` § `DEFAULT_ENV`](https://docs.rs/crate/tracing-subscriber/0.3.23/source/src/filter/env/mod.rs#L249),
[`abscissa_core 0.9.0` `src/application.rs` § `term_colors`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L151).

The JSON-RPC server does not use the framework's request logger, because
parameters can contain secrets. `MethodLoggerMiddleware` logs the method name
and whether the response is an error, at `debug` level only
([`zallet-core/src/components/json_rpc/server.rs` § `MethodLoggerMiddleware`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L99),
[`zallet-core/src/components/json_rpc/server/method_logger.rs` § `rpc call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/method_logger.rs#L36)).

Log lines at the default level that mark the startup milestones of
`zallet start`, in order:

| Line | Meaning | Source |
|---|---|---|
| `Loading configuration` with `config=<path>` | Resolved configuration path, logged even when no file exists. | [`zallet-core/src/commands.rs` § `Loading configuration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L240) |
| `Backing full node consensus rules are compatible with this Zallet build` | The [consensus compatibility check](../glossary.md#consensus-compatibility-check) passed. | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| `Creating empty database` or `Applying latest database migrations` | `Database::open` found no database (or an empty file), or an existing one. | [`zallet-core/src/components/database.rs` § `Applying latest database migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L113) |
| ``Configure `rpc.bind` to start the RPC server`` (warning) | `rpc.bind` is empty; no JSON-RPC server starts and no new `.cookie` is written. A stale `.cookie` from an earlier run is not removed, so its presence does not show that a server is running. | [`zallet-core/src/components/json_rpc.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `Opened RPC endpoint at <addr>` | The JSON-RPC server bound its address. | [`zallet-core/src/components/json_rpc/server.rs` § `Opened RPC endpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L117) |
| `Spawned Zallet tasks` | The supervisor received the handles of its tasks. Some can be placeholders that never complete: the `No JSON-RPC` task when `rpc.bind` is empty, and the Zebra backend's `Zebra read-state syncer` task. | [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |

Then one of two alternative shutdown paths:

| Line | Meaning | Source |
|---|---|---|
| `<task> task exited`, then `An ongoing Zallet task exited; cancelling the remaining tasks` | One supervised task ended; the process is stopping. The first line carries that task's result. When the result is `Ok`, `Shutting down Zallet` follows. | [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |
| `Received SIGINT` or `Received SIGTERM`, `starting shutdown`; then `Shutting down Zallet` | Signal-initiated shutdown. | [`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289), [`zallet-core/src/commands/start.rs` § `Shutting down Zallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L248) |

[Startup and supervision](startup-and-supervision.md) describes the start
sequence and the supervised tasks.

## Locks

| Lock | Mechanism | Protects | Taken by | Source |
|---|---|---|---|---|
| [Datadir lock](../glossary.md#datadir-lock) | Non-blocking exclusive `flock` (Unix) or `LockFileEx` (Windows) on `<datadir>/.lock`, through `fmutex`; advisory; released by the kernel when the process exits | Exclusion between locking commands that use the same data directory. `database.wallet` resolves independently of the data directory and can be absolute, so two data directories naming one database do not share the lock; `backup` deliberately takes no lock | The commands with Lock = yes in the [command table](cli-and-config.md#command-table), for their whole run | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58), [`fmutex 0.3.0` `src/unix.rs` § `flock`](https://docs.rs/crate/fmutex/0.3.0/source/src/unix.rs#L12) |
| Sync gate | In-process `tokio::sync::watch` channel | Balance and spend methods from an incomplete or rolling-back view | Written by the sync tasks, read by the JSON-RPC methods | [`zallet-core/src/components/sync/status.rs` § `SyncStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L28) |
| [Keystore lock](../glossary.md#keystore-lock) | Decrypted identities held in memory, cleared by a [relock task](../glossary.md#relock) | [Spending key](../glossary.md#spending-key) material, when the identity file is passphrase-encrypted | `walletpassphrase` and `walletlock`; see [Keystore](keystore.md) | [`zallet-core/src/components/keystore.rs` § `relock_task`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L202) |
| [Connection pool](../glossary.md#connection-pool) slot | `Database::handle` waits without a time limit for a pooled connection; a small `database.max_connections` can starve foreground work | Bounded number of open connections | Every database user in the process | [`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224) |
| In-process read/write lock | `std::sync::RwLock` taken by `DbConnection::with` (read) and `with_mut` (write) after a connection is acquired; no time limit | Serializes wallet writes within the process, because SQLite does not reliably follow the busy handler | Every database user in the process | [`zallet-core/src/components/database/connection.rs` § `with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L195) |
| SQLite file locks | SQLite locking; `rusqlite` installs a 5 s busy timeout on every connection. `backup` sets it to zero on both of its connections and applies its own retry policy | Atomicity of each database transaction; `backup` holds the read lock for each 4096-page step | The [connection pool](../glossary.md#connection-pool); `backup` | [`rusqlite 0.37.0` `src/inner_connection.rs` § `sqlite3_busy_timeout`](https://docs.rs/crate/rusqlite/0.37.0/source/src/inner_connection.rs#L119), [`zallet-core/src/commands/backup.rs` § `busy_timeout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L313) |
| `<backup>.partial` | Exclusive creation of a fixed temporary name | Concurrent backups to one destination | `backup` | [`zallet-core/src/commands/backup.rs` § `PARTIAL_SUFFIX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L211) |

The SQLite busy timeout bounds neither the wait for a pool slot nor the wait
for the in-process lock; a stalled operation can be waiting on any of the three.

`lock_datadir` first restricts the data directory and refuses a path that is
missing or not a directory, then opens or creates `.lock`, then tries the lock.
On Unix the restriction sets mode `0700`; on other systems only the existence
and type checks run
([`zallet-core/src/fs.rs` § `restrict_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L141)).
A held lock gives `err-init-zallet-already-running`. Because the lock is
advisory and the file persists, a leftover `.lock` after a crash does not block
the next start: ownership is the kernel lock, not the file. Offline repair
therefore requires that every process writing the target database is stopped,
whichever data directory it uses.

## Node compatibility failures

`zallet start` connects to the [full node](../glossary.md#full-node) before it
opens the wallet database, so every failure in this section leaves
`wallet.db` untouched (tests in `start.rs` assert this for the backend
admission and consensus cases;
[`zallet-core/src/commands/start.rs` § `run_with_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L136)).

The [Zebra](../glossary.md#zebra) backend fails in this order
([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73)):

1. Regtest [activation heights](../glossary.md#activation-height) out of order:
   `err-init-invalid-regtest-nuparams`.
2. No `[indexer.read_state_service]`: "the zebra-state backend requires an
   [indexer.read_state_service] config section". This includes a start with no
   configuration file.
3. No `indexer.validator_address`: "indexer.validator_address is required".
4. Opening the read-state service, with a distinct message per step
   ([`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163)):

   | Step | Message |
   |---|---|
   | gRPC address lookup fails | "failed to resolve indexer.read_state_service.grpc_address '…': {error}" |
   | gRPC address resolves to nothing | `indexer.read_state_service.grpc_address '…' resolved to no IP addresses` |
   | [zebrad](../glossary.md#zebrad) state version cannot be read | "failed to read the zebra-state database version at '…': {error}" |
   | No state database of the expected format | "no zebra-state v{major} database found under '…'; check that indexer.read_state_service.zebra_state_path points at zebrad's state cache directory, and that zebrad's on-disk state format matches Zallet's zebra-state version" |
   | Read-state initialization, including a gRPC address that resolves but has no listener | the underlying error |

   ([`backends/zebra/src/read_state.rs` § `ResolveGrpcAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L58))

The validator JSON-RPC client is built without sending a request. Its first
request is `getblockchaininfo`, sent by the consensus compatibility check
below, so an unreachable zebrad RPC endpoint or wrong credentials fail `start`
at that step, still before the database is opened
([`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154)).

Then the [consensus compatibility check](../glossary.md#consensus-compatibility-check)
compares, for each [network upgrade](../glossary.md#network-upgrade), the
activation height the node reports with the one this build schedules. An
incompatibility is an upgrade this build cannot interpret, or a known upgrade
scheduled at different heights or on one side only (including one the node
reports as disabled or does not report); its divergence height is the earlier
of the two heights
([`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517)):

| Result | Effect |
|---|---|
| No incompatibility | Logs the compatibility line and continues. |
| An incompatibility at or below the node tip | Refuses to start with `err-init-incompatible-consensus`, which lists each upgrade with its branch and heights. Exit code 1. |
| Only future incompatibilities | Warns `warn-init-pending-incompatible-consensus` and passes the earliest height as the [shutdown height](../glossary.md#shutdown-height). Steady-state sync stops there, logs `warn-init-consensus-divergence-reached` and returns `Ok(())`, which ends the process with exit code 0. The block at that height is fetched and decoded before the guard, so a failure there comes first and ends the process with exit code 1 ([`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L237); [`zallet-core/src/components/sync.rs` § `warn-init-consensus-divergence-reached`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L872)). |

[Network upgrades](../protocol/network-upgrades.md) describes how an
incompatibility is detected, and [Chain interface](chain-interface.md) the
backend.

## Incomplete scans

A wallet whose scan lags by more than `sync.lock_threshold` typically shows,
in `getwalletstatus`, `locked: true` with `fully_synced_height` far below
`node_tip.height` or absent, and `sync_work_remaining` present; gated methods
return -10 (or -2 while `Recovering`, which takes priority). A lag within the
threshold after steady-state sync has reached the tip leaves `locked: false`
with work outstanding. These states are normal during the first sync and after
a long stop. [Sync engine](sync-engine.md) explains the two scan regions and the
order of the [scan queue](../glossary.md#scan-queue).

Four conditions are not normal:

| Condition | How it shows | What the code does | Source |
|---|---|---|---|
| [Tree divergence](../glossary.md#tree-divergence) in steady-state sync that the [tree recovery ladder](../glossary.md#tree-recovery-ladder) resolves | A warning naming the attempt; -2 from gated methods from each successful rewind until the wallet has resynced | Requests rewinds of `TREE_RECOVERY_LADDER` = 1, 100, 288, 1152, 4608, 18432 blocks below the current wallet tip in turn, floored at the [wallet birthday](../glossary.md#wallet-birthday). Truncation can land lower than requested (logged with the actual height), and a rejected target is retried at the safe height the wallet reports. The same rewind and -2 also follow an ordinary [reorganization](../glossary.md#reorganization) | [`zallet-core/src/components/sync.rs` § `recover_from_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L741), [`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702) |
| Tree divergence during the initial scan or history recovery | During initialization, the error ends `start` (exit 1). History recovery retries the range after 1, 2, 5, 15 and 30 s (`TREE_DIVERGENCE_RETRIES` = 5), waiting for steady-state sync to repair the tree, then fails | Neither path rewinds or enters `Recovering`; the ladder belongs to steady-state sync | [`zallet-core/src/components/sync.rs` § `TREE_DIVERGENCE_RETRIES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L565), [`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328) |
| Steady-state recovery that gives up | `start` exits 1 with "the wallet's note commitment tree diverges from the chain's (first seen at height {observed_at}); rolling back as far as {rolled_back_to} did not resolve it. Rewind the wallet further and let it rescan, with `zallet repair truncate-wallet <height>` for a height between {birthday} and {rolled_back_to}" | Fails the sync task with `WalletTreeDiverged`: the ladder is exhausted, the birthday floor leaves no lower target, or a rewind did not move the wallet down. `rolled_back_to` is where the wallet stopped | [`zallet-core/src/components/sync/error.rs` § `WalletTreeDiverged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L52) |
| No common ancestor found | `start` exits 1 with `the wallet's chain history diverges from the best chain below its birthday (height {birthday}); cannot continue syncing` | Fails the sync task with `WalletDivergedBelowBirthday` on two paths: the [fork-point](../glossary.md#fork-point) walk reaches the birthday without finding a stored block hash on the [best chain](../glossary.md#best-chain); or, after a `BlockConflict(h)`, the wallet holds no block hash at `h - 1`, and the displayed "birthday" is then `h - 1`, not the wallet birthday. Neither path establishes that the chain diverged below the birthday; missing block metadata produces the second. No repair command handles this case | [`zallet-core/src/components/sync.rs` § `step_back_to_best_chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L791), [`zallet-core/src/components/sync.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L909), [`zallet-core/src/components/sync/error.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L47) |

A note whose [witness](../glossary.md#witness) cannot be built does not change
the status; a spend that selects it fails. `zallet repair check-witnesses`
reports some of these cases (see [Repair commands](#repair-commands)).

## Exit codes

| Code | Cause | Source |
|---|---|---|
| 0 | The command returned `Ok`. | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L161) |
| 0 | `SIGINT` or `SIGTERM` (Ctrl-C off Unix) received after `run_on_runtime` has registered its signal listener, when the listener's branch of the `select!` is chosen. A signal before registration follows the process's existing disposition, and a command that completes in the same poll returns its own result. | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268) |
| 0 | `start`: a supervised task returned `Ok(())`, for example the shutdown-height guard was reached (an error fetching or decoding the block at that height comes first and gives exit code 1). | [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |
| 0 | `--help`, `--version`, handled by the [backend binary](../glossary.md#backend-binary)'s argument parser after the [launcher](../glossary.md#launcher) has dispatched to it. | [`clap_builder 4.6.0` `src/util/mod.rs` § `SUCCESS_CODE`](https://docs.rs/crate/clap_builder/4.6.0/source/src/util/mod.rs#L26) |
| 1 | The command returned an error, including a failed startup step of `start` or a supervised task that returned an error. The error, a blank line and two lines pointing to the issue tracker go to stderr. | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268), [`zallet-core/src/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L84) |
| 1 | Configuration failure before the command ran (`err-config-file-not-found`, `err-config-file-invalid`, `err-config-backend-mismatch`, `err-init-cannot-find-home-dir`), printed by Abscissa as `error: <name> fatal error: …`. A configuration file that exists but cannot be read gives an I/O error that does not name the path. | [`abscissa_core 0.9.0` `src/application/exit.rs` § `fatal_error`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application/exit.rs#L7), [`zallet-core/src/application.rs` § `read_to_string`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L101) |
| 1 | Launcher failure, printed as `error: …`: a configuration file that is not valid TOML (prefixed with its path, before the backend parses it), an invalid `backend` value, or an operating-system error when starting the backend binary. These precede the backend, so they also apply to `--help` and `--version`. | [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278), [`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| 2 | Command-line usage error (clap). | [`clap_builder 4.6.0` `src/util/mod.rs` § `USAGE_CODE`](https://docs.rs/crate/clap_builder/4.6.0/source/src/util/mod.rs#L32) |
| 101 | `start`: a supervised task panicked or was aborted and the supervisor selected its join result. The supervisor's `.expect(...)` panics and the panic unwinds out of `main`; neither workspace sets a `panic` profile option, so the build unwinds. Derived from the source; see [Startup and supervision](startup-and-supervision.md#what-a-task-exit-means). | [`zallet-core/src/commands/start.rs` § `unexpected panic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L76) |

On Unix the launcher `exec`s the backend binary, so the codes above are the
process's. On other systems it forwards the child's code clamped to 0..=255,
and a child that ends without a code gives 1
([`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L232)). Because a
consensus-divergence shutdown exits 0, a service manager configured to restart
only on failure does not restart it (derived from the source).

## Backup

`zallet backup <DESTINATION>` snapshots the configured wallet database
(`database.wallet`, default `wallet.db`) with SQLite's Online Backup API. A
restore also needs the [encryption identity file](../glossary.md#encryption-identity-file),
which the backup excludes. It takes no datadir lock and opens the source read-only, so it runs
against a running or a stopped wallet
([`zallet-core/src/commands/backup.rs` § `BackupCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L100)).

1. A missing or zero-length database, or any error reading its metadata
   (for example a permission error), gives `err-backup-no-wallet`.
2. An existing directory as destination receives
   `zallet-wallet-backup-YYYYMMDD-HHMMSS.db` (UTC); any other path is used as
   given. An existing file is refused
   ([`zallet-core/src/commands/backup.rs` § `resolve_destination`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L169)).
3. The copy is written to `<destination>.partial` (`0600`), 4096 pages per step
   (`PAGES_PER_STEP`). A busy step is retried after 250 ms
   (`BUSY_RETRY_PAUSE`). The copy fails after a busy streak of 30 s
   (`MAX_BUSY_WAIT`; a step that makes progress resets it), or when the
   stepping loop still has work after 10 minutes (`MAX_BACKUP_DURATION`),
   because a write between steps restarts the copy. The 10-minute timer starts
   after the backup handle is created and is checked only after a step that
   did not complete; setup, the integrity check, syncing and publication are
   outside it. Neither limit bounds the whole command
   ([`zallet-core/src/commands/backup.rs` § `PAGES_PER_STEP`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L42)).
4. `PRAGMA quick_check` must return `ok`, or the copy is discarded
   (`err-backup-integrity`). An error executing the check is returned as is.
   Removing the discarded temporary file can itself fail
   ([`zallet-core/src/commands/backup.rs` § `quick_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L368)).
5. The file is synced and published under its final name with
   `Publish::NoClobber`. On Windows publication is one write-through
   `MoveFileExW` without replacement. On Unix it is an atomic no-replace
   rename where the platform and filesystem support it, else a create-new hard
   link, else a check that the destination is absent followed by an ordinary
   rename, in which a file created between the two is replaced. Unix then
   syncs the parent directory. A failure after publication gives
   `err-backup-post-publication`; the published file is complete and verified,
   but the `.partial` file can remain or the directory entry may not be durable.
   In the wallet build the command then prints a reminder naming the identity
   file
   ([`zallet-core/src/fs.rs` § `NoClobber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L376),
   [`zallet-core/src/fs.rs` § `publish_via_hard_link`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L696)).

![Deployment diagram. The default data directory on the Zallet host holds wallet.db, the identity file, an optional zallet.toml, a persistent .lock and a .cookie written only when the RPC server starts. Inside wallet.db, the account-level keys of a phrase and their discoverable chain activity are separated from local account identity, wallet-only history, imported items and migrated legacy Sapling accounts, and from encrypted mnemonic phrases. Edges show zallet backup writing a snapshot that the operator places back at database.wallet for Database::open; export-mnemonic writing an age-encrypted phrase that only a matching identity decrypts; import-mnemonic taking a plaintext phrase; z_recoveraccounts taking operator metadata and the local seed and fetching the birthday from zebrad; and the sync tasks reading zebrad's finalized state from a filesystem path and its non-finalized state over gRPC.](../diagrams/a14-recoverable-assets.svg)

*Figure A14-1. Where each asset lives and how it is restored. Omits: the
[zcashd](../glossary.md#zcashd) `wallet.dat` of a migrated wallet, which keeps whatever the importer
skipped, overridden paths, and SQLite journal files.*

| Asset | In a `zallet backup` file | Recoverable from a [mnemonic phrase](../glossary.md#mnemonic-phrase) | Source |
|---|---|---|---|
| Accounts at a [ZIP 32](../references.md#zip-32) account index of a phrase's seed, and the on-chain activity a rescan discovers for them | Yes | Yes: `import-mnemonic`, then `z_recoveraccounts` with the [seed fingerprint](../glossary.md#seed-fingerprint), [account index](../glossary.md#wallet-account), name and birthday for each account, then a rescan | [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `zip32_account_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L32) |
| The original account UUID, locally recorded transactions (including ones that expired unmined), and sent-note and [memo](../glossary.md#memo) data the chain cannot reproduce | Yes | No: account import assigns a fresh UUID, and a rewind keeps this data because the chain cannot supply it | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `account_uuid`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L518), [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `Do not delete sent notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5044) |
| Mnemonic phrases (encrypted to the configured recipients) | Yes | A phrase is its own root; `import-mnemonic` stores it again as a new record | [`zallet-core/src/commands/export_mnemonic.rs` § `ExportMnemonicCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/export_mnemonic.rs#L15) |
| [Standalone keys](../glossary.md#standalone-key), [legacy seeds](../glossary.md#legacy-seed) and the accounts of their keys, migrated [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account), imported addresses and viewing keys ([view-only accounts](../glossary.md#view-only-account)) | Yes | No command or method recreates them from a phrase. A child account's key derives from the phrase, but `z_recoveraccounts` takes no legacy address index. A [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) encodes the raw legacy seed, but Zallet does not extract it. Recoverable from a snapshot or by importing the original material again | [`zallet-core/i18n/en-US/zallet_core.ftl` § `cmd-confirm-backup-not-complete-backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L101) |
| Encryption identity file | No; only a reminder is printed | No: the built-in generator produces a random `X25519` key, not derived from any seed | [`zallet-core/src/commands/backup.rs` § `cmd-backup-identity-reminder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L155), [`zallet-core/src/commands/generate_encryption_identity.rs` § `generate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L27) |
| `zallet.toml` | No | No; `example-config` regenerates a skeleton | [`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159) |
| `.cookie` | No | Written afresh, replacing any old one, when the JSON-RPC server starts; not written when `rpc.bind` is empty | [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44) |
| `.lock` | No | Opened or created by each locking command; it normally persists | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |

The snapshot holds viewing keys in the clear and spending material (mnemonic
phrases, standalone keys, legacy seeds) as [age](../glossary.md#age-encryption)
ciphertext. Decrypting that ciphertext needs an identity that matches one of
its recipients, and the passphrase if the identity file is
passphrase-encrypted; a newly generated identity cannot decrypt it. In the
wallet build, `start` also refuses to run unless the configured identity file
exists (`err-init-identity-not-found`)
([`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216)).
The `export-mnemonic` warning text states that a phrase is not a complete
backup and still says "There is currently no complete backup RPC or command"
([`zallet-core/src/commands/export_mnemonic.rs` § `eprintln`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/export_mnemonic.rs#L85)).

## Restore as implemented

There is no restore command. Restoring is a sequence of operator steps that
the existing code paths support
([Backup and restore](../../guide/backup.md#restoring)).

- **From a backup.** With every process using the database stopped, a copy of
  the snapshot is placed at the `database.wallet` path, and a matching identity
  at `keystore.encryption_identity`. `Database::open` opens whatever file is at
  that path through SQLite and creates an empty wallet if there is none; it
  does not locate a backup. SQLite plays back a hot rollback journal that it
  finds beside that path when it opens the file for writing, so a snapshot
  placed over a database that was not shut down cleanly, with that database's
  journal files left beside it, can be modified by them. Placing the copy at a
  fresh path, or moving the previous database together with its journal files
  aside, avoids this; the verified backup itself stays untouched
  ([`libsqlite3-sys 0.35.0` `sqlite3/sqlite3.c` § `hasHotJournal`](https://docs.rs/crate/libsqlite3-sys/0.35.0/source/sqlite3/sqlite3.c#L63322)).
  At the next `start`, `Database::open` restricts the file (mode `0600` on
  Unix; on other systems only an existence and type check, so an existing
  restored file keeps its access control list), checks the minimum version and
  the network (see [Upgrade and rollback limits](#upgrade-and-rollback-limits)),
  and applies any newer migrations
  ([`zallet-core/src/components/database.rs` § `Database::open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66),
  [`zallet-core/src/fs.rs` § `restrict_existing_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L96)).
  The snapshot carries its [scan queue](../glossary.md#scan-queue). On start,
  sync reconciles it with the backend's tip, verifies the selected ranges and
  resumes scanning near the tip, while history recovery handles older ranges;
  a block hash that changed since the snapshot requires reorganization
  recovery, and an initialization scan can fail (derived from the source)
  ([`zallet-core/src/components/sync.rs` § `select_initial_scan_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L304),
  [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126)).
- **From a mnemonic phrase.**
  1. `generate-encryption-identity` (or an existing identity),
     `init-wallet-encryption`, and `import-mnemonic`, which takes the plaintext
     phrase and stores it as confirmed, so the
     [backup confirmation](../glossary.md#backup-confirmation) gate does not
     apply.
  2. A configuration with the intended network, the Zebra
     `[indexer.read_state_service]` section and `indexer.validator_address`,
     and one `rpc.bind` address: the default bind list is empty, and then
     `start` serves no JSON-RPC.
  3. `start`; if the identity file is passphrase-encrypted, `walletpassphrase`.
  4. `z_recoveraccounts` with the recorded name, seed fingerprint,
     [ZIP 32](../references.md#zip-32) account index and birthday height of
     each account. It checks the keystore lock first (-13), then needs a known
     wallet chain height (-28 "Wallet sync required" until the first chain tip
     is recorded; no summary is needed), validates every argument and fetches
     each birthday's chain state, checks backup confirmation (-18) and decrypts
     each seed, and only then imports the accounts.

     These inputs identify account-level accounts only. For a migrated
     [legacy Sapling child account](../glossary.md#legacy-sapling-child-account)
     they give the [legacy account](../glossary.md#legacy-account) at index
     `0x7FFFFFFF`, not the child, and an account of a
     [legacy seed](../glossary.md#legacy-seed) has no phrase to import. The
     funds of those accounts need a snapshot, or the original zcashd wallet or
     exported keys imported again ([Keystore](keystore.md#accounts-of-migrated-sapling-keys)).

  Each account is imported by its own `import_account_hd` call, in its own
  database transaction. A failure partway leaves the earlier accounts
  committed, returns an error, and skips the final key reload. A retry should
  list the accounts already present and request only the missing seed and
  index pairs, and a restart makes the scanner pick up committed accounts.
  Even on success the method logs a warning, and the accounts are not scanned
  until restart, if the sync engine has shut down
  ([`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `import_account_hd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L126),
  [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L139),
  [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `import_account_hd`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2159)).

## Repair commands

Both commands take the datadir lock and then call `Database::open`, so they
refuse to run while a `zallet start` on the same data directory holds the
lock. A process using the same database through another data directory is not
excluded (see [Locks](#locks)). Opening the database can itself modify it: it
creates a missing database, restricts its permissions, applies migrations and
records the running version
([Upgrade and rollback limits](#upgrade-and-rollback-limits)). Neither command
contacts the node.

### `repair truncate-wallet <MAX_HEIGHT>`

Makes one `WalletWrite::truncate_to_height(MAX_HEIGHT)` call and prints the
height actually reached
([`zallet-core/src/commands/repair/truncate_wallet.rs` § `truncate_to_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/truncate_wallet.rs#L22)).
In `zcash_client_sqlite`, in one transaction:

- The target is the highest height at or below `MAX_HEIGHT` that is in the
  `blocks` table and compatible with every pool's
  [note commitment tree](../glossary.md#note-commitment-tree). If none
  qualifies the command fails with `RequestedRewindInvalid`, which reports a
  safe rewind height or that none could be determined. Unlike the sync engine,
  the command does not retry at that height
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574)).
- Above the target, blocks are deleted, transactions become unmined (rows are
  kept), and the scan queue is trimmed. Each pool's tree receives the action
  its checkpoints require: truncation at a checkpoint at the target, no change
  when it retains no checkpoint above the target, or a reset to its retained
  completed-subtree roots
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `TreeTruncation`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4655)).
  Sent and received notes are kept. [Data model](data-model.md) lists the
  tables the [wallet rewind](../glossary.md#wallet-rewind) touches.

The rewind preserves a scan queue; the next `start` reconciles it with the
backend's tip as described under [Restore as implemented](#restore-as-implemented).

### `repair check-witnesses [--queue-rescan]`

Calls `check_witnesses()`, which, in one transaction, takes the wallet's known
chain height, selects the unspent notes eligible at that height, and for each
tries to build a witness at checkpoint depth zero of its pool's tree: the
latest retained [tree checkpoint](../glossary.md#tree-checkpoint), which need not be the anchor a later spend uses.
A missing subtree (`TreeIncomplete`) adds the block ranges that cover it;
any other tree error aborts the command
([`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `check_witnesses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1325),
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `check_witnesses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L857)).
With no known chain height it returns no ranges; with one but no
[wallet birthday](../glossary.md#wallet-birthday) it fails with `AccountUnknown`.

The command prints one `start..end` line per range. With `--queue-rescan` it
then calls `queue_rescans(ranges, ScanPriority::Verify)` in a separate
transaction and logs `Queued <n> range(s)` on success; the printed ranges
alone do not show that the write committed, the exit status does. Without the
flag nothing is queued, but `Database::open` may still have modified the
database
([`zallet-core/src/commands/repair/check_witnesses.rs` § `check_witnesses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L22)).

Empty output does not certify the anchor of a particular spend. The check
examines only the wallet's own notes, so it cannot detect a tree that
disagrees with the chain at positions where the wallet holds no note. The help
text directs a tree conflict to `truncate-wallet`
([`zallet-core/src/cli.rs` § `CheckWitnessesCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L426)).

## Upgrade and rollback limits

`Database::open` applies these rules to an existing, non-empty wallet database
before any migration
([`zallet-core/src/components/database.rs` § `verify_existing_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L240)):

1. The latest row of `ext_zallet_db_version_metadata` must be a SemVer version
   at or above `MIN_COMPATIBLE_ZALLET_VERSION` = `0.1.0-alpha.4`. A lower
   version, a missing row, and every error from the version query (a missing
   table, an unreadable file, a value of the wrong type) give
   `err-init-db-incompatible-alpha`; a string that is not SemVer gives
   `err-init-db-invalid-zallet-version`. The message therefore does not by
   itself show that the wallet is obsolete
   ([`zallet-core/src/components/database.rs` § `verify_alpha_db_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L276),
   [`zallet-core/src/components/database.rs` § `latest_recorded_zallet_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L290)).
2. The network recorded in `ext_zallet_db_wallet_metadata` must equal
   `consensus.network`, or `err-init-config-db-mismatch`.

It then runs `WalletMigrator::init_or_migrate` with the Zallet-owned
migrations, and appends a row `(version, git revision, clean, time)` when the
latest row differs from the running build
([`zallet-core/src/components/database.rs` § `ext_zallet_db_version_metadata`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L148)).
[Data model](data-model.md) describes the
[schema migrations](../glossary.md#schema-migration).

Limits, derived from the source at the baseline:

- **Upgrade is one-way in the code.** The database-open path runs forward
  migrations only, and Zallet provides no command to reverse them (one unit
  test calls a migration's `down`).
- **No newer-version check.** The version check is a lower bound only.
  `schemerz` applies the registered migrations that are not yet applied and
  does not look for applied migrations it does not know
  ([`schemerz 0.3.0` `src/lib.rs` § `up`](https://docs.rs/crate/schemerz/0.3.0/source/src/lib.rs#L344)).
  This does not establish that an older binary can open a newer database:
  the older `zcash_client_sqlite` also reads and decodes the stored viewing
  keys before it migrates
  ([`zcash_client_sqlite 0.23.0` `src/wallet/init.rs` § `verify_network_compatibility`](https://docs.rs/crate/zcash_client_sqlite/0.23.0/source/src/wallet/init.rs#L626)),
  and a binary records its version row only after initialization succeeds.
  The beta.5 changelog states that 0.1.0-beta.4 and earlier cannot open the
  database once beta.5 has migrated it; rolling back across that change means
  restoring a backup taken with the earlier release
  ([Operating Zallet](../../operations/README.md#shutdown-and-upgrades)).
- **Interrupted first initialization.** The migrations commit before the
  version row is written in its own statement. On first initialization, a
  stop after any migration has committed and before the version row is
  written leaves a file that every later open rejects with
  `err-init-db-incompatible-alpha` before migrating. An existing database
  keeps its previous version row, and the next open skips the migrations
  already recorded.
- **Network is permanent.** A wallet database cannot change network; the
  remedy is another data directory.

## Symptom table

![Activity diagram. From the symptom, a switch on where it appears: start exits before serving, start exits after running, a JSON-RPC error, or a spend failing for a missing witness. Before serving, the full stderr error block is read and the message selects the branch: lock held, configuration or Zebra deployment, incompatible consensus, network mismatch, or version or read failure of the database. After running, the selected task's result is read: a consensus-divergence warning with exit 0, WalletTreeDiverged, WalletDivergedBelowBirthday, a signal, or another error. RPC errors split into -10, -2 and -28, the last by method and message. The missing-witness branch stops Zallet, runs repair check-witnesses, inspects the result, and restarts.](../diagrams/a14-diagnosis.svg)

*Figure A14-2. Diagnostic decision tree. Omits: keystore errors (locked
wallet, missing recipients, unconfirmed backup), launcher errors, and the
backup command's own errors, which the table below lists.*

Message text is quoted from `zallet-core/i18n/en-US/zallet_core.ftl` or from
the code; `{…}` marks a substituted value. A command error prints the
message, a blank line and two lines pointing to the issue tracker; the
underlying error is the text above them. JSON-RPC rows give the wire code.
The RPC codes for keystore states are derived from the source at the
baseline; [Keystore](keystore.md#behaviour-while-locked) lists them per method.

| Symptom | Message | Cause | Remedy | Source |
|---|---|---|---|---|
| Any locking command exits 1 | `err-init-zallet-already-running` "Cannot obtain a lock on data directory {datadir}. zallet is probably already running." | Another process holds `.lock` | Stop the other process | [`commands.rs` § `err-init-zallet-already-running`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L92) |
| Any locking command or `Database::open` exits 1 | `err-init-failed-to-restrict-permissions` "Failed to restrict permissions on {path}: {error}" | The data directory is missing or not a directory, or the database path cannot be created or restricted (for example a missing parent, or a directory at that path) | Read the path and the operating-system error; create the data directory only if it is missing | [`commands.rs` § `err-init-failed-to-restrict-permissions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L63), [`database.rs` § `err-init-failed-to-restrict-permissions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L90) |
| Launcher exits 1 | "error: {path}: failed to parse config file: {error}"; "error: {path}: invalid `backend` value …" | The configuration file is not valid TOML, or `backend` is not a string naming a backend | Correct the file | [`main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| Launcher exits 1 | "error: failed to run the backend binary `…`: {os error}", optionally followed by the `zallet-*` binaries found beside the launcher | The operating system could not start `zallet-<backend>`: absent beside the launcher and on `PATH`, not executable, or another error | Read the operating-system error; install the backend binary or correct its permissions | [`main.rs` § `report_spawn_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L244) |
| Exit 1 before the command | `err-config-file-not-found` "Configuration file at {path} does not exist." | Explicit `--config` names a missing file | Correct the path | [`application.rs` § `err-config-file-not-found`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L94) |
| Exit 1 before the command | `err-config-file-invalid` "Failed to parse configuration file at {path}: {error}" | Unknown key, wrong type, or a required value missing (a TOML syntax error is reported first by the launcher) | Correct the file | [`application.rs` § `err-config-file-invalid`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L105) |
| Exit 1 before the command | `err-config-backend-mismatch` | A backend binary run directly against a file naming another backend | Run the launcher | [`application.rs` § `err-config-backend-mismatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L168) |
| `start` exits 1 | "the zebra-state backend requires an [indexer.read_state_service] config section"; "indexer.validator_address is required" | Section or key absent | Add it | [`chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| `start` exits 1 | `failed to resolve indexer.read_state_service.grpc_address …`; `… resolved to no IP addresses` | The gRPC address does not resolve | Correct `grpc_address` or name resolution | [`read_state.rs` § `ResolveGrpcAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L58) |
| `start` exits 1 | "failed to read the zebra-state database version at '…'"; "no zebra-state v{major} database found under '…'" | The state path cannot be inspected; or no state database of the pinned `zebra-state` format is there | Correct `zebra_state_path` or its access, or align the zebrad and `zebra-state` versions | [`read_state.rs` § `DatabaseMissing`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L74) |
| `start` exits 1 | `err-init-incompatible-consensus`, listing each upgrade with the node's and this build's activation heights | An upgrade this build cannot interpret, or an upgrade scheduled at different heights or on one side only, already in effect at the node tip | Compare the listed heights; align `consensus.network` and the activation schedule (on regtest, `consensus.regtest_nuparams` and the node's); upgrade the component whose rules differ | [`chain.rs` § `err-init-incompatible-consensus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L542) |
| Warning at start, later exit 0 | `warn-init-pending-incompatible-consensus`, then `warn-init-consensus-divergence-reached` | The same kind of incompatibility, with a future divergence height | As above, before that height | [`chain.rs` § `warn-init-pending-incompatible-consensus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L551) |
| Command opening the database exits 1 | `err-init-config-db-mismatch` | `consensus.network` differs from the network recorded in the wallet database | Restore the setting, or use another data directory | [`database.rs` § `err-init-config-db-mismatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L267) |
| Command opening the database exits 1 | `err-init-db-incompatible-alpha` | Latest version row below `0.1.0-alpha.4` or missing, or the version query failed | Preserve the database. Check the configured `database.wallet` path, that SQLite can read the file, and its latest `ext_zallet_db_version_metadata` row. If the wallet is confirmed obsolete, use a compatible backup or a new data directory | [`database.rs` § `latest_recorded_zallet_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L290) |
| Command opening the database exits 1 | `err-init-db-invalid-zallet-version` | The latest version row is not SemVer | Preserve the database and inspect the row | [`database.rs` § `invalid_zallet_version_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L310) |
| Keystore command or `start` exits 1 | `err-init-identity-not-found` "Encryption identity file could not be located at {path}. …" | Identity file missing (for `start`, the database was already created or migrated) | Restore the identity, or generate one for a new wallet | [`keystore.rs` § `err-init-identity-not-found`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L224) |
| Key operation fails | `err-keystore-missing-recipients` "The wallet has not been set up to store key material securely." with "Have you run '…'?" | `init-wallet-encryption` not run | Run it | [`zallet_core.ftl` § `err-keystore-missing-recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L294) |
| `z_getnewaccount`, `z_recoveraccounts`, `z_exportkey`, `z_exportviewingkey` return -13 | `Error: Please enter the wallet passphrase with walletpassphrase first.` | Passphrase-encrypted identity not unlocked | `walletpassphrase` | [`utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64) |
| `z_sendmany`, `z_sendfromaccount`, `z_shieldcoinbase`, `signmessage` return -20 | The keystore error as text: the error kind, "Wallet is locked" (`err-wallet-locked`), and the issue-tracker lines | Passphrase-encrypted identity not unlocked. The handlers intend -13 but compare the error's full text with "Wallet is locked", which does not match at the baseline | `walletpassphrase` | [`keystore.rs` § `decrypt_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L921), [`z_send_many.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L205) |
| `z_getnewaccount`, `z_recoveraccounts`, `z_getaddressforaccount` return -18 | `Error: Please acknowledge that you have backed up the wallet's emergency recovery phrase by using the zallet confirm-backup command first.` | The seed is not recorded as backed up while `keystore.require_backup` is in effect: a generated or migrated phrase that is not confirmed, or, for `z_getaddressforaccount`, an account of a [legacy seed](../glossary.md#legacy-seed), which `confirm-backup` cannot confirm | For a phrase, stop `zallet start` (the command takes the datadir lock), run `zallet confirm-backup`, with `--seedfp` when the wallet holds several phrases; or, the only way for a legacy seed, set `keystore.require_backup = false` | [`utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L81) |
| `start` exits 1 | "Only one RPC bind address is supported (for now)" | `rpc.bind` lists more than one address; checked before the loopback policy | Configure exactly one address | [`json_rpc.rs` § `Only one RPC bind address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L87) |
| `start` exits 1 | `err-init-rpc-bind-not-loopback` | A single non-loopback `rpc.bind` without `rpc.allow_insecure_remote_bind` | Bind to loopback, or set `rpc.allow_insecure_remote_bind` | [`json_rpc.rs` § `err-init-rpc-bind-not-loopback`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L101) |
| `start` exits 1 | `err-init-rpc-auth-invalid`, `err-init-rpc-auth-cookie-user-reserved` | An `[[rpc.auth]]` entry that parses but fails validation (for example an empty password), or user `__cookie__`. Checked only when `rpc.bind` is set; an entry that does not deserialize fails earlier with `err-config-file-invalid` | Correct the entry | [`server.rs` § `err-init-rpc-auth-cookie-user-reserved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L79) |
| `zallet rpc` fails | "No JSON-RPC port is available." (`err-rpc-cli-no-server`) | `rpc.bind` is empty in the configuration the client reads. `zallet rpc help` is answered locally and does not need a server | Set `rpc.bind` | [`rpc_cli.rs` § `WalletHasNoRpcServer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L105) |
| Warning at start | `warn-config-unused`, `warn-config-deprecated-ignored` | A key with no effect is set | Remove it ([keys with no effect](cli-and-config.md#keys-accepted-with-no-effect)) | [`start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| Gated method returns -10 | "Wallet is still catching up …" | `CatchingUp`. A wallet with no account has no fully scanned height and stays `CatchingUp` | Wait and check `getwalletstatus`; if the wallet has no account, create or recover one | [`status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L126) |
| Gated method returns -2 | "Wallet is recovering from a chain reorganization (rolled back to {h}) …" | A rewind succeeded (reorganization or tree recovery) and the wallet has not yet resynced | Wait; the log gives the actual rewind height | same |
| Method returns -28 | depends on the method | See the [-28 table](#sync-gate) | Read the method and message: balance methods need a wallet summary; account recovery and `z_getnotescount` need only a known chain height; `z_getnewaccount` can ask for a retry once the node catches up; `getwalletstatus` reports an unavailable backend | [`get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173) |
| `start` exits 1 after running | `WalletTreeDiverged` text | Steady-state tree recovery gave up | If a checkpoint below `rolled_back_to` and at or above the birthday exists, stop Zallet, run `zallet repair truncate-wallet` with a lower height and check the height it prints; otherwise use the next row's remedy | [`error.rs` § `WalletTreeDiverged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L52) |
| `start` exits 1 after running | `WalletDivergedBelowBirthday` text | No common ancestor found from the wallet's stored block hashes; the displayed height can be the missing predecessor of a conflicting block | None implemented. Preserve the database and a matching identity; check the configured network and node and the wallet's block metadata; prefer a known-good snapshot; rebuilding from phrases recovers only the accounts those phrases and the operator's records cover | [`error.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L47) |
| `backup` exits 1 | `err-backup-no-wallet` | The configured database is missing or empty, or its metadata cannot be read | Check `database.wallet` and its access | [`zallet_core.ftl` § `err-backup-no-wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L331) |
| `backup` exits 1 | `err-backup-needs-recovery` | The database has a hot journal or write-ahead log needing recovery, which the read-only connection cannot apply | Start the original wallet once and stop it cleanly, then retry | [`zallet_core.ftl` § `err-backup-needs-recovery`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L327) |
| `backup` exits 1 | `err-backup-partial-in-the-way` | `<destination>.partial` exists | Check that no backup to that destination is running before removing it | [`zallet_core.ftl` § `err-backup-partial-in-the-way`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L336) |
| `backup` exits 1 | `err-backup-destination-exists`, `-timestamp-collision`, `-source-busy`, `-not-completing`, `-integrity`, `-cannot-create`; or a SQLite error passed through | See each message; several describe the failure without an action | Act on the message | [`zallet_core.ftl` § `err-backup-cannot-create`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L321) |
| `backup` exits 1 after writing | `err-backup-post-publication` | A step after publication failed | Keep the published file, which is complete and verified; inspect the filesystem error, and remove a leftover `.partial` only when no backup is running | [`zallet_core.ftl` § `err-backup-post-publication`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L340) |

## Open questions

- The beta.5 changelog and [Operating Zallet](../../operations/README.md#shutdown-and-upgrades)
  state that 0.1.0-beta.4 and earlier cannot open a database once beta.5 has
  migrated it. Neither Zallet nor `schemerz` checks for a newer database; which
  step of an older binary's open fails was not established, and no older
  binary was run.
- Exit code 0 on a consensus-divergence shutdown is derived from control flow;
  no test asserts it, and whether it is intended for service managers is not
  recorded.
- `z_sendfromaccount` and `pczt_sign` are not gated by the sync status, unlike
  `z_sendmany` and `pczt_create`. The rationale is not recorded.
- Exit code 101 after a supervised-task panic is derived from the source and
  the standard library's behaviour; no test asserts it.

## References

- [zcash_client_sqlite](../references.md#zcash_client_sqlite)
- [schemerz](../references.md#schemerz)
- [rusqlite](../references.md#rusqlite)
- [abscissa_core](../references.md#abscissa_core)
- [age](../references.md#age)
- [ZIP 32](../references.md#zip-32)
- [zebra-state](../references.md#zebra-state)
- [JSON-RPC](../references.md#json-rpc)
- [UML](../references.md#uml)
- [PlantUML](../references.md#plantuml)
- [arc42](../references.md#arc42)
