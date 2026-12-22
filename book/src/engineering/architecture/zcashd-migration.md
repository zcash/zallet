# Importing from zcashd

Status: Reviewed. Baseline: Zallet v0.1.0-beta.5 (affd707).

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
| `migrate-zcash-conf` | Writes a `zallet.toml` from a `zcash.conf`. | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashConfCmd`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/cli.rs#L148) |
| `migrate-zcashd-wallet` | Imports the keys, accounts and transactions of a `wallet.dat` file into the wallet database and the keystore. | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashdWalletCmd`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/cli.rs#L186) |
| `import-address` | Imports one [transparent address](../glossary.md#transparent-address), public key or [redeem script](../glossary.md#redeem-script) as [watch-only](../glossary.md#view-only-account). | `zallet_build = "wallet"` and feature `transparent-key-import` | [`zallet-core/src/cli.rs` § `ImportAddressCmd`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/cli.rs#L336) |

The modules are compiled under the same conditions
([`zallet-core/src/commands.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands.rs#L47)),
so both migration commands exist only in the
[wallet build](../glossary.md#wallet-build) with `zcashd-import` enabled. The
feature turns on `transparent-key-import`, the optional crates `zewif`,
`zewif-zcashd`, `which` and `bech32`, the `zcashd-compat` feature of
`zcash_client_backend`, and the `zcashd-compat` and `zewif` features of
`zcash_client_sqlite`
([`zallet-core/Cargo.toml` § `zcashd-import`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/Cargo.toml#L210)).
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
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `run`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L26)).
For each line, `split_zcashd_conf_line` cuts at the first `#`, trims space, tab,
carriage return and line feed, skips an empty line, splits at the first `=`
and trims both sides. A non-empty line without `=` is an error
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `split_zcashd_conf_line`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L257)).
The literal option name is then looked up in the table built by
`build_actions`, and the action found decides the outcome
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `build_actions`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L466)).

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
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `zcashd_default_data_dir`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L213)).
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
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `dump_wallet`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L119)).

### Classes of outcome

`build_actions` recognises 173 zcashd options. Every other option name is an
error that no flag overrides.

| Class | Count | Action | Effect |
|---|---|---|---|
| Mapped | 15 | `MapTo`, `MapMulti`, `CollectRpcCredential` | Written to a `zallet.toml` key. A `MapTo` option that repeats, or that collides with a related option (`testnet` with `regtest`), is an error. `rpcuser` and `rpcpassword` may appear once each. |
| Warned | 11 | `Warn` | A message on standard error. Unless `--allow-warnings` is given, the command then fails without writing anything. |
| Ignored | 147 | `Ignore` | Nothing: 25 wallet-related options and the 122 node options in the array `node_options_unused_wallet`. |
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
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `resolve_rpc_credential`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L274)).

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
([`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/json_rpc.rs#L74)).
A migrated file with several `rpcbind` values therefore does not start
without editing. The full option-by-option table, with the zcashd semantics
and the status of each target in Zallet, is in
[Configuration options](../zcashd-gap/config-options.md).

### Writing the file

After the warnings gate and then the beta gate, the command serialises
`ZalletConfig` with the mapped fields, the network, and `features.as_of_version`
set to the running version
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `run`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcash_conf.rs#L26)).
Optional fields that no option set stay absent from the TOML; the output is not
a list of runtime defaults. Without `-o` it writes `zallet.toml` in the Zallet
data directory and never overwrites an existing file. With `-o -` it writes to
standard output. With `-o <path>` it overwrites an existing file only with
`-f`. All validation and warning failures occur before any output. Once
writing starts, the file is opened (truncating it on the forced path) and
written directly, with no temporary file and no rollback, so an input/output
error can leave a partial file; a rerun to the default path then finds an
existing file
([`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands.rs#L159)).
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

![Activity diagram of migrate-zcashd-wallet from the datadir lock to the import report check. Filesystem and database-initialisation effects are marked separately from imported wallet data. The chain and no-scan branches of birthday estimation are separate. A keystore error and an import error both lead to provisional-mnemonic cleanup. The import has a preflight before its transaction. Watch-key registration and its exposure are separate transactions. The backup reminder is printed after the post-import result is determined.](../diagrams/a12-pipeline.svg)

*Figure A12-1. Stages of `migrate-zcashd-wallet`, with each durable write
marked and the transaction scope of each group of writes. Omits: log output,
the printing of the legacy fingerprint, the passphrase retry loop and the
individual error variants.*

### Stages

The numbers are used by the tables below. Before stage 10, no key, account or
transaction from the source wallet has been imported. Filesystem and database
initialisation effects may already persist: stage 1 restricts the permissions
of the data directory and creates the `.lock` file
([`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands.rs#L58)),
and stage 2 creates or restricts the wallet database file, applies any
[schema migration](../glossary.md#schema-migration), and inserts a row in
`ext_zallet_db_version_metadata` when the last row does not name the running
version, even on a current schema
([`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/database.rs#L66)).
Stage 10 commits keystore rows in `wallet.db` before stage 11 takes the write
lock for the import.

1. **Lock and gates.** `run_with` takes the
   [datadir lock](../glossary.md#datadir-lock) for the whole run, then
   rejects a missing beta flag
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `MigrateZcashdWalletCmd::run_with`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63)).
2. **Open.** Unless `--no-scan` is given it builds the
   [chain backend](../glossary.md#chain-backend); it then opens the database
   (`Database::open`) and constructs the `KeyStore`. The import holds one
   pooled connection from stage 5 onwards, and every keystore call in stage 10
   acquires another one. With an explicit `database.max_connections = 1`, which
   `Database::open` takes literally, the command can therefore wait
   indefinitely at `KeyStoreSecretSink::new`; the automatic
   [connection pool](../glossary.md#connection-pool) size leaves room for the
   second connection (derived from source)
   ([`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/database.rs#L224)).
3. **Locate and dump.** `dump_wallet` resolves the path (default `wallet.dat`,
   joined like the configuration path above). With `--zcashd-install-dir` it
   runs `<dir>/zcutil/bin/db_dump`, which must exist. Otherwise
   `BDBDump::from_file` runs the `db_dump` whose path was compiled in, if that
   file still exists at run time, else a `db_dump` on `PATH`. The compiled-in
   `db_dump` is that of BDB 6.2.23, which the `zewif-zcashd` build script tries
   to build from a vendored archive on Linux, macOS and the Berkeley Software
   Distribution systems; a failed build leaves only the `PATH` fallback. If the
   dump fails and `which` finds no `db_dump` on `PATH`, the command reports the
   utility as unavailable
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `dump_wallet`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L119);
   [`zewif-zcashd 0.1.0-rc.8` `src/bdb_dump.rs` § `resolve_db_dump_path`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/bdb_dump.rs#L48)).
4. **Parse.** `collect_records` splits the dump into records; an unparsable
   database key aborts unless `--allow-warnings` is given, in which case it is
   skipped
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `collect_records`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L114)).
   `ZcashdParser::parse_dump_with_options` parses the records. If the wallet
   is encrypted under a [master key](../glossary.md#master-key), the command
   prompts for the passphrase and retries; a wrong passphrase is asked again
   up to three attempts. The set of records the parser did not consume is
   discarded without a message.
5. **Network check.** `check_network` requires the wallet network to equal
   the configured network (Mainnet, Testnet or regtest)
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_network`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L229)).
   On regtest only, Zallet supplies a fallback network for a wallet without a
   `networkinfo` record.
6. **Build the interchange document.** The export height is the
   [chain tip](../glossary.md#chain-tip) if the chain backend reports a height
   above 0, else the largest non-zero [expiry height](../glossary.md#expiry-height)
   among the wallet's transactions, else 0. `migrate_to_zewif` builds the
   document, and the parsed wallet is dropped
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L253);
   [`zewif-zcashd 0.1.0-rc.8` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/migrate_to_zewif.rs#L116)).
   On regtest the document's activation schedule is constructed from the
   destination's configured parameters (`derive_regtest_activations`), so the
   later upstream check of that schedule compares the destination
   configuration with itself and does not establish the source node's
   historical schedule
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `derive_regtest_activations`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L656)).
7. **Normalise the seed material (memory only).** An encrypted secret store
   in the document is rejected. The mnemonic fingerprint is that of the first
   mnemonic seed in the store. The exporter already places a
   [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) beside a
   parsed legacy seed (see [Failure and retry](#failure-and-retry)), so
   Zallet's own derivation with `zcash_keys::keys::zcashd::derive_mnemonic`,
   for a legacy seed without a mnemonic, is a fallback. If there is still no
   mnemonic and the document holds a seedless legacy account, a
   [minted mnemonic](../glossary.md#minted-mnemonic) of 24 English words is
   generated from the system random number generator (`minted_seed`)
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `derive_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L343);
   [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mint_legacy_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1205)).
   The phrase exists only in memory at this point.
8. **Re-import guard.** `check_reimport` runs on the fingerprints of the
   existing zcashd-sourced accounts and on the fingerprint from stage 7 (see
   [Re-import guard](#re-import-guard)). A refusal here writes nothing.
9. **Enrichment and birthday estimation.** With a chain backend, block hashes
   recorded on the transactions are resolved to main-chain heights,
   `backfill_mined_heights` fills in missing mined heights, the
   [wallet birthday](../glossary.md#wallet-birthday) is estimated and the
   [treestate](../glossary.md#treestate) at the height below it (saturating at
   0) is fetched. With `--no-scan` only the estimate is computed (see
   [Birthday](#birthday-logic-and-its-risk)). `enriched_document` then rebuilds
   the document with the normalised secret store, the legacy account anchored
   at the mnemonic, and the birthdays
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `enriched_document`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1360)).
10. **Key material into the keystore (K).** `KeyStoreSecretSink::new` obtains
    the keystore encryptor, so `init-wallet-encryption` must have run even for
    a wallet with no secrets. The sink then stores every seed, then every
    transparent key, then every [Sapling](../glossary.md#sapling-pool) key; [Sprout](../glossary.md#sprout-pool) keys and extracted
    [unified spending keys](../glossary.md#unified-spending-key) are counted and produce warnings. Each call
    returns its error at once, which ends stage 10. This runs before any
    wallet-database import write and outside the database write lock, because
    the keystore shares that lock
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `KeyStoreSecretSink::new`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L481);
    [`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore/zewif.rs#L67)).
    For a transparent key the sink checks the secret against the recorded
    public key in its compressed or uncompressed serialisation
    ([`zallet-core/src/components/keystore/zewif.rs` § `store_transparent_key`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore/zewif.rs#L168)).
    For a seed that is not minted, the line naming the legacy fingerprint is
    printed at the end of this stage, before the import.
11. **Upstream import (A).** Inside `DbConnection::with_mut`, holding the write
    lock, Zallet calls `import_wallet` with `DiscardSecrets`, because the
    secrets are already stored
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `import_wallet`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L537)).
    Before opening its transaction, `import_wallet` checks the network and the
    regtest [activation heights](../glossary.md#activation-height), every seed
    against its fingerprint, and every compressed transparent key against its
    public key; an entry with an uncompressed public key is classified without
    a check of its secret and is later reported as skipped
    ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `check_transparent_key`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1105)).
    It then runs one `transactionally` scope that imports each account,
    registers the standalone transparent keys and redeem scripts, sets a chain
    tip if at least one account was imported and none is known, tries to store
    each transaction, and marks transparent addresses as exposed
    ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_wallet`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L889)).
    Account creation inside this scope also changes wallet-wide state; see
    [Durable boundaries](#durable-boundaries).
    If K or A returns an error and the mnemonic was minted,
    `remove_provisional_mnemonic` attempts to delete it (see
    [Failure and retry](#failure-and-retry))
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `remove_provisional_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1097)).
12. **Report.** `log_import_report` logs the imported and skipped accounts,
    the registered keys and scripts and the stored transactions, and, when the
    document has at least one address-book entry, a warning that the address
    book was not migrated
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `log_import_report`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1451)).
    For a minted mnemonic, a notice and the legacy fingerprint are printed now.
    The exposure height for stage 13 is then chosen: the height of the birthday
    chain state plus 1, else the no-scan estimate, else 0
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `exposure_height`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L574)).
13. **Post-import work (P).** `finish_import` runs three functions, each
    attempted even if an earlier one returned an error; the first error is
    returned and the others are logged
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `finish_import`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L602)):
    - `register_watch_pubkeys` registers watch-only public keys (from zcashd
      `importpubkey`) that the upstream importer has no path for, skipping
      uncompressed or unparsable keys and addresses that the wallet already
      tracks as derived or that another account holds. For each account with
      candidates it commits the registration and then, in a second
      transaction, the exposures; an error in the second leaves the
      registration committed, and an error for one account leaves earlier
      accounts committed
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `register_watch_pubkeys`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L854)).
    - `expose_spending_key_addresses` marks the addresses of imported standalone
      [spending keys](../glossary.md#spending-key) as exposed, so that `listaddresses` reports them
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `expose_spending_key_addresses`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L995)).
    - `expose_registered_script_addresses` does the same for the
      [pay-to-script-hash addresses](../glossary.md#pay-to-script-hash-address)
      of registered redeem scripts
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `expose_registered_script_addresses`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1061)).
14. **Partial-import check.** Only if every P function succeeded,
    `check_import_report` fails with `NothingImported` when the document has
    accounts and none was imported, and with `PartialImport` when an account
    or a transparent spending key was skipped, unless `--allow-partial-import`
    is given
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_import_report`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1553)).
    The check sees only what the upstream report lists. A transparent key that
    the exporter failed to convert is dropped with a warning on standard error
    before the secret store is built, reaches neither K nor A, and does not by
    itself produce `PartialImport`
    ([`zewif-zcashd 0.1.0-rc.8` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/secrets.rs#L85)).
15. **Backup reminder and warnings.** After `finish_import` has produced its
    result (the first P error or the verdict of stage 14),
    `print_backup_reminder` runs, and the saved result is then returned. The
    reminder tells the operator to keep `wallet.dat` and to back up both
    `wallet.db` and the
    [encryption identity file](../glossary.md#encryption-identity-file)
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `print_backup_reminder`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1156)).

There is no `catch_unwind` around the parser. A panic in `zewif-zcashd` aborts
the process before stage 10, so no source-wallet material has been imported;
the effects of stages 1 and 2 remain.

### Durable boundaries

| Stage | Writes | Transaction scope | Source |
|---|---|---|---|
| 1 | Data-directory permissions and the `.lock` file; the lock is held until the command returns. | Not a database write. | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands.rs#L58) |
| 2 | Creation or permission change of the database file; schema migrations if the database is new or older than the code; a row in `ext_zallet_db_version_metadata` if the last row does not match the running version. | Those of the migration machinery (see [Data model](data-model.md)); the metadata row is one autocommitted statement. | [`zallet-core/src/components/database.rs` § `open`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/database.rs#L66) |
| 10, per seed | One row in `ext_zallet_keystore_mnemonics` (`ON CONFLICT … DO UPDATE` of `backup_confirmed` only) or `ext_zallet_keystore_legacy_seeds` (`ON CONFLICT … DO NOTHING`). | One autocommitted statement on a pooled connection. | [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L638); [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L783) |
| 10, per transparent key | One row in `ext_zallet_keystore_standalone_transparent_keys` (`ON CONFLICT (pubkey) DO NOTHING`). | One explicit transaction per key: the sink passes a single key per call. | [`zallet-core/src/components/keystore.rs` § `store_encrypted_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L883) |
| 10, per Sapling key | One row in `ext_zallet_keystore_standalone_sapling_keys` (`ON CONFLICT (dfvk) DO UPDATE`). | One autocommitted statement. | [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_standalone_sapling_key`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L855) |
| 11 | Accounts; for each new account a [wallet rewind](../glossary.md#wallet-rewind) to its birthday, which can truncate scanned state, [note commitment tree](../glossary.md#note-commitment-tree) data and the [scan queue](../glossary.md#scan-queue) of an existing database; the default [unified address](../glossary.md#unified-address) and the transparent addresses up to the [gap limit](../glossary.md#gap-limit); standalone transparent [receivers](../glossary.md#receiver) and scripts; chain tip; transactions with their outputs and the tracking records their storage derives; address exposures. | One `transactionally` scope; any error rolls all of it back. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L975); [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L648) |
| 10 or 11, returned error with a minted mnemonic | At most one `DELETE` from `ext_zallet_keystore_mnemonics`. | One autocommitted statement. | [`zallet-core/src/components/keystore.rs` § `delete_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L702) |
| 13, `register_watch_pubkeys` | Standalone public-key receivers, then their exposures. | Two transactions per account that has candidates, committed in that order. | [`zallet-core/src/components/database/connection.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/database/connection.rs#L278) |
| 13, `expose_spending_key_addresses` | Exposures. | At most one transaction. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `mark_transparent_addresses_exposed`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2447) |
| 13, `expose_registered_script_addresses` | Exposures. | At most one transaction. | same |

Standard output (the fingerprint lines, the notice, the reminder) is not a
durable boundary, but the fingerprint line of a non-minted seed is printed
before stage 11 and so also appears when the import later fails.

### Failure and retry

The tables are derived from the source at the baseline. No wallet file was
migrated to produce them, and no test asserts the retry outcomes except the
property tests of `check_reimport`. "K" is the set of keystore rows written in
stage 10, "A" the import transaction, "P" the post-import transactions. The
tables cover errors that the command returns. "Already committed" always
includes the effects of stages 1 and 2.

**Wallet with a [mnemonic phrase](../glossary.md#mnemonic-phrase)** (zcashd 4.7.0
or later):

| Failure point | Already committed | What a rerun does |
|---|---|---|
| Stages 1 to 9, including the passphrase, network check, export and `KeyStoreSecretSink::new` | No source-wallet material. | Runs from the start. |
| Stage 10, entry *n* (wrong language, invalid phrase, fingerprint mismatch, invalid key, key that does not match its public key, input/output error) | K entries 1 to *n*−1. A seed whose fingerprint does not match is stored before the check fails. | Stores the same rows again without duplicates and fails at the same entry if the cause is in the data. The stored rows remain. |
| Stage 11, before or inside the transaction (derivation mismatch, decoding, [frontier](../glossary.md#frontier), transaction parse, [transaction ID](../glossary.md#transaction-id) mismatch, conflict, SQLite) | All of K. A is rolled back. | Runs the import again. |
| Stage 13, any function | K, A, and every P transaction that committed. A watch-key registration can be committed without its exposure, and other receivers can already have been exposed by A. | Refused by the guard: `MultiImportDisabled`, or `DuplicateImport` with `--allow-multiple-wallet-imports`. No operation resumes P for the committed accounts. |
| Stage 14, `PartialImport` | K, A and P. | Refused by the guard, as above. The message directs the operator to a fresh `wallet.db` and `--allow-partial-import`. |

`NothingImported` is not an outcome of this pipeline with the pinned exporter.
`build_accounts` always appends the synthesized `Legacy` account
([`zewif-zcashd 0.1.0-rc.8` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/accounts.rs#L50)),
stage 7 gives it a seed in every case where it lacks one, and `import_account`
imports such an account by derivation or returns an error that rolls back A
([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1508)).
A successful A therefore contains the legacy account, and the
`NothingImported` check protects the generic report contract (derived from
source).

**Wallet with a [legacy seed](../glossary.md#legacy-seed)** (before zcashd
4.7.0, encrypted wallet): as for a mnemonic wallet. The exporter places the
legacy seed and its [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic)
in the secret store, and K stores both
([`zewif-zcashd 0.1.0-rc.8` `src/migrate/secrets.rs` § `legacy_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/secrets.rs#L55)).
The derivation is deterministic, so a rerun computes the same fingerprint and
the guard recognises a committed import as a duplicate. The reconstruction
uses English [BIP 39](../references.md#bip-39) entropy and increments the first
byte of the seed until the entropy is valid. zcashd additionally rejects a
candidate for which the unified spending key of account 0 or the transparent
account key of the legacy account cannot be derived, and then tries the next
byte
([`zcashd` `src/zcash/address/mnemonic.cpp` § `FromLegacySeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/mnemonic.cpp#L50)).
The Rust helper does not reproduce that rejection, so the two agree whenever
zcashd accepts its first valid candidate (derived from source).

An unencrypted wallet from before 4.7.0 does not take this path. zcashd keys
its plaintext `hdseed` record by the seed fingerprint
([`zcashd` `src/wallet/walletdb.cpp` § `ReadKeyValue`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L365)),
while `parse_hdseed` tests for a record with an empty key suffix through
`has_value_for_keyname`, so the record is never parsed
([`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_hdseed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L796);
[`zewif-zcashd 0.1.0-rc.8` `src/zcashd_dump.rs` § `has_value_for_keyname`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_dump.rs#L166)).
The encrypted `chdseed` record is found by `has_keys_for_keyname` and is
parsed. Derived from the source at the baseline, the plaintext legacy seed is
lost to the import and is stored nowhere. Such a wallet receives a minted
mnemonic only if the migration reaches stage 7 with no other usable seed and a
seedless legacy account; the minted phrase is unrelated to the lost seed. A
wallet that fails earlier, for example a Mainnet or Testnet wallet without
`networkinfo` (see [What the parser reads](#what-the-parser-reads)), stops
before any minting.

**Seedless wallet** (no mnemonic and no parsed legacy seed; a mnemonic is
minted in stage 7):

| Failure point | Already committed | What a rerun does |
|---|---|---|
| Stages 1 to 9 | No source-wallet material; the minted phrase existed only in memory. | Runs from the start and mints a different mnemonic. |
| Stage 10, entry *n* | K entries 1 to *n*−1. The minted mnemonic is the only seed and is stored first; cleanup then attempts to delete it. | Mints a new mnemonic and stores the other rows again without duplicates. |
| Stage 11 | K; A rolled back. Cleanup attempts to delete the minted mnemonic. | As above. |
| Stage 13 or 14 (`PartialImport`) | K, the minted mnemonic, A and the P transactions that committed. | Refused with `MultiImportDisabled`. With `--allow-multiple-wallet-imports` the new mnemonic has a new fingerprint and is not recognised as a duplicate. A then fails with `StandaloneImportConflict` if the first legacy account holds any of the standalone spending keys or redeem scripts. Otherwise A commits a second legacy account, and P skips watch-only public keys that the first account holds. |

Cleanup (`remove_provisional_mnemonic`) deletes the minted mnemonic only after
it has decoded the fingerprint and confirmed that no account derives from it.
If decoding, that query or the deletion fails, or an account references the
mnemonic, the row stays and a warning names it; `list_seed_fingerprints` and
`select_seed` then see it
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `seed_is_referenced`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1113)).
A deletion that removes no row (the phrase was never stored) is not an error.

The `StandaloneImportConflict` outcome is derived from the source: the
database refuses a standalone public-key receiver or redeem script that
another account already holds
([`zcash_client_sqlite 0.24.0` `src/error.rs` § `StandaloneImportConflict`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/error.rs#L325);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_script`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1182)),
the error escapes the import transaction, and cleanup then attempts to delete
the new mnemonic.

**Abrupt exit.** Cleanup runs only on a returned error, and the command keeps
no record of an interrupted stage. Interruption by a signal ends the command
at an `.await` boundary
([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands.rs#L268)),
and a process kill or crash can occur anywhere. An exit after a keystore
commit can leave a minted mnemonic and the earlier K rows without cleanup or
warning. An exit after A commits can leave any completed prefix of the P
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
keystore, transaction history or any completion marker. `check_reimport`
accepts any import into a database where that set is empty. Otherwise it
returns `MultiImportDisabled` unless `--allow-multiple-wallet-imports` is
given, and `DuplicateImport` if the incoming mnemonic fingerprint is in the set
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_reimport`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1525)).
A stable fingerprint (mnemonic or legacy seed) therefore prevents a rerun of
the same wallet, while a newly minted fingerprint passes with the flag.
The set is read on the command's database handle before stage 10, outside the
import transaction
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `existing_zcashd_sourced_accounts`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L382)).
The datadir lock serialises cooperating commands that use the same data
directory, such as `zallet start` or a second migration. It does not exclude a
writer that reaches the same database file from another data directory, which
an absolute `database.wallet` path permits
([`zallet-core/src/config.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/config.rs#L199)).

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
   ([`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore/zewif.rs#L67)).
   K without A leaves keystore rows that no account uses; the code accepts
   this because every K write is idempotent. A is atomic. A without P is
   accepted explicitly in `finish_import`: watch-only public keys may be
   unregistered or registered without exposure, and the addresses of
   standalone keys and redeem scripts may stay unexposed and absent from
   `listaddresses`. The unit of commitment inside P is the transaction, not the
   function.
3. **What happens on retry?** Before A commits, a rerun repairs K and retries
   A. After A commits, the guard refuses a rerun of a wallet with a stable
   fingerprint, so missing P work is permanent; the only route is a new
   `wallet.db`. A seedless wallet rerun with `--allow-multiple-wallet-imports`
   starts a new import rather than repairing the first (see the seedless
   table). The guard reads outside the import transaction (see above).
4. **Does any read path see only one side?** Yes. `z_exportkey` reads
   `ext_zallet_keystore_standalone_sapling_keys` directly, so it exports a
   migrated Sapling spending key that only K holds
   ([`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/json_rpc/methods/export_key.rs#L27)).
   A keystore mnemonic that no account uses is visible to `getwalletinfo` and
   to seed selection. `signmessage` first looks up the address in the wallet's
   receiver metadata, and only a `StandalonePubkey` receiver supplies the public
   key for the keystore lookup
   ([`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `get_transparent_secret_key`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/json_rpc/methods/sign_message.rs#L67)).
   Signing and spending therefore reach a standalone transparent key only
   through a receiver registered in A or P.

### What the parser reads

The parser is `ZcashdParser::parse`
([`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L235)).
A [record type](../glossary.md#record-type) is the key name of a
[`wallet.dat`](../glossary.md#walletdat) entry; zcashd reads the same records
in `ReadKeyValue`.

| Handling | Record types |
|---|---|
| Required; absence is an error | `bestblock`, `defaultkey`, `version`, `minversion`; for a wallet written by zcashd 5.0.0 or later also `networkinfo`, `orchard_note_commitment_tree` and transparent key material (`key`, or `ckey` in an encrypted wallet) |
| Consistency checks; failure is an error | `key` with `ckey`, and `zkey` with `czkey`, present together (`InconsistentKeyEncryption`); a count of `key`, `sapzkey` or `zkey` records different from that of its metadata records `keymeta`, `sapzkeymeta` or `zkeymeta`, and a key whose metadata record is missing |
| Parsed | `key`, `keymeta`, `ckey`, `wkey` (in the parser's own layout only), `watchs`, `cscript`, `pool`, `name`, `purpose`, `sapzaddr`, `sapextfvk`, `sapzkey`, `sapzkeymeta`, `csapzkey`, `zkey`, `zkeymeta`, `tx`, `chdseed`, `mnemonicphrase`, `cmnemonicphrase`, `mnemonichdchain`, `unifiedaccount`, `unifiedfvk`, `unifiedaddrmeta`, `recipientmapping`, `mkey` |
| Parsed but unused by the export | `bestblock_nomerkle`, `orderposnext`, `witnesscachesize`, `defaultkey`, `pool` |
| Error | `czkey` without `zkey` (encrypted Sprout keys): `EncryptedSproutUnsupported` fails the whole import |
| Error (derived from source) | `wkey` in the layout that zcashd reads (a version field before the private key): the parser expects the private key first and rejects the length, which fails the whole import. zcashd at the baseline reads this record but never writes it. A `key` without its checksum, and a `sapextfvk` marker other than `'1'`, also fail the parse; see [the storage comparison](../zcashd-gap/storage-and-keys.md#record-wkey) |
| Not parsed, discarded without a message | `hdseed` (see above), `vkey`, `destdata`, `acc`, `acentry`, `hdchain`, any other name |

Sources:
[`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L434);
[`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_sprout_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L654).
`--allow-warnings` relaxes none of these checks.

`unifiedaccount` and `unifiedfvk` are read only if at least one
`unifiedaddrmeta` record exists
([`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_unified_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L736)).
Lenient parsing (`--allow-warnings`) skips only a `tx` record whose value
returns a parse error. A `tx` record whose key does not parse as a transaction
ID, or a duplicate transaction ID, is an error in either mode, and parsing a
`tx` value uses assertions that panic on some legacy encodings
([`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_transactions`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L1039)).
The parser network rule: `networkinfo` is
authoritative; its absence is an error for a wallet from zcashd 5.0.0 or later
and requires the fallback network otherwise
([`zewif-zcashd 0.1.0-rc.8` `src/zcashd_parser.rs` § `parse_network_info`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/zcashd_parser.rs#L934)).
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
| Mnemonic phrase and its metadata (`mnemonicphrase`, `mnemonichdchain`) | The exporter identifies the phrase by `mnemonichdchain.seed_fp`; a phrase without that metadata is not exported as the original mnemonic. zcashd's backup flag is dropped. A new keystore row starts with an unconfirmed [backup confirmation](../glossary.md#backup-confirmation); an existing confirmed row stays confirmed. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/secrets.rs` § `mnemonic_seed_fingerprint`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/secrets.rs#L13); [`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore.rs#L638) |
| Plaintext legacy seed (`hdseed`) | Never parsed and stored nowhere; a minted mnemonic may replace it as derivation root (see [Failure and retry](#failure-and-retry)). | `parse_hdseed` above |
| Transparent key that the exporter cannot convert | Dropped with a warning on standard error before K and A; not reported as skipped. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/secrets.rs#L85) |
| Uncompressed transparent key | Secret stored under its compressed public key; the upstream importer skips it (`UncompressedPubKey`), so its address is unknown and `PartialImport` follows unless allowed. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `register_transparent_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1141) |
| Compressed transparent key (`key`, `ckey`) | Secret stored. The upstream importer looks up the key's address among the document's legacy addresses, whatever record supplied that address. A key whose address is not found is skipped (`NoOwningAccount`) and `PartialImport` follows unless allowed. A receiver already derived for the account keeps its derived representation. A `wkey` record does not reach this stage: see [the storage comparison](../zcashd-gap/storage-and-keys.md#record-wkey). | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/addresses.rs` § `attach_transparent_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/addresses.rs#L55) |
| Watch-only script without a standard transparent address encoding | Dropped by the exporter with a warning on standard error. | same |
| Watch-only address with no public key or script | Recorded on the legacy account; counted as not recognised (`addresses_not_recognized`) unless the wallet already knows the address. | same |
| Redeem script the wallet cannot represent | Counted, not stored. | `register_transparent_keys` |
| Sprout spending keys (`zkey`) | Counted with a warning; not stored. The Sprout addresses are attached to the legacy account and not stored. | [`zallet-core/src/components/keystore/zewif.rs` § `store_sprout_key`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/keystore/zewif.rs#L224) |
| [Sapling](../glossary.md#sapling-pool) spending keys (`sapzkey`, `csapzkey`) | Stored in the keystore as standalone keys. Storing them creates no tracking account, so their notes are recognised only if an independently imported account has the corresponding viewing capability. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1508) |
| [Sapling addresses](../glossary.md#shielded-payment-address) (`sapzaddr`) and Sapling [full viewing keys](../glossary.md#full-viewing-key) (`sapextfvk`) | The exporter places address strings on the legacy account: each `sapzaddr`, and the default address of a `sapextfvk` that has no `sapzaddr`. The viewing keys are not installed on any account. `import_account` records only transparent addresses. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/addresses.rs` § `attach_sapling_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/addresses.rs#L179) |
| Unified address metadata (`unifiedaddrmeta`) | The exporter reconstructs each unified address with its [diversifier index](../glossary.md#diversifier-index). `import_account` ignores these entries, including their transparent receivers. Some of the same receivers can exist through the account's own default and gap-limit address derivation. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/addresses.rs` § `attach_unified_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/addresses.rs#L252) |
| Address book (`name`, `purpose`) and recipient mappings (`recipientmapping`) | Merged by address into address-book entries (recipient mappings with an empty unified address are skipped); the number of entries is counted, and a warning that the address book was not migrated appears when it is positive. The recipient unified address of a sent output is lost. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/address_book.rs` § `build_address_book`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/address_book.rs#L11) |
| Transaction metadata (comments, order position, receive time), sent and received output records | Not read by the upstream importer. Each transaction is tried once, in order of mined height and then transaction ID with unmined ones last, against the destination wallet's state at that moment (including accounts that existed before the import), and is stored only if relevant then (see [Birthday](#birthday-logic-and-its-risk)). | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1411) |
| Note commitment tree, [witness cache](../glossary.md#witness-cache), best block, key metadata, [keypool](../glossary.md#keypool) records | Not stored as records; the trees are rebuilt by scanning. Selected fields feed the export: the best block gives the export block hash, key metadata gives transparent derivation paths and scopes, and the [Orchard](../glossary.md#orchard-pool) [note positions](../glossary.md#note-position) give mined heights. | [`zewif-zcashd 0.1.0-rc.8` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/migrate_to_zewif.rs#L116) |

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
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `earliest_activity_estimate`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1295)).
The exported document carries a mined height only for transactions that have
an entry in zcashd's Orchard note-position map, which zcashd keeps for
transactions with wallet-received Orchard notes
([`zewif-zcashd 0.1.0-rc.8` `src/migrate/transactions.rs` § `collect_tx_heights`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/transactions.rs#L33);
[`zcashd` `src/rust/src/wallet.rs` § `wallet_note_positions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rust/src/wallet.rs#L588)).
In chain mode `backfill_mined_heights` therefore first assigns heights from
block hashes that resolve on the main chain
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `backfill_mined_heights`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1319)).

Three heights must be distinguished: the estimate, the height of the prior
chain state handed to the upstream importer, and the stored account birthday,
which `AccountBirthday::height` computes as the prior height plus 1
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4057)).

| Mode | Estimate and prior chain state | Stored birthday | Basis reported upstream |
|---|---|---|---|
| Chain (default) | Estimate = min(transaction estimate, tip), where the tip counts only above 0; else 0. The treestate as of estimate − 1 (saturating at 0) is fetched; a missing treestate fails the import. Every account receives that chain state, and `recover_until` = tip when the tip is above 0. | estimate, or 1 when the estimate is 0 | `ChainState` |
| `--no-scan` | An account that `zewif-zcashd` gave a height (the lowest note-position mined height among its relevant transactions) keeps it; any other account gets the estimate, else 0. The prior height is that height − 1, saturating at 0. | that height, or 1 when it is 0 | `BirthdayHeight` |
| Neither height nor chain state | Prior height = Sapling activation − 1 (not reached by Zallet's enrichment). | Sapling activation | `SaplingActivation` |

Sources:
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L450);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `set_recover_until_height`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1410);
[`zewif-zcashd 0.1.0-rc.8` `src/migrate/migrate_to_zewif.rs` § `set_account_birthdays`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/migrate_to_zewif.rs#L176);
[`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `account_birthday`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L708).

The estimate can be later than the wallet's real first activity, and the
scan then starts above history that only the chain holds. Derived from the
source at the baseline:

- A wallet that records no transaction gets the tip as its birthday. History
  that zcashd never recorded is not scanned; examples are keys imported with
  `importprivkey` and `rescan=false`, and transactions removed by
  `zapwallettxes`.
- A transaction whose block hash does not resolve and that has no expiry
  height contributes nothing. Transactions before [Overwinter](../glossary.md#network-upgrade) have no
  serialised expiry field. Before [NU5](../glossary.md#network-upgrade), zcashd
  normally writes an expiry of zero into [coinbase transactions](../glossary.md#coinbase-transaction), and
  consensus ignores that field for them
  ([ZIP 203](../references.md#zip-203), Final). A
  transaction whose block hash does not resolve keeps any mined height it
  already has.
- The margin of 1000 blocks is a heuristic. zcashd's expiry delta is
  configurable (`txexpirydelta`)
  ([`zcashd` `src/wallet/wallet.cpp` § `expiryDelta`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6887)),
  so an unmined transaction whose expiry was set more than 1000 blocks after
  its creation yields an estimate later than its creation. The estimate is
  exact only for the transactions that contribute a mined height, and nothing
  bounds history that is absent from `wallet.dat`.

All transactions in the document are carried into A, including unmined ones and
ones recorded against blocks outside the main chain, because the post-import
scan cannot recover them. Each is tried once, against the destination wallet's
keys and receivers as they stand at that point of A. Watch-only public keys are
registered only in P, after A, and A has no second pass, so a transaction
relevant only to such a key is not stored. If it is unmined or off the main
chain, a rescan of main-chain blocks does not recover it either. A pre-existing
account in the destination database can also make a transaction relevant
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `decrypt_and_store_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L291)).
The scan itself is described in
[Sync engine](sync-engine.md); the operator view is in
[`migrate-zcashd-wallet`](../../cli/migrate-zcashd-wallet.md#how-the-wallet-birthday-is-chosen).

### Legacy account handling

zcashd 4.7.0 and later derive the keys behind `getnewaddress` and the Sapling
form of `z_getnewaddress` from the mnemonic seed at [ZIP 32](../references.md#zip-32)
(Final) account index `ZCASHD_LEGACY_ACCOUNT_INDEX` = `0x7FFFFFFF`
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `ZCASHD_LEGACY_ACCOUNT_INDEX`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L51)).
The Sprout form of `z_getnewaddress`, permitted before Canopy, generates a
random Sprout key
([`zcashd` `src/wallet/rpcwallet.cpp` § `GenerateNewSproutZKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L3235)).
The importer reproduces the [legacy account](../glossary.md#legacy-account)
in four steps:

1. `zewif-zcashd` emits one account per unified account that has metadata and
   a matching [unified full viewing key](../glossary.md#unified-full-viewing-key), named `Account #N`, with key source
   `Derived(fingerprint, N)` and provenance `zcashd_mnemonic`, and always one
   synthesized account named `Legacy` with viewing key
   `TransparentAddressSet` and provenance `zcashd_legacy`. Its key source is
   `Derived(fingerprint, 0x7FFFFFFF)` when the wallet has a usable mnemonic or
   a parsed legacy seed, and `Imported` otherwise
   ([`zewif-zcashd 0.1.0-rc.8` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.8/source/src/migrate/accounts.rs#L50)).
   The transparent addresses of `key` records, watch-only entries with a
   standard encoding and redeem scripts, and every Sapling and Sprout address,
   are attached to `Legacy`; a unified address goes to its unified account, or
   to `Legacy` when that account is absent. There is no account per standalone
   key.
2. `enriched_document` re-points a derived key source at `0x7FFFFFFF` to the
   mnemonic fingerprint, and anchors the first seedless legacy account of each
   wallet at (mnemonic fingerprint, `0x7FFFFFFF`). A seedless legacy account
   is one with provenance `zcashd_legacy`, viewing key
   `TransparentAddressSet` and a key source that is not derived
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `is_seedless_legacy_account`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1190)).
3. `import_account` imports an account with a derived key source whose seed
   is in the document through `import_account_hd`, with the provenance as key
   source. A unified account is first checked against its recorded
   unified full viewing key; a
   unified account whose seed is not in the document is imported from that
   key instead. A `TransparentAddressSet` account without a seed would be
   skipped (`TransparentAddressSetWithoutSeed`); the anchoring of step 2 is what
   prevents that.
4. A compressed standalone transparent key whose
   [pay-to-public-key-hash address](../glossary.md#pay-to-public-key-hash-address)
   is among the legacy account's addresses becomes a standalone receiver of
   that account, unless the account already holds that address as a derived
   receiver; the keystore holds the secret.

The import prints the legacy fingerprint and asks the operator to set
`features.legacy_pool_seed_fingerprint`, which selects the
[legacy pool account](../glossary.md#legacy-pool-account)
([`zallet-core/src/components/json_rpc/payments.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/json_rpc/payments.rs#L1352)).
The importer never writes that option. The derivation and the account model
are explained in [Keys and addresses](../protocol/keys-and-addresses.md); the
keystore tables in [Keystore](keystore.md).

## `import-address`

`import-address` adds one watch-only transparent receiver to an existing
account
([`zallet-core/src/commands/import_address.rs` § `ImportAddressCmd::run_with`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/import_address.rs#L33)).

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
   ([`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `parse_import`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L155)).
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
   ([`zallet-core/src/commands/import_address.rs` § `rewind_to_chain_state`](https://github.com/zcash/zallet/blob/affd7070e504a43aea273197450c25617f6f6ed6/zallet-core/src/commands/import_address.rs#L142)).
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
3. Do all zcashd versions that can produce a `wallet.dat` for migration write
   `defaultkey` and `minversion`, which the parser requires?
4. The `hdseed` parsing defect was established by reading code; no fixture in
   the trees examined holds a genuine plaintext `hdseed`. The `zewif-zcashd`
   tests run a seedless pre-Sapling wallet through parsing and export, and the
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
