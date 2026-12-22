# Commands and configuration

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Operator view: [command-line reference](../../cli/README.md) and
[configuration reference](../../config/README.md).

## Command model

### Types

The command line is one [clap](https://docs.rs/crate/clap_builder/4.6.0) tree
of `#[derive(Parser)]` types in `zallet-core/src/cli.rs`: four types give the
structure of the tree, and the remaining 17 are the argument structs of the
leaf commands (`StartCmd`, `BackupCmd` and the others). Every [backend binary](../glossary.md#backend-binary)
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
The arguments of a command are in `cli.rs`, and its behaviour is in a module
under `zallet-core/src/commands/` declared in `commands.rs`
([`zallet-core/src/commands.rs` § `add_rpc_user`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L23)).

![Class diagram: EntryPoint owns one ZalletCmd; ZalletCmd lists its sixteen variants with build condition and the resources each takes, in the order it takes them; Repair and Regtest own RepairCmd and RegtestCmd.](../diagrams/a11-command-tree.svg)

*Figure A11-1. The command tree, with the build condition of each variant and
the resources the command takes. Omits: the argument structs (`StartCmd`,
`BackupCmd` and the others) and their flags, which the operator pages list,
and the run-time prerequisites of individual commands.*

### How a command runs

[Startup and supervision](startup-and-supervision.md) describes
[launcher dispatch](startup-and-supervision.md#launcher-dispatch),
[boot](startup-and-supervision.md#boot),
[signals](startup-and-supervision.md#signals) and exit codes, which apply to
every command. Specific to the command line:

- Launcher validation of the configuration file can fail even for `--help`,
  and a locator option after the subcommand name can select a backend whose
  parser then rejects the invocation
  ([Launcher dispatch](startup-and-supervision.md#launcher-dispatch)).
- Abscissa runs `EntryPoint::run`, which delegates to `self.cmd.run()`. Each
  leaf command implements `AsyncRunnable`; its `Runnable::run` calls
  `run_on_runtime`
  ([`zallet-core/src/commands.rs` § `Runnable for EntryPoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L216),
  [`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)).
- The three commands that may need the chain (`start`, `import-address`,
  `migrate-zcashd-wallet`) enter their backend through
  [`ChainRuntime`](chain-interface.md#chainruntime).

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

Columns: **Build** is the condition for the command to exist in the selected
[backend build](building-blocks.md#feature-matrix) ("wallet" is
`zallet_build = "wallet"`, the default; the other names are cargo features of
`zallet-core`).
**Lock** is the datadir lock.
**DB** is `Database::open`, which creates or migrates the
wallet database. **[Keystore](../glossary.md#keystore)** is
`KeyStore::new`, which requires the
[encryption identity file](../glossary.md#encryption-identity-file). **Node** is
`ChainFactory::build`, which connects to the full node.

| Command | Build | Lock | DB | Keystore | Node | Source | Operator page |
|---|---|---|---|---|---|---|---|
| `start` | all | yes | yes | [wallet build](../glossary.md#wallet-build) | yes | [`zallet-core/src/commands/start.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L131) | [start](../../cli/start.md) |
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

Derived from the source at the baseline:

- Every command with Keystore = yes opens the database first, so a missing
  identity file still creates or migrates `wallet.db` before
  `err-init-identity-not-found` is raised
  ([`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216)).
- The three commands that may connect to the node reach backend admission at a
  command-specific point relative to `Database::open`
  ([`start`](startup-and-supervision.md#order-of-run_with_config),
  [the others](startup-and-supervision.md#other-commands-that-construct-the-backend)).
- `backup` and the `rpc` client can run with `start`
  ([Backup](operations-and-diagnosis.md#backup)).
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
`zallet rpc --timeout` is independent of the server's `rpc.timeout`
([The `rpc` client command](json-rpc.md#the-rpc-client-command)); its 0 is
mapped to `u64::MAX` seconds
([`zallet-core/src/commands/rpc_cli.rs` § `u64::MAX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L68)).

## Data directory

### Resolution

The data directory is `--datadir` as given,
else `home_dir()` joined with `.zallet`, else the error
`err-init-cannot-find-home-dir`. The `XDG` base directories are deliberately not
used; the rationale is recorded in the code comment
([`zallet-core/src/commands.rs` § `EntryPoint::datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L180)).
The help text says the path must be absolute, but nothing checks it.

Zallet resolves three configuration paths against the data directory with
[`Path::join`](https://doc.rust-lang.org/std/path/struct.Path.html#method.join),
without canonicalization: `database.wallet`, `keystore.encryption_identity` and
`indexer.read_state_service.zebra_state_path`. `external.export_dir` and
`indexer.db_path` have no effect and are not resolved at all
(see [keys with no effect](#keys-accepted-with-no-effect))
([`zallet-core/src/commands.rs` § `resolve_datadir_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L101)).
`indexer.validator_cookie_path` is the exception: the Zebra backend uses it as
given
([`backends/zebra/src/chain.rs` § `validator_cookie_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L97)).

### Layout

The table gives the default layout. Absolute values of the three path keys
above, an absolute `--config`, and the `backup` destination can place files
outside the data directory.

Permissions are those the code enforces on Unix: a new private file is
created `0600` ([`zallet-core/src/fs.rs` § `OWNER_ONLY_FILE_MODE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L21)), a new private directory is requested `0700`, and `restrict_dir`
and `restrict_existing_file` set those modes on existing paths. On Windows a new
private file gets an owner-only access control list, and new directories inherit
their parent's access control. On other targets new files and directories inherit permissions. On
every target `restrict_dir` and `restrict_existing_file` refuse a path of the
wrong type and otherwise change nothing off Unix
([`zallet-core/src/fs.rs` § `create_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L42),
[`zallet-core/src/fs.rs` § `restrict_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L141),
[`zallet-core/src/fs.rs` § `create_private_dir_all`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L171)).

| File | Purpose | Created by | Permissions enforced | Source |
|---|---|---|---|---|
| data directory | Holds the files below in the default layout. | The operator, or `generate-encryption-identity` | `0700` (`OWNER_ONLY_DIR_MODE`) at every `lock_datadir`, and at creation by `create_private_dir_all` | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |
| `zallet.toml` (or `--config`) | Configuration. | The operator, `example-config`, `migrate-zcash-conf` | None: created at the process umask | [`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159) |
| `.lock` | Target of the datadir lock; empty. | `lock_datadir` (`File::create`) | None (umask), inside the `0700` directory | [`zallet-core/src/commands.rs` § `lockfile_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L69) |
| `wallet.db` (`database.wallet`) | The wallet database: chain-derived data, accounts, and the [keystore](../glossary.md#keystore) tables with encrypted key material. | `Database::open` | `0600` before every `Database::open`: a missing file is created `0600`, an existing one is restricted. The journal files follow SQLite's [`findCreateFileMode`](https://docs.rs/crate/libsqlite3-sys/0.35.0/source/sqlite3/sqlite3.c#L45010). `backup` opens it read-only and does not change its mode | [`zallet-core/src/components/database.rs` § `create_or_restrict_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L88) |
| `encryption-identity.txt` (`keystore.encryption_identity`) | The age identity that decrypts the key material in `wallet.db`. | `generate-encryption-identity`, or the operator with an external `age` tool | `0600` when Zallet creates it; never overwritten (`Publish::NoClobberStrict`). A file supplied by the operator is only read, not restricted | [`zallet-core/src/commands/generate_encryption_identity.rs` § `write_identity_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L113) |
| `.cookie` | Per-process credential for cookie authentication, `__cookie__:<random>`. | `generate_cookie`, when the JSON-RPC server starts (only if `rpc.bind` is set) | `0600`; replaced each time an enabled server starts ([Authentication](json-rpc.md#1-authentication)) | [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44), [`zallet-core/src/components/json_rpc/server.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L85) |
| `.cookie.tmp`, `encryption-identity.txt.<16 hex>.tmp`, `<backup destination>.partial` (transient) | Staging files for atomic publication; see [Backup](operations-and-diagnosis.md#backup) for a stale `.partial`. | `fs::Publish` | `0600` | [`zallet-core/src/fs.rs` § `Publish`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L355), [`zallet-core/src/commands/backup.rs` § `PARTIAL_SUFFIX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L211) |
| backup file (any path) | A `zallet backup` snapshot. | `backup` | `0600` from creation. An existing destination is refused (`Publish::NoClobber`), with the exception given in [Backup](operations-and-diagnosis.md#backup) | [`zallet-core/src/commands/backup.rs` § `copy_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L220), [`zallet-core/src/fs.rs` § `publish_via_hard_link`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L696) |
| zebrad state directory (`indexer.read_state_service.zebra_state_path`) | zebrad's state, opened read-only. | zebrad | Not touched | [`backends/zebra/src/chain.rs` § `resolve_datadir_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L107) |

## Configuration loading

![Activity diagram with two swimlanes. The launcher scans the datadir and config options, reads the backend key, and execs the backend binary. The backend binary parses the command line, resolves the data directory and the configuration path, loads and parses the file or takes the defaults, sets the datadir, checks the backend key, and stores the configuration once.](../diagrams/a11-config-resolution.svg)

*Figure A11-2. How a command line becomes the stored `ZalletConfig`, with the
exits of the launcher, of argument parsing and of configuration loading.
Omits: the checks that run later, when a component reads its keys (listed
below), and the warnings for keys with no effect.*

The configuration is one TOML file. The launcher reads only its `backend` key,
from a generic `toml::Table`; the backend binary reads the file again and
deserializes it with `toml::from_str` into `ZalletConfig`. The typed
configuration is stored once with `CfgCell::set_once` and there is no reload
path, so a change takes effect at the next command invocation
([`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167),
[`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)).

- **File or defaults.** `config_path` first resolves the data directory; if
  that fails (no `--datadir` and no home directory), it returns no path,
  Abscissa takes the defaults, and `process_config` then fails with
  `err-init-cannot-find-home-dir`, even with an absolute `--config`. Once the
  data directory resolves, an explicit `--config` is loaded even if missing,
  so a missing file fails with `err-config-file-not-found`; a file that
  exists but cannot be read as UTF-8 text fails with a framework I/O error
  that does not name the path; and a file that does not deserialize fails with
  `err-config-file-invalid`.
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
  `[note_management]` (TOML also lets
  [a child table header](https://toml.io/en/v1.0.0#table) supply its parent). The required
  values are `consensus.network` and `features.as_of_version`, and both fields of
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
| `consensus.regtest_nuparams` syntax `"<branch id hex>:<height>"`, on every network: the branch ID must be one that `BranchId::try_from` recognizes and the height a decimal `u32`. Branch ID `0` (Sprout) is accepted and has no effect | Backend parse | `err-config-file-invalid`, "Invalid `regtest_nuparam`" | [`zallet-core/src/network.rs` § `try_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L102) |
| Regtest activation heights nondecreasing in upgrade order; the first entry for a repeated branch counts ([`zallet-core/src/network.rs` § `from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48)) | `ConsensusSection::network()`, called by `Database::open` (after the file is created or restricted), the [sync engine](../glossary.md#sync-engine), the Zebra backend and the regtest command | `err-init-invalid-regtest-nuparams` | [`zallet-core/src/config.rs` § `network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L374) |
| Recorded Zallet version and network type ([Opening the database](data-model.md#opening-the-database)) | `Database::open` of an existing database, before migrations | `err-init-db-incompatible-alpha`, `err-init-db-invalid-zallet-version`; `err-init-config-db-mismatch` | [`zallet-core/src/components/database.rs` § `verify_existing_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L240) |
| `[indexer.read_state_service]` present, `validator_address` set | Zebra `ChainFactory::build` | literal messages | [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73) |
| Bind settings ([The server](json-rpc.md#the-server)) | JSON-RPC spawn, in `start` | "Only one RPC bind address is supported (for now)", `err-init-rpc-bind-not-loopback` | [`zallet-core/src/components/json_rpc.rs` § `for_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L59) |
| `rpc.auth` entries ([Authentication](json-rpc.md#1-authentication)) | JSON-RPC spawn | `err-init-rpc-auth-invalid`, `err-init-rpc-auth-cookie-user-reserved` | [`zallet-core/src/components/json_rpc/server/authorization.rs` § `AuthorizationLayer::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L156) |
| Confirmation pair ([Confirmations](transaction-construction.md#confirmations)) | Each send without `minconf` | `err-confirmations-policy-invalid` | [`zallet-core/src/components/json_rpc/payments.rs` § `confirmations_policy_for_minconf`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L191) |

A schema error (an unknown key, a wrong type, or a zero for a `NonZero` field
such as `sync.recover_batch_size`) fails every command that loads the file.
The semantic checks in the table run only when the component that owns them
is reached, so they do not affect the other commands.

## Configuration keys

"[wallet]" on a key marks a key that exists only in the wallet build;
on a consumer it marks a consumer that exists only in the wallet build. The
[configuration reference](../../config/README.md) carries the operator
descriptions; [zcashd configuration options](../zcashd-gap/config-options.md)
maps the zcashd options onto these keys.

| Key | Type | Default | Run-time consumer | Source |
|---|---|---|---|---|
| `backend` (top level) | `Option<BackendName>` | unset; the launcher then uses `"zebra"` (`DEFAULT_BACKEND`) | Launcher dispatch; `after_config` mismatch check | [`zallet/src/main.rs` § `backend_from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L167) |
| `builder.trusted_confirmations` | `Option<u32>` | 3 | `BuilderSection::confirmations_policy`: the send policy when `minconf` is omitted ([Confirmations](transaction-construction.md#confirmations)) | [`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309) |
| `builder.untrusted_confirmations` | `Option<u32>` | 10 | Same. An invalid pair fails at send time, although the documentation comment says that a value below `trusted_confirmations` is ignored. The zero-confirmation shielding allowance is off with the default configuration, unlike in [`ConfirmationsPolicy::default`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L516) | [`zallet-core/src/config.rs` § `untrusted_confirmations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L299) |
| `builder.spend_zeroconf_change` | `Option<bool>` | `true` | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `spend_zeroconf_change`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L144) |
| `builder.tx_expiry_delta` | `Option<u16>` | 40 | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L148) |
| `builder.limits.orchard_actions` | `Option<u16>` | 50 | Per-pool limit consumed by `check_shielded_action_limits`; `z_sendmany` also uses it as an early recipient cap ([Checks in order](transaction-construction.md#checks-in-order)) | [`zallet-core/src/components/json_rpc/payments.rs` § `check_shielded_action_limits`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L924), [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `actions_limit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L159), [`zallet-core/src/components/json_rpc/payments.rs` § `orchard_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L449) |
| `consensus.network` | `"main"`, `"test"` or `"regtest"`; required in a file | `main` only without a file | Through `ConsensusSection::network()`: `Database::open`, sync, the Zebra backend and the regtest command. As the raw network type: the database network check, the default of `keystore.require_backup`, the zcashd importer and `zallet rpc help` | [`zallet-core/src/config.rs` § `ConsensusSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L344) |
| `consensus.regtest_nuparams` | list of `"<branch id hex>:<height>"` | empty | Parsed on every network, applied by `Network::from_type` on regtest only ([Upgrade schedules](chain-interface.md#upgrade-schedules)). An unlisted upgrade activates with the next listed one, or never if none follows | [`zallet-core/src/network.rs` § `from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48) |
| `database.wallet` | `Option<PathBuf>` | `wallet.db`, data-directory relative | `wallet_db_path`, read by `Database::open` and `backup` | [`zallet-core/src/config.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L199) |
| `database.max_connections` | `Option<NonZeroUsize>` | automatic: `pool_max_size` | Size of [the connection pool](data-model.md#the-connection-pool). An explicit size is used literally | [`zallet-core/src/components/database/connection.rs` § `pool_max_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L76) |
| `external.broadcast` | `Option<bool>` | `true` | `broadcast_transactions`: `false` skips node submission after the wallet has recorded the transaction ([Storing and broadcasting](transaction-construction.md#storing-and-broadcasting)) | [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1666) |
| `external.export_dir` | `Option<PathBuf>` | unset | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `export_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L153) |
| `external.notify` | `Option<String>` | unset | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/commands/start.rs` § `notify`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L156) |
| `features.as_of_version` | `String`; required in a file | the running version, only without a file | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `as_of_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L495) |
| `features.legacy_pool_seed_fingerprint` [wallet] | `Option<SeedFingerprint>` | unset | `legacy_pool_account`, for `ANY_TADDR` and for `import-address` without `--account` ([The legacy pool account](transaction-construction.md#the-legacy-pool-account)). `z_getbalances` does not read it ([RPC differences](json-rpc.md#method-specific-behaviour)) | [`zallet-core/src/components/json_rpc/payments.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1372), [`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332) |
| `features.deprecated.<name>` | any TOML value | empty | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `DeprecatedFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L592) |
| `features.experimental.<name>` | any TOML value | empty | None; see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `ExperimentalFeaturesSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L608) |
| `indexer.validator_address` | `Option<String>`, `host:port` | unset | Zebra backend: required; JSON-RPC client of zebrad at `http://{address}` | [`backends/zebra/src/chain.rs` § `validator_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L84) |
| `indexer.validator_cookie_path` | `Option<PathBuf>` | unset | Zebra backend: cookie authentication to zebrad, file re-read on every request; used as given | [`backends/zebra/src/chain.rs` § `validator_cookie_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L97) |
| `indexer.validator_user` | `Option<String>` | `""` | Zebra backend: Basic authentication when no cookie path is set | [`backends/zebra/src/chain.rs` § `validator_user`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L91) |
| `indexer.validator_password` | `Option<String>` | `""` | Same | [`backends/zebra/src/chain.rs` § `validator_password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L94) |
| `indexer.db_path` | `Option<PathBuf>` | unset | None; deprecated, see [keys with no effect](#keys-accepted-with-no-effect) | [`zallet-core/src/config.rs` § `db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L639) |
| `[indexer.read_state_service]` (section) | optional table | absent | Required by the Zebra backend | [`zallet-core/src/config.rs` § `read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L651) |
| `indexer.read_state_service.grpc_address` | `String`; required in the section | none | zebrad gRPC indexer endpoint followed for the non-finalized tip (read-state service) | [`backends/zebra/src/chain.rs` § `grpc_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L106) |
| `indexer.read_state_service.zebra_state_path` | `PathBuf`; required in the section | none | zebrad state directory, opened read-only; data-directory relative | [`backends/zebra/src/chain.rs` § `zebra_state_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L107) |
| `keystore.encryption_identity` [wallet] | `Option<PathBuf>` | `encryption-identity.txt`, data-directory relative | `KeyStore::new`, `generate-encryption-identity`, `init-wallet-encryption`, the reminder printed by `backup`, the text of `confirm-backup` | [`zallet-core/src/config.rs` § `encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L180) |
| `keystore.require_backup` [wallet] | `Option<bool>` | `true`, except `false` on regtest | `KeyStore::backup_required`: the [backup confirmation gate](keystore.md#backup-confirmation-gate) | [`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192) |
| `note_management.min_note_value` [wallet] | `Option<u32>` zatoshis | 1 000 000 | `split_policy`: splitting of the change output in proposals | [`zallet-core/src/config.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L759) |
| `note_management.target_note_count` [wallet] | `Option<NonZeroU16>` | 4 | Same | [`zallet-core/src/components/json_rpc/payments.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L386) |
| `rpc.bind` | list of socket addresses | empty: no JSON-RPC server | `JsonRpc::spawn`; the target of `zallet rpc` (not read by `zallet rpc help` in the wallet build) | [`zallet-core/src/components/json_rpc.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74) |
| `rpc.allow_insecure_remote_bind` | `Option<bool>` | `false` | [Bind policy](../glossary.md#bind-policy) `BindPolicy::for_addr` | [`zallet-core/src/components/json_rpc.rs` § `for_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L59) |
| `rpc.timeout` | `Option<u64>` seconds | 30 | HTTP middleware timeout of the server | [`zallet-core/src/components/json_rpc/server.rs` § `timeout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L72) |
| `rpc.async_operation_limit` | `Option<usize>` | 1000 | Capacity of the queue of [asynchronous operations](../glossary.md#asynchronous-operation) [wallet]; parsed in both builds. 0 rejects every new queued operation | [`zallet-core/src/components/json_rpc/server.rs` § `async_operation_limit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L62) |
| `[[rpc.auth]]` `user` | `String`; required per entry | none | `AuthorizationLayer::new`; the `zallet rpc` client | [`zallet-core/src/config.rs` § `RpcAuthSection`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L852) |
| `[[rpc.auth]]` `password` | `Option<SecretString>` | none | Same. The [`rpc` client](json-rpc.md#the-rpc-client-command) uses the first entry with a `password`, and the server keeps the last entry per `user`, so duplicate users can make the client choose a password that the server rejects | [`zallet-core/src/commands/rpc_cli.rs` § `password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L79) |
| `[[rpc.auth]]` `pwhash` | `Option<String>`, `salt$hash` | none | `AuthorizationLayer::new`; a hash of the empty password is refused | [`zallet-core/src/components/json_rpc/server/authorization.rs` § `pwhash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L181) |
| `sync.recover_batch_size` | `Option<NonZeroU32>` | 1000 | Batch size of [history recovery](../glossary.md#history-recovery) | [`zallet-core/src/components/sync.rs` § `recover_batch_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L170) |
| `sync.lock_threshold` | `Option<u32>` | 100 | `status::channel`: the [lock threshold](../glossary.md#lock-threshold) of the [sync gate](../glossary.md#sync-gate) | [`zallet-core/src/commands/start.rs` § `lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L186) |

Two fields of `ZalletConfig`, `datadir` and `loaded_from_file`, are
`#[serde(skip)]` and set by `process_config`; they cannot appear in a file. No
key has a `serde(alias)` or `serde(rename)`; `indexer.db_path` is the only
deprecated key.

The example file printed by `example-config` is rendered by
`ZalletConfig::generate_example` from the documentation comments and a
hand-maintained map of defaults.
The output is compared with a golden file by a command-line test
(`backends/zebra/tests/cmd/example_config.toml`), and a unit test parses it
back
([`zallet-core/src/config.rs` § `generate_example`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L928)).
The generator panics if an ordinary field of a rendered section has no entry
in that map. Fields of list sections (`[[rpc.auth]]`) bypass the map,
flattened and deprecated fields are skipped, and a new top-level field or
section that the renderer does not match explicitly falls through `_ => ()`
and is silently left out of the example
([`zallet-core/src/config.rs` § `sec_def`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L1109)).
[Adding a configuration key](../working-on-zallet.md#adding-a-configuration-key)
gives the procedure.

### Keys accepted with no effect

| Key or option | What happens | Source |
|---|---|---|
| `builder.spend_zeroconf_change` | `start` logs `warn-config-unused` (issue zcash/zallet#199 in the code comment). | [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141) |
| `builder.tx_expiry_delta` | `start` logs `warn-config-unused` (issue zcash/zallet#200). Transaction creation uses the protocol crate's [`default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83). | [`zallet-core/src/commands/start.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L148) |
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
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag).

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

- Messages are [Fluent](https://projectfluent.org/) strings. Zallet packages
  `zallet-core/i18n/` with `RustEmbed`, which embeds the catalog in the release
  binary and reads the source directory in its ordinary debug build
  ([`rust-embed 8.11.0` `src/lib.rs` § `RustEmbed`](https://docs.rs/crate/rust-embed/8.11.0/source/src/lib.rs#L30)).
  The fallback language is
  `en-US` (`zallet-core/i18n.toml`), and `en-US/zallet_core.ftl` is the only
  file at the baseline
  ([`zallet-core/src/i18n.rs` § `Localizations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L11)).
- Code refers to a message with `fl!("message-id", args…)`, which passes the
  crate's `LANGUAGE_LOADER` to
  [`i18n_embed_fl::fl!`](https://docs.rs/crate/i18n-embed-fl/0.10.1/source/src/lib.rs#L233), so the
  build checks the identifier and any named arguments
  ([`zallet-core/src/lib.rs` § `fl`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L91)).
  A new user-facing message is added to the `.ftl` file under the section for
  its area.
- The backend binary passes `DesktopLanguageRequester::requested_languages()`
  to `boot`, which calls `load_languages` before Abscissa parses the command
  line, so that the usage headings (`usage-header`, `flags-header`) are
  localized. Only the first call loads; it also turns off Unicode isolation
  marks, which the common Windows terminals do not support according to the
  code comment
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
- These messages remain English literals: the launcher's errors, the Zebra
  backend's errors (it contains no `fl!` call), several of the regtest
  command's errors (its backup-confirmation error uses `fl!`), the "Only one
  RPC bind address" error, the sync gate messages, and the warnings printed by
  `export-mnemonic`
  ([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73);
  [`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L126)).
  [From an error to a message](crosscutting.md#from-an-error-to-a-message)
  gives the formatting of each error type.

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
- [clap_builder](../references.md#clap_builder)
- [rust-embed](../references.md#rust-embed)
- [zcash_client_backend](../references.md#zcash_client_backend)
- [zcash_protocol](../references.md#zcash_protocol)
