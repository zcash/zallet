# Importing from zcashd

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes, from the inside, the two commands that import a
[zcashd](../glossary.md#zcashd) installation into Zallet: the configuration
importer and the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration),
together with the related `import-address` command. It lists every stage of the
wallet import, every durable write and its transaction scope, what is already
committed when a stage returns an error and what a rerun then does, what an
abrupt exit can leave behind, and what the importer reads, transforms and
discards. A reader can afterwards predict the state of a Zallet wallet after a
failed import and change the importer without breaking its atomicity rules.

## Terminology

The page relies on these glossary entries:
[zcashd](../glossary.md#zcashd),
[zcashd wallet migration](../glossary.md#zcashd-wallet-migration),
[`wallet.dat`](../glossary.md#walletdat),
[BDB](../glossary.md#berkeley-db),
[record type](../glossary.md#record-type),
[Zcash Wallet Interchange Format](../glossary.md#zcash-wallet-interchange-format),
[wallet build](../glossary.md#wallet-build),
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag),
[datadir lock](../glossary.md#datadir-lock),
[keystore](../glossary.md#keystore),
[extension tables](../glossary.md#extension-tables),
[wallet database](../glossary.md#wallet-database),
[schema migration](../glossary.md#schema-migration),
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[minted mnemonic](../glossary.md#minted-mnemonic),
[reconstructed mnemonic](../glossary.md#reconstructed-mnemonic),
[legacy seed](../glossary.md#legacy-seed),
[seed fingerprint](../glossary.md#seed-fingerprint),
[backup confirmation](../glossary.md#backup-confirmation),
[standalone key](../glossary.md#standalone-key),
[legacy account](../glossary.md#legacy-account),
[legacy pool account](../glossary.md#legacy-pool-account),
[wallet account](../glossary.md#wallet-account),
[wallet birthday](../glossary.md#wallet-birthday),
[master key](../glossary.md#master-key),
[keypool](../glossary.md#keypool).

## Commands and build condition

| Command | Purpose | Build condition | Source |
|---|---|---|---|
| `migrate-zcash-conf` | Writes a `zallet.toml` from a `zcash.conf`. | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashConfCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L148) |
| `migrate-zcashd-wallet` | Imports the keys, accounts and transactions of a `wallet.dat` file into the wallet database and the keystore. | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashdWalletCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L186) |
| `import-address` | Imports one [transparent address](../glossary.md#transparent-address), public key or [redeem script](../glossary.md#redeem-script) as [watch-only](../glossary.md#view-only-account). | `zallet_build = "wallet"` and feature `transparent-key-import` | [`zallet-core/src/cli.rs` § `ImportAddressCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L336) |

The modules are compiled under the same conditions
([`zallet-core/src/commands.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L47)),
so both migration commands exist only in the
[wallet build](../glossary.md#wallet-build) with `zcashd-import` enabled. The
feature turns on `transparent-key-import`, the optional crates `zewif`,
`zewif-zcashd`, `which` and `bech32`, and the `zewif` feature of
`zcash_client_sqlite`; the `zcashd-compat` feature of `zcash_client_sqlite` is
enabled in every build
([`zallet-core/Cargo.toml` § `zcashd-compat`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L131);
[`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L212)).
It is not a default feature of `zallet-core` or of the [Zebra](../glossary.md#zebra) backend crate; the
release `Dockerfile` and continuous integration enable it explicitly. The
crates are described in [Dependencies](dependencies.md); the command set is in
[Command line and configuration](cli-and-config.md).

Both migration commands refuse to run without the
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag)
`--this-is-beta-code-and-you-will-need-to-redo-the-migration-later`.
The operator procedure is in the [zcashd migration guide](../../zcashd/README.md).

## `migrate-zcash-conf`

### Parsing

The command resolves the file path (default `zcash.conf`; a relative path is
joined to `--zcashd-datadir`, else to the zcashd default [data directory](../glossary.md#data-directory), with
no `~` expansion) and reads it line by line
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L26)).
For each line, `split_zcashd_conf_line` cuts at the first `#`, trims space, tab,
carriage return and line feed, skips an empty line, splits at the first `=`
and trims both sides. A non-empty line without `=` is an error
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `split_zcashd_conf_line`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L257)).
The literal option name is then looked up in the table built by
`build_actions`, and the action found decides the outcome
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `build_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L466)).

The parser is stricter than the one in zcashd. A section header (`[test]`), a
negated option (`nofoo=1`), a network-prefixed key (`test.rpcport`), a leading
`-`, a bare boolean line (`daemon`) and `includeconf` are all errors in Zallet,
unless the literal name is in the table (`nodebug` is an ignored entry).
zcashd reads its file through the Boost configuration-file iterator with a
wildcard set of admitted key names, rejects duplicates of options not on its
list of repeatable options, and prepends `-` to each key before its own option
handling interprets negations
([`zcashd` `src/util/system.cpp` § `ReadConfigFile`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/util/system.cpp#L373)).
Admission of a key name by zcashd does not mean that zcashd implements it. A
boolean mapping in Zallet accepts only `0` or `1`. `testnet` and `regtest`
select their network only for the exact value `1`; any other value leaves the
network as [Mainnet](../glossary.md#zcash-network) without a warning.

The zcashd default data directory computed by `zcashd_default_data_dir` is
`%APPDATA%\Zcash` on Windows, `~/.zcash` on Unix, and the
`xdg` data home followed by `Zcash` on macOS
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `zcashd_default_data_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L213)).
zcashd itself uses `~/Library/Application Support/Zcash` on macOS
([`zcashd` `src/util/system.cpp` § `GetDefaultDataDir`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/util/system.cpp#L227)),
so on macOS both migration commands need `--zcashd-datadir` or an absolute
path for a stock installation. The wallet importer reuses this function and
joins the wallet path to it directly. zcashd keeps network-specific files,
including `wallet.dat`, in a `testnet3` or `regtest` subdirectory of its data
directory
([`zcashd` `src/chainparamsbase.cpp` § `strDataDir`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/chainparamsbase.cpp#L50)),
so for a stock Testnet or regtest wallet the subdirectory must be part of
`--zcashd-datadir` or of the wallet path; selecting the network in Zallet does
not append it
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `dump_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L119)).

### Classes of outcome

`build_actions` recognises 173 zcashd options. Every other option name is an
error that no flag overrides.

| Class | Count | Action | Effect |
|---|---|---|---|
| Mapped | 15 | `MapTo`, `MapMulti`, `CollectRpcCredential` | Written to a `zallet.toml` key. A `MapTo` option that repeats, or that collides with a related option (`testnet` with `regtest`), is an error. `rpcuser` and `rpcpassword` may appear once each. |
| Warned | 11 | `Warn` | A message on standard error, printed after the whole file has been processed; an error in any line returns before the messages are printed. Unless `--allow-warnings` is given, the command then fails without writing the configuration. |
| Ignored | 147 | `Ignore` | Nothing: 25 options with an entry of their own and the 122 node options in the array `node_options_unused_wallet`. |
| Error | all other names | none | `err-migrate-unknown-zcashd-option`; nothing is written. |

The warned options are `disablewallet` (unless `0`), `migration`,
`migrationdestaddress`, `paytxfee`, `rescan`, `salvagewallet`,
`zapwallettxes`, `flushwallet` (unless `1`), `preferredtxversion`, `daemon`
(unless `0`) and `rpcport`. Further warnings come from the credential rules.
An `rpcauth` entry for the cookie user `__cookie__` is dropped. `rpcuser` and
`rpcpassword` produce nothing when the password is absent or empty. With a
non-empty password, an empty user name is migrated with a warning, and a user
name containing `:`, equal to `__cookie__`, or equal to a migrated `rpcauth`
user produces a warning and is not migrated
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `resolve_rpc_credential`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L274)).

### Mapped options

| zcashd option | Zallet key | Notes |
|---|---|---|
| `orchardactionlimit` | `builder.limits.orchard_actions` | Accepts 0; zcashd requires at least 1. |
| `spendzeroconfchange` | `builder.spend_zeroconf_change` | `0` or `1`. |
| `txexpirydelta` | `builder.tx_expiry_delta` | At least 4. |
| `walletbroadcast` | `external.broadcast` | `0` or `1`. |
| `walletnotify` | `external.notify` | |
| `walletrequirebackup` | `keystore.require_backup` | `0` or `1`. |
| `exportdir` | `external.export_dir` | |
| `nuparams` | `consensus.regtest_nuparams` | May repeat. |
| `regtest` | `consensus.network` | Regtest if the value is `1`. |
| `testnet` | `consensus.network` | Testnet if the value is `1`. |
| `rpcauth` | `[[rpc.auth]]` | May repeat; split at the first `:`. |
| `rpcuser` | `[[rpc.auth]]` user | Combined with `rpcpassword`. |
| `rpcpassword` | `[[rpc.auth]]` `pwhash` | Stored as a salted hash. |
| `rpcbind` | `rpc.bind` | May repeat; the port 8234 is appended. |
| `rpcservertimeout` | `rpc.timeout` | Seconds. |

Several mapped options have no effect when Zallet starts. `zallet start`
accepts at most one `rpc.bind`: an empty list disables the [JSON-RPC](../glossary.md#json-rpc) server,
and a single non-loopback address requires `rpc.allow_insecure_remote_bind =
true`, which defaults to false
([`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74)).
A migrated file with several `rpcbind` values therefore does not start
without editing.

Two further conditions are not established by a successful conversion. The
command starts from the default configuration, and no zcashd option maps to
`[indexer.read_state_service]` or `indexer.validator_address`, both of which
the Zebra backend requires; they must be added before `zallet start` and before
any migration that uses the [chain backend](../glossary.md#chain-backend)
([`backends/zebra/src/chain.rs` § `read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L76)).
The part of an `rpcauth` value after the first `:` is copied without
validation and is parsed as a password hash only when the JSON-RPC server
starts
([`zallet-core/src/components/json_rpc/server/authorization.rs` § `PasswordHash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L183)).

The full option-by-option table, with the zcashd semantics
and the status of each target in Zallet, is in
[Configuration options](../zcashd-gap/config-options.md).

### Writing the file

After the warnings gate and then the beta gate, the command serialises
`ZalletConfig` with the mapped fields, the network, and `features.as_of_version`
set to the running version
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L26)).
Optional fields that no option set stay absent from the TOML; the output is not
a list of runtime defaults. Without `-o` it writes `zallet.toml` in the Zallet
data directory and never overwrites an existing file. With `-o -` it writes to
standard output. With `-o <path>` it overwrites an existing file only with
`-f`. All validation and warning failures occur before any TOML output. Once
writing starts, the file is opened (truncating it on the forced path) and
written directly, with no temporary file and no rollback, so an input/output
error can leave a partial file; a rerun to the default path then finds an
existing file
([`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159)).
The command writes nothing else and touches no database. The operator page is
[`migrate-zcash-conf`](../../cli/migrate-zcash-conf.md).

## `migrate-zcashd-wallet`

### Overview

The wallet importer does not read [BDB](../glossary.md#berkeley-db)
files itself. It runs `db_dump` on the file, parses the dump into a typed zcashd
wallet with the crate `zewif-zcashd`, exports that wallet to a
[ZeWIF](../glossary.md#zcash-wallet-interchange-format) document, enriches the
document with chain data and normalised seed material, stores the secrets in
the [keystore](../glossary.md#keystore), and hands the document to
`zcash_client_sqlite::zewif::import_wallet`, which creates the accounts and
stores the transactions in the [wallet database](../glossary.md#wallet-database).
Zallet then performs post-import work that the upstream importer does not do.

![Activity diagram of migrate-zcashd-wallet from the datadir lock to the import report check. Filesystem and database-initialisation effects are marked separately from imported wallet data. The chain and no-scan branches of birthday estimation are separate. Construction of the keystore sink comes before the keystore writes and fails without cleanup. An error in a keystore write and an import error both lead to provisional-mnemonic cleanup. The import has a preflight before its transaction. Watch-key registration and its exposure are separate transactions, and an error in either skips the later watch accounts but not the other two post-import functions. The backup reminder is printed after the post-import result is determined.](../diagrams/a12-pipeline.svg)

*Figure A12-1. Stages of `migrate-zcashd-wallet`, with each durable write
marked and the transaction scope of each group of writes. Omits: log output,
the printing of the mnemonic fingerprint, the passphrase retry loop and the
individual error variants.*

### Stages

The numbers are used by the tables below. Before stage 10, no key, account or
transaction from the source wallet has been imported. Filesystem and database
initialisation effects persist for the steps that were reached. Stage 1 sets
the data directory to owner-only access (on Unix) and creates or truncates the
`.lock` file before it tries to take the lock, and so before the beta gate
([`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58)).
Stage 2 creates the wallet database file or (on Unix) restricts the access of
an existing one, applies any
[schema migration](../glossary.md#schema-migration), and inserts a row in
`ext_zallet_db_version_metadata` when the last row does not match the running
build in package version, Git revision and cleanliness, even on a current
schema
([`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66)).
Stage 10 commits keystore rows in `wallet.db` before stage 11 takes the write
lock for the import.

1. **Lock and gates.** `run_with` takes the
   [datadir lock](../glossary.md#datadir-lock) for the whole run, then
   rejects a missing beta flag
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `MigrateZcashdWalletCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63)).
2. **Open.** Unless `--no-scan` is given it builds the
   [chain backend](../glossary.md#chain-backend); it then opens the database
   (`Database::open`) and constructs the `KeyStore`, which loads the
   [encryption identity file](../glossary.md#encryption-identity-file) and
   fails if it is absent. The import holds one
   pooled connection from stage 5 onwards. In stage 10 the construction of the
   sink and the storage of each seed, transparent key or [Sapling](../glossary.md#sapling-pool) key
   acquire another one. With an explicit `database.max_connections = 1`, which
   `Database::open` takes literally, the command can therefore wait
   indefinitely at `KeyStoreSecretSink::new`; the automatic
   [connection pool](../glossary.md#connection-pool) size leaves room for the
   second connection (derived from source)
   ([`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224)).
3. **Locate and dump.** `dump_wallet` resolves the path (default `wallet.dat`,
   joined like the configuration path above). With `--zcashd-install-dir` it
   runs `<dir>/zcutil/bin/db_dump`, which must exist. Otherwise
   `BDBDump::from_file` runs the `db_dump` whose path was compiled in, if that
   file still exists at run time, else a `db_dump` on `PATH`. The compiled-in
   `db_dump` is that of BDB 6.2.23, which the `zewif-zcashd` build script tries
   to build from a vendored archive on Linux, macOS, FreeBSD, OpenBSD and
   NetBSD; a failed build leaves only the `PATH` fallback. If this default
   lookup fails and `which` finds no `db_dump` on `PATH`, the command reports
   the utility as unavailable. Any other failure, including that of an existing
   `db_dump` under `--zcashd-install-dir`, is reported as a dump error
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `dump_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L119);
   [`zewif-zcashd 0.1.0-rc.9` `src/bdb_dump.rs` § `resolve_db_dump_path`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/bdb_dump.rs#L48)).
4. **Parse.** `collect_records` splits the dump into records; an unparsable
   database key aborts unless `--allow-warnings` is given, in which case it is
   skipped
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `collect_records`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L114)).
   `ZcashdParser::parse_dump_with_options` parses the records. If the wallet
   is encrypted under a [master key](../glossary.md#master-key), the command
   prompts for the passphrase and retries; a wrong passphrase is asked again
   up to three attempts. Some inconsistencies between records fail the parse
   (see [What the parser reads](#what-the-parser-reads)). The set of records
   the parser did not consume is discarded without a message.
5. **Network check.** `check_network` requires the wallet network to equal
   the configured network (Mainnet, Testnet or regtest)
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L229)).
   On regtest only, Zallet supplies a fallback network for a wallet without a
   `networkinfo` record.
6. **Build the interchange document.** With a chain backend, the command first
   takes a [chain snapshot](../glossary.md#chain-view) and reads its tip; an error in either ends the
   command. The export height is the
   [chain tip](../glossary.md#chain-tip) if its height is above 0, else the largest non-zero [expiry height](../glossary.md#expiry-height)
   among the wallet's transactions, else 0. `migrate_to_zewif` builds the
   document, and the parsed wallet is dropped
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L253);
   [`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L122)).
   The export fails when the phrase does not have the fingerprint that
   `mnemonichdchain` records, when a `unifiedaccount` or `unifiedaddrmeta`
   record names a viewing key that the wallet does not hold, when the legacy
   account cannot be derived from the mnemonic, or when the public key of a
   `key`, `ckey` or `wkey` record is not a valid curve point
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `MissingAccountUfvk`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L119);
   [`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `record_transparent_key`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L190)).
   On regtest the document's activation schedule is constructed from the
   destination's configured parameters (`derive_regtest_activations`), so the
   later upstream check of that schedule compares the destination
   configuration with itself and does not establish the source node's
   historical schedule
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `derive_regtest_activations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L617)).
7. **Normalise the seed material (memory only).** An encrypted secret store
   in the document is rejected. The mnemonic fingerprint is that of the first
   mnemonic seed in the store
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mnemonic_fingerprint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1140)).
   For a wallet with a [legacy seed](../glossary.md#legacy-seed) and no
   recorded phrase, the exporter has already placed the
   [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) there,
   unless the fingerprint in `mnemonichdchain` names another seed; Zallet
   derives none itself (see [Failure and retry](#failure-and-retry)). Two
   conditions together cause a
   [minted mnemonic](../glossary.md#minted-mnemonic): the store is absent or
   holds no mnemonic, and the document holds an account with provenance
   `zcashd_legacy`, viewing key `TransparentAddressSet` and no derived key
   source (`has_seedless_legacy_account`). The pinned exporter produces such an
   account whenever it has no mnemonic, so the case covers a wallet without any
   seed and a wallet that holds a legacy seed whose reconstructed mnemonic was
   withheld. The minted mnemonic has 24 English words and is
   generated from the system random number generator (`minted_seed`)
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mint_legacy_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1174)).
   The phrase exists only in memory at this point.
8. **Re-import guard.** `check_reimport` runs on the fingerprints of the
   existing zcashd-sourced accounts and on the fingerprint from stage 7 (see
   [Re-import guard](#re-import-guard)). A refusal here writes no key, account
   or transaction; the effects of stages 1 and 2 remain.
9. **Enrichment and birthday estimation.** With a chain backend, block hashes
   recorded on the transactions are looked up on the main chain; one without a
   returned height is ignored. With the Zebra backend a failed header lookup
   also counts as an absent block
   ([`backends/zebra/src/chain/reader.rs` § `block_header_by_hash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L172)).
   `backfill_mined_heights` then fills in missing mined heights, the
   [wallet birthday](../glossary.md#wallet-birthday) is estimated and the
   [treestate](../glossary.md#treestate) at the height below it (saturating at
   0) is fetched. With `--no-scan` only the estimate is computed (see
   [Birthday](#birthday-logic-and-its-risk)). `enriched_document` then rebuilds
   the document with the normalised secret store, a seedless legacy account
   anchored at the minted mnemonic, a normalised reserved-index derivation (see
   [Legacy account handling](#legacy-account-handling)), and the birthdays
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `enriched_document`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1329)).
10. **Key material into the keystore (K).** `KeyStoreSecretSink::new` obtains
    the keystore encryptor, so `init-wallet-encryption` must have run even for
    a wallet with no secrets. An error here returns directly: nothing has been
    stored, and no cleanup runs. The sink then stores every seed (a mnemonic
    phrase, a legacy seed, or both), then every
    transparent key, then every [Sapling](../glossary.md#sapling-pool) key; [Sprout](../glossary.md#sprout-pool) keys and extracted
    [unified spending keys](../glossary.md#unified-spending-key) are counted and produce warnings. Each call
    returns its error at once, which ends stage 10. This runs before any
    wallet-database import write and outside the write lock that A holds: each
    row write takes that shared lock for itself, so storing from inside A would
    deadlock
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `KeyStoreSecretSink::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L442);
    [`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L67)).
    For a transparent key the sink checks the secret against the recorded
    public key in its compressed or uncompressed serialisation
    ([`zallet-core/src/components/keystore/zewif.rs` § `store_transparent_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L168)).
    For a mnemonic that is not minted, the line naming its fingerprint as the
    seed of the legacy account is printed at the end of this stage, before the
    import.
11. **Upstream import (A).** Inside `DbConnection::with_mut`, holding the write
    lock, Zallet calls `import_wallet` with `DiscardSecrets`, because the
    secrets are already stored
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `import_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L498)).
    Before opening its transaction, `import_wallet` checks the network and the
    regtest [activation heights](../glossary.md#activation-height), every seed
    against its fingerprint, and every compressed transparent key against its
    public key; an entry with an uncompressed public key is classified without
    a check of its secret and is later reported as skipped
    ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `check_transparent_key`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1105)).
    It then runs one `transactionally` scope that imports each account,
    registers the standalone transparent keys and redeem scripts, sets a chain
    tip if at least one account was imported and none is known, tries to store
    each transaction, and marks transparent addresses as exposed (the rules are
    under [Durable boundaries](#durable-boundaries))
    ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_wallet`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L889)).
    Account creation inside this scope also changes wallet-wide state; see
    [Durable boundaries](#durable-boundaries).
    If a K write or A returns an error and the mnemonic was minted,
    `remove_provisional_mnemonic` attempts to delete it (see
    [Failure and retry](#failure-and-retry))
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `remove_provisional_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1058)).
12. **Report.** `log_import_report` logs the imported and skipped accounts,
    the registered keys and scripts and the stored transactions, and, when the
    document has at least one address-book entry, a warning that the address
    book was not migrated
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `log_import_report`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1420)).
    For a minted mnemonic, a notice and its fingerprint are printed now.
    The exposure height for stage 13 is then chosen: the height of the birthday
    chain state plus 1, else the no-scan estimate, else 0
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `exposure_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L535)).
13. **Post-import work (P).** `finish_import` runs three functions, each
    attempted even if an earlier one returned an error; the first error is
    returned and the others are logged
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `finish_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L563)):
    - `register_watch_pubkeys` registers watch-only public keys (from zcashd
      `importpubkey`) that the upstream importer has no path for. An entry
      with [spend authority](../glossary.md#spending-key) is left to the upstream importer. The function skips
      uncompressed or unparsable keys and addresses that the wallet already
      tracks as derived or that another account holds. For each account with
      candidates it commits the registration and then, in a second
      transaction, the exposures. An error in either ends the function: an
      error in the second leaves the registration committed, earlier accounts
      stay committed, and later accounts are not attempted
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `register_watch_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L815)).
    - `expose_spending_key_addresses` selects from the document's compressed
      standalone transparent [spending keys](../glossary.md#spending-key) those
      that were not skipped and whose address is not a derived [receiver](../glossary.md#receiver) of an
      account in the import report, and marks their addresses as exposed, so
      that `listaddresses` reports them. An address that an account outside the
      report already holds is not excluded
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `expose_spending_key_addresses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L956)).
    - `expose_registered_script_addresses` marks every unexposed
      [pay-to-script-hash address](../glossary.md#pay-to-script-hash-address)
      of a standalone script held by an account in the import report. If the
      import upgraded an existing account, this includes scripts that the
      account held before
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `expose_registered_script_addresses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1022)).
14. **Partial-import check.** Only if every P function succeeded,
    `check_import_report` fails with `NothingImported` when the document has
    accounts and none was imported, and with `PartialImport` when an account
    or a transparent spending key was skipped, unless `--allow-partial-import`
    is given
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_import_report`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1522)).
    The check sees only what the upstream report lists. If the private key of
    a transparent key record fails export conversion, the exporter prints a
    warning on standard error and omits the entry from the secret store. The
    address and public key were attached to the document before that, with a
    spend authority, so neither A nor `register_watch_pubkeys` registers a standalone
    receiver for them. The loss does not by itself produce `PartialImport`
    ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L82);
    [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `account_watch_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L751)).
15. **Backup reminder and warnings.** After `finish_import` has produced its
    result (the first P error or the verdict of stage 14),
    `print_backup_reminder` runs, and the saved result is then returned. The
    reminder tells the operator to keep `wallet.dat` and to back up both
    `wallet.db` and the
    [encryption identity file](../glossary.md#encryption-identity-file)
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `print_backup_reminder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1117)).

There is no `catch_unwind` around the parser. A panic in `zewif-zcashd` aborts
the process in stage 4, so no source-wallet material has been imported; the
effects of stages 1 and 2 remain.

### Durable boundaries

| Stage | Writes | Transaction scope | Source |
|---|---|---|---|
| 1 | Data-directory permissions (Unix) and the `.lock` file, created or truncated; the lock is held until the command returns. | Not a database write. | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58) |
| 2 | Creation of the database file, or its permission change (Unix); schema migrations if the database is new or older than the code; a row in `ext_zallet_db_version_metadata` if the last row does not match the package version, Git revision and cleanliness of the running build. | Those of the migration machinery (see [Data model](data-model.md)); the metadata row is one autocommitted statement. | [`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66) |
| 10, per seed | One row in `ext_zallet_keystore_mnemonics` (`ON CONFLICT … DO UPDATE` of `backup_confirmed` only) or `ext_zallet_keystore_legacy_seeds` (`ON CONFLICT … DO NOTHING`). | One autocommitted statement on a pooled connection. | [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638); [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L783) |
| 10, per transparent key | One row in `ext_zallet_keystore_standalone_transparent_keys` (`ON CONFLICT (pubkey) DO NOTHING`). | One explicit transaction per key: the sink passes a single key per call. | [`zallet-core/src/components/keystore.rs` § `store_encrypted_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L883) |
| 10, per Sapling key | One row in `ext_zallet_keystore_standalone_sapling_keys` (`ON CONFLICT (dfvk) DO UPDATE`). | One autocommitted statement. | [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L855) |
| 11 | New accounts, or the viewing key of an existing one; for each new account a [wallet rewind](../glossary.md#wallet-rewind) to its birthday, which can truncate scanned state, [note commitment tree](../glossary.md#note-commitment-tree) data and the [scan queue](../glossary.md#scan-queue) of an existing database; the default [unified address](../glossary.md#unified-address) and the transparent addresses up to the [gap limit](../glossary.md#gap-limit); standalone transparent [receivers](../glossary.md#receiver) and scripts; chain tip; transactions with their outputs and the tracking records their storage derives; deletions from the transaction-retrieval queue; address exposures. | One `transactionally` scope; any error rolls all of it back. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L975); [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L648) |
| 10 (entry writes) or 11, returned error with a minted mnemonic | At most one `DELETE` from `ext_zallet_keystore_mnemonics`. | One autocommitted statement. | [`zallet-core/src/components/keystore.rs` § `delete_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L702) |
| 13, `register_watch_pubkeys` | Standalone public-key receivers, then their exposures. | Up to two transactions per account that has candidates, committed in that order; none for the accounts after an error. | [`zallet-core/src/components/database/connection.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L278) |
| 13, `expose_spending_key_addresses` | Exposures. | At most one transaction. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `mark_transparent_addresses_exposed`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2447) |
| 13, `expose_registered_script_addresses` | Exposures. | At most one transaction. | same |

Standard output (the fingerprint lines, the notice, the reminder) is not a
durable boundary, but the fingerprint line of a mnemonic that was not minted is
printed before stage 11 and so also appears when the import later fails.

The rules by which A derives wallet state are as follows (derived from source).

- **Existing account.** When an item of the [incoming viewing key](../glossary.md#incoming-viewing-key) matches an
  account already in the database, no account is created. If the new key covers
  the existing one and adds to it, the existing row receives the new viewing
  key and keeps its identifier, name, account kind, key source, spending-key
  flag and birthday, and no rewind takes place; otherwise the result is
  `AccountCollision`. The import report lists an upgraded account under its
  name in the document
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `add_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L481);
  [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `upgrade_account_ufvk`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2264)).
- **Chain tip.** Account creation establishes a tip when the account birthday
  is above Sapling activation. If the wallet still knows none, A assumes the
  largest of the export height, the highest mined height in the document and
  the wallet birthday, with `--no-scan` as well
  ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `assumed_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1019)).
- **Transactions.** Each transaction is tried once, by mined height and then
  [transaction ID](../glossary.md#transaction-id), with unmined ones last, and is stored if it involves the
  wallet as it stands then: its keys, its receivers and the outputs already
  recorded. The order does not follow spending dependencies. A transaction
  relevant only because it spends a wallet output of its parent is not stored
  if it is tried before that parent. An attempt that stores no transaction can
  still extend the chain tip to the mined height and remove
  the transaction from the retrieval queue. The report counts as stored every
  transaction present after its attempt, including one that was there before
  ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1411);
  [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L988)).
- **Exposure.** A recorded exposure height is applied to an address that the
  wallet recognises. An address without one is marked exposed when an address
  at a higher child index of the same account and scope is exposed by the
  document or by one of its transactions, at the lowest such height. A receiver
  that was exposed before the document was applied, such as the default address
  of a new account, is not evidence for lower indices. Other keypool addresses
  stay unexposed
  ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `mark_addresses_exposed`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1257)).

### Failure and retry

The tables are derived from the source at the baseline. No wallet file was
migrated to produce them, and no test asserts the retry outcomes except the
property tests of `check_reimport`. "K" is the set of keystore rows written in
stage 10, "A" the import transaction, "P" the post-import transactions. The
tables cover errors that the command returns. The effects of stages 1 and 2
persist in addition to what "Already committed" lists, as far as those stages
were reached. A wallet is classified by the records it holds, not by the zcashd
version that wrote it: zcashd does not create a mnemonic for an encrypted
wallet when it loads it, but only when the wallet is unlocked
([`zcashd` `src/wallet/wallet.cpp` § `HaveMnemonicSeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6724)).

**Wallet with a [mnemonic phrase](../glossary.md#mnemonic-phrase)** (a
`mnemonicphrase` or `cmnemonicphrase` record, written by zcashd 4.7.0 or later):

| Failure point | Already committed | What a rerun does |
|---|---|---|
| Stages 1 to 9, including the passphrase, inconsistent records, network check, export and a guard refusal, and `KeyStoreSecretSink::new` | No source-wallet material. | Runs from the start. |
| Stage 10, entry *n* (phrase in a language other than English, invalid key, key that does not match its public key, input/output error) | K entries 1 to *n*−1. The sink also checks each phrase and seed fingerprint, storing a seed before its fingerprint check, so a fingerprint mismatch would leave entry *n* as well; the parser has already verified both. | Stores the same rows again without duplicates and fails at the same entry if the cause is in the data. The stored rows remain. |
| Stage 11, before or inside the transaction (derivation mismatch, decoding, [frontier](../glossary.md#frontier), transaction parse, [transaction ID](../glossary.md#transaction-id) mismatch, `AccountCollision` with an account of the database that already holds a viewing key of the document, other conflict, SQLite) | All of K. No write of A: the preflight failed before the transaction opened, or the transaction rolled back. | Runs the import again. |
| Stage 13, any function | K, A, and every P transaction that committed. A watch-key registration can be committed without its exposure, and other receivers can already have been exposed by A. | Refused by the guard if A left a qualifying derived account: `MultiImportDisabled`, or `DuplicateImport` with `--allow-multiple-wallet-imports`. If A only upgraded existing accounts that do not qualify, the guard permits the rerun, and A can then fail with `AccountCollision`. No operation resumes P for the committed accounts. |
| Stage 14, `PartialImport` | K, A and P. | As for stage 13. The message directs the operator to a fresh `wallet.db` and `--allow-partial-import`. |

`NothingImported` is not an outcome of this pipeline with the pinned exporter.
`build_accounts` always appends the synthesized `Legacy` account
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L98)),
stage 7 gives it a seed in every case where it lacks one, and `import_account`
imports such an account by derivation, creating or upgrading an account, or
returns an error that rolls back A
([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1508)).
A successful A therefore contains the legacy account, and the
`NothingImported` check protects the generic report contract (derived from
source).

**Wallet with a [legacy seed](../glossary.md#legacy-seed) and no mnemonic
phrase** (an `hdseed` or `chdseed` record only): as for a mnemonic wallet, if
the reconstructed mnemonic is not withheld (see below).
The parser reads the plaintext `hdseed` record, or decrypts `chdseed`, and
requires a 32-byte seed whose fingerprint is the record key
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_hdseed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L839)).
The exporter places the
[reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) and then the
legacy seed in the secret store, and K stores both
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39)).
The derivation is deterministic, so a rerun computes the same fingerprint and
the guard recognises a committed import as a duplicate. The reconstruction is
the English [BIP 39](../references.md#bip-39) phrase whose entropy is the
32-byte seed itself: the helper increments the first byte only if that length
or value is refused as entropy, which does not occur for 32 bytes
([`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15)).
zcashd uses its selected language, and it additionally rejects a
candidate for which the unified spending key of account 0 or the transparent
account key of the legacy account cannot be derived, and then tries the next
byte
([`zcashd` `src/zcash/address/mnemonic.cpp` § `FromLegacySeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/mnemonic.cpp#L50)).
The Rust helper does not reproduce that rejection, so the two agree when
zcashd uses English and accepts its first candidate (derived from source).

A recorded phrase takes precedence over the reconstruction. Without one, the
exporter withholds the reconstructed mnemonic, and exports the legacy seed
alone, if the `mnemonichdchain` record names another seed fingerprint. The
exporter's second comparison, with the fingerprint of a skipped encrypted phrase, applies
only to `EncryptedKeyPolicy::Skip`, which Zallet does not use
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `Skipped`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L940);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `EncryptedKeyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L204)).
When the reconstruction is withheld, Zallet mints a mnemonic for the legacy
account, and the seedless table below applies. A wallet that holds both a recorded phrase and an
`hdseed` or `chdseed` record is a mnemonic wallet; K stores its
legacy seed as well.

A Mainnet or Testnet wallet without `networkinfo` (see
[What the parser reads](#what-the-parser-reads)) stops in stage 4, before any
of this.

**Wallet with a minted mnemonic** (no recorded phrase, and no legacy seed or a
withheld reconstruction; called seedless below because its legacy account has
no recorded seed):

| Failure point | Already committed | What a rerun does |
|---|---|---|
| Stages 1 to 9, and `KeyStoreSecretSink::new` | No source-wallet material. From stage 7 on a minted phrase exists, only in memory. | Runs from the start and mints a different mnemonic. |
| Stage 10, entry *n* | K entries 1 to *n*−1. The minted mnemonic is stored first, or directly after the legacy seed when the reconstructed mnemonic was withheld; cleanup then attempts to delete it. | Mints a new mnemonic and stores the other rows again without duplicates. |
| Stage 11 | K; no write of A. Cleanup attempts to delete the minted mnemonic. | As above. |
| Stage 13 or 14 (`PartialImport`) | K, the minted mnemonic, A and the P transactions that committed. | Refused with `MultiImportDisabled`. With `--allow-multiple-wallet-imports` the new mnemonic has a new fingerprint and is not recognised as a duplicate. A then fails with `AccountCollision` if the first import created an account for a Sapling key or a unified key of the wallet, and with `StandaloneImportConflict` if the first legacy account holds any of the standalone transparent spending keys or redeem scripts. Otherwise A commits a second legacy account, and P skips watch-only public keys that the first account holds. |

Cleanup (`remove_provisional_mnemonic`) deletes the minted mnemonic only after
it has decoded the fingerprint and found no account whose derived source names
it; a derivation recorded on an account imported from a viewing key is not
consulted. If decoding, that query or the deletion fails, or such an account
exists, the row stays and a warning names it; `list_seed_fingerprints` and
`select_seed` then see it
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `seed_is_referenced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1102)).
A deletion that removes no row (the phrase was never stored) is not an error.

Both conflict outcomes are derived from the source. The database refuses an
account whose viewing key another account already holds, unless the import adds
capability to that account
([`zcash_client_sqlite 0.24.0` `src/error.rs` § `AccountCollision`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/error.rs#L136)),
and a standalone public-key receiver or redeem script that another account
already holds
([`zcash_client_sqlite 0.24.0` `src/error.rs` § `StandaloneImportConflict`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/error.rs#L325);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_script`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1182)).
Accounts are imported before standalone keys, so `AccountCollision` is
returned first. The error escapes the import transaction, and cleanup then
attempts to delete the new mnemonic.

**Abrupt exit.** Cleanup runs only on a returned error, and the command keeps
no record of an interrupted stage. An interrupt or termination signal ends the
command only when the migration future yields at an `.await`. The command then
returns without an error, without a completed import and without the backup
reminder. Between the construction of the sink and the
return, only the cleanup awaits; the entry writes, A and P run without yielding
([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)),
and a process kill or crash can occur anywhere. An exit after a keystore
commit can leave a minted mnemonic and the earlier K rows without cleanup or
warning. A kill or crash after A commits can leave any completed prefix of the P
transactions. A rerun then applies the ordinary guard and does not resume the
interrupted stage (derived from source).

![Activity diagram of a rerun: the minted or resolved fingerprint, whether a qualifying fingerprint exists, whether the multiple-import flag is given, whether the fingerprint is known, and the outcomes of the second import.](../diagrams/a12-retry.svg)

*Figure A12-2. Decision taken by a rerun of `migrate-zcashd-wallet` after a
failure, for the three kinds of wallet. Omits: failures that recur
deterministically, and reruns on a database that holds a different imported
wallet.*

### Re-import guard

`existing` is the set of seed fingerprints of every derived account whose key
source is `zcashd_mnemonic` or `zcashd_legacy`. It does not consult the
keystore, transaction history or any completion marker, and the accounts of
standalone Sapling keys, which are imported from viewing keys, do not count.
`check_reimport`
accepts any import into a database where that set is empty, including one in
which an earlier import only upgraded accounts that do not qualify (see
[Durable boundaries](#durable-boundaries)). Otherwise it
returns `MultiImportDisabled` unless `--allow-multiple-wallet-imports` is
given, and `DuplicateImport` if the incoming mnemonic fingerprint is in the set
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_reimport`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1494)).
A stable fingerprint (recorded or reconstructed mnemonic) therefore prevents a rerun of
the same wallet once an import has left a qualifying account with it, while a
newly minted fingerprint passes with the flag.
The set is read on the command's database handle before stage 10, outside the
import transaction
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `existing_zcashd_sourced_accounts`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L343)).
The datadir lock serialises cooperating commands that use the same data
directory, such as `zallet start` or a second migration. It does not exclude a
writer that reaches the same database file from another data directory, which
an absolute `database.wallet` path permits
([`zallet-core/src/config.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L199)).

### Atomicity

The four questions of the repository's database write atomicity rules
(`AGENTS.md`, section "Database Write Atomicity"), answered for the import:

1. **How many writes?** K issues one write per seed, transparent key and
   Sapling key, each committed on its own. A is one transaction, but it
   contains many statements, including account-triggered rewinds of
   wallet-wide scan state. A returned error with a minted mnemonic adds at
   most one `DELETE`. P adds up to two transactions per imported account with
   watch-only public keys, plus two.
2. **Must they land together?** K is written before A by design, so that no
   account exists without its secrets
   ([`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L67)).
   K without A leaves keystore rows without the incoming accounts; the code
   accepts this because every K write is idempotent. Such a row is not
   necessarily unused: a standalone receiver that the wallet already held for
   the same public key, or a multisig script that contains it, can use the
   secret from then on (question 4). A is atomic. A without P is
   accepted explicitly in `finish_import`: watch-only public keys may be
   unregistered or registered without exposure, and the addresses of
   standalone keys and redeem scripts may stay unexposed and absent from
   `listaddresses`. The unit of commitment inside P is the transaction, not the
   function.
3. **What happens on retry?** Before A commits, a rerun repairs K and retries
   A. After A commits, the guard refuses a rerun of a wallet with a stable
   fingerprint if a qualifying derived account exists, and nothing resumes P.
   A missing watch-only public key or representable redeem script can be added
   one at a time with [`import-address --account`](#import-address), which can
   also queue a rescan but does not run the exposure pass of the migration.
   Repeating the complete migration needs a new `wallet.db`.
   A seedless wallet rerun with `--allow-multiple-wallet-imports`
   starts a new import rather than repairing the first (see the seedless
   table). The guard reads outside the import transaction (see above).
4. **Does any read path see only one side?** Yes. `z_exportkey` reads
   `ext_zallet_keystore_standalone_sapling_keys` directly, so it exports a
   migrated Sapling spending key once K has committed, whether or not A created
   the account that tracks the key's notes
   ([`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27)).
   A keystore mnemonic that no account uses is visible to `getwalletinfo` and
   to seed selection. `signmessage` first looks up the address in the wallet's
   receiver metadata, and only a `StandalonePubkey` receiver supplies the public
   key for the keystore lookup
   ([`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `get_transparent_secret_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L70)).
   Spending collects the public keys of an account's standalone receivers and
   of its standalone multisig scripts in the same way
   ([`zallet-core/src/components/json_rpc/utils.rs` § `standalone_transparent_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L115)).
   Neither lookup considers which import registered the receiver. Once K has
   committed, a receiver that existed before the migration can therefore sign,
   and can spend if the other conditions of a send are met, even if A rolled
   back (derived from source).

### What the parser reads

The parser is `ZcashdParser::parse`
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L246)).
A [record type](../glossary.md#record-type) is the key name of a
[`wallet.dat`](../glossary.md#walletdat) entry. zcashd reads most of these
records in `ReadKeyValue`, and reads `minversion` in `LoadWallet` and the two
best-block records in `ReadBestBlock`
([`zcashd` `src/wallet/walletdb.cpp` § `ReadBestBlock`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L283);
[`zcashd` `src/wallet/walletdb.cpp` § `minversion`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L932)).

| Handling | Record types |
|---|---|
| Required; absence is an error | `bestblock`, `defaultkey`, `version`, `minversion`; for a wallet written by zcashd 5.0.0 or later also `networkinfo`, `orchard_note_commitment_tree` and transparent key material (`key`, or `ckey` in an encrypted wallet) |
| Plaintext and encrypted forms together | Error (`InconsistentKeyEncryption`) for `key` with `ckey`, `sapzkey` with `csapzkey`, and `zkey` with `czkey`. For `hdseed` with `chdseed`, and `mnemonicphrase` with `cmnemonicphrase`, the two record keys must be equal. The plaintext record is used; the encrypted one is still decrypted and validated, and fails the parse if its value is invalid |
| Metadata checks; failure is an error | For plaintext `key`, `sapzkey` and `zkey`: a count different from that of the metadata records `keymeta`, `sapzkeymeta` or `zkeymeta`, or a key without its metadata record. For `ckey` and `csapzkey`: a key without its metadata record; the counts are not compared. Without any key record, `keymeta` records alone are an error, while `sapzkeymeta` or `zkeymeta` records alone pass. `wkey` has no metadata record |
| Key checks; failure is an error | A `key` without its checksum; a `ckey`, `csapzkey` or `wkey` secret that does not derive the recorded key; a seed or phrase whose fingerprint is not the record key; more than one record of a seed or phrase type; a phrase invalid in its recorded language; a `sapextfvk` marker other than `'1'`, or two `sapextfvk` with one [incoming viewing key](../glossary.md#incoming-viewing-key); a `unifiedfvk` for another network or not keyed by its fingerprint; a non-zero `unifiedaccount` or `unifiedaddrmeta` value |
| Parsed | `key`, `keymeta`, `ckey`, `wkey`, `watchs`, `cscript`, `pool`, `name`, `purpose`, `sapzaddr`, `sapextfvk`, `sapzkey`, `sapzkeymeta`, `csapzkey`, `zkey`, `zkeymeta`, `tx`, `hdseed`, `chdseed`, `mnemonicphrase`, `cmnemonicphrase`, `mnemonichdchain`, `unifiedaccount`, `unifiedfvk`, `unifiedaddrmeta`, `recipientmapping`, `mkey` |
| Parsed but unused by the export | `bestblock_nomerkle`, `orderposnext`, `witnesscachesize`, `defaultkey`, `pool` |
| Error | `czkey` without `zkey` (encrypted Sprout keys): `EncryptedSproutUnsupported` fails the whole import |
| Not parsed, discarded without a message | `vkey`, `destdata`, `acc`, `acentry`, `hdchain`, any other name |

Sources:
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L451);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_encrypted_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L522);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_sprout_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L687);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_hdseed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L839);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_mnemonic_phrase`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L904);
[`zewif-zcashd 0.1.0-rc.9` `src/error.rs` § `InconsistentKeyEncryption`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/error.rs#L150).
`--allow-warnings` relaxes none of these checks.

`wkey` is parsed in the layout that zcashd reads: a version, the private key
without a checksum, two times and a comment
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_wallet_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L557)).
zcashd at the baseline reads this record and creates none, but its wallet
recovery (`-salvagewallet`) copies existing ones into the new file
([`zcashd` `src/wallet/walletdb.cpp` § `Recover`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L1238)); see
[the storage comparison](../zcashd-gap/storage-and-keys.md#record-wkey).
`unifiedaccount`, `unifiedfvk` and `unifiedaddrmeta` are read independently of
each other
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_unified_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L769));
an account or address record without its `unifiedfvk` passes the parser and
fails the export. Two `unifiedaccount` records that name one viewing key
collapse into the later one, so there is one account per distinct viewing key.
Lenient parsing (`--allow-warnings`) skips only a `tx` record whose value
returns a parse error, and prints the whole record value in hexadecimal to
standard error. That value is zcashd's wallet transaction, which holds wallet
metadata besides the network transaction. A `tx` record whose key does not parse as a transaction
ID, or a duplicate transaction ID, is an error in either mode, and parsing a
`tx` value uses assertions that panic on some legacy encodings
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_transactions`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L1121)).
The parser network rule: `networkinfo` is
authoritative; its absence is an error for a wallet from zcashd 5.0.0 or later
and requires the fallback network otherwise
([`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_network_info`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L1016)).
Because Zallet supplies a fallback only on regtest, a Mainnet or Testnet wallet
from before 5.0.0 without `networkinfo` fails (derived from source).

### What the importer drops

![Mapping from groups of wallet.dat records through elements of the ZeWIF document to keystore tables, wallet tables, or discarded, with each edge labelled by its transformation and condition.](../diagrams/a12-lineage.svg)

*Figure A12-3. Lineage of `wallet.dat` record groups through the interchange
document to Zallet's stores. Omits: per-field transformations inside a
group, record types discarded by the parser, the records whose selected fields
only feed other elements (named in the legend), and the post-import
registration of watch-only public keys.*

| zcashd material | Outcome in Zallet | Source |
|---|---|---|
| Mnemonic phrase and its metadata (`mnemonicphrase`, `cmnemonicphrase`, `mnemonichdchain`) | The phrase is identified by the fingerprint of its own seed, and is exported also without `mnemonichdchain`. A phrase in a language other than English is exported and then fails stage 10. zcashd's backup flag is dropped. A new keystore row starts with an unconfirmed [backup confirmation](../glossary.md#backup-confirmation); an existing confirmed row stays confirmed. | [`zewif-zcashd 0.1.0-rc.9` `src/zcashd_wallet/mnemonic_seed.rs` § `recorded_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_wallet/mnemonic_seed.rs#L120); [`zallet-core/src/components/keystore/zewif.rs` § `store_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L133); [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638) |
| Legacy seed (`hdseed`, `chdseed`) | Stored in the keystore, also when the wallet has a mnemonic phrase. Without a recorded phrase, its reconstructed mnemonic is the derivation root unless `mnemonichdchain` names another seed; the reconstruction is then withheld and a mnemonic is minted (see [Failure and retry](#failure-and-retry)). | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L82) |
| Transparent key whose private key the exporter cannot convert | The secret is dropped with a warning on standard error and reaches neither K nor A; not reported as skipped. The address and public key stay in the document with a spend authority, and no receiver is registered for them. An invalid public key fails the export instead. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L82); [`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `record_transparent_key`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L190) |
| Uncompressed transparent key | Secret stored under its compressed public key. The upstream importer skips the entry (`UncompressedPubKey`) and registers no receiver, so `PartialImport` follows unless allowed. Its address is counted as not recognised unless the wallet already holds it. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `register_transparent_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1141) |
| Compressed transparent key (`key`, `ckey`, `wkey`) | Secret stored. The exporter merges records by address and keeps the first owner assigned. The owner of a `key` or `ckey` is the unified or legacy account whose seed fingerprint and account index its metadata names, if that account's viewing key derives the public key at the recorded path; an unclaimed `unifiedfvk` is never a candidate. Otherwise, and for a `wkey` that no such record precedes, it is the legacy account. The upstream importer requests registration with the owner of the address and counts the request in `transparent_keys_registered`. A new row results only if the address is new to the wallet: a derived or address-only row stays with the account that holds it, even another one, an address-only row of the same account gains the public key, and a standalone public key of another account is an error (`StandaloneImportConflict`). `NoOwningAccount` is a generic outcome; the pinned exporter emits an address for every such key. The times and comment of a `wkey` are dropped. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `attach_transparent_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L62); [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `transparent_key_route`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L556); [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_pubkey_inner`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1098) |
| Watch-only script without a standard transparent address encoding | Dropped by the exporter with a warning on standard error. | `attach_transparent_addresses` above |
| Watch-only address with no public key or script | Merged with an earlier record of the same address, else recorded on the legacy account; counted as not recognised (`addresses_not_recognized`) unless the wallet already knows the address. | same |
| Redeem script the wallet cannot represent | Counted, not stored. | `register_transparent_keys` |
| Sprout spending keys (`zkey`) | Counted with a warning; not stored. The Sprout addresses are attached to the legacy account and not stored. | [`zallet-core/src/components/keystore/zewif.rs` § `store_sprout_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L224) |
| [Sapling](../glossary.md#sapling-pool) spending keys (`sapzkey`, `csapzkey`) | Each is stored in the keystore as a standalone key. A key whose external incoming viewing key no other exported account scans with also becomes an account of its own, which recognises its notes. Zallet's send methods never use the stored key, and most such accounts cannot be spent from (see [Legacy account handling](#legacy-account-handling)). | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419); [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1508) |
| Imported Sapling [full viewing keys](../glossary.md#full-viewing-key) (`sapextfvk`) | Each key whose external incoming viewing key no other exported account scans with becomes a view-only account. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L98) |
| [Sapling addresses](../glossary.md#shielded-payment-address) (`sapzaddr`) | The exporter attaches each address to the account whose key views it, else to the legacy account, and adds some default addresses that zcashd left unrecorded. `import_account` records only transparent addresses, so the list of addresses handed out is lost. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `attach_sapling_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L261) |
| Unified address metadata (`unifiedaddrmeta`) | The exporter reconstructs each unified address with its [diversifier index](../glossary.md#diversifier-index). `import_account` ignores these entries, including their transparent receivers. Some of the same receivers can exist through the account's own default and gap-limit address derivation. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `attach_unified_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L382) |
| Address book (`name`, `purpose`) and recipient mappings (`recipientmapping`) | Merged by address into address-book entries (recipient mappings with an empty unified address are skipped); the number of entries is counted, and a warning that the address book was not migrated appears when it is positive. The recipient unified address of a sent output is lost. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/address_book.rs` § `build_address_book`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/address_book.rs#L11) |
| Transaction metadata (comments, order position, receive time), sent and received output records | Not read by the upstream importer. Each raw transaction is tried once against the destination wallet's state at that moment (including accounts that existed before the import), and is stored only if relevant then (see [Durable boundaries](#durable-boundaries) and [Birthday](#birthday-logic-and-its-risk)). | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1411) |
| Note commitment tree, [witness cache](../glossary.md#witness-cache), best block, key metadata, [keypool](../glossary.md#keypool) records | Not stored as records; the trees are rebuilt by scanning. Selected fields feed the export: the first hash of the `bestblock` locator gives the export block hash, or zero if the locator is empty; zcashd at the baseline writes an empty `bestblock` and puts the locator in `bestblock_nomerkle`. Key metadata gives transparent derivation paths and scopes, and the [Orchard](../glossary.md#orchard-pool) [note positions](../glossary.md#note-position) give mined heights. | [`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L122); [`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `best_block_hash`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L184); [`zcashd` `src/wallet/walletdb.cpp` § `WriteBestBlock`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L276) |

The record-by-record outcome table, with columns for bytes kept, export,
address recognition, balance, spend authority and outgoing history, is in
[Storage and keys](../zcashd-gap/storage-and-keys.md). The user-facing list is
in the [zcashd migration guide](../../zcashd/README.md#what-is-not-migrated).

### Birthday logic and its risk

The importer computes one birthday estimate for the whole wallet.
`earliest_activity_estimate` returns the smaller of the lowest recorded mined
height and the lowest non-zero expiry height among unmined transactions minus
`EXPIRY_HEIGHT_MARGIN` (1000 blocks), saturating at 0; a transaction with
neither contributes nothing
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `earliest_activity_estimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1264)).
The exported document carries a mined height only for transactions that have
an entry in zcashd's Orchard note-position map, which zcashd keeps for
transactions with wallet-received Orchard notes
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/transactions.rs` § `collect_tx_heights`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/transactions.rs#L33);
[`zcashd` `src/rust/src/wallet.rs` § `wallet_note_positions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rust/src/wallet.rs#L588)).
The document carries a block hash only for a transaction with a non-zero block
hash and a non-negative index in its block
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/transactions.rs` § `convert_transaction`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/transactions.rs#L41)).
In chain mode `backfill_mined_heights` therefore first assigns heights from
block hashes that resolve on the main chain to the transactions without one
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `backfill_mined_heights`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1288)).

Three heights must be distinguished: the estimate, the height of the prior
chain state handed to the upstream importer, and the stored account birthday,
which `AccountBirthday::height` computes as the prior height plus 1. The table
applies to accounts that A creates; an upgraded account keeps its birthday
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4057)).

| Mode | Estimate and prior chain state | Stored birthday | Basis reported upstream |
|---|---|---|---|
| Chain (default) | Estimate = the smaller of the transaction estimate and the tip, of those that exist; the tip counts only above 0; 0 if neither exists. The treestate as of estimate − 1 (saturating at 0) is fetched; a missing treestate fails the import. Every account receives that chain state, and `recover_until` = tip when the tip is above 0. | estimate, or 1 when the estimate is 0 | `ChainState` |
| `--no-scan` | An account that `zewif-zcashd` gave a height (the lowest note-position mined height among its relevant transactions) keeps it; any other account gets the estimate, else 0. The prior height is that height − 1, saturating at 0, with empty note commitment tree frontiers and a zero block hash. | that height, or 1 when it is 0 | `BirthdayHeight` |
| Neither height nor chain state | Prior height = Sapling activation − 1, saturating at 0 (not reached by Zallet's enrichment). | Sapling activation, or 1 when it is absent or 0 | `SaplingActivation` |

Sources:
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L411);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `set_recover_until_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1379);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `set_account_birthdays`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L198);
[`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `account_birthday`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L708).

The estimate can be later than the wallet's real first activity, and the
scan then starts above history that only the chain holds. Derived from the
source at the baseline:

- Without a transaction estimate, a new account gets the tip as its birthday in
  chain mode if the tip is above 0, and 1 with `--no-scan`. In chain mode,
  history that zcashd never recorded is then not scanned; examples are keys
  imported with `importprivkey` and `rescan=false`, and transactions removed by
  `zapwallettxes`.
- A transaction contributes nothing if its block hash does not resolve, it has
  no mined height from the note-position map, and it has no expiry height.
  Transactions before [Overwinter](../glossary.md#network-upgrade) have no
  serialised expiry field. Before [NU5](../glossary.md#network-upgrade), zcashd
  normally writes an expiry of zero into [coinbase transactions](../glossary.md#coinbase-transaction), and
  consensus ignores that field for them
  ([ZIP 203](../references.md#zip-203), Final).
- If the tip is at height 0, it is left out of the minimum, so a positive
  transaction estimate leads to a request for a treestate that the chain does
  not have, and the import fails.
- The margin of 1000 blocks is a heuristic. zcashd's expiry delta is
  configurable (`txexpirydelta`)
  ([`zcashd` `src/wallet/wallet.cpp` § `expiryDelta`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6887)),
  so an unmined transaction whose expiry was set more than 1000 blocks after
  its creation yields an estimate later than its creation. The estimate is
  exact only for the transactions that contribute a mined height, and nothing
  bounds history that is absent from `wallet.dat`.

All transactions in the document are carried into A, including unmined ones and
ones recorded against blocks outside the main chain, because the post-import
scan does not recover them. Each is tried once, against the destination wallet's
keys and receivers as they stand at that point of A. Watch-only public keys are
registered only in P, after A, and A has no second pass, so a transaction
relevant only to such a key is not stored. The same holds for a transaction
whose only relevance is an output of a parent that is tried after it. A later
scan can find either one if it is mined on the main chain in the scanned range;
if it is unmined or off the main chain, no scan recovers it. A pre-existing
account in the destination database can also make a transaction relevant
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `decrypt_and_store_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L291)).
The scan itself is described in
[Sync engine](sync-engine.md); the operator view is in
[`migrate-zcashd-wallet`](../../cli/migrate-zcashd-wallet.md#how-the-wallet-birthday-is-chosen).

### Legacy account handling

zcashd 4.7.0 and later derive the keys behind `getnewaddress` and the Sapling
form of `z_getnewaddress` from the mnemonic seed at [ZIP 32](../references.md#zip-32)
(Final) account index `ZCASHD_LEGACY_ACCOUNT_INDEX` = `0x7FFFFFFF`
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `ZCASHD_LEGACY_ACCOUNT_INDEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L51)).
The Sprout form of `z_getnewaddress`, permitted before Canopy, generates a
random Sprout key
([`zcashd` `src/wallet/rpcwallet.cpp` § `GenerateNewSproutZKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L3235)).
The importer reproduces the [legacy account](../glossary.md#legacy-account)
in four steps:

1. `zewif-zcashd` emits these accounts, in this order
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L98)):

   | Account | Viewing key | Key source | Provenance |
   |---|---|---|---|
   | `Account #N`, one per distinct viewing key named by a `unifiedaccount` record | [unified full viewing key](../glossary.md#unified-full-viewing-key) | `Derived(fingerprint, N)`, both copied from the record | `zcashd_mnemonic` |
   | `Unified key <fingerprint>`, one per `unifiedfvk` that no `unifiedaccount` claims | unified full viewing key | none | `zcashd_orphaned_ufvk` |
   | `zcashd legacy sapling <i>`, one per uncovered Sapling spending key | `SaplingExtFvk` | `Derived` if the metadata is verified against an exported seed (see below), else `Imported` | `zcashd_sapling_key` |
   | `zcashd sapling viewing key <i>`, one per uncovered `sapextfvk` | `SaplingExtFvk` | `Imported` | `zcashd_sapling_viewing_key` |
   | `Legacy`, always present and last | unified full viewing key derived from the mnemonic, else `TransparentAddressSet` | `Derived(fingerprint, 0x7FFFFFFF)` with a recorded or unwithheld reconstructed mnemonic, else `Imported` | `zcashd_legacy` |

   Coverage is decided by viewing key, not by metadata. A Sapling key is
   covered when its external
   [incoming viewing key](../glossary.md#incoming-viewing-key) is the external
   or internal one of a unified account, of an unclaimed `unifiedfvk`, of
   `Legacy`, or of a Sapling key that already got an account. A key and its
   change key, stored as two records, therefore give one account
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419)).

   The derivation of an uncovered spending key is recorded only if all of the
   following hold; otherwise the source is `Imported`:

   - its metadata has a seed fingerprint equal to that of an exported seed (the
     recorded or reconstructed mnemonic, or the legacy seed);
   - its path is `m/32'/coin_type'/account'`, with an account index other than
     the reserved one, or `m/32'/coin_type'/0x7FFFFFFF'/i'`, with the wallet's
     [coin type](../glossary.md#coin-type) and the indices written in decimal;
   - that seed reproduces the extended full viewing key at that path.

   The first form of path gives the account index alone. The second gives
   account index `0x7FFFFFFF` and
   [legacy address index](../glossary.md#legacy-sapling-child-account) `i`.
   zcashd used the first form with the legacy seed before 4.7.0 and the second
   with the mnemonic since; the exporter does not enforce that pairing
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `sapling_key_source`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L488);
   [`zcashd` `src/wallet/wallet.cpp` § `MnemonicHDSeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L7393)).

   Redeem scripts, Sprout addresses, and transparent keys that no account
   derives are attached to `Legacy`, as are watch-only entries with a standard
   encoding whose address no earlier key record assigned to another account.
   There is no account per standalone transparent key.
2. `enriched_document` anchors the first seedless legacy account of each
   wallet at (minted mnemonic fingerprint, `0x7FFFFFFF`). A seedless legacy
   account is one with provenance `zcashd_legacy`, viewing key
   `TransparentAddressSet` and a key source that is not derived
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `is_seedless_legacy_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1159)).
   It also replaces the fingerprint of any derived key source at `0x7FFFFFFF`
   that differs from the mnemonic fingerprint, and keeps its legacy address
   index. The two are equal in ordinary zcashd metadata, but the exporter does
   not enforce this for the fingerprint it copies from `unifiedaccount`, and a
   Sapling key can be verified against the legacy seed. An account with a
   unified full viewing key that the mnemonic does not reproduce then fails the
   check of step 3 (derived from source).
3. `import_account` imports a unified or legacy account whose seed is in the
   document through `import_account_hd`, with the provenance as key source,
   after checking the seed against any recorded unified full viewing key. A
   unified account whose seed is not in the document, and an unclaimed
   `unifiedfvk`, is imported from its viewing key; the latter is view-only.
   In either case an account that the database already holds is upgraded or
   refused (see [Durable boundaries](#durable-boundaries)).
   A `SaplingExtFvk` account is always imported from its viewing key: a
   spending key's account has the purpose `Spending`, with the derivation if
   one is recorded, and a `sapextfvk` account is view-only
   ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `account_purpose`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1663)).
   A `TransparentAddressSet` account without a seed would be skipped
   (`TransparentAddressSetWithoutSeed`); the anchoring of step 2 is what
   prevents that.
4. A compressed standalone transparent key becomes a standalone receiver of
   the account to which the document attaches its
   [pay-to-public-key-hash address](../glossary.md#pay-to-public-key-hash-address),
   unless the wallet already holds that address, in this or another account
   (see [What the importer drops](#what-the-importer-drops)); the keystore
   holds the secret.

The purpose `Spending` of a standalone Sapling key's account does not by itself
make it spendable in Zallet (derived from source). `z_sendmany` derives the
spending key from a mnemonic in the keystore and never reads the standalone
Sapling key. The outcome depends on the recorded derivation:

| Recorded derivation | `z_sendmany` from the account |
|---|---|
| With a legacy address index | Refused before a proposal is made ([`zallet-core/src/components/json_rpc/utils.rs` § `ensure_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L292)) |
| None | Error for an account without a payment source ([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `err-from-address-no-payment-source`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L201)) |
| Account level, from the legacy seed | Error: the keystore has no mnemonic for that fingerprint ([`zallet-core/src/components/keystore.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960)) |
| Account level, from the stored mnemonic | Can spend: the spending key is derived again from the mnemonic. The case is narrow: zcashd normally covers such a key with a unified account, and the metadata record it writes for the key normally has no path (see [Sapling](../zcashd-gap/storage-and-keys.md#sapling)). |

`z_exportkey` exports the key.

The import prints the fingerprint of the mnemonic from which the legacy account
is derived (recorded, reconstructed or minted), and asks the operator to set
`features.legacy_pool_seed_fingerprint` to it. The option selects the
[legacy pool account](../glossary.md#legacy-pool-account): the account with that
seed fingerprint, account index `0x7FFFFFFF` and no legacy address index. The
fingerprint of the raw [legacy seed](../glossary.md#legacy-seed), which is the
key of the `hdseed` record, is a different value. The importer creates no pool
account under it, so with that value the lookup finds none, and a request for
the pool, such as `ANY_TADDR` in `z_sendmany`, returns error −4
([`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332);
[`zallet-core/src/components/json_rpc/payments.rs` § `get_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1346)).
The importer never writes that option. The derivation and the account model
are explained in [Keys and addresses](../protocol/keys-and-addresses.md); the
keystore tables in [Keystore](keystore.md).

## `import-address`

`import-address` adds one transparent receiver to an existing
account, without key material. "Watch-only" describes this operation: if the
keystore already holds the secret of an imported public key or of a member of
an imported script, signing and spending can use it (see
[Atomicity](#atomicity))
([`zallet-core/src/commands/import_address.rs` § `ImportAddressCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L33)).

1. It takes the datadir lock and opens the database, with the effects of
   `Database::open` described above.
2. The target is the account given by `--account`, which must exist and needs
   no legacy-pool configuration. Without `--account` the target is the legacy
   pool account, which requires both `features.legacy_pool_seed_fingerprint`
   and an account matching it; otherwise the command fails.
3. A string that decodes as a [transparent address](../glossary.md#transparent-address)
   is imported as a bare address. Otherwise `parse_import` classifies hex input
   as a public key (a pay-to-public-key-hash receiver) or a
   [redeem script](../glossary.md#redeem-script) (a pay-to-script-hash
   receiver), as `z_importaddress` does. A public key yields the address of its
   compressed serialisation, also when the input was uncompressed
   ([`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `parse_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L155)).
   A redeem script must also be small enough for a pay-to-script-hash spend
   and be standard multisig, or the database rejects it
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_script`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1182)).
4. Unless `--no-rescan` is given, the chain backend is built before the
   receiver is imported, so a backend construction error occurs before
   registration. A successful construction does not guarantee that the later
   chain queries of step 6 succeed.
5. The receiver operation is one transaction. It may insert a row, add key
   material to an existing address-only row of the same account, and reconcile
   outputs that the wallet has already observed for that address. Importing the same
   receiver again does not duplicate it
   ([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `import_standalone_transparent_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2214)).
6. Unless `--no-rescan` is given, the command takes a snapshot of the
   [chain view](../glossary.md#chain-view), fetches
   the treestate as of the account birthday − 1 and, in a second transaction,
   calls `rewind_to_chain_state` with an empty set of accounts whose birthday
   may be lowered
   ([`zallet-core/src/commands/import_address.rs` § `rewind_to_chain_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L142)).
   The rewind applies to the wallet-wide scan queue. It requeues the range
   from the birthday to the wallet's known chain tip when the wallet knows a
   tip above the target, and otherwise adds no range
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5310)).
7. On success the command prints the imported address.

Derived from the source: if a snapshot, treestate or rewind error occurs in
step 6, the receiver stays imported and no rescan is queued; a rerun does not
duplicate the receiver and then attempts step 6 again. The operator page is
[`import-address`](../../cli/import-address.md); the account and receiver
tables are in [Data model](data-model.md).

## Open questions

1. Is it intended that `store_seed` stores a seed before checking its
   fingerprint?
2. The re-import guard is read outside the import transaction, which the
   repository's one-shot guard rule does not permit. Whether moving it inside
   `import_wallet`'s transaction is planned is not recorded.
3. Which zcashd versions and settings produce a `wallet.dat` without
   `defaultkey` or `minversion`, both of which the parser requires? zcashd at
   the baseline can omit `minversion`: it writes the record only when the
   wallet version is raised above 40000, which `-upgradewallet=0` prevents on
   the first run, and it loads a wallet without the record
   ([`zcashd` `src/wallet/wallet.cpp` § `SetMinVersion`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1654);
   [`zcashd` `src/wallet/wallet.cpp` § `upgradewallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6706)).
4. No fixture in the trees examined holds an `hdseed`, `chdseed` or `wkey`
   record; the `zewif-zcashd` unit tests build such records in memory. The
   `zcash_client_sqlite` tests cover rollback of a failed import and
   idempotence of standalone receivers.
5. The Zallet tree has no command-line case for `migrate-zcashd-wallet` or
   `import-address`; the property tests of `check_reimport` and the parsing
   tests of `parse_import` are not end-to-end retry tests. Stack-level
   coverage belongs in the integration-tests repository.
6. Whether the `NothingImported` check is meant to remain reachable for
   documents produced by other exporters is not recorded.

## References

- [ZIP 32](../references.md#zip-32) (Final).
- [ZIP 203](../references.md#zip-203) (Final), transaction expiry.
- [BIP 39](../references.md#bip-39), mnemonic phrases.
- [zcashd](../references.md#zcashd), at the baseline revision.
- Crates: [`zewif`](../references.md#zewif), [`zewif-zcashd`](../references.md#zewif-zcashd), [`zcash_client_sqlite`](../references.md#zcash_client_sqlite), [`zcash_keys`](../references.md#zcash_keys).
- Operator pages: [`migrate-zcash-conf`](../../cli/migrate-zcash-conf.md), [`migrate-zcashd-wallet`](../../cli/migrate-zcashd-wallet.md), [`import-address`](../../cli/import-address.md), [zcashd migration guide](../../zcashd/README.md).
- Gap analysis: [Configuration options](../zcashd-gap/config-options.md), [Storage and keys](../zcashd-gap/storage-and-keys.md).
