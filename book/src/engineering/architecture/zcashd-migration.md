# Importing from zcashd

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Commands and build condition

| Command | Purpose | Build condition | Source |
|---|---|---|---|
| `migrate-zcash-conf` | Writes a `zallet.toml` from a `zcash.conf`. | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashConfCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L148) |
| `migrate-zcashd-wallet` | Imports the keys, accounts and transactions of a `wallet.dat` file into the wallet database and the [keystore](../glossary.md#keystore). | `zallet_build = "wallet"` and feature `zcashd-import` | [`zallet-core/src/cli.rs` § `MigrateZcashdWalletCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L186) |
| `import-address` | Imports one transparent address, public key or redeem script as watch-only. | `zallet_build = "wallet"` and feature `transparent-key-import` | [`zallet-core/src/cli.rs` § `ImportAddressCmd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L336) |

The modules are compiled under the same conditions
([`zallet-core/src/commands.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L47)),
so both migration commands exist only in the
[wallet build](../glossary.md#wallet-build) with `zcashd-import` enabled. The
release image and continuous integration enable this non-default feature
explicitly; [Feature matrix](building-blocks.md#feature-matrix) and
[Dependencies](dependencies.md#zcash-ecosystem-crates) give what it turns on.
The command set is in
[Command line and configuration](cli-and-config.md).

Both migration commands refuse to run without the
[beta acknowledgement flag](../glossary.md#beta-acknowledgement-flag)
`--this-is-beta-code-and-you-will-need-to-redo-the-migration-later`.
The operator procedure is in the [zcashd migration guide](../../zcashd/README.md).

## `migrate-zcash-conf`

### Parsing

The command resolves the file path (default `zcash.conf`; a relative path is
joined to `--zcashd-datadir`, else to the zcashd default data directory, with
no `~` expansion) and reads it line by line
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L26)).
For each line, `split_zcashd_conf_line` cuts at the first `#`, trims space, tab,
carriage return and line feed, skips an empty line, splits at the first `=`
and trims both sides. A non-empty line without `=` is an error
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `split_zcashd_conf_line`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L257)).
The literal option name is then looked up in the table built by
`build_actions`, and the action found decides the outcome
([`zallet-core/src/commands/migrate_zcash_conf.rs` § `build_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcash_conf.rs#L466)).

[How each system is configured](../zcashd-gap/config-options.md#how-each-system-is-configured)
compares this grammar with zcashd's. A network-prefixed key (`test.rpcport`), a
key with a leading `-` and `includeconf` are also unknown names here, and a
section header (`[test]`) or a bare `daemon` is a line without `=`.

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

[Configuration options](../zcashd-gap/config-options.md#summary) counts the
options that `build_actions` maps, warns about and ignores, and its
[option table](../zcashd-gap/config-options.md#option-table) gives each target,
value limit and credential rule. Any other name fails with
`err-migrate-unknown-zcashd-option`, which no flag overrides, and nothing is
written. Warnings are printed on standard error after the whole file has been
processed, and only if no line gave an error; the command then fails without
writing the configuration unless `--allow-warnings` is given.

A successful conversion does not establish that the file can start a wallet or
a migration that uses the [chain backend](../glossary.md#chain-backend):
[Configuration options](../zcashd-gap/config-options.md#summary) lists what is
missing. The part of an `rpcauth` value after the first `:` is copied without
validation and is parsed as a password hash only when the JSON-RPC server
starts
([`zallet-core/src/components/json_rpc/server/authorization.rs` § `PasswordHash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L183)).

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

The wallet importer does not read Berkeley DB (BDB) files itself. It runs
`db_dump` on the file, parses the dump into a typed zcashd wallet with the crate
`zewif-zcashd`, exports that wallet to a Zcash Wallet Interchange Format (ZeWIF)
document, enriches the document with chain data and normalised seed material,
stores the secrets in the [keystore](../glossary.md#keystore), and hands the
document to `zcash_client_sqlite::zewif::import_wallet`, which creates the
accounts and stores the transactions in the wallet database. Zallet then
performs post-import work that the upstream importer does not do.

![Activity diagram of migrate-zcashd-wallet from the datadir lock to the import report check. Filesystem and database-initialisation effects are marked separately from imported wallet data. The chain and no-scan branches of birthday estimation are separate. Construction of the keystore sink comes before the keystore writes and fails without cleanup. An error in a keystore write and an import error both lead to provisional-mnemonic cleanup. The import has a preflight before its transaction. Watch-key registration and its exposure are separate transactions, and an error in either skips the later watch accounts but not the other two post-import functions. The backup reminder is printed after the post-import result is determined.](../diagrams/a12-pipeline.svg)

*Figure A12-1. Stages of `migrate-zcashd-wallet`, with each durable write
marked and the transaction scope of each group of writes. Omits: log output,
the printing of the mnemonic fingerprint, the passphrase retry loop and the
individual error variants.*

### Stages

The numbers are used by the tables below. Before stage 10, no key, account or
transaction from the source wallet has been imported; the effects of stages 1
and 2 listed under [Durable boundaries](#durable-boundaries) persist. Those of
stage 1 precede the beta gate.

1. **Lock and gates.** `run_with` takes the
   datadir lock for the whole run, then
   rejects a missing beta flag
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `MigrateZcashdWalletCmd::run_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L63)).
2. **Open.** Unless `--no-scan` is given it builds the
   [chain backend](../glossary.md#chain-backend); it then opens the database
   (`Database::open`) and constructs the `KeyStore`, which loads the
   [encryption identity file](../glossary.md#encryption-identity-file) and
   fails if it is absent. The import holds one
   pooled connection from stage 5 onwards. In stage 10 the construction of the
   sink and the storage of each seed, transparent key or Sapling key
   acquire another one. With an explicit `database.max_connections = 1`, which
   `Database::open` takes literally, the command can therefore wait
   indefinitely at `KeyStoreSecretSink::new`; the automatic
   connection pool size leaves room for the
   second connection (derived from source)
   ([`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224)).
3. **Locate and dump.** `dump_wallet` resolves the path (default `wallet.dat`,
   joined like the configuration path above). With `--zcashd-install-dir` it
   runs `<dir>/zcutil/bin/db_dump`, which must exist. Otherwise
   [`zewif-zcashd 0.1.0-rc.9` `src/bdb_dump.rs` § `from_file`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/bdb_dump.rs#L58)
   selects a vendored build or the one on `PATH`. If this default
   lookup fails and `which` finds no `db_dump` on `PATH`, the command reports
   the utility as unavailable. Any other failure, including that of an existing
   `db_dump` under `--zcashd-install-dir`, is reported as a dump error
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `dump_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L119)).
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
6. **Build the interchange document.** With a chain backend, the command first
   takes a [chain snapshot](../glossary.md#chain-view) and reads its tip; an error in either ends the
   command. The export height is the
   chain tip if its height is above 0, else the largest non-zero expiry height
   among the wallet's transactions, else 0. `migrate_to_zewif` builds the
   document, and the parsed wallet is dropped
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `migrate_zcashd_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L253);
   [`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L122)).
   The export fails when the phrase does not have the fingerprint that
   `mnemonichdchain` records, when a `unifiedaccount` or `unifiedaddrmeta`
   record names a viewing key that the wallet does not hold, when the [legacy
   account](../glossary.md#legacy-account) cannot be derived from the mnemonic, or when the public key of a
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
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `minted_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L332);
   [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mint_legacy_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1174)).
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
   wallet birthday is estimated and the
   treestate at the height below it (saturating at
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
    transparent key, then every Sapling key; Sprout keys and extracted
    unified spending keys are counted and produce warnings. Each call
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
    seed of the legacy account is printed at the end of this stage and can
    therefore appear on a failed import.
11. **Upstream import (A).** Inside `DbConnection::with_mut`, holding the write
    lock, Zallet calls [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_wallet`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L889)
    with `DiscardSecrets`, because K has committed
    ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `import_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L498)).
    A failure of its preflight checks or of its single transaction leaves K in
    place. An entry with an uncompressed public key is reported as skipped
    ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `check_transparent_key`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1105)).
    [Durable boundaries](#durable-boundaries) gives the rules by which A derives
    wallet state, including the wallet-wide effects of account creation.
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
      with spend authority is left to the upstream importer. The function skips
      uncompressed or unparsable keys and addresses that the wallet already
      tracks as derived or that another account holds. For each account with
      candidates it commits the registration and then, in a second
      transaction, the exposures. An error in either ends the function: an
      error in the second leaves the registration committed, earlier accounts
      stay committed, and later accounts are not attempted
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `register_watch_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L815)).
    - `expose_spending_key_addresses` selects from the document's compressed
      standalone transparent spending keys those
      that were not skipped and whose address is not a derived receiver of an
      account in the import report, and marks their addresses as exposed, so
      that `listaddresses` reports them. An address that an account outside the
      report already holds is not excluded
      ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `expose_spending_key_addresses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L956)).
    - `expose_registered_script_addresses` marks every unexposed
      pay-to-script-hash address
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
| 11 | New accounts, or the viewing key of an existing one; for each new account a wallet rewind to its birthday, which can truncate scanned state, note commitment tree data and the scan queue of an existing database; the default unified address and the transparent addresses up to the gap limit; standalone transparent receivers and scripts; chain tip; transactions with their outputs and the tracking records their storage derives; deletions from the transaction-retrieval queue; address exposures. | One `transactionally` scope; any error rolls all of it back. | [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L975); [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L648) |
| 10 (entry writes) or 11, returned error with a minted mnemonic | At most one `DELETE` from `ext_zallet_keystore_mnemonics`. | One autocommitted statement. | [`zallet-core/src/components/keystore.rs` § `delete_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L702) |
| 13, `register_watch_pubkeys` | Standalone public-key receivers, then their exposures. | Up to two transactions per account that has candidates, committed in that order; none for the accounts after an error. | [`zallet-core/src/components/database/connection.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L278) |
| 13, `expose_spending_key_addresses` | Exposures. | At most one transaction. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `mark_transparent_addresses_exposed`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2447) |
| 13, `expose_registered_script_addresses` | Exposures. | At most one transaction. | same |

The rules by which A derives wallet state are as follows (derived from source).

- **Existing account.** When an item of the incoming viewing key matches an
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
- **Transactions.** Each transaction is tried once, in the order that
  `import_transactions` documents, and is stored if it involves the wallet as it
  stands then. That order does not follow spending dependencies: a transaction
  relevant only because it spends a wallet output of its parent is not stored
  if it is tried before that parent. An attempt that stores no transaction can
  still extend the chain tip to the mined height and remove
  the transaction from the retrieval queue. The report counts as stored every
  transaction present after its attempt, including one that was there before
  ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `import_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1411);
  [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L988)).
- **Exposure.** `mark_addresses_exposed` documents which recorded addresses
  become exposed; other [keypool](../glossary.md#keypool) addresses stay
  unexposed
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

**Wallet with a mnemonic phrase** (a
`mnemonicphrase` or `cmnemonicphrase` record, written by zcashd 4.7.0 or later):

| Failure point | Already committed | What a rerun does |
|---|---|---|
| Stages 1 to 9, including the passphrase, inconsistent records, network check, export and a guard refusal, and `KeyStoreSecretSink::new` | No source-wallet material. | Runs from the start. |
| Stage 10, entry *n* (phrase in a language other than English, invalid key, key that does not match its public key, input/output error) | K entries 1 to *n*−1. The sink also checks each phrase and seed fingerprint, storing a seed before its fingerprint check, so a fingerprint mismatch would leave entry *n* as well; the parser has already verified both. | Stores the same rows again without duplicates and fails at the same entry if the cause is in the data. The stored rows remain. |
| Stage 11, before or inside the transaction (derivation mismatch, decoding, frontier, transaction parse, transaction ID mismatch, `AccountCollision` with an account of the database that already holds a viewing key of the document, other conflict, SQLite) | All of K. No write of A: the preflight failed before the transaction opened, or the transaction rolled back. | Runs the import again. |
| Stage 13, any function | K, A, and every P transaction that committed. A watch-key registration can be committed without its exposure, and other receivers can already have been exposed by A. | Refused by the guard if A left a qualifying derived account: `MultiImportDisabled`, or `DuplicateImport` with `--allow-multiple-wallet-imports`. If A only upgraded existing accounts that do not qualify, the guard permits the rerun, and A can then fail with `AccountCollision`. No operation resumes P for the committed accounts. |
| Stage 14, `PartialImport` | K, A and P. | As for stage 13. The message directs the operator to a fresh `wallet.db` and `--allow-partial-import`. |

`NothingImported` is not an outcome of this pipeline with the pinned exporter:
the exporter always emits the `Legacy` account
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L98)),
and stage 7 gives it a seed where it lacks one, so A imports or upgrades it, or
rolls back (derived from source).

**Wallet with a [legacy seed](../glossary.md#legacy-seed) and no mnemonic
phrase** (an `hdseed` or `chdseed` record only): as for a mnemonic wallet, if
the reconstructed mnemonic is not withheld (see below).
K stores the
[reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) and then the
legacy seed
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39)).
The reconstruction
([`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15))
is deterministic, so a rerun computes the same fingerprint and the guard
recognises a committed import as a duplicate. The phrase is English and equals
that of zcashd's own upgrade if zcashd uses English and accepts its first
candidate
([`zcashd` `src/zcash/address/mnemonic.cpp` § `FromLegacySeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/mnemonic.cpp#L50);
derived from source).

The exporter withholds the reconstructed mnemonic, and exports the legacy seed
alone, if the `mnemonichdchain` record names another seed fingerprint
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39)).
Zallet then mints a mnemonic for the legacy account, and the seedless table
below applies. A wallet that holds both a recorded phrase and an `hdseed` or
`chdseed` record is a mnemonic wallet; K stores its legacy seed as well.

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
This cleanup is the only caller of `KeyStore::delete_mnemonic`.

Accounts are imported first, so `AccountCollision`
([`zcash_client_sqlite 0.24.0` `src/error.rs` § `AccountCollision`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/error.rs#L136))
takes precedence over `StandaloneImportConflict`
([`zcash_client_sqlite 0.24.0` `src/error.rs` § `StandaloneImportConflict`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/error.rs#L325));
cleanup then attempts to delete the new mnemonic (derived from source).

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
The set is read on the command's database handle before stage 10, outside the
import transaction
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `existing_zcashd_sourced_accounts`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L343)).
The datadir lock serialises cooperating commands that use the same data
directory, such as `zallet start` or a second migration. It does not exclude a
writer that reaches the same database file from another data directory, which
an absolute `database.wallet` path permits
([`zallet-core/src/config.rs` § `wallet_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L199)).

### Atomicity

K is written before A by design, so that no account exists without its secrets
([`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L67));
every K write is idempotent. A is atomic. `finish_import` explicitly accepts A
without P: watch-only public keys may be unregistered or registered without
exposure, and the addresses of [standalone keys](../glossary.md#standalone-key) and redeem scripts may stay
unexposed and absent from `listaddresses`.

Committed K rows are usable even if A rolled back (derived from source):

- `z_exportkey` exports a migrated Sapling spending key, whether or not A
  created the account that tracks its notes
  ([`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27)).
- A mnemonic that no account uses is visible to `getwalletinfo` and to seed
  selection.
- A standalone receiver that the wallet already held for the same public key,
  or a multisig script that contains it, can use the secret in `signmessage`,
  and in a spend if the other conditions of a send are met
  ([`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `get_transparent_secret_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L70);
  [`zallet-core/src/components/json_rpc/utils.rs` § `standalone_transparent_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L115)).

Before A commits, a rerun repairs K and retries A; nothing resumes P. A missing
watch-only public key or representable redeem script can be added one at a time
with [`import-address --account`](#import-address), which can also queue a
rescan but does not run the exposure pass of the migration. Repeating the
complete migration needs a new `wallet.db`.

### What the parser reads

[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_dump_with_options`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L164)
documents which absent records fail the parse, and
[Record types](../zcashd-gap/storage-and-keys.md#record-types) gives the
handling of each [record type](../glossary.md#record-type). Records that the
parser does not consume, `acc`, `acentry` and `hdchain` among them, are
discarded without a message. These checks add to that documentation:

| Handling | Record types |
|---|---|
| Plaintext and encrypted forms together | Error (`InconsistentKeyEncryption`) for `key` with `ckey`, `sapzkey` with `csapzkey`, and `zkey` with `czkey`. For `hdseed` with `chdseed`, and `mnemonicphrase` with `cmnemonicphrase`, the two record keys must be equal. The plaintext record is used; the encrypted one is still decrypted and validated, and fails the parse if its value is invalid |
| Metadata checks; failure is an error | For plaintext `key`, `sapzkey` and `zkey`: a count different from that of the metadata records `keymeta`, `sapzkeymeta` or `zkeymeta`, or a key without its metadata record. For `ckey` and `csapzkey`: a key without its metadata record; the counts are not compared. Without any key record, `keymeta` records alone are an error, while `sapzkeymeta` or `zkeymeta` records alone pass. `wkey` has no metadata record |
| Key checks; failure is an error | A `key` without its checksum; a `ckey`, `csapzkey` or `wkey` secret that does not derive the recorded key; a seed or phrase whose fingerprint is not the record key; more than one record of a seed or phrase type; a phrase invalid in its recorded language; a `sapextfvk` marker other than `'1'`, or two `sapextfvk` with one incoming viewing key; a `unifiedfvk` for another network or not keyed by its fingerprint; a non-zero `unifiedaccount` or `unifiedaddrmeta` value; any `czkey`, even with the passphrase (`EncryptedSproutUnsupported` when there is no `zkey`) |

Sources:
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L451);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_encrypted_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L522);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L592);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_sprout_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L687);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `checked_legacy_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L1369);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_mnemonic_phrase`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L904);
[`zewif-zcashd 0.1.0-rc.9` `src/error.rs` § `InconsistentKeyEncryption`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/error.rs#L150).
`--allow-warnings` relaxes none of these checks.

The storage comparison describes [`wkey`](../zcashd-gap/storage-and-keys.md#record-wkey).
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

[Record types](../zcashd-gap/storage-and-keys.md#record-types) gives the outcome
of each record, with columns for bytes kept, export, address recognition,
balance, spend authority and outgoing history. The importer adds these rules:

- **Unconvertible private key.** The secret of a transparent key that the
  exporter cannot convert reaches neither K nor A, and the loss escapes
  `PartialImport` (stage 14 of [Stages](#stages)).
- **Owner of a transparent key.** The exporter merges the `key`, `ckey` and
  `wkey` records by address and keeps the first owner assigned. The owner of a
  `key` or `ckey` is the unified or legacy account whose seed fingerprint and
  account index its metadata names, if that account's viewing key derives the
  public key at the recorded path; an unclaimed `unifiedfvk` is never a
  candidate. Otherwise, and for a `wkey` that no such record precedes, it is the
  legacy account
  ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/addresses.rs` § `attach_transparent_addresses`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/addresses.rs#L62);
  [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `transparent_key_route`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L556)).
- **Receiver that already exists.** For each compressed key the import requests
  a registration with that owner and counts the request in
  `transparent_keys_registered`. A derived or address-only row stays with the
  account that holds it, even another one; an address-only row of the same
  account gains the public key; a standalone public key of another account is an
  error (`StandaloneImportConflict`)
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_pubkey_inner`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1098)).
- **Uncompressed key.** The secret is stored under the compressed public key and
  the import skips the entry (`UncompressedPubKey`), so `PartialImport` follows
  unless allowed
  ([`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `register_transparent_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1141)).
- **Unrecognised addresses.** The address of an uncompressed key, or a watch-only
  address with no public key or script, is counted in
  `addresses_not_recognized` unless the wallet already holds it.
- **Watch-only script without a standard transparent address encoding.** The
  exporter drops it with a warning on standard error.
- **Transactions.** Each raw transaction is tried once and stored only if
  relevant then ([Durable boundaries](#durable-boundaries)).

The user-facing list is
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

The stored account birthday is the height of the prior chain state plus 1; an
upgraded account keeps its birthday
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4057)).

| Mode | Estimate and prior chain state | Stored birthday | Basis reported upstream |
|---|---|---|---|
| Chain (default) | Estimate = the smaller of the transaction estimate and the tip, of those that exist; the tip counts only above 0; 0 if neither exists. The treestate as of estimate − 1 (saturating at 0) is fetched; a missing treestate fails the import. Every account receives that chain state, and `recover_until` = tip when the tip is above 0. | estimate, or 1 when the estimate is 0 | `ChainState` |
| `--no-scan` | An account that `zewif-zcashd` gave a height (the lowest note-position mined height among its relevant transactions) keeps it; any other account gets the estimate, else 0. The prior height is that height − 1, saturating at 0, with empty note commitment tree frontiers and a zero block hash. | that height, or 1 when it is 0 | `BirthdayHeight` |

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
  Examples are transactions from before
  [ZIP 203](https://zips.z.cash/zip-0203#specification) and, normally, zcashd
  coinbase transactions from before NU5, whose expiry height is zero.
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
scan does not recover them. A transaction relevant only to a watch-only public
key, which P registers after A, or only to an output of a parent that is tried
after it ([Durable boundaries](#durable-boundaries)), is not stored. A later scan
can find it if it is mined on the main chain in the scanned range; otherwise no
scan recovers it. A pre-existing account in the destination database can also
make a transaction relevant
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `decrypt_and_store_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L291)).
The scan itself is described in
[Sync engine](sync-engine.md); the operator view is in
[`migrate-zcashd-wallet`](../../cli/migrate-zcashd-wallet.md#how-the-wallet-birthday-is-chosen).

### Legacy account handling

zcashd 4.7.0 and later derive the keys behind `getnewaddress` and the Sapling
form of `z_getnewaddress` from the mnemonic seed at [ZIP 32](../references.md#zip-32)
(Final) account index `ZCASHD_LEGACY_ACCOUNT_INDEX` = `0x7FFFFFFF`
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `ZCASHD_LEGACY_ACCOUNT_INDEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L51)).
[ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path) (Final) names 4.6.0 as
the first such release; the zcashd release notes
([`zcashd` `doc/release-notes/release-notes-4.7.0.md` § `0x7FFFFFFF`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/doc/release-notes/release-notes-4.7.0.md#L178))
and `zcash_keys`
([`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `Post470LegacySapling`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L81))
place it at 4.7.0.
The Sprout form of `z_getnewaddress`, permitted before Canopy, generates a
random Sprout key
([`zcashd` `src/wallet/rpcwallet.cpp` § `GenerateNewSproutZKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L3235)).
The importer reproduces the [legacy account](../glossary.md#legacy-account)
in four steps:

1. Zallet consumes the accounts that `zewif-zcashd` exports, named `Account #N`
   for a unified account, `Unified key <fingerprint>` for a `unifiedfvk` that no
   `unifiedaccount` claims, `zcashd legacy sapling <i>` and
   `zcashd sapling viewing key <i>` for
   [uncovered Sapling keys](../glossary.md#uncovered-sapling-key), and `Legacy`,
   which is always present and last
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `WalletAccounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L48)).

   Coverage is decided by viewing key, not by metadata, and for a parent before
   its change key. A Sapling key is covered when its external incoming viewing
   key is the external or internal one of a unified account, of an unclaimed
   `unifiedfvk`, of `Legacy`, or of a Sapling key that already got an account. A
   key and its change key therefore give one account
   ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419)).

   The derivation of an uncovered spending key is recorded only if an exported
   seed (the recorded or reconstructed mnemonic, or the legacy seed) has the
   fingerprint in the key's metadata and reproduces the key's extended full
   viewing key at the recorded path. The path `m/32'/coin_type'/account'` gives
   an account index alone; `m/32'/coin_type'/0x7FFFFFFF'/i'` gives account index
   `0x7FFFFFFF` and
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
   wallet at (minted mnemonic fingerprint, `0x7FFFFFFF`), by the predicate of
   stage 7
   ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `is_seedless_legacy_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1159)).
   It also replaces the fingerprint of any derived key source at `0x7FFFFFFF`
   that differs from the mnemonic fingerprint, and keeps its legacy address
   index. The two are equal in ordinary zcashd metadata, but the exporter does
   not enforce this for the fingerprint it copies from `unifiedaccount`, and a
   Sapling key can be verified against the legacy seed. An account with a
   unified full viewing key that the mnemonic does not reproduce then fails the
   check of step 3 (derived from source).
3. `import_account` follows the upstream
   [import pipeline](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L9);
   [Account capabilities](keystore.md#account-capabilities) gives the resulting
   purpose and derivation. An account imported by derivation has the key source
   `zcashd_mnemonic` (unified) or `zcashd_legacy`, and an unclaimed `unifiedfvk`
   becomes view-only. An account that the database already holds is upgraded or
   refused (see [Durable boundaries](#durable-boundaries)). The anchoring of step
   2 prevents the skip reason `TransparentAddressSetWithoutSeed`.
4. A compressed standalone transparent key becomes a standalone receiver of
   the account to which the document attaches its
   pay-to-public-key-hash address,
   unless the wallet already holds that address, in this or another account
   (see [What the importer drops](#what-the-importer-drops)); the keystore
   holds the secret.

The purpose `Spending` of a standalone Sapling key's account does not by itself
make it spendable in Zallet:
[Accounts of migrated Sapling keys](keystore.md#accounts-of-migrated-sapling-keys)
gives the outcome of each method per recorded derivation.

The import prints the fingerprint of the mnemonic from which the legacy account
is derived (recorded, reconstructed or minted), and asks the operator to set
`features.legacy_pool_seed_fingerprint` to it; it never writes that option. The
fingerprint of the raw [legacy seed](../glossary.md#legacy-seed), which is the
key of the `hdseed` record, is a different value: with it, a request for the
[legacy pool account](transaction-construction.md#the-legacy-pool-account)
finds none and returns error −4
([`zallet-core/src/components/json_rpc/payments.rs` § `get_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1346)).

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
3. A string that decodes as a transparent address
   is imported as a bare address. Otherwise `parse_import` classifies hex input
   as a public key or a redeem script, as `z_importaddress` does. A public key
   yields the address of its compressed serialisation, also when the input was
   uncompressed
   ([`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `parse_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L155)).
   The database decides which redeem scripts are accepted
   ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_script`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1182)).
4. Unless `--no-rescan` is given, the chain backend is built before the
   receiver is imported, so a backend construction error occurs before
   registration.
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
   coverage: [ADR 0010](../adr/0010-stack-tests-in-integration-tests.md).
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
