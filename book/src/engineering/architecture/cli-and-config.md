# Commands and configuration

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes the command-line interface and the configuration file from
the inside: the command types, how a command runs, which resources each command
takes, how the [data directory](../glossary.md#data-directory) and the configuration are resolved, and which
configuration keys have a run-time effect. After reading it, an engineer can
add a command or a configuration key in the right place and predict what a
given command line does before it reaches the wallet. The operator view of the
same material is the [command-line reference](../../cli/README.md) and the
[configuration reference](../../config/README.md).

## Terminology

[Launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[wallet build](../glossary.md#wallet-build),
[merchant terminal build](../glossary.md#merchant-terminal-build),
[data directory](../glossary.md#data-directory),
[datadir lock](../glossary.md#datadir-lock),
[wallet database](../glossary.md#wallet-database),
[keystore](../glossary.md#keystore),
[encryption identity file](../glossary.md#encryption-identity-file),
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag),
[JSON-RPC](../glossary.md#json-rpc),
[cookie authentication](../glossary.md#cookie-authentication),
[bind policy](../glossary.md#bind-policy),
[Zcash network](../glossary.md#zcash-network),
[full node](../glossary.md#full-node),
[read-state service](../glossary.md#read-state-service),
[lock threshold](../glossary.md#lock-threshold),
[confirmations policy](../glossary.md#confirmations-policy).

## Command model

### Types

The command line is one [clap](https://docs.rs/crate/clap_builder/4.6.0) tree
of `#[derive(Parser)]` types in `zallet-core/src/cli.rs`: four types give the
structure of the tree, and the remaining 17 are the argument structs of the
leaf commands (`StartCmd`, `BackupCmd` and the others). Every backend binary
embeds the same tree.

| Type | Role | Source |
|---|---|---|
| `EntryPoint` | Root parser. Holds the three root options and the selected `ZalletCmd`. | [`zallet-core/src/cli.rs` § `EntryPoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L29) |
| `ZalletCmd` | One variant per top-level command. Variants are compiled in or out by `#[cfg]` on the build configuration and features. | [`zallet-core/src/cli.rs` § `ZalletCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L54) |
| `RepairCmd` | Subcommands of `zallet repair`. | [`zallet-core/src/cli.rs` § `RepairCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L410) |
| `RegtestCmd` | Subcommands of the hidden `zallet regtest`. In the [merchant terminal build](../glossary.md#merchant-terminal-build) the enum has no variants. | [`zallet-core/src/cli.rs` § `RegtestCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L455) |

The [Abscissa](../references.md#abscissa_core) derives (`Command`, `Runnable`)
are applied only under the `outside_buildscript` cfg, because `build.rs`
includes `cli.rs` to generate shell completions with `clap_complete` and
manual pages with `clap_mangen`
([`zallet-core/build.rs` § `clap_complete`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L8),
[`zallet-core/build.rs` § `clap_mangen`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L9)).
A new command therefore touches `cli.rs` (its arguments), a module under
`zallet-core/src/commands/` declared in `commands.rs` (its behaviour), and,
when it takes a new resource, the [command table](#command-table) below
([`zallet-core/src/commands.rs` § `add_rpc_user`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L23)).

![Class diagram: EntryPoint owns one ZalletCmd; ZalletCmd lists its sixteen variants with build condition and the resources each takes, in the order it takes them; Repair and Regtest own RepairCmd and RegtestCmd.](../diagrams/a11-command-tree.svg)

*Figure A11-1. The command tree, with the build condition of each variant and
the resources the command takes. Omits: the argument structs (`StartCmd`,
`BackupCmd` and the others) and their flags, which the operator pages list,
and the run-time prerequisites of individual commands.*

### How a command runs

1. The [launcher](../glossary.md#launcher) `zallet` scans the arguments for
   `-d/--datadir` and `-c/--config`, reads the configuration file as a
   generic TOML table, and takes its top-level `backend` key. A readable file
   that is not valid TOML, or whose `backend` value is not a valid name, ends
   the launcher with an English `error:` message and exit code 1, even for
   `--help`. An absent or unreadable file, or no resolvable path, selects
   `"zebra"` (`DEFAULT_BACKEND`). The launcher
   then hands the unchanged arguments to `zallet-<backend>`, found next to the
   launcher or else on `PATH`: on Unix by `exec`; elsewhere it runs the binary
   as a child and returns its exit code clamped to 0..255, or failure when
   the child has no code. A binary that cannot be run ends the launcher with
   exit code 1
   ([`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181),
   [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L232)).
   The scan is best effort: it stops at a `--` token that has not already
   been consumed as the value of `-d` or `-c`, accepts the two options
   anywhere before it (also after the subcommand name), and does not parse
   short-option clusters such as `-vd`. Clap accepts the options only before
   the subcommand name, because they are not declared `global`, so a command
   line with a locator after the subcommand is dispatched by its file and
   then rejected by the backend binary's parser
   ([`zallet/src/main.rs` § `scan_locator_args`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L83)).
2. The [backend binary](../glossary.md#backend-binary) calls
   `application::boot` with its `ChainRuntime`. `boot` loads the message
   languages, records the runtime in a process-wide `OnceLock`, and hands
   control to Abscissa
   ([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17),
   [`zallet-core/src/application.rs` § `boot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L186)).
3. Abscissa parses the arguments (help and version print and exit 0; a usage
   error exits 2), registers the components (terminal,
   Zallet's own `Tracing`, a multi-thread Tokio runtime with a 20 s shutdown
   timeout `TOKIO_SHUTDOWN_TIMEOUT`), loads the configuration as described in
   [Configuration loading](#configuration-loading), and calls
   `EntryPoint::run`
   ([`abscissa_core 0.9.0` `src/application.rs` § `init`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L89),
   [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128)).
4. Each leaf command implements `AsyncRunnable`. Its `Runnable::run` calls
   `run_on_runtime`, which runs the command future on the Tokio runtime in a
   biased `select!` against `SIGINT` and `SIGTERM` (Ctrl-C off Unix). The
   signal listeners are registered when `shutdown` is first polled inside
   `run_on_runtime`. A signal received after that, when its branch is chosen,
   ends the command with `Ok(())`; a command that completes in the same poll
   returns its own result; a signal received before registration follows the
   process's existing disposition. An error is printed to stderr and the
   process exits with code 1
   ([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268),
   [`zallet-core/src/commands.rs` § `shutdown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L289)).
5. The three commands that may need the chain (`start`, `import-address`,
   `migrate-zcashd-wallet`) do not name a backend. They call
   `chain_runtime().run_start()` (or `run_import_address`,
   `run_migrate_zcashd_wallet`), and the backend calls back into a generic
   `run_with<F: ChainFactory>`
   ([`zallet-core/src/commands/start.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129)).
   [Chain interface](chain-interface.md) describes `ChainRuntime` and
   `ChainFactory`; [Startup and supervision](startup-and-supervision.md)
   describes what `start` does after this point.

A resource is taken inside the command, not by the framework. Every command
that calls `Database::open` calls `ZalletConfig::lock_datadir` first; the doc
comment states that any command that writes to the data directory should
([`zallet-core/src/config.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L167)).
The guard is held in a `let _lock` binding for the life of the command.
Four commands write files without the lock and can therefore run while
`zallet start` holds it: `example-config` and `migrate-zcash-conf` (their
output defaults to `zallet.toml` in the data directory),
`generate-encryption-identity` (its default output is in the data directory),
and `backup`, whose destination may be inside it
([`zallet-core/src/commands/example_config.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/example_config.rs#L28),
[`zallet-core/src/commands/generate_encryption_identity.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L54),
[`zallet-core/src/commands/backup.rs` § `BackupCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L100)).

## Command table

Columns: **Build** is the condition under which the variant exists ("wallet"
is `zallet_build = "wallet"`, the default; the other names are cargo features
of `zallet-core`). The default features of `zallet-zebra` enable only
`spend-index`, so `rpc-cli` and `zcashd-import` (which enables
`transparent-key-import`) are present only in a build that enables them
([`backends/zebra/Cargo.toml` § `default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62),
[`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L212)).
**Lock** is the [datadir lock](../glossary.md#datadir-lock).
**DB** is `Database::open`, which creates or migrates the
[wallet database](../glossary.md#wallet-database). **Keystore** is
`KeyStore::new`, which requires the
[encryption identity file](../glossary.md#encryption-identity-file). **Node** is
`ChainFactory::build`, which connects to the [full node](../glossary.md#full-node).

| Command | Build | Lock | DB | Keystore | Node | Source | Operator page |
|---|---|---|---|---|---|---|---|
| `start` | all | yes | yes | wallet build | yes | [`zallet-core/src/commands/start.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L131) | [start](../../cli/start.md) |
| `example-config` | all | no | no | no | no | [`zallet-core/src/commands/example_config.rs` § `ExampleConfigCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/example_config.rs#L14) | [example-config](../../cli/example-config.md) |
| `migrate-zcash-conf` | wallet, `zcashd-import` | no | no | no | no | [`zallet-core/src/commands/migrate_zcash_conf.rs` § `MigrateZcashConfCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L25) | [migrate-zcash-conf](../../cli/migrate-zcash-conf.md) |
| `migrate-zcashd-wallet` | wallet, `zcashd-import` | yes | yes | yes | yes, unless `--no-scan` | [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L70) | [migrate-zcashd-wallet](../../cli/migrate-zcashd-wallet.md) |
| `generate-encryption-identity` | wallet | no | no | no | no | [`zallet-core/src/commands/generate_encryption_identity.rs` § `GenerateEncryptionIdentityCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L22) | [generate-encryption-identity](../../cli/generate-encryption-identity.md) |
| `init-wallet-encryption` | wallet | yes | yes | yes | no | [`zallet-core/src/commands/init_wallet_encryption.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/init_wallet_encryption.rs#L18) | [init-wallet-encryption](../../cli/init-wallet-encryption.md) |
| `generate-mnemonic` | wallet | yes | yes | yes | no | [`zallet-core/src/commands/generate_mnemonic.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_mnemonic.rs#L20) | [generate-mnemonic](../../cli/generate-mnemonic.md) |
| `import-mnemonic` | wallet | yes | yes | yes | no | [`zallet-core/src/commands/import_mnemonic.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_mnemonic.rs#L20) | [import-mnemonic](../../cli/import-mnemonic.md) |
| `export-mnemonic` | wallet | yes | yes | yes | no | [`zallet-core/src/commands/export_mnemonic.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/export_mnemonic.rs#L24) | [export-mnemonic](../../cli/export-mnemonic.md) |
| `backup` | all | no | read-only SQLite connection, not `Database::open` | no | no | [`zallet-core/src/commands/backup.rs` § `BackupCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L100) | [backup](../../cli/backup.md) |
| `confirm-backup` | wallet | yes | yes | yes | no | [`zallet-core/src/commands/confirm_backup.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/confirm_backup.rs#L25) | [confirm-backup](../../cli/confirm-backup.md) |
| `import-address` | wallet, `transparent-key-import` | yes | yes | no | yes, unless `--no-rescan` | [`zallet-core/src/commands/import_address.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L35) | [import-address](../../cli/import-address.md) |
| `add-rpc-user` | all | no | no | no | no | [`zallet-core/src/commands/add_rpc_user.rs` § `AddRpcUserCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/add_rpc_user.rs#L12) | [add-rpc-user](../../cli/add-rpc-user.md) |
| `rpc` | `rpc-cli` | no | no | no | no; an HTTP client of a running Zallet, except `zallet rpc help` in the wallet build, which is answered locally | [`zallet-core/src/commands/rpc_cli.rs` § `RpcCliCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L48) | [rpc](../../cli/rpc.md) |
| `repair truncate-wallet` | all | yes | yes | no | no | [`zallet-core/src/commands/repair/truncate_wallet.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/truncate_wallet.rs#L16) | [truncate-wallet](../../cli/repair/truncate-wallet.md) |
| `repair check-witnesses` | all | yes | yes | no | no | [`zallet-core/src/commands/repair/check_witnesses.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L16) | [check-witnesses](../../cli/repair/check-witnesses.md) |
| `regtest generate-account-and-miner-address` | wallet; hidden. At run time: refuses a non-regtest network before `Database::open`, then requires a wallet with no recorded chain height, exactly one seed, and [backup confirmation](../glossary.md#backup-confirmation) if `keystore.require_backup` applies | yes | yes | yes | no | [`zallet-core/src/commands/regtest/generate_account_and_miner_address.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/regtest/generate_account_and_miner_address.rs#L27) | none |
| `help`, `--help`, `--version` (clap) | all | no | no | no | no | [`zallet-core/src/cli.rs` § `help_template`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L19) | [command-line tool](../../cli/README.md) |

Consequences that follow from the table, derived from the source at the
baseline:

- Every command with Keystore = yes opens the database first, so a missing
  identity file still creates or migrates `wallet.db` before
  `err-init-identity-not-found` is raised
  ([`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216)).
- The three commands that may connect to the node do so at different points:
  - `start` builds the chain backend and runs the
    [consensus compatibility check](../glossary.md#consensus-compatibility-check)
    before `Database::open`, so a failure there leaves the database untouched
    ([`zallet-core/src/commands/start.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L129)).
  - `migrate-zcashd-wallet` takes the lock, checks its beta flag, builds the
    backend unless `--no-scan`, then opens the database
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63)).
  - `import-address` opens the database, resolves the account and parses the
    input before it builds the backend. A backend failure therefore can
    leave the database created or migrated. The address is then written
    before the [chain view](../glossary.md#chain-view) snapshot and tree-state lookup, so a failure in those
    steps leaves the address imported without the rescan queued
    ([`zallet-core/src/commands/import_address.rs` § `run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L33)).
- `backup`, `generate-encryption-identity`, the config writers and the `rpc`
  client run while `zallet start` holds the lock. `backup` relies on SQLite's
  Online Backup API for a consistent snapshot of a database that is being
  written, and opens its source read-only without changing its mode
  ([`zallet-core/src/commands/backup.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L110)).
- `lock_datadir` refuses a missing data directory. When
  `generate-encryption-identity` writes to a file, it creates the missing
  ancestors of that file, which for the default output is the data
  directory; existing ancestors keep their permissions. Writing to stdout or
  to a path elsewhere creates no data directory
  ([`zallet-core/src/commands/generate_encryption_identity.rs` § `create_private_dir_all`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L56)).

Command internals are described elsewhere: the keystore commands in
[Keystore](keystore.md), the importers in
[zcashd migration](zcashd-migration.md), `backup` and `repair` in
[Operations and diagnosis](operations-and-diagnosis.md), and the `rpc` client
in [JSON-RPC](json-rpc.md).

### Root options

The three options of `EntryPoint` are accepted only before the subcommand
name (they are not clap `global` options).

| Option | Type | Default | Consumer | Source |
|---|---|---|---|---|
| `-v/--verbose` | bool | false | None. Accepted with no effect; log verbosity is set by `RUST_LOG` only. | [`zallet-core/src/cli.rs` § `verbose`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L35) |
| `-d/--datadir` | path | `home_dir()` joined with `.zallet` (`$HOME/.zallet` on Unix; `home_dir` of the `home` crate) | `EntryPoint::datadir`, then `config.datadir`; the launcher | [`zallet-core/src/commands.rs` § `EntryPoint::datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L180) |
| `-c/--config` | path | `zallet.toml` in the data directory | `resolve_config_path`; the launcher | [`zallet-core/src/commands.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L115) |

No other command-line input reaches the configuration. `process_config` sets
only `datadir` and `loaded_from_file`, and the single `Override` hook (on
`StartCmd`) returns the configuration unchanged
([`zallet-core/src/commands/start.rs` § `override_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L253)).
`zallet rpc --timeout` is a client-side setting independent of the server's
`rpc.timeout`; its default is 900 s (`DEFAULT_HTTP_CLIENT_TIMEOUT`), and 0
is mapped to `u64::MAX` seconds, an effectively unlimited timeout
([`zallet-core/src/commands/rpc_cli.rs` § `DEFAULT_HTTP_CLIENT_TIMEOUT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L25),
[`zallet-core/src/commands/rpc_cli.rs` § `u64::MAX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L68)).

## Data directory

### Resolution

The [data directory](../glossary.md#data-directory) is `--datadir` as given,
else `home_dir()` joined with `.zallet`, else the error
`err-init-cannot-find-home-dir`. The `XDG` base directories are deliberately not
used; the rationale is recorded in the code comment
([`zallet-core/src/commands.rs` § `EntryPoint::datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L180)).
The help text says the path must be absolute, but nothing checks it.

Three configuration paths are resolved against the data directory:
`database.wallet`, `keystore.encryption_identity` and
`indexer.read_state_service.zebra_state_path`. A relative value is joined to
the data directory with `Path::join`, without canonicalization; an absolute
value replaces the data directory. `external.export_dir` and
`indexer.db_path` have no effect and are not resolved at all
(see [keys with no effect](#keys-accepted-with-no-effect))
([`zallet-core/src/commands.rs` § `resolve_datadir_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L101)).
`indexer.validator_cookie_path` is the exception: the [Zebra](../glossary.md#zebra) backend uses it as
given
([`backends/zebra/src/chain.rs` § `validator_cookie_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L97)).

### Layout

The table gives the default layout. Absolute values of the three path keys
above, an absolute `--config`, and the `backup` destination can place files
outside the data directory.

Permissions are those the code enforces on Unix: a new private file is
created `0600`, a new private directory is requested `0700` (the umask can
only narrow it), and `restrict_dir` and `restrict_existing_file` set those
modes on existing paths. On Windows a new private file gets an owner-only
access control list, and new directories inherit their parent's access
control. On other targets new files and directories inherit permissions. On
every target `restrict_dir` and `restrict_existing_file` refuse a path of the
wrong type and otherwise change nothing off Unix
([`zallet-core/src/fs.rs` § `create_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L42),
[`zallet-core/src/fs.rs` § `restrict_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L141),
[`zallet-core/src/fs.rs` § `create_private_dir_all`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L171)).

| File | Purpose | Created by | Permissions enforced | Source |
|---|---|---|---|---|
| data directory | Holds the files below in the default layout. | The operator, or `generate-encryption-identity` | `0700` (`OWNER_ONLY_DIR_MODE`) at every `lock_datadir`, and at creation by `create_private_dir_all` | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |
| `zallet.toml` (or `--config`) | Configuration. | The operator, `example-config`, `migrate-zcash-conf` | None: created at the process umask, deliberately, because the operator edits it | [`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159) |
| `.lock` | Target of the [datadir lock](../glossary.md#datadir-lock); empty. | `lock_datadir` (`File::create`) | None (umask), inside the `0700` directory | [`zallet-core/src/commands.rs` § `lockfile_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L69) |
| `wallet.db` (`database.wallet`) | The [wallet database](../glossary.md#wallet-database): chain-derived data, accounts, and the [keystore](../glossary.md#keystore) tables with encrypted key material. | `Database::open` | `0600` before every `Database::open`: a missing file is created `0600`, an existing one is restricted. SQLite's journal files take the database file's mode, per the code comment. `backup` opens it read-only and does not change its mode | [`zallet-core/src/components/database.rs` § `create_or_restrict_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L88) |
| `encryption-identity.txt` (`keystore.encryption_identity`) | The [age identity](../glossary.md#age-identity) that decrypts the key material in `wallet.db`. | `generate-encryption-identity`, or the operator with an external `age` tool | `0600` when Zallet creates it; never overwritten (`Publish::NoClobberStrict`). A file supplied by the operator is only read, not restricted | [`zallet-core/src/commands/generate_encryption_identity.rs` § `write_identity_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L113) |
| `.cookie` | Per-process credential for [cookie authentication](../glossary.md#cookie-authentication), `__cookie__:<random>`. | `generate_cookie`, when the JSON-RPC server starts (only if `rpc.bind` is set) | `0600`; replaced at each start, before the `rpc.auth` entries are validated and the socket is bound, so a failed start can briefly leave it; `CookieGuard::drop` attempts removal and logs a failure. A host crash runs no guard | [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44), [`zallet-core/src/components/json_rpc/server.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L85) |
| `.cookie.tmp`, `encryption-identity.txt.<16 hex>.tmp`, `<backup destination>.partial` (transient) | Staging files for atomic publication. A stale `.partial` makes a later backup to the same destination fail with `err-backup-partial-in-the-way`. | `fs::Publish` | `0600` | [`zallet-core/src/fs.rs` § `Publish`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L355), [`zallet-core/src/commands/backup.rs` § `PARTIAL_SUFFIX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L211) |
| backup file (any path) | A `zallet backup` snapshot. | `backup` | `0600` from creation. An existing destination is refused (`Publish::NoClobber`). The refusal is atomic where a no-replace rename or a hard link is available; the final fallback, a checked rename, can replace a file created concurrently at the destination | [`zallet-core/src/commands/backup.rs` § `copy_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L220), [`zallet-core/src/fs.rs` § `publish_via_hard_link`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L696) |
| [zebrad](../glossary.md#zebrad) state directory (`indexer.read_state_service.zebra_state_path`) | [zebrad](../glossary.md#zebrad)'s state, opened read-only. | zebrad | Not touched | [`backends/zebra/src/chain.rs` § `resolve_datadir_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L107) |

## Configuration loading

![Activity diagram with two swimlanes. The launcher scans the datadir and config options, reads the backend key, and execs the backend binary. The backend binary parses the command line, resolves the data directory and the configuration path, loads and parses the file or takes the defaults, sets the datadir, checks the backend key, and stores the configuration once.](../diagrams/a11-config-resolution.svg)

*Figure A11-2. How a command line becomes the stored `ZalletConfig`, with the
exits of the launcher, of argument parsing and of configuration loading.
Omits: the checks that run later, when a component reads its keys (listed
below), and the warnings for keys with no effect.*

The configuration is one TOML file, read twice by a launched command. The
launcher parses it as a generic `toml::Table` and owns the TOML syntax and
`backend` errors of that read (described in
[How a command runs](#how-a-command-runs)). The backend binary then reads it
again and deserializes it with `toml::from_str` into `ZalletConfig`; it owns
the schema errors. The typed configuration is stored once with
`CfgCell::set_once` and there is no reload path, so a change takes effect at
the next command invocation
([`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167),
[`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)).

- **File or defaults.** `config_path` first resolves the data directory; if
  that fails (no `--datadir` and no home directory), it returns no path,
  Abscissa takes the defaults, and `process_config` then fails with
  `err-init-cannot-find-home-dir`, even with an absolute `--config`. Once the
  data directory resolves, an explicit `--config` is loaded even if missing,
  so a missing file fails with `err-config-file-not-found`; a file that
  exists but cannot be read as UTF-8 text fails with a framework I/O error;
  and a file that does not deserialize fails with `err-config-file-invalid`.
  A missing default file yields `ZalletConfig::default()`
  ([`zallet-core/src/commands.rs` § `config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L223),
  [`zallet-core/src/application.rs` § `load_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L88)).
  The defaults have network `main`, `features.as_of_version` equal to the
  running version, and no `[indexer.read_state_service]`. Without a file,
  `zallet start` with an existing data directory therefore fails in the
  Zebra backend's missing-section check; with a missing data directory it
  fails earlier, in `lock_datadir`.
- **Diagnostic path.** The two `err-config-file-*` messages name the path made
  absolute with `std::path::absolute`, or the path as supplied if that fails.
- **Strict parsing.** `ZalletConfig` and every section carry
  `#[serde(deny_unknown_fields)]`, except `[features.deprecated]` and
  `[features.experimental]`, which collect any key into a map. An unknown or
  misspelt key passes the launcher, whose read ignores it, and is a parse
  error in the backend binary, `err-config-file-invalid`, which names the
  path and the TOML error
  ([`zallet-core/src/config.rs` § `ZalletConfig`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L87)).
- **Required tables.** Of the section fields of `ZalletConfig`, only `[sync]`
  has `#[serde(default)]`, so a file must contain the tables `[builder]`,
  `[builder.limits]`, `[consensus]`, `[database]`, `[external]`,
  `[features]`, `[features.deprecated]`, `[features.experimental]`,
  `[indexer]` and `[rpc]`, and in the wallet build `[keystore]` and
  `[note_management]`. A table may be supplied implicitly by a child table
  header (`[builder.limits]` supplies `[builder]`). The required values are
  `consensus.network` and `features.as_of_version`, and both fields of
  `[indexer.read_state_service]` when that optional table is present. An
  empty table suffices for every other section, whose fields are optional or
  defaulted. The acceptance test fixture writes every header
  ([`backends/zebra/tests/acceptance.rs` § `features.experimental`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/acceptance.rs#L74)).
- **Backend check.** `process_config` sets `loaded_from_file` by calling
  `config_path` a second time, so the flag reflects a second existence check
  of the default file, not the load decision; the two differ only if the
  file appears or disappears during startup. When `loaded_from_file` is set
  and the file names a `backend`, `after_config` refuses a name other than
  the binary's `backend_name()` with `err-config-backend-mismatch`. An
  absent key places no constraint. `after_config` then runs the components'
  fallible `after_config` hooks before `CfgCell::set_once`
  ([`zallet-core/src/commands.rs` § `process_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L235),
  [`zallet-core/src/application.rs` § `components.after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L178)).
- **Checks at first use.** The remaining validation runs when a component
  reads its keys:

| Check | When | Error | Source |
|---|---|---|---|
| Backend name charset `[a-z0-9-]+` | Launcher read, then backend parse | launcher `error:` message; `err-config-file-invalid` when the backend binary is run directly | [`zallet-core/src/config.rs` § `BackendName`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L36), [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46) |
| `consensus.regtest_nuparams` syntax `"<branch id hex>:<height>"`, on every network | Backend parse | `err-config-file-invalid` | [`zallet-core/src/network.rs` § `try_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L102) |
| Regtest [activation heights](../glossary.md#activation-height) nondecreasing in upgrade order (the first entry for a repeated branch counts) | `ConsensusSection::network()`, called by `Database::open` (after the file is created or restricted), the [sync engine](../glossary.md#sync-engine), the Zebra backend and the regtest command | `err-init-invalid-regtest-nuparams` | [`zallet-core/src/config.rs` § `network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L374) |
| Recorded Zallet version at least `0.1.0-alpha.4` (`MIN_COMPATIBLE_ZALLET_VERSION`), then stored network type equals `consensus.network` | `Database::open`, nonempty database only (a zero-length file counts as new), before migrations | incompatible-database error; `err-init-config-db-mismatch` | [`zallet-core/src/components/database.rs` § `verify_existing_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L240) |
| `[indexer.read_state_service]` present, `validator_address` set | Zebra `ChainFactory::build` | literal messages | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| At most one `rpc.bind`; loopback unless `rpc.allow_insecure_remote_bind` | JSON-RPC spawn, in `start` | "Only one RPC bind address is supported (for now)", `err-init-rpc-bind-not-loopback` | [`zallet-core/src/components/json_rpc.rs` § `for_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L59) |
| `rpc.auth` entries: exactly one of `password` and `pwhash`, non-empty password, user not `__cookie__` | JSON-RPC spawn | `err-init-rpc-auth-invalid`, `err-init-rpc-auth-cookie-user-reserved` | [`zallet-core/src/components/json_rpc/server/authorization.rs` § `AuthorizationLayer::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L156) |
| `max(untrusted_confirmations, 1)` not below `max(trusted_confirmations, 1)` | Each send without `minconf` | `err-confirmations-policy-invalid` | [`zallet-core/src/components/json_rpc/payments.rs` § `confirmations_policy_for_minconf`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L191) |

A schema error (an unknown key, a wrong type, or a zero for a `NonZero` field
such as `sync.recover_batch_size`) fails every command that loads the file.
The semantic checks in the table run only when the component that owns them
is reached, so they do not affect the other commands.

## Configuration keys

Default is the value used when the key is unset. Consumer is the run-time
reader. "[wallet]" on a key marks a key that exists only in the wallet build;
on a consumer it marks a consumer that exists only in the wallet build. The
[configuration reference](../../config/README.md) carries the operator
descriptions; [zcashd configuration options](../zcashd-gap/config-options.md)
maps the zcashd options onto these keys.

| Key | Type | Default | Run-time consumer | Source |
|---|---|---|---|---|
| `backend` (top level) | `Option<BackendName>` | unset; the launcher then uses `"zebra"` (`DEFAULT_BACKEND`) | Launcher dispatch; `after_config` mismatch check | [`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| `builder.trusted_confirmations` | `Option<u32>` | 3 | `BuilderSection::confirmations_policy`, used by `z_sendmany`, `z_sendfromaccount` and `pczt_create` when `minconf` is omitted (an explicit `minconf` bypasses both keys); 0 is raised to 1 | [`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309) |
| `builder.untrusted_confirmations` | `Option<u32>` | 10 | Same; 0 is raised to 1 for the comparison and the policy, and also enables the policy's zero-confirmation allowance for [shielding](../glossary.md#shielding) transparent funds. Thus `trusted = 1, untrusted = 0` is accepted, and `trusted = 3, untrusted = 0` fails with `err-confirmations-policy-invalid` | [`zallet-core/src/config.rs` § `untrusted_confirmations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L299) |
| `builder.spend_zeroconf_change` | `Option<bool>` | `true` | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `spend_zeroconf_change`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L144) |
| `builder.tx_expiry_delta` | `Option<u16>` | 40 | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L148) |
| `builder.limits.orchard_actions` | `Option<u16>` | 50 | Limit applied to each step of a [transaction proposal](../glossary.md#transaction-proposal) and to each [shielded pool](../glossary.md#shielded-pool) ([Sapling](../glossary.md#sapling-pool), [Orchard](../glossary.md#orchard-pool), [Ironwood](../glossary.md#ironwood-pool)) separately: the larger of the pool's spends and outputs, change included, must not exceed it (`check_shielded_action_limits`, used by the shared payment path and `z_shieldcoinbase`). `z_sendmany` also refuses more recipients than the limit before [input selection](../glossary.md#input-selection) | [`zallet-core/src/components/json_rpc/payments.rs` § `check_shielded_action_limits`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L924), [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `actions_limit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L159), [`zallet-core/src/components/json_rpc/payments.rs` § `orchard_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L449) |
| `consensus.network` | `"main"`, `"test"` or `"regtest"`; required in a file | `main` only without a file | Through `ConsensusSection::network()`: `Database::open`, sync, the Zebra backend and the regtest command. As the raw network type: the database network check, the default of `keystore.require_backup`, the zcashd importer and `zallet rpc help` | [`zallet-core/src/config.rs` § `ConsensusSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L344) |
| `consensus.regtest_nuparams` | list of `"<branch id hex>:<height>"` | empty | Parsed on every network; applied by `Network::from_type` on regtest only, walking the upgrades in protocol order. An unlisted upgrade activates with the next listed one, or never if none follows | [`zallet-core/src/network.rs` § `from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48) |
| `database.wallet` | `Option<PathBuf>` | `wallet.db`, data-directory relative | `wallet_db_path`, read by `Database::open` and `backup` | [`zallet-core/src/config.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L199) |
| `database.max_connections` | `Option<NonZeroUsize>` | automatic: twice the logical CPU count, raised to at least the four connections sync retains (`LONG_LIVED_SYNC_CONNECTIONS`) plus four (`MIN_FOREGROUND_CONNECTIONS`) | Size of the [connection pool](../glossary.md#connection-pool). A configured value is used literally, without the floor; a value at or below the connections sync retains can starve other database users | [`zallet-core/src/components/database/connection.rs` § `pool_max_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L76) |
| `external.broadcast` | `Option<bool>` | `true` | `broadcast_transactions` skips submission to the node when `false`. The transaction is still built and recorded in the wallet, with its inputs pending-spent; the `broadcast` field of the send result is the only indication that it was not submitted | [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1666) |
| `external.export_dir` | `Option<PathBuf>` | unset | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `export_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L153) |
| `external.notify` | `Option<String>` | unset | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `notify`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L156) |
| `features.as_of_version` | `String`; required in a file | the running version, only without a file | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `as_of_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L495) |
| `features.legacy_pool_seed_fingerprint` [wallet] | `Option<SeedFingerprint>` | unset | `legacy_pool_account`: the [legacy pool account](../glossary.md#legacy-pool-account) of `z_sendmany` with the `ANY_TADDR` source, and the account of `import-address` without `--account`. A [legacy Sapling child account](../glossary.md#legacy-sapling-child-account) with the same seed and index is excluded. `z_getbalances` does not read it: it omits both legacy transparent fields at this baseline | [`zallet-core/src/components/json_rpc/payments.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1372), [`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332) |
| `features.deprecated.<name>` | any TOML value | empty | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `DeprecatedFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L592) |
| `features.experimental.<name>` | any TOML value | empty | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `ExperimentalFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L608) |
| `indexer.validator_address` | `Option<String>`, `host:port` | unset | Zebra backend: required; JSON-RPC client of zebrad at `http://{address}` | [`backends/zebra/src/chain.rs` § `validator_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L84) |
| `indexer.validator_cookie_path` | `Option<PathBuf>` | unset | Zebra backend: cookie authentication to zebrad, file re-read on every request; used as given | [`backends/zebra/src/chain.rs` § `validator_cookie_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L97) |
| `indexer.validator_user` | `Option<String>` | `""` | Zebra backend: Basic authentication when no cookie path is set | [`backends/zebra/src/chain.rs` § `validator_user`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L91) |
| `indexer.validator_password` | `Option<String>` | `""` | Same | [`backends/zebra/src/chain.rs` § `validator_password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L94) |
| `indexer.db_path` | `Option<PathBuf>` | unset | None; deprecated, see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L639) |
| `[indexer.read_state_service]` (section) | optional table | absent | Required by the Zebra backend | [`zallet-core/src/config.rs` § `read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L651) |
| `indexer.read_state_service.grpc_address` | `String`; required in the section | none | zebrad gRPC indexer endpoint followed for the non-finalized tip ([read-state service](../glossary.md#read-state-service)) | [`backends/zebra/src/chain.rs` § `grpc_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L106) |
| `indexer.read_state_service.zebra_state_path` | `PathBuf`; required in the section | none | zebrad state directory, opened read-only; data-directory relative | [`backends/zebra/src/chain.rs` § `zebra_state_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L107) |
| `keystore.encryption_identity` [wallet] | `Option<PathBuf>` | `encryption-identity.txt`, data-directory relative | `KeyStore::new`, `generate-encryption-identity`, `init-wallet-encryption`, the reminder printed by `backup`, the text of `confirm-backup` | [`zallet-core/src/config.rs` § `encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L180) |
| `keystore.require_backup` [wallet] | `Option<bool>` | `true`, except `false` on regtest | `KeyStore::backup_required`: creating or recovering an account from a phrase, and deriving an address for any account with a recorded [seed fingerprint](../glossary.md#seed-fingerprint), need [backup confirmation](../glossary.md#backup-confirmation) of that seed. A [legacy seed](../glossary.md#legacy-seed) cannot be confirmed | [`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192) |
| `note_management.min_note_value` [wallet] | `Option<u32>` [zatoshis](../glossary.md#zatoshi) | 1 000 000 | `split_policy`: splitting of the [change output](../glossary.md#change-output) in proposals | [`zallet-core/src/config.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L759) |
| `note_management.target_note_count` [wallet] | `Option<NonZeroU16>` | 4 | Same | [`zallet-core/src/components/json_rpc/payments.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L386) |
| `rpc.bind` | list of socket addresses | empty: no JSON-RPC server | `JsonRpc::spawn`; the target of `zallet rpc` (not read by `zallet rpc help` in the wallet build) | [`zallet-core/src/components/json_rpc.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `rpc.allow_insecure_remote_bind` | `Option<bool>` | `false` | [Bind policy](../glossary.md#bind-policy) `BindPolicy::for_addr` | [`zallet-core/src/components/json_rpc.rs` § `for_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L59) |
| `rpc.timeout` | `Option<u64>` seconds | 30 | HTTP middleware timeout of the server | [`zallet-core/src/components/json_rpc/server.rs` § `timeout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L72) |
| `rpc.async_operation_limit` | `Option<usize>` | 1000 | Capacity of the queue of [asynchronous operations](../glossary.md#asynchronous-operation) [wallet]; parsed in both builds. 0 rejects every new queued operation | [`zallet-core/src/components/json_rpc/server.rs` § `async_operation_limit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L62) |
| `[[rpc.auth]]` `user` | `String`; required per entry | none | `AuthorizationLayer::new`; the `zallet rpc` client | [`zallet-core/src/config.rs` § `RpcAuthSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L852) |
| `[[rpc.auth]]` `password` | `Option<SecretString>` | none | Same. The `zallet rpc` client uses the first entry that has a `password`, else the cookie; a cookie read failure is logged and the request is sent without credentials. The server keeps one credential per `user` (the last entry wins), so duplicate users can give the client a password the server does not accept | [`zallet-core/src/commands/rpc_cli.rs` § `password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L79) |
| `[[rpc.auth]]` `pwhash` | `Option<String>`, `salt$hash` | none | `AuthorizationLayer::new`; a hash of the empty password is refused | [`zallet-core/src/components/json_rpc/server/authorization.rs` § `pwhash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L181) |
| `sync.recover_batch_size` | `Option<NonZeroU32>` | 1000 | Batch size of [history recovery](../glossary.md#history-recovery) | [`zallet-core/src/components/sync.rs` § `recover_batch_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L170) |
| `sync.lock_threshold` | `Option<u32>` | 100 | `status::channel`: the [lock threshold](../glossary.md#lock-threshold) of the [sync gate](../glossary.md#sync-gate) | [`zallet-core/src/commands/start.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L186) |

Two fields of `ZalletConfig`, `datadir` and `loaded_from_file`, are
`#[serde(skip)]` and set by `process_config`; they cannot appear in a file. No
key has a `serde(alias)` or `serde(rename)`; `indexer.db_path` is the only
deprecated key.

The example file printed by `example-config` is rendered by
`ZalletConfig::generate_example` from the documentation comments and a
hand-maintained map of defaults ("we just need to remember to update this").
The output is compared with a [golden file](../glossary.md#golden-file-test) by a command-line test
(`backends/zebra/tests/cmd/example_config.toml`), and a unit test parses it
back
([`zallet-core/src/config.rs` § `generate_example`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L928)).
The generator panics if an ordinary field of a rendered section has no entry
in that map. Fields of list sections (`[[rpc.auth]]`) bypass the map,
flattened and deprecated fields are skipped, and a new top-level field or
section that the renderer does not match explicitly falls through `_ => ()`
and is silently left out of the example
([`zallet-core/src/config.rs` § `sec_def`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L1109)).
A new key therefore needs an entry in the defaults map, a new section needs
an explicit arm in the renderer, and the golden file must be updated and
checked to contain the key, not only to parse.

### Keys accepted with no effect

| Key or option | What happens | Source |
|---|---|---|
| `builder.spend_zeroconf_change` | `start` logs `warn-config-unused` (issue zcash/zallet#199 in the code comment). | [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| `builder.tx_expiry_delta` | `start` logs `warn-config-unused` (issue zcash/zallet#200). The [expiry height](../glossary.md#expiry-height) of created transactions does not depend on it. | [`zallet-core/src/commands/start.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L148) |
| `external.export_dir` | `start` logs `warn-config-unused`. The comment notes that the importer migrates it from zcashd. | [`zallet-core/src/commands/start.rs` § `export_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L153) |
| `external.notify` | `start` logs `warn-config-unused`. | [`zallet-core/src/commands/start.rs` § `notify`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L156) |
| `indexer.db_path` | `start` logs `warn-config-deprecated-ignored`; the comment says only the removed Zaino backend read it. The example file omits it. | [`zallet-core/src/commands/start.rs` § `warn-config-deprecated-ignored`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L163) |
| `features.as_of_version` | Required in a file, no warning. No command checks the loaded value; the example generator reads only the value of a default configuration. Its documentation says an incompatible value makes most commands fail; no code does this. | [`zallet-core/src/config.rs` § `as_of_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L495) |
| `features.deprecated.*`, `features.experimental.*` | Parsed into maps, never read, no warning. | [`zallet-core/src/config.rs` § `DeprecatedFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L592) |
| `-v/--verbose` | Parsed, never read. | [`zallet-core/src/cli.rs` § `verbose`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L35) |

The warnings are emitted only by `start`. The other commands accept the same
keys silently.

## Beta acknowledgement flags

Three commands refuse to run without a
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag), a
boolean option whose only purpose is to make the operator acknowledge that the
output will need to be produced again.

| Command | Flag | Checked | Error | Source |
|---|---|---|---|---|
| `example-config` | `--this-is-beta-code-and-you-will-need-to-recreate-the-example-later` | First check inside the command, before the example is generated or written | `example-beta-code` | [`zallet-core/src/commands/example_config.rs` § `this_is_beta_code_and_you_will_need_to_recreate_the_example_later`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/example_config.rs#L16) |
| `migrate-zcash-conf` | `--this-is-beta-code-and-you-will-need-to-redo-the-migration-later` | After reading and converting `zcash.conf` and after the `--allow-warnings` check, before writing | `migrate-beta-code` | [`zallet-core/src/commands/migrate_zcash_conf.rs` § `this_is_beta_code_and_you_will_need_to_redo_the_migration_later`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L168) |
| `migrate-zcashd-wallet` | `--this-is-beta-code-and-you-will-need-to-redo-the-migration-later` | After taking the datadir lock, before the node and the database | `migrate-beta-code` | [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `this_is_beta_code_and_you_will_need_to_redo_the_migration_later`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L72) |

The two config-writing commands share an output rule. The output path is
independent of any input path (`-c` or the `zcash.conf` location): without
`-o` they write `zallet.toml` in the data directory and never overwrite it;
`--force` permits an overwrite only of a path named with `-o`; `-o -` writes
to stdout; any other `-o` path is used as given, so a relative one resolves
against the current directory, not the data directory. The file is written
in place, not staged: with overwrite permitted it is truncated before
`write_all`, and without it `create_new` creates it, so an I/O failure
during the write can leave an incomplete file, which a retry without
`--force` then refuses
([`zallet-core/src/commands.rs` § `resolve_output_target`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L133),
[`zallet-core/src/commands.rs` § `overwrite_allowed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L148),
[`zallet-core/src/fs.rs` § `create_or_create_new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L190)).

## Localization of messages

- Messages are [Fluent](https://projectfluent.org/) strings loaded from
  `zallet-core/i18n/` with `RustEmbed`: a release build embeds them in the
  binary, while a debug build without the `debug-embed` feature reads them
  from the file system at run time
  ([`rust-embed 8.11.0` `src/lib.rs` § `RustEmbed`](https://docs.rs/crate/rust-embed/8.11.0/source/src/lib.rs#L30)).
  The fallback language is
  `en-US` (`zallet-core/i18n.toml`), and `en-US/zallet_core.ftl` is the only
  file at the baseline
  ([`zallet-core/src/i18n.rs` § `Localizations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L11)).
- Code refers to a message with `fl!("message-id", args…)`, which wraps
  `i18n_embed_fl::fl!` and checks the identifier at compile time
  ([`zallet-core/src/lib.rs` § `fl`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L91)).
  A new user-facing message is added to the `.ftl` file under the section for
  its area.
- The backend binary passes `DesktopLanguageRequester::requested_languages()`
  to `boot`, which calls `load_languages` before Abscissa parses the command
  line, so that the usage headings (`usage-header`, `flags-header`) are
  localized. Only the first call loads; it also turns off Unicode isolation
  marks, which common Windows terminals do not render
  ([`zallet-core/src/i18n.rs` § `load_languages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L28)).
- `build.rs` loads the fallback language to render the shell completions,
  then iterates over the language directories under `i18n/` and writes one
  root manual page, `zallet.1.gz`, for each. Because only the first
  `load_languages` call loads, every iteration uses the language of that
  first load; with `en-US` as the only catalog this has no visible effect at
  the baseline
  ([`zallet-core/build.rs` § `load_languages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L76),
  [`zallet-core/build.rs` § `manpage_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L80),
  [`zallet-core/build.rs` § `generate_manpages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L134)).
- Not every message is localized. The Zebra backend's configuration and
  state errors, several of the regtest command's errors (its
  backup-confirmation error uses `fl!`), the "Only one RPC bind address"
  error, several `SyncError` messages (others format the wrapped error), the
  warnings printed by `export-mnemonic`, and the launcher's errors are
  English literals in code. An error formatted through
  `zallet_core::error::Error` ends with a localized footer that points to the
  issue tracker (`err-ux-A`, `err-ux-B`, `err-ux-C`); clap and Abscissa
  framework errors use their own formatters
  ([`zallet-core/src/error.rs` § `err-ux-A`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L88)).
  [Crosscutting concerns](crosscutting.md) describes the error model.

## Open questions

- Whether `features.as_of_version` and the deprecated and experimental feature
  maps are intended to be checked in a later release is not recorded beyond
  their documentation comments.
- The launcher honours `--datadir` and `--config` after the subcommand when
  it selects the backend, while clap in the backend binary rejects them there;
  whether the asymmetry is intended is not recorded.
- `indexer.validator_cookie_path` is not resolved against the data directory,
  unlike the other path keys. The rationale is not recorded.

## References

- [abscissa_core](../references.md#abscissa_core)
- [jsonrpsee](../references.md#jsonrpsee)
- [rusqlite](../references.md#rusqlite)
- [tokio](../references.md#tokio)
- [age](../references.md#age)
- [JSON-RPC](../references.md#json-rpc)
- [UML](../references.md#uml)
- [PlantUML](../references.md#plantuml)
- [arc42](../references.md#arc42)
