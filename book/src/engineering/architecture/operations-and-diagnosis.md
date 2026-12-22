# Operations and diagnosis

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Operator procedures: [Operating Zallet](../../operations/README.md),
[Backup and restore](../../guide/backup.md),
[Troubleshooting](../../troubleshooting.md) and the
[repair tools](../../cli/repair/README.md).

## Status surfaces

| State | Surface |
|---|---|
| Sync | `getwalletstatus`, the error codes of the gated methods, the log on stderr |
| [Keystore lock](../glossary.md#keystore-lock) | `unlocked_until` of `getwalletinfo` ([`zallet-core/src/components/json_rpc/methods/get_wallet_info.rs` § `unlocked_until`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_info.rs#L113)) |
| [Asynchronous operations](../glossary.md#asynchronous-operation) | `z_getoperationstatus`, and `z_getoperationresult`, which removes the completed entries it returns; see [JSON-RPC](json-rpc.md#asynchronous-operations) |

The default build has no metrics endpoint and no status file.

### `getwalletstatus`

`getwalletstatus` exists in both builds. It reads the node tip from a fresh
[chain snapshot](../glossary.md#chain-view), the wallet's state from the
database, and `locked` from the [sync engine](../glossary.md#sync-engine)'s status channel
([`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L96)).

| Field | Meaning | Source in code | Absent when |
|---|---|---|---|
| `node_tip` `{blockhash, height}` | The tip of the backend's chain snapshot. With the Zebra backend this is the read-state service's tip, which can lag zebrad. | `chain.snapshot().tip()` | Never absent. If the chain cannot be read, the method fails with `InWarmup` (-28). |
| `wallet_tip` `{blockhash, height}` | The wallet's known [chain height](data-model.md#heights-the-wallet-derives), with the block metadata stored at exactly that height. | `chain_height`, `block_metadata` | The wallet has no known chain height, or no block metadata at that height (lower scanned blocks are not used instead). Then `fully_synced_height` and `sync_work_remaining` are absent too. |
| `fully_synced_height` | The fully scanned height. | `block_fully_scanned` | Nothing is fully scanned: no account or birthday, or a recovered wallet that is still scanning the region near the tip. |
| `sync_work_remaining` `{unscanned_blocks, progress{numerator, denominator}}` | Blocks in suggested scan ranges, and scan progress plus recovery progress. | `suggest_scan_ranges`, `get_wallet_summary(ConfirmationsPolicy::MIN)` | No unscanned blocks and progress complete, or no wallet summary. |
| `locked` | `true` unless the [sync status](../glossary.md#sync-status) is `Synced`. | `SyncStatusReader::status` | Never absent. |

Source:
[`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `status_data`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L131),
[`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `sync_work_remaining`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L176),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712),
[`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204).

The backend snapshot, the database and the status channel are read one after
another, so one response can straddle a sync update.

`locked` predicts the [sync gate](#sync-gate) only. It can be `false` with
scan work outstanding, or `true` when `wallet_tip` equals `node_tip`, for
example while [history recovery](../glossary.md#history-recovery) backfills
below the [sync boundary](../glossary.md#sync-boundary). A locked wallet can
omit `sync_work_remaining` or have a fully scanned height equal to the node
tip. [Sync status and the sync gate](sync-engine.md#sync-status-and-the-sync-gate)
gives the derivation.

### Sync gate

[Sync status and the sync gate](sync-engine.md#sync-status-and-the-sync-gate)
gives the derivation of the [sync status](../glossary.md#sync-status), and
[The sync gate](json-rpc.md#the-sync-gate) the nine gated methods and the
results -10 and -2. A separate
[warm-up error](../glossary.md#rpc-warm-up), `InWarmup` (-28), has causes that
depend on the method:

| Method | Message | Cause | Source |
|---|---|---|---|
| `z_getbalances`, `z_getbalanceforaccount` | "Wallet sync required" | [`get_wallet_summary`](data-model.md#get_wallet_summary-and-the-balance-buckets) returns `None`. | [`get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173) |
| `z_getnotescount`, `z_getnewaccount`, `z_recoveraccounts` | "Wallet sync required" | The wallet has no known chain height (`chain_height` returns `None`). A wallet with no account can already have one. | [`recover_accounts.rs` § `chain_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L76) |
| `z_getnewaccount` | "Wallet has scanned block {scanned}, past birthday {b} chosen from chain tip {tip}; retry once the node has caught up with the wallet" | The wallet scanned past the chosen birthday on every attempt. | [`get_new_account.rs` § `ScannedPastBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L179) |
| `getwalletstatus` | the backend's error text | The chain snapshot or its tip cannot be read. | [`get_wallet_status.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L105) |

### Logs

[Cross-cutting concerns](crosscutting.md#logging-and-tracing) describes the
subscriber, the filter and what the log can contain. At the default level,
these lines mark the milestones of `zallet start`, in order:

| Line | Meaning | Source |
|---|---|---|
| `Loading configuration` with `config=<path>` | Resolved configuration path, logged even when no file exists. | [`zallet-core/src/commands.rs` § `Loading configuration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L240) |
| `Backing full node consensus rules are compatible with this Zallet build` | The [consensus compatibility check](../glossary.md#consensus-compatibility-check) passed. | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| `Creating empty database` or `Applying latest database migrations` | `Database::open` found no database (or an empty file), or an existing one. | [`zallet-core/src/components/database.rs` § `Applying latest database migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L113) |
| ``Configure `rpc.bind` to start the RPC server`` (warning) | `rpc.bind` is empty; no JSON-RPC server starts and no `.cookie` is written. A `.cookie` left by an earlier run stays (see [Locks](#locks)). | [`zallet-core/src/components/json_rpc.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `Opened RPC endpoint at <addr>` | The JSON-RPC server bound its address. | [`zallet-core/src/components/json_rpc/server.rs` § `Opened RPC endpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L117) |
| `Spawned Zallet tasks` | The supervisor received the handles of its tasks, including any [placeholder tasks](startup-and-supervision.md#supervised-tasks). | [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |

Then one of two shutdown paths:

| Line | Meaning | Source |
|---|---|---|
| `<task> task exited`, then `An ongoing Zallet task exited; cancelling the remaining tasks` | One supervised task ended; the process is stopping. The first line carries that task's result. When the result is `Ok`, `Shutting down Zallet` follows. | [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |
| `Received SIGINT` or `Received SIGTERM`, `starting shutdown`; then `Shutting down Zallet` | Signal-initiated shutdown. | [`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289), [`zallet-core/src/commands/start.rs` § `Shutting down Zallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L248) |

[Startup and supervision](startup-and-supervision.md) describes the start
sequence and the supervised tasks.

## Locks

| Lock | Protects | Taken by | Source |
|---|---|---|---|
| Datadir lock: advisory, non-blocking, on `<datadir>/.lock`, taken with [`fmutex`](https://docs.rs/fmutex/0.3.0/fmutex/) (`flock` on Unix, `LockFileEx` on Windows) | Exclusion between locking commands that use the same data directory. `database.wallet` resolves independently of the data directory and can be absolute, so two data directories naming one database do not share the lock | The commands with Lock = yes in the [command table](cli-and-config.md#command-table), for their whole run; `backup` takes none | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |
| [Sync gate](sync-engine.md#sync-status-and-the-sync-gate) | Balance and spend methods from an incomplete or rolling-back view | Written by the sync tasks, read by the JSON-RPC methods | [`zallet-core/src/components/sync/status.rs` § `SyncStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L28) |
| [Keystore lock](keystore.md#lock-state) | Spending key material, when the identity file is passphrase-encrypted | `walletpassphrase` and `walletlock` | [`zallet-core/src/components/keystore.rs` § `relock_task`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L202) |
| [Connection pool slot](data-model.md#the-connection-pool), waited for without a time limit | Number of open connections | Every database user in the process | [`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224) |
| [In-process read/write lock](data-model.md#dbconnection-and-the-write-lock), no time limit | Serializes wallet writes within the process | Every database user in the process | [`zallet-core/src/components/database/connection.rs` § `with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L195) |
| SQLite file locks, with [`rusqlite`'s default busy timeout](https://docs.rs/rusqlite/0.37.0/rusqlite/struct.Connection.html#method.busy_timeout). `backup` disables the timeout on both of its connections and retries each step itself | Each database transaction; `backup` holds the read lock for each 4096-page step | The connection pool; `backup` | [`zallet-core/src/commands/backup.rs` § `busy_timeout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L313) |
| `<backup>.partial`, created exclusively | Concurrent backups to one destination | `backup` | [`zallet-core/src/commands/backup.rs` § `PARTIAL_SUFFIX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L211) |

The waits for a pool slot and for the in-process lock are independent of the
SQLite busy timeout; a stalled operation can be waiting on any of the three.

Neither leftover file indicates a running process. `.lock` persists after
every run and does not block the next start, because ownership is the kernel
lock. A `.cookie` stays behind after a crash, or when `CookieGuard` fails to
delete it at shutdown, which only logs `Failed to remove cookie file <path>`;
the next start with `rpc.bind` set replaces it
([`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L22)).

Offline repair requires that every process writing the target database is
stopped, whichever data directory it uses.

## Node compatibility failures

`zallet start` builds the backend and runs the consensus compatibility check
before it opens the wallet database, so every failure in this section leaves
`wallet.db` untouched
([Startup and supervision](startup-and-supervision.md#order-of-run_with_config)).
[Construction](chain-interface.md#construction) gives the order of the
backend's own checks, and the [symptom table](#symptom-table) the message of
each.

The first request to zebrad's JSON-RPC endpoint is `getblockchaininfo`, sent
by the consensus compatibility check, so an unreachable endpoint or wrong
credentials fail `start` at that step
([`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154)).

An incompatibility active at the node tip refuses startup with exit code 1. A
future one only warns, and [steady-state sync](../glossary.md#steady-state-sync) normally stops at the reported
[shutdown height](../glossary.md#shutdown-height) with exit code 0; a failure
to fetch or decode the block at that height exits with code 1 instead
([Shutdown height](sync-engine.md#shutdown-height)). The diagnostic gives, for
each listed upgrade, its branch ID and the activation height on each side
([Result](chain-interface.md#result);
[`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517)).

## Incomplete scans

While the scan lags by more than `sync.lock_threshold`, `getwalletstatus`
typically shows `locked: true`, `fully_synced_height` far below
`node_tip.height` or absent, and `sync_work_remaining` present. This is normal
during the first sync and after a long stop.

[Tree divergence and the recovery ladder](sync-engine.md#tree-divergence-and-the-recovery-ladder)
and [Fork location](sync-engine.md#fork-location) describe the paths that
produce these conditions:

| Condition | How it shows | Notes | Source |
|---|---|---|---|
| Steady-state [tree divergence](../glossary.md#tree-divergence) that the [tree recovery ladder](../glossary.md#tree-recovery-ladder) resolves | A warning naming the attempt; -2 from gated methods from each successful rewind until the wallet has resynced | An ordinary reorganization also gives the rewind and the -2. The log gives the height actually reached | [`zallet-core/src/components/sync.rs` § `recover_from_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L741) |
| Tree divergence during the initial scan or history recovery | Initial scan: `start` exits 1. History recovery: delayed retries of the range (`TREE_DIVERGENCE_RETRIES`), then exit 1 | Neither path rewinds or enters `Recovering` | [`zallet-core/src/components/sync.rs` § `TREE_DIVERGENCE_RETRIES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L565), [`zallet-core/src/components/sync.rs` § `initialize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L328) |
| Steady-state recovery that gives up (`WalletTreeDiverged`) | `start` exits 1 with "the wallet's note commitment tree diverges from the chain's (first seen at height {observed_at}); rolling back as far as {rolled_back_to} did not resolve it. Rewind the wallet further and let it rescan, with `zallet repair truncate-wallet <height>` for a height between {birthday} and {rolled_back_to}" | `rolled_back_to` is where the wallet stopped | [`zallet-core/src/components/sync/error.rs` § `WalletTreeDiverged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L52) |
| No common ancestor found (`WalletDivergedBelowBirthday`) | `start` exits 1 with `the wallet's chain history diverges from the best chain below its birthday (height {birthday}); cannot continue syncing` | The displayed "birthday" can be the height of missing predecessor metadata, so the message does not establish that the chain diverged below the birthday. No repair command handles this case | [`zallet-core/src/components/sync.rs` § `step_back_to_best_chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L791), [`zallet-core/src/components/sync.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L909), [`zallet-core/src/components/sync/error.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L47) |

A note whose witness cannot be built does not change the status; a spend that
selects it fails. `zallet repair check-witnesses` reports some of these cases
(see [Repair commands](#repair-commands)).

## Exit codes

| Code | Cause | Source |
|---|---|---|
| 0 | The command returned `Ok`, or a supervised task of `start` returned `Ok(())`. | [`abscissa_core 0.9.0` `src/application.rs` § `shutdown`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L161), [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50) |
| 0 | A [signal](startup-and-supervision.md#signals) ended the command. | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268) |
| 0 | `--help`, `--version`, handled by the [backend binary](../glossary.md#backend-binary) after the [launcher](../glossary.md#launcher) has dispatched to it. | [`clap_builder 4.6.0` `src/util/mod.rs` § `SUCCESS_CODE`](https://docs.rs/crate/clap_builder/4.6.0/source/src/util/mod.rs#L26) |
| 1 | The command or a supervised task of `start` returned an error. The error and the [issue-tracker footer](crosscutting.md#from-an-error-to-a-message) go to stderr. | [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268), [`zallet-core/src/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L84) |
| 1 | [Configuration failure](cli-and-config.md#configuration-loading) before the command ran (`err-config-file-not-found`, `err-config-file-invalid`, `err-config-backend-mismatch`, `err-init-cannot-find-home-dir`), printed by Abscissa as `error: <name> fatal error: …`. A configuration file that exists but cannot be read gives an I/O error that does not name the path. | [`abscissa_core 0.9.0` `src/application/exit.rs` § `fatal_error`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application/exit.rs#L7), [`zallet-core/src/application.rs` § `read_to_string`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L101) |
| 1 | [Launcher failure](startup-and-supervision.md#launcher-dispatch), printed as `error: …`. It precedes the backend, so it also applies to `--help` and `--version`. | [`zallet/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L278) |
| 2 | Command-line usage error. | [`clap_builder 4.6.0` `src/util/mod.rs` § `USAGE_CODE`](https://docs.rs/crate/clap_builder/4.6.0/source/src/util/mod.rs#L32) |
| 101 | `start`: the supervisor selected the join result of a task that panicked or was aborted, and unwinding completed (derived from the source; see [Startup and supervision](startup-and-supervision.md#what-a-task-exit-means)). | [`zallet-core/src/commands/start.rs` § `unexpected panic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L76) |

A consensus-divergence shutdown reports success to the service manager
(derived from the source).

## Backup

`zallet backup <DESTINATION>` snapshots the configured wallet database
(`database.wallet`, default `wallet.db`) with the
[SQLite Online Backup API](https://www.sqlite.org/backup.html). It takes no
datadir lock and opens the source read-only, so it runs against a running or a
stopped wallet. It does not copy the [encryption identity file](../glossary.md#encryption-identity-file), which a
restore also needs ([`zallet-core/src/commands/backup.rs` § `BackupCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L100)).

1. A missing or zero-length database, or any error reading its metadata, gives
   `err-backup-no-wallet`.
2. An existing directory as destination receives
   `zallet-wallet-backup-YYYYMMDD-HHMMSS.db` (UTC); any other path is used as
   given. An existing file is refused
   ([`zallet-core/src/commands/backup.rs` § `resolve_destination`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L169)).
3. The copy is written to `<destination>.partial` (`0600`), 4096 pages per step
   (`PAGES_PER_STEP`). An existing `.partial` file, from a concurrent or an
   interrupted backup, is refused with `err-backup-partial-in-the-way`
   ([`zallet-core/src/commands/backup.rs` § `PARTIAL_SUFFIX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L211)).
   A busy step is retried after 250 ms
   (`BUSY_RETRY_PAUSE`). The copy fails after a busy streak of 30 s
   (`MAX_BUSY_WAIT`; a step that makes progress resets it), or when the
   stepping loop still has work after 10 minutes (`MAX_BACKUP_DURATION`), which
   [restarts by concurrent writes](https://www.sqlite.org/backup.html) can
   cause. The 10-minute clock starts after `Backup::new` succeeds and is checked
   only after a step that does not complete the copy, so a step that returns
   `Done` wins even past the deadline. Setup, the integrity check, the file sync
   and publication are outside both limits
   ([`zallet-core/src/commands/backup.rs` § `PAGES_PER_STEP`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L42),
   [`zallet-core/src/commands/backup.rs` § `Backup::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L318)).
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
   In the [wallet build](../glossary.md#wallet-build) the command then prints a reminder naming the identity
   file
   ([`zallet-core/src/fs.rs` § `NoClobber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L376),
   [`zallet-core/src/fs.rs` § `publish_via_hard_link`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L696)).

![Deployment diagram. The default data directory on the Zallet host holds wallet.db, the identity file, an optional zallet.toml, a persistent .lock and a .cookie written only when the RPC server starts. Inside wallet.db, the account-level keys of a phrase and their discoverable chain activity are separated from local account identity, wallet-only history, imported items and migrated legacy Sapling accounts, and from encrypted mnemonic phrases. Edges show zallet backup writing a snapshot that the operator places back at database.wallet for Database::open; export-mnemonic writing an age-encrypted phrase that only a matching identity decrypts; import-mnemonic taking a plaintext phrase; z_recoveraccounts taking operator metadata and the local seed and fetching the birthday from zebrad; and the sync tasks reading zebrad's finalized state from a filesystem path and its non-finalized state over gRPC.](../diagrams/a14-recoverable-assets.svg)

*Figure A14-1. Where each asset lives and how it is restored. Omits: the
zcashd `wallet.dat` of a migrated wallet, which keeps whatever the importer
skipped, overridden paths, and SQLite journal files.*

| Asset | In a `zallet backup` file | Recoverable from a mnemonic phrase | Source |
|---|---|---|---|
| Accounts at a ZIP 32 account index of a phrase's seed, and the on-chain activity a rescan discovers for them | Yes | Yes: `import-mnemonic`, then `z_recoveraccounts` with the seed fingerprint, account index, name and birthday for each account, then a rescan | [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `zip32_account_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L32) |
| The original account UUID, locally recorded transactions (including ones that expired unmined), and sent-note and memo data the chain cannot reproduce | Yes | No: account import assigns a fresh UUID | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `account_uuid`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L518), [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `Do not delete sent notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5044) |
| Mnemonic phrases (encrypted to the configured recipients) | Yes | `import-mnemonic` stores a phrase again as a new record | [`zallet-core/src/commands/export_mnemonic.rs` § `ExportMnemonicCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/export_mnemonic.rs#L15) |
| [Standalone keys](../glossary.md#standalone-key), [legacy seeds](../glossary.md#legacy-seed) and the accounts of their keys, migrated [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account), imported addresses and viewing keys (view-only accounts) | Yes | No command or method recreates them from a phrase, a [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) of the legacy seed included: `decrypt_seed` returns the seed derived from the phrase ([Accounts of migrated Sapling keys](keystore.md#accounts-of-migrated-sapling-keys)). Recoverable from a snapshot or by importing the original material again | [`zallet-core/i18n/en-US/zallet_core.ftl` § `cmd-confirm-backup-not-complete-backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L101), [`zallet-core/src/components/keystore.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960) |
| Encryption identity file | No; only a reminder is printed | No: `generate-encryption-identity` produces a random key, not derived from any seed | [`zallet-core/src/commands/backup.rs` § `cmd-backup-identity-reminder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L155), [`zallet-core/src/commands/generate_encryption_identity.rs` § `generate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L27) |
| `zallet.toml` | No | No; `example-config` regenerates a skeleton | [`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159) |
| `.cookie`, `.lock` | No | Not needed; Zallet creates them (see [the layout](cli-and-config.md#layout)) | [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44), [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |

A snapshot exposes what
[a copy of the database file](keystore.md#exposure)
exposes. The matching identity is restored separately, with its passphrase if
it is encrypted. In the wallet build, `start` refuses to run
unless the configured identity file exists (`err-init-identity-not-found`)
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
  at `keystore.encryption_identity`. The path is fresh, or the previous
  database and [its journals](https://docs.rs/crate/libsqlite3-sys/0.35.0/source/sqlite3/sqlite3.c#L63322)
  are first moved aside together. `Database::open` creates an empty wallet if
  no file is there; it does not locate a backup.
  At the next `start`, `Database::open` runs the checks and migrations of
  [Opening the database](data-model.md#opening-the-database). On Windows a
  restored file keeps its access control list
  ([`zallet-core/src/fs.rs` § `restrict_existing_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L96)).
  The snapshot carries its scan queue, which `start` reconciles with the
  current backend ([Initialization](sync-engine.md#initialization)). It can
  encounter a reorganization since the snapshot, and an initialization scan can
  fail (derived from the source).
- **From a mnemonic phrase.**
  1. `generate-encryption-identity` (or an existing identity),
     `init-wallet-encryption`, and `import-mnemonic`, which takes the plaintext
     phrase and stores it as confirmed, so the
     [backup confirmation](keystore.md#backup-confirmation-gate) gate does not
     apply.
  2. A configuration with the intended network, the
     `[indexer.read_state_service]` section, `indexer.validator_address`, and
     one `rpc.bind` address.
  3. `start`; if the identity file is passphrase-encrypted, `walletpassphrase`.
  4. `z_recoveraccounts` with the recorded name, seed fingerprint, ZIP 32
     account index and birthday height of each account
     ([steps](keystore.md#z_recoveraccounts)). It returns -28 "Wallet sync
     required" until the first chain tip is recorded.

     These inputs restore account-level accounts only. Migrated
     [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account)
     and the accounts of legacy seeds need a snapshot, or the original
     zcashd wallet or exported keys imported again
     ([Keystore](keystore.md#accounts-of-migrated-sapling-keys)).

  After a partial recovery, a retry lists the accounts already present and
  requests only the missing seed and index pairs. A restart makes the scanner
  pick up committed accounts when the final key reload was missed, either
  because the call failed partway or because the sync engine had shut down, in
  which case the method succeeds with a warning
  ([`z_recoveraccounts`](keystore.md#z_recoveraccounts);
  [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L139)).

## Repair commands

Both commands take the [datadir lock](#locks), then call `Database::open` with
its [normal side effects](data-model.md#opening-the-database). Neither contacts
the node.

### `repair truncate-wallet <MAX_HEIGHT>`

Makes one [`truncate_to_height`](data-model.md#truncate_to_height) call with
`MAX_HEIGHT` and prints the height actually reached
([`zallet-core/src/commands/repair/truncate_wallet.rs` § `truncate_to_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/truncate_wallet.rs#L22)).
If no height at or below `MAX_HEIGHT` qualifies, it fails with
`RequestedRewindInvalid`, which reports a safe rewind height or that none could
be determined. Unlike the sync engine, the command does not retry at that
height ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574)). The next
`start` rescans from the reached height.

### `repair check-witnesses [--queue-rescan]`

Calls `check_witnesses()`
([`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `check_witnesses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1325)).
A missing subtree (`TreeIncomplete`) adds the block ranges that cover it; any
other tree error aborts the command. With no known chain height it returns no
ranges; with one but no wallet birthday it fails with `AccountUnknown`.

It can print no ranges even when a later payment cannot build a witness,
because it uses the latest retained checkpoint and
[`select_unspent_note_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L1087),
while a payment uses the anchor of its confirmations policy and the predicate
in [Spendability](data-model.md#spendability). That query also leaves out notes
in a shard with an unscanned range, through the view
`v_{pool}_shard_unscanned_ranges`
([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `unscanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L1118)).

It examines only the wallet's own notes, so it cannot detect a tree that
disagrees with the chain where the wallet holds no note. The help text directs
a tree conflict to `truncate-wallet`
([`zallet-core/src/cli.rs` § `CheckWitnessesCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L426)).

The command prints one `start..end` line per range. With `--queue-rescan` it
then calls `queue_rescans(ranges, ScanPriority::Verify)` in a separate
transaction and logs `Queued <n> range(s)` on success; the exit status, not
the printed ranges, shows that the write committed
([`zallet-core/src/commands/repair/check_witnesses.rs` § `check_witnesses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L22)).

## Upgrade and rollback limits

[Opening the database](data-model.md#opening-the-database) gives the version
and network checks, the migrations and the effect of an interrupted first
initialization. For an operator:

- `err-init-db-incompatible-alpha` can also mean a missing version row or a
  failed read of the version, so it does not by itself show that the wallet is
  obsolete
  ([`zallet-core/src/components/database.rs` § `latest_recorded_zallet_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L290)).
- **Upgrade is one-way.** Zallet provides no command to reverse a migration.
- **No newer-version check.** The version check is a lower bound only. It does
  not establish that an older binary can open a newer database, whose stored
  viewing keys the
  [older decoder](https://docs.rs/crate/zcash_client_sqlite/0.23.0/source/src/wallet/init.rs#L626)
  reads before it migrates.
  The beta.5 changelog states that 0.1.0-beta.4 and earlier cannot open the
  database once beta.5 has migrated it; rolling back across that change means
  restoring a backup taken with the earlier release
  ([Operating Zallet](../../operations/README.md#shutdown-and-upgrades)).
- **Network is permanent.** A wallet database cannot change network; the
  remedy is another data directory.

## Symptom table

![Activity diagram. From the symptom, a switch on where it appears: start exits before serving, start exits after running, a JSON-RPC error, or a spend failing for a missing witness. Before serving, the full stderr error block is read and the message selects the branch: lock held, configuration or Zebra deployment, incompatible consensus, network mismatch, or version or read failure of the database. After running, the selected task's result is read: a consensus-divergence warning with exit 0, WalletTreeDiverged, WalletDivergedBelowBirthday, a signal, or another error. RPC errors split into -10, -2 and -28, the last by method and message. The missing-witness branch stops Zallet, runs repair check-witnesses, inspects the result, and restarts.](../diagrams/a14-diagnosis.svg)

*Figure A14-2. Diagnostic decision tree. Omits: keystore errors (locked
wallet, missing recipients, unconfirmed backup), launcher errors, and the
backup command's own errors, which the table below lists.*

Message text is quoted from `zallet-core/i18n/en-US/zallet_core.ftl` or from
the code; `{…}` marks a substituted value. JSON-RPC rows give the wire
code. The RPC codes for keystore states are derived from the source at the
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
| `start` exits 1 | "failed to resolve indexer.read_state_service.grpc_address '…': {error}"; "indexer.read_state_service.grpc_address '…' resolved to no IP addresses" | The gRPC address lookup fails; or it returns no address | Correct `grpc_address` or name resolution | [`read_state.rs` § `ResolveGrpcAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L58) |
| `start` exits 1 | "failed to read the zebra-state database version at '…': {error}"; "no zebra-state v{major} database found under '…'; check that indexer.read_state_service.zebra_state_path points at zebrad's state cache directory, and that zebrad's on-disk state format matches Zallet's zebra-state version" | The state path cannot be inspected; or no state database of the pinned `zebra-state` format is there | Correct `zebra_state_path` or its access, or align the zebrad and `zebra-state` versions | [`read_state.rs` § `DatabaseMissing`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L74) |
| `start` exits 1 | The underlying error | Read-state initialization failed, for example because the gRPC address resolves but has no listener | Start zebrad, or correct `grpc_address` | [`read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163) |
| `start` exits 1 | `err-init-incompatible-consensus`, listing each upgrade with the node's and this build's activation heights | An upgrade this build cannot interpret, or an upgrade scheduled at different heights or on one side only, already in effect at the node tip | Compare the listed heights; align `consensus.network` and the activation schedule (on regtest, `consensus.regtest_nuparams` and the node's); upgrade the component whose rules differ | [`chain.rs` § `err-init-incompatible-consensus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L542) |
| Warning at start, later exit 0 | `warn-init-pending-incompatible-consensus`, then `warn-init-consensus-divergence-reached` | The same kind of incompatibility, with a future divergence height | As above, before that height | [`chain.rs` § `warn-init-pending-incompatible-consensus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L551) |
| Command opening the database exits 1 | `err-init-config-db-mismatch` | `consensus.network` differs from the network recorded in the wallet database | Restore the setting, or use another data directory | [`database.rs` § `err-init-config-db-mismatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L267) |
| Command opening the database exits 1 | `err-init-db-incompatible-alpha` | Latest version row below `0.1.0-alpha.4` or missing, or the version query failed | Preserve the database. Check the configured `database.wallet` path, that SQLite can read the file, and its latest `ext_zallet_db_version_metadata` row. If the wallet is confirmed obsolete, use a compatible backup or a new data directory | [`database.rs` § `latest_recorded_zallet_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L290) |
| Command opening the database exits 1 | `err-init-db-invalid-zallet-version` | The latest version row is not SemVer | Preserve the database and inspect the row | [`database.rs` § `invalid_zallet_version_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L310) |
| Keystore command or `start` exits 1 | `err-init-identity-not-found` "Encryption identity file could not be located at {path}. …" | Identity file missing (for `start`, the database was already created or migrated) | Restore the identity, or generate one for a new wallet | [`keystore.rs` § `err-init-identity-not-found`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L224) |
| Key operation fails | `err-keystore-missing-recipients` "The wallet has not been set up to store key material securely." with "Have you run '…'?" | `init-wallet-encryption` not run | Run it | [`zallet_core.ftl` § `err-keystore-missing-recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L294) |
| A method that needs the unlocked keystore returns -13 ([which methods](keystore.md#behaviour-while-locked)) | `Error: Please enter the wallet passphrase with walletpassphrase first.` | Passphrase-encrypted identity not unlocked | `walletpassphrase` | [`utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64) |
| A spend method or `signmessage` returns -20 ([which methods, and why not -13](keystore.md#behaviour-while-locked)) | The keystore error as text: the error kind, "Wallet is locked" (`err-wallet-locked`), and the issue-tracker lines | Passphrase-encrypted identity not unlocked | `walletpassphrase` | [`zallet-core/src/components/keystore.rs` § `decrypt_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L921), [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L205) |
| An account method returns -18 ([which methods](keystore.md#backup-confirmation-gate)) | `Error: Please acknowledge that you have backed up the wallet's emergency recovery phrase by using the zallet confirm-backup command first.` | The seed is not recorded as backed up while `keystore.require_backup` is in effect | For a phrase, stop `zallet start` (the command takes the datadir lock), run `zallet confirm-backup`, with `--seedfp` when the wallet holds several phrases; or, the only way for a legacy seed, set `keystore.require_backup = false` | [`utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L81) |
| `start` exits 1 | "Only one RPC bind address is supported (for now)" | `rpc.bind` lists more than one address; checked before the loopback policy | Configure exactly one address | [`json_rpc.rs` § `Only one RPC bind address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L87) |
| `start` exits 1 | `err-init-rpc-bind-not-loopback` | A single non-loopback `rpc.bind` without `rpc.allow_insecure_remote_bind` | Bind to loopback, or set `rpc.allow_insecure_remote_bind` | [`json_rpc.rs` § `err-init-rpc-bind-not-loopback`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L101) |
| `start` exits 1 | `err-init-rpc-auth-invalid`, `err-init-rpc-auth-cookie-user-reserved` | An `[[rpc.auth]]` entry that parses but fails validation (for example an empty password), or user `__cookie__`. Checked only when `rpc.bind` is set; an entry that does not deserialize fails earlier with `err-config-file-invalid` | Correct the entry | [`server.rs` § `err-init-rpc-auth-cookie-user-reserved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L79) |
| `zallet rpc` fails | "No JSON-RPC port is available." (`err-rpc-cli-no-server`) | `rpc.bind` is empty in the configuration the client reads. `zallet rpc help` is answered locally and does not need a server | Set `rpc.bind` | [`rpc_cli.rs` § `WalletHasNoRpcServer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L105) |
| Warning at start | `warn-config-unused`, `warn-config-deprecated-ignored` | A key with no effect is set | Remove it ([keys with no effect](cli-and-config.md#keys-accepted-with-no-effect)) | [`start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| Gated method returns -10 | "Wallet is still catching up ({behind} blocks behind the chain tip); balance and spend operations are unavailable until it is synced" | `CatchingUp`. A wallet with no account has no fully scanned height and stays `CatchingUp` | Wait and check `getwalletstatus`; if the wallet has no account, create or recover one | [`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L126) |
| Gated method returns -2 | "Wallet is recovering from a chain reorganization (rolled back to {h}); balance and spend operations are unavailable until it has resynced" | A rewind succeeded (reorganization or tree recovery) and the wallet has not yet resynced | Wait; the log gives the actual rewind height | same |
| Method returns -28 | depends on the method | See the [-28 table](#sync-gate) | — | [`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173) |
| `start` exits 1 after running | `WalletTreeDiverged` text | Steady-state tree recovery gave up | If a checkpoint below `rolled_back_to` and at or above the birthday exists, stop Zallet, run `zallet repair truncate-wallet` with a lower height and check the height it prints; otherwise use the next row's remedy | [`error.rs` § `WalletTreeDiverged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L52) |
| `start` exits 1 after running | `WalletDivergedBelowBirthday` text | No common ancestor found from the wallet's stored block hashes; the displayed height can be the missing predecessor of a conflicting block | None implemented. Preserve the database and a matching identity; check the configured network and node and the wallet's block metadata; prefer a known-good snapshot; rebuilding from phrases recovers only the accounts those phrases and the operator's records cover | [`error.rs` § `WalletDivergedBelowBirthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L47) |
| `backup` exits 1 | `err-backup-no-wallet` | The configured database is missing or empty, or its metadata cannot be read | Check `database.wallet` and its access | [`zallet_core.ftl` § `err-backup-no-wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L331) |
| `backup` exits 1 | `err-backup-needs-recovery` | The database has a hot journal or write-ahead log needing recovery, which the read-only connection cannot apply | Start the original wallet once and stop it cleanly, then retry | [`zallet_core.ftl` § `err-backup-needs-recovery`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L327) |
| `backup` exits 1 | `err-backup-partial-in-the-way` | `<destination>.partial` exists | Check that no backup to that destination is running before removing it | [`zallet_core.ftl` § `err-backup-partial-in-the-way`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L336) |
| `backup` exits 1 | `err-backup-destination-exists`, `-timestamp-collision`, `-source-busy`, `-not-completing`, `-integrity`, `-cannot-create`; or a SQLite error passed through | See each message; several describe the failure without an action | — | [`zallet_core.ftl` § `err-backup-cannot-create`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L321) |
| `backup` exits 1 after writing | `err-backup-post-publication` | A step after publication failed | Keep the published file, which is complete and verified; inspect the filesystem error, and remove a leftover `.partial` only when no backup is running | [`zallet_core.ftl` § `err-backup-post-publication`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L340) |

## Open questions

- The beta.5 changelog states that 0.1.0-beta.4 and earlier cannot open a
  database once beta.5 has migrated it. Which step of an older binary's open
  fails was not established, and no older binary was run.
- Exit code 0 on a consensus-divergence shutdown is derived from control flow;
  no test asserts it, and whether it is intended for service managers is not
  recorded.
- `z_sendfromaccount` and `pczt_sign` are not gated by the sync status, unlike
  `z_sendmany` and `pczt_create`. The rationale is not recorded.
- Exit code 101 is covered by the open questions of
  [Startup and supervision](startup-and-supervision.md#open-questions).

## References

- [zcash_client_sqlite](../references.md#zcash_client_sqlite)
- [rusqlite](../references.md#rusqlite)
- [abscissa_core](../references.md#abscissa_core)
- [zebra-state](../references.md#zebra-state)
- [ZIP 32](../references.md#zip-32)
