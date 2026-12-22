# Data model

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes everything Zallet persists and how it is opened, written
and read: the database layer, the `zcash_client_sqlite` schema by functional
group, the queries behind the balance methods, Zallet's own tables and
migrations, and the atomicity rules for writes. It ends with an inventory of
all state in the process and what a
[chain reorganization](../glossary.md#reorganization), a restart and a manual
rewind do to each piece. After reading it, an engineer can locate the row
behind any value Zallet reports and judge whether a change to the database is
atomic.

## Terminology

This page relies on these glossary entries:
[wallet database](../glossary.md#wallet-database),
[extension tables](../glossary.md#extension-tables),
[connection pool](../glossary.md#connection-pool),
[schema migration](../glossary.md#schema-migration),
[wallet account](../glossary.md#wallet-account),
[note commitment tree](../glossary.md#note-commitment-tree),
[tree checkpoint](../glossary.md#tree-checkpoint),
[scan queue](../glossary.md#scan-queue),
[scan range](../glossary.md#scan-range),
[anchor height](../glossary.md#anchor-height),
[confirmations policy](../glossary.md#confirmations-policy),
[spendable balance](../glossary.md#spendable-balance),
[pending balance](../glossary.md#pending-balance),
[locked output](../glossary.md#locked-output),
[wallet rewind](../glossary.md#wallet-rewind),
[keystore](../glossary.md#keystore).

## Stores

Zallet keeps durable wallet state in one SQLite file, the wallet database
(`wallet.db` in the [data directory](../glossary.md#data-directory) unless
`database.wallet` names another path). The file holds two schemas side by
side:

- the schema of [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
  0.24.0, which Zallet does not modify and reaches through the data-access
  traits of [`zcash_client_backend`](../references.md#zcash_client_backend)
  0.26.0 and through a few read-only queries;
- extension tables named `ext_zallet_*`, created by Zallet's own
  migrations: two registered in every build and five registered only in the
  [wallet build](../glossary.md#wallet-build)
  ([`zallet-core/src/components/database.rs` § `all_external_migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L43)).

The [encryption identity file](../glossary.md#encryption-identity-file) is a
second durable store, outside the database;
[Keystore](keystore.md) describes it. The configuration file and the
[datadir lock](../glossary.md#datadir-lock) file also persist on disk. All of these, and the volatile state, are
listed in the [state inventory](#state-inventory). The upstream features that shape the
schema are `orchard` and `transparent-inputs`, which Zallet always enables, so
every statement below holds with both on
([`zallet-core/Cargo.toml`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L126)).

## The database layer

### `Database` and `DbHandle`

`Database` is a cloneable wrapper around one `deadpool` pool of `DbConnection`
values. `DbHandle` is the pool's guard type,
`deadpool::managed::Object<WalletManager>`; it dereferences to `DbConnection`
and returns the connection to the pool when dropped
([`zallet-core/src/components/database.rs` § `DbHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L29),
[§ `Database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L55)).

| Method | Behaviour | Source |
|---|---|---|
| `Database::open(config)` | Opens, checks and migrates the database; see [Opening the database](#opening-the-database). | [`database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66) |
| `Database::handle()` | Awaits a pooled connection with no timeout. | [`database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224) |
| `Database::params()` | Returns the network parameters without touching the pool. | [`database.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L235) |

`Database::handle` documents a liveness rule: a task that holds a `DbHandle`
does not await anything that acquires another pooled connection, including
any `KeyStore` method that reads key material, because those acquire their
own connection. The lint `clippy::await_holding_invalid_type` warns on a
handle held across an `.await`; a site that holds one anyway carries an
`#[expect]` with a justification. One-shot command-line commands are exempt,
on the stated assumption that the automatic pool size leaves spare connections
([`database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L197)).

### The connection pool

`WalletManager::create` opens each connection through `deadpool_sqlite` and
loads the SQLite `rarray` virtual-table module, which the upstream queries use
for array parameters
([`zallet-core/src/components/database/connection.rs` § `create`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L156)).
The pool size is chosen as follows
([`connection.rs` § `pool_max_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L76)):

| Configuration | Pool size |
|---|---|
| `database.max_connections` unset | `max(2 × logical CPUs, LONG_LIVED_SYNC_CONNECTIONS + MIN_FOREGROUND_CONNECTIONS)` = at least 4 + 4 = 8 |
| `database.max_connections = n` | `n` (a `NonZeroUsize`), taken literally with no foreground headroom |

`LONG_LIVED_SYNC_CONNECTIONS = 4` is the number of connections the
[sync engine](../glossary.md#sync-engine) holds for the life of the process
([`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139)).
`MIN_FOREGROUND_CONNECTIONS = 4` matches the default `zcashd` [RPC](../glossary.md#json-rpc) thread count
([`connection.rs` § `MIN_FOREGROUND_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L64)).
The sync engine acquires its four connections one at a time as it spawns its
tasks, and `Database::handle` waits without a timeout. Derived from source: a
configured size below 4 can stall sync while it starts; a size of exactly 4
leaves no connection for [JSON-RPC](../glossary.md#json-rpc) requests or other
database users once sync has started
([`zallet-core/src/config.rs` § `max_connections`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L408)).
[Configuration](../../config/README.md) documents the option.

### `DbConnection` and the write lock

`DbConnection` owns one `rusqlite::Connection` and a clone of
`WalletManager.lock`, an `Arc<RwLock<()>>` shared by every connection of the
pool. Its four accessors run a synchronous closure inside
`tokio::task::block_in_place`, under that lock. The typed pair builds a fresh
`WalletDb::from_connection(conn, params, SystemClock, UnwrapErr(SysRng))` for
each call; the raw pair passes the connection and the network parameters
([`connection.rs` § `DbConnection::with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L195),
[§ `with_raw`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L225)):

| Accessor | Lock | Closure receives |
|---|---|---|
| `with` | read | `WalletDb<&rusqlite::Connection, ..>` |
| `with_mut` | write | `WalletDb<&mut rusqlite::Connection, ..>` |
| `with_raw` | read | `(&rusqlite::Connection, &Network)` |
| `with_raw_mut` | write | `(&mut rusqlite::Connection, &Network)` |

The lock exists because SQLite does not reliably honour the five-second busy
handler that `rusqlite` configures, so concurrent writers on separate pooled
connections could fail with `DatabaseBusy`
([`connection.rs` § `WalletManager`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L118)).
The lock is taken only inside the synchronous accessors, after a connection
has been acquired, and is never held across a pool acquisition. Because the
keystore writes through `with_raw_mut` as well, every write made through the
pool is serialized; reads through the pool run concurrently with each other
but not with a write. Connections opened outside the pool, such as those of
`zallet backup`, are not covered by the lock (derived from source:
[`zallet-core/src/components/keystore.rs` § `with_db_mut`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L471)).

`DbConnection` implements the upstream traits by delegation:

| Trait | Accessor | Source |
|---|---|---|
| `WalletRead` | `with` | [`connection.rs` § `WalletRead`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L301) |
| `InputSource` | `with` | [`connection.rs` § `InputSource`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L583) |
| `WalletWrite` | `with_mut` | [`connection.rs` § `WalletWrite`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L751) |
| `OutputLockStore` | `with_mut` (including the read `get_locked_outputs`) | [`connection.rs` § `OutputLockStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L1028) |
| `WalletCommitmentTrees` | `with_mut` | [`connection.rs` § `WalletCommitmentTrees`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L1056) |

Several upstream trait methods with default bodies are not forwarded, so the
default runs on `DbConnection` in place of the `WalletDb` override. Three of
them change behaviour: `InputSource::select_spendable_pq_outputs` returns an
empty list; `InputSource::get_immature_coinbase_outputs_for_addresses` is
`unimplemented!()`; and `WalletWrite::import_standalone_transparent_pubkeys`
loops over single-key imports, each its own transaction, where the `WalletDb`
override uses one transaction for the batch
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `import_standalone_transparent_pubkeys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4494),
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `import_standalone_transparent_pubkeys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2232)).
The only Zallet caller of the batch import, `migrate-zcashd-wallet`, resolves
to the inherent `DbConnection` method of the same name, which wraps the batch
in one transaction
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L843)).
These consequences are derived from source; see
[Transaction construction](transaction-construction.md). The test
`db_connection_forwards_ironwood_reads_and_tree_ops` asserts that the
[Ironwood pool](../glossary.md#ironwood-pool) tree methods are forwarded
([`zallet-core/src/components/database/tests.rs` § `db_connection_forwards_ironwood_reads_and_tree_ops`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/tests.rs#L242)).

Zallet issues no `PRAGMA` on wallet connections. Foreign-key enforcement is on
because the bundled SQLite is compiled with `SQLITE_DEFAULT_FOREIGN_KEYS=1`;
the upstream migrator turns it off on the migrating connection before the
migration run and back on only after every migration succeeds; a failed run
returns with enforcement still off on that connection
([`zcash_client_sqlite 0.24.0` `src/wallet/init.rs` § `init_wallet_db_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init.rs#L636),
[§ `foreign_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init.rs#L707)).

## Opening the database

`Database::open` runs once per process, from `zallet start` and from each
command-line command that opens the wallet through the pool
([`database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66)).
`zallet backup` is the exception: it opens the configured database file
read-only with its own connection, outside the pool, and runs no check or
migration
([`zallet-core/src/commands/backup.rs` § `copy_into`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L287)).
[Startup and supervision](startup-and-supervision.md) places `Database::open`
in the boot order.

| Step | Action | Failure |
|---|---|---|
| 1 | `db_exists` := the file exists with a length above zero. A zero-length file counts as missing. | I/O error: `Init` |
| 2 | `create_or_restrict_private_file(path)`: create the file owner-only before SQLite opens it, so that journal files inherit the mode. An existing file is set to mode `0600` on Unix; on Windows an existing file's access control list is left as found ([`zallet-core/src/fs.rs` § `restrict_existing_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L96)). | `err-init-failed-to-restrict-permissions` |
| 3 | Build the pool (see above) and acquire one handle. | |
| 4 | If `db_exists`: `verify_existing_database` on a read accessor. | see below |
| 5 | `WalletMigrator::new().with_external_migrations(all_external_migrations(network)).init_or_migrate(..)` under `with_mut`. | `WalletMigrationError::SeedRequired`: `Init` "TODO: Support seed-required migrations"; any other returned error: `Init`. The upstream setup also contains `expect` calls (migrations-table setup, migration registration) that panic in place of returning an error. |
| 6 | Read the newest `ext_zallet_db_version_metadata` row; insert a row (`PKG_VERSION`, commit hash, clean flag, current UTC time) if the tuple differs. | `Init` |

`verify_existing_database` makes two checks before any migration runs
([`database.rs` § `verify_existing_database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L240)):

1. `verify_alpha_db_compatibility`: the newest recorded version has to parse
   as a semantic version of at least `MIN_COMPATIBLE_ZALLET_VERSION` = `0.1.0-alpha.4`.
   A missing table, a missing row or a query error gives
   `err-init-db-incompatible-alpha`; an unparsable version gives
   `err-init-db-invalid-zallet-version`. The floor dates from a format break of
   the chain indexer that earlier releases embedded
   ([`database.rs` § `MIN_COMPATIBLE_ZALLET_VERSION`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L39)).
2. `verify_wallet_network_type`: `ext_zallet_db_wallet_metadata.network_type`
   must equal the configured network, else `err-init-config-db-mismatch`
   ([`database.rs` § `verify_wallet_network_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L249)).

Inside step 5 the upstream migrator checks the SQLite library version, creates
`schemer_migrations`, and runs `verify_network_compatibility`. For each stored
account it compares the network of the
[unified full viewing key](../glossary.md#unified-full-viewing-key), or of the
[unified incoming viewing key](../glossary.md#unified-incoming-viewing-key)
when the account has none, with the configured network, and it
rejects an account that has neither key
([`zcash_client_sqlite 0.24.0` `src/wallet/init.rs` § `verify_network_compatibility`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init.rs#L678),
[`src/wallet/init/migrations.rs` § `verify_network_compatibility`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L769)).

Three consequences follow from the order, derived from source:

- The version check is a lower bound only. A database last written by a newer
  Zallet passes it on an older binary. `schemerz` skips applied migration
  identifiers and does not reject identifiers that the binary does not know
  ([`schemerz 0.3.0` `src/lib.rs` § `up`](https://docs.rs/crate/schemerz/0.3.0/source/src/lib.rs#L344)).
  Whether the older binary can then validate, migrate and use the newer schema
  is not established by any check; if step 6 is reached, it appends the older
  version, so the newest row goes backwards.
- Each migration commits in its own transaction, and the version row is
  written in a separate statement after the last one. On first
  initialization, a process that stops after any migration has committed and
  before the version row is written leaves a non-empty file with no qualifying
  version row; every later open refuses it in step 4, before step 5 can resume
  the remaining migrations. On an existing database, the previous version row
  survives such an interruption, and the next open skips the migrations
  already recorded in `schemer_migrations`.
- A database created by the [merchant terminal build](../glossary.md#merchant-terminal-build)
  has no keystore tables; the [wallet build](../glossary.md#wallet-build) adds
  them on its next open. Opening a wallet-build database with the merchant
  terminal build removes nothing, because no migration drops those tables.

## The upstream schema

The upstream crate defines the final schema twice: as the sum of its
migrations, which create it at run time, and as golden `TABLE_*` and `VIEW_*`
constants in `src/wallet/db.rs`, which only the test `verify_schema` compares
against `sqlite_master`. That test expects 47 tables (45 application tables,
`schemer_migrations` and `sqlite_sequence`) and 17 views
([`zcash_client_sqlite 0.24.0` `src/wallet/init.rs` § `verify_schema`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init.rs#L881)).
The groups below follow the functional split of the schema. Pool codes stored
in `output_pool`, `pool` and `spend_pool` columns are 0
[transparent](../glossary.md#transparent-pool), 2
[Sapling](../glossary.md#sapling-pool), 3
[Orchard](../glossary.md#orchard-pool) and 4 Ironwood
([`src/wallet/db.rs` § `VIEW_RECEIVED_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1511)).
The entity-relationship diagrams show key columns only and draw only foreign
keys declared in the schema; grey entities belong to another group.

| Group | Tables | Purpose |
|---|---|---|
| [1 Accounts and addresses](#group-1-accounts-and-addresses) | 3 | Accounts, their viewing keys and the addresses derived from them. |
| [2 Blocks, transactions, sent outputs](#group-2-blocks-transactions-and-sent-outputs) | 3 | Scanned block metadata, every transaction of interest, outputs the wallet sent. |
| [3 Received shielded notes](#group-3-received-shielded-notes) | 6 | Notes received per [shielded pool](../glossary.md#shielded-pool) and the transactions that spend them. |
| [4 Transparent outputs](#group-4-transparent-outputs-and-spend-tracking) | 6 | Received transparent outputs and the data used to detect their spends. |
| [5 Note commitment trees](#group-5-note-commitment-trees) | 15 | Sharded tree storage, five tables per shielded pool. |
| [6 Scan queue and request queue](#group-6-scan-queue-locators-and-request-queue) | 4 | What to scan next, [nullifiers](../glossary.md#nullifier) seen out of order, transactions to fetch. |
| [7 Pool migration](#group-7-orchard-to-ironwood-migration) | 8 | State of the [Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration) engine. |
| 8 Internal | 2 | `schemer_migrations` (applied migration identifiers) and `sqlite_sequence` (the `AUTOINCREMENT` counter of `accounts`). |

### Group 1: accounts and addresses

![Entity-relationship diagram of accounts, addresses and zip48_account_descriptors; each address and the optional descriptor belong to one account.](../diagrams/a7-er-accounts.svg)

*Figure A7-1. Group 1 tables and their foreign keys. Omits [receiver](../glossary.md#receiver) caches,
[post-quantum](../glossary.md#post-quantum-receiver) key columns and the per-pool [incoming viewing key](../glossary.md#incoming-viewing-key) item caches.*

| Table | Purpose and key relations | Source |
|---|---|---|
| `accounts` | One row per wallet account. `id` is internal; `uuid` is the wallet account identifier. In the wallet build, the RPCs that parse the account with `parse_account_parameter` (`z_getaddressforaccount`, `z_getbalanceforaccount`, `z_sendfromaccount`) also accept a legacy numeric [ZIP 32](https://zips.z.cash/zip-0032) (Final) account index; others, such as `z_importaddress` and `z_getaccount`, take only the UUID ([`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307)). `account_kind` is 0 for an account derived from a seed (requires `hd_seed_fingerprint`, `hd_account_index` and `ufvk`) and 1 for an imported one. Unique indexes cover `uuid`, `ufvk`, `uivk` and the triple (`hd_seed_fingerprint`, `hd_account_index`, `zcashd_legacy_address_index`). `zcashd_legacy_address_index` is -1 except for a migrated [legacy Sapling child account](../glossary.md#legacy-sapling-child-account), which the numeric form skips. `birthday_height` and `recover_until_height` drive scanning. | [`src/wallet/db.rs` § `TABLE_ACCOUNTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L81) |
| `addresses` | Addresses generated or imported for an account. `UNIQUE` (`account_id`, `key_scope`, `diversifier_index_be`) distinguishes diversified addresses; an imported standalone receiver has `diversifier_index_be` `NULL`, which that constraint does not compare, and is kept unique by the constraints on `imported_transparent_receiver_pubkey` and `imported_transparent_receiver_script`. `key_scope` holds the [key scope](../glossary.md#key-scope) codes, −1 for an imported transparent receiver and −2 for an external [post-quantum receiver](../glossary.md#post-quantum-receiver). `exposed_at_height` and `reservation_expiry_height` implement the transparent [gap limit](../glossary.md#gap-limit). | [`src/wallet/db.rs` § `TABLE_ADDRESSES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L236) |
| `zip48_account_descriptors` | At most one [multisignature](../glossary.md#redeem-script) output descriptor per account ([ZIP 48](https://zips.z.cash/zip-0048), Draft). | [`src/wallet/db.rs` § `TABLE_ZIP48_ACCOUNT_DESCRIPTORS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L152) |

The only persistent trigger in the schema, `reset_pq_history_on_birthday_change`,
clears `addresses.pq_history_end` when an account's birthday is lowered
([`src/wallet/init/migrations/pq_address_history.rs` § `reset_pq_history_on_birthday_change`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations/pq_address_history.rs#L43)).

### Group 2: blocks, transactions and sent outputs

![Entity-relationship diagram of blocks, transactions and sent_notes; a transaction optionally references a block, and each sent output belongs to one transaction and one sending account.](../diagrams/a7-er-transactions.svg)

*Figure A7-2. Group 2 tables. Omits the note commitment tree sizes and counts
per pool in `blocks` beyond the three sizes shown, and the fee and creation
columns of `transactions`.*

| Table | Purpose and key relations | Source |
|---|---|---|
| `blocks` | One row per scanned block: hash, time and the end size of each tree. `sapling_tree` is a legacy column now written as `x'00'`. | [`src/wallet/db.rs` § `TABLE_BLOCKS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L351) |
| `transactions` | One row per transaction the wallet knows, keyed by `id_tx` with a unique [transaction ID](../glossary.md#transaction-id) `txid`. `mined_height` is the height at which it was mined, `block` the same height when the block row exists, and `confirmed_unmined_at_height` the tip at which the node last reported it as not mined. Checks enforce `block IS NULL OR mined_height = block`, `min_observed_height <= mined_height` and that `confirmed_unmined_at_height` is set only while unmined. `raw` holds the full transaction once fetched. | [`src/wallet/db.rs` § `TABLE_TRANSACTIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L414) |
| `sent_notes` | One row per output the wallet sent, unique on (`transaction_id`, `output_pool`, `output_index`): outputs of transactions it created, and outputs recovered by outgoing decryption. `to_account_id` is set when the recipient is an account of the wallet, including change to the sending account, and becomes `NULL` if that account is deleted. | [`src/wallet/db.rs` § `TABLE_SENT_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1043) |

### Group 3: received shielded notes

![Entity-relationship diagram of the received-note and note-spend tables of the Sapling, Orchard and Ironwood pools, each linked to transactions, accounts and addresses.](../diagrams/a7-er-shielded-notes.svg)

*Figure A7-3. Group 3 tables. The right-hand `transactions` entity is the same
table as the left-hand one, drawn twice to show the spending transaction.
Omits `diversifier`, `rcm`, `memo` and the Orchard note fields.*

Each pool has a `{pool}_received_notes` table and a
`{pool}_received_note_spends` table
([`src/wallet/db.rs` § `TABLE_SAPLING_RECEIVED_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L464),
[§ `TABLE_ORCHARD_RECEIVED_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L557),
[§ `TABLE_IRONWOOD_RECEIVED_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L633)).
A received-note row is unique on (`transaction_id`, `output_index`) for
Sapling or (`transaction_id`, `action_index`) for Orchard and Ironwood, and
on its [nullifier](../glossary.md#nullifier) `nf` once known. The columns that
the query side reads are:

| Column | Meaning |
|---|---|
| `value`, `is_change` | Note value in [zatoshis](../glossary.md#zatoshi); whether the note is [change](../glossary.md#change-output). |
| `commitment_tree_position` | The [note position](../glossary.md#note-position), needed for a [witness](../glossary.md#witness). |
| `recipient_key_scope` | Scope of the key that decrypted the note; nullable in the schema. An output found only by outgoing decryption produces no received-note row, only a `sent_notes` row ([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_shielded_outputs`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1482)). |
| `lock_expiry_height`, `lock_owner` | Output lock; see [Output locks](#output-locks). |
| `witness_settled_height` | Height through which every block after the note's block has been scanned; set by `mark_stabilized_notes` and cleared by `truncate_to_height` when above the truncation height. |

A spends row records that a transaction spends a note, unique on
(note, transaction), because several unmined transactions may spend the same
note. Whether a note counts as spent is decided at query time: a note is
spent when a spends row links it to a transaction that is mined or not yet
expired at the [target height](../glossary.md#target-height)
([`src/wallet/common.rs` § `spent_notes_clause`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L184),
[§ `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)).

### Group 4: transparent outputs and spend tracking

![Entity-relationship diagram of the six transparent tables and their links to transactions, accounts, addresses and tx_locator_map.](../diagrams/a7-er-transparent.svg)

*Figure A7-4. Group 4 tables. Omits `script`, `value_zat` and other
non-key columns, and the check constraints on post-quantum coins.*

| Table | Purpose and key relations | Source |
|---|---|---|
| `transparent_received_outputs` | One row per transparent output received by an address of the wallet, kept after the output is spent (spends are recorded in the next table), unique on (`transaction_id`, `output_index`); `address_id` is mandatory. `max_observed_unspent_height` is the highest height at which the output was observed unspent. `coin_kind` is 0 for a legacy and 1 for a post-quantum coin. | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_RECEIVED_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L920) |
| `transparent_received_output_spends` | Output-to-spending-transaction pairs, as for shielded notes. | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_RECEIVED_OUTPUT_SPENDS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L968) |
| `transparent_spend_map` | [Outpoints](../glossary.md#outpoint) spent by a wallet transaction, recorded even when the spent output is not yet known. | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_SPEND_MAP`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1001) |
| `transparent_spend_search_queue` | Received outputs whose spend must be searched for, for example the transparent half of a [TEX address](../glossary.md#tex-address) payment found during recovery. | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_SPEND_SEARCH_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1104) |
| `transparent_spend_locator_map` | Outpoints spent in scanned blocks by transactions the wallet does not store, unique on the previous outpoint (`prevout_txid`, `prevout_output_index`); the spending transaction is identified by an indexed foreign key to its `tx_locator_map` locator, which several inputs can share. Deleted with `tx_locator_map` and pruned below the [fully scanned height](../glossary.md#fully-scanned-height). | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_SPEND_LOCATOR_MAP`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1419) |
| `transparent_tx_address_observations` | For each wallet-involved transaction, each input (`involvement` 1) or output (0) that names a [transparent address](../glossary.md#transparent-address), including addresses the wallet does not yet control, so that a later import or gap-limit advance can match earlier activity. Compact block scanning supplies output rows only; full transaction data supplies both. `WITHOUT ROWID`. | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_TX_ADDRESS_OBSERVATIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1471) |

### Group 5: note commitment trees

![Entity-relationship diagram of the five Sapling tree tables; only tree checkpoints and their removed marks are linked.](../diagrams/a7-er-trees.svg)

*Figure A7-5. The five tree tables of one pool, shown with the `sapling`
prefix. The `orchard` and `ironwood` prefixes have the same tables and the same
single foreign key.*

Each shielded pool stores its [note commitment tree](../glossary.md#note-commitment-tree)
as a `shardtree::ShardTree` split into [shards](../glossary.md#shard) of height
16 (`SAPLING_SHARD_HEIGHT`, `ORCHARD_SHARD_HEIGHT`, `IRONWOOD_SHARD_HEIGHT`)
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `SAPLING_SHARD_HEIGHT`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L189);
[`src/wallet/db.rs` § `TABLE_SAPLING_TREE_SHARDS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1128)).
[Commitment tree storage](#commitment-tree-storage) describes how the tables
are written.

| Table (per prefix) | Content |
|---|---|
| `{pool}_tree_shards` | One row per shard: `shard_index`, the height at which the shard's subtree is complete (`subtree_end_height`), its root, the serialized shard and a nullable `contains_marked` column that the shard writers do not maintain. |
| `{pool}_tree_cap` | The part of the tree above the shards, stored with `cap_id` = 0 when present; no row means an empty cap ([`src/wallet/commitment_tree.rs` § `get_cap`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L627)). |
| `{pool}_tree_checkpoints` | One row per [tree checkpoint](../glossary.md#tree-checkpoint): the [block height](../glossary.md#block-height) and the tree position at the end of that block, `NULL` for an empty tree. |
| `{pool}_tree_checkpoint_marks_removed` | Positions whose witness mark was removed at a checkpoint, kept so that a rollback can restore them. |
| `{pool}_tree_retained_checkpoints` | Checkpoints kept durably on the anchor grid, exempt from pruning. |

### Group 6: scan queue, locators and request queue

![Entity-relationship diagram of scan_queue, tx_locator_map, nullifier_map and tx_retrieval_queue; nullifier_map references tx_locator_map and tx_retrieval_queue optionally references transactions.](../diagrams/a7-er-scanning.svg)

*Figure A7-6. Group 6 tables. `scan_queue` has no foreign key: it covers block
heights logically, not by reference to `blocks`.*

| Table | Purpose and key relations | Source |
|---|---|---|
| `scan_queue` | Half-open block ranges [`block_range_start`, `block_range_end`) with a priority; see [Scan queue](#scan-queue). | [`src/wallet/db.rs` § `TABLE_SCAN_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1341) |
| `tx_locator_map` | (`block_height`, `tx_index`) to `txid` for scanned blocks. It has no foreign key to `blocks`, so that the nullifier map can be loaded apart from scanning. | [`src/wallet/db.rs` § `TABLE_TX_LOCATOR_MAP`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1361) |
| `nullifier_map` | Nullifiers seen in blocks scanned out of order, unique per (`spend_pool`, `nf`), so that a note discovered later can be marked spent. Cascades from `tx_locator_map`. | [`src/wallet/db.rs` § `TABLE_NULLIFIER_MAP`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1384) |
| `tx_retrieval_queue` | Pending [transaction data requests](../glossary.md#transaction-data-request), unique per (`txid`, `query_type`). The code maps `query_type` 0 to a status request and 1 to an enhancement request ([`src/wallet.rs` § `code`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5912)); the comment on the table constant states the reverse. | [`src/wallet/db.rs` § `TABLE_TX_RETRIEVAL_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1083) |

### Group 7: Orchard-to-Ironwood migration

![Entity-relationship diagram of the eight orchard_ironwood_migration tables: a migration per account owns crossing values, preparation inputs and outputs, direct funding and transactions; each transaction owns dependencies and spend nullifiers.](../diagrams/a7-er-pool-migration.svg)

*Figure A7-7. Group 7 tables. Omits the fee, change and unsatisfiability
columns.*

These tables hold the state of the [Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration)
engine of [ZIP 318](https://zips.z.cash/zip-0318) (Draft). A partial unique
index allows at most one migration per account whose `status` is not
`complete`, `failed`, `superseded` or `cancelled`. A migration transaction has
`pczt` `NULL` exactly while its `state` is `planned`
([`src/wallet/db.rs` § `TABLE_ORCHARD_IRONWOOD_MIGRATIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L730),
[§ `TABLE_ORCHARD_IRONWOOD_MIGRATION_TRANSACTIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L815),
[§ `INDEX_ORCHARD_IRONWOOD_MIGRATIONS_ACCOUNT`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L879)).
Zallet calls no pool-migration API at this baseline; `truncate_to_height`
nevertheless rewinds these tables.

### Views

The schema defines 17 views. Upstream documents `v_transactions` and
`v_tx_outputs` as part of its public API; Zallet's own SQL names only those
two. Other views are read indirectly through upstream functions, for example
`v_received_output_spends` by the transparent balance query
([`src/wallet.rs` § `v_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L14)).

| View | Content | Named directly in Zallet SQL |
|---|---|---|
| `v_transactions` | One row per (account, transaction): `account_balance_delta`, `fee_paid` (repeated on the row of every participating account, so it is counted once when aggregating across accounts), note counts, `block_time`, `expired_unmined`, `is_shielding`, `pool_crossing_value`, `trust_status` and others. `expired_unmined` is `mined_height IS NULL AND expiry_height BETWEEN 1 AND MAX(blocks.height)`. | yes |
| `v_tx_outputs` | Received and sent outputs of a transaction, grouped per (transaction, pool, output index); a sent row's `to_address` takes precedence. | yes |
| `v_received_outputs`, `v_received_output_spends` | All received outputs and their spends across the four pools. | no |
| `v_migration_transactions`, `v_transactions_with_pending_migrations` | Scheduled migration transactions, alone and merged with `v_transactions`. | no |
| `v_{sapling,orchard,ironwood}_shard_scan_ranges`, `_shard_unscanned_ranges`, `_shards_scan_state` | Scan state per shard, used by spendability and progress. | no |
| `v_address_uses`, `v_address_first_use` | Address use across the received-output tables. | no |

Source: [`src/wallet/db.rs` § `VIEW_TRANSACTIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1690),
[§ `VIEW_TX_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1935).

## The query side

### Heights the wallet derives

| Height | Definition | Source |
|---|---|---|
| [Chain tip](../glossary.md#chain-tip) | `MAX(scan_queue.block_range_end) − 1`. It comes from the scan queue, so it can be above the highest `blocks` row. | [`src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712) |
| [Wallet birthday](../glossary.md#wallet-birthday) | `MIN(accounts.birthday_height)`. | [`src/wallet.rs` § `wallet_birthday`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3588) |
| [Fully scanned height](../glossary.md#fully-scanned-height) | End − 1 of the first `Scanned` range ordered by start, if that range starts at or below the birthday; otherwise none. | [`src/wallet.rs` § `fully_scanned_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3891) |
| Maximum scanned height | `MAX(blocks.height)`. | [`src/wallet.rs` § `block_max_scanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3951) |
| [Target height](../glossary.md#target-height) | Chain tip + 1. | [`src/wallet.rs` § `get_wallet_snapshot`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3016) |
| Anchor height | See below. | [`src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740) |

### Spendability

A received shielded note is spendable at a target height when all of the
following hold:

1. **Common anchor.** `get_anchor_height(target, trusted)` sets the policy
   depth to `target − trusted`, takes each pool tree's highest checkpoint at or
   below it, ignores pools that have none, requires the values that are present
   to be equal, and requires the range from that checkpoint + 1 to the policy
   depth to be fully scanned. The result is the anchor height; if the present
   values disagree there is no anchor and no note is spendable
   ([`src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740),
   [`src/wallet/commitment_tree.rs` § `max_checkpoint_at_or_below`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L950)).
2. **[Pruning window](../glossary.md#pruning-depth) scanned.** No range with priority above `Scanned` overlaps
   (tip − `PRUNING_DEPTH`, min(target − trusted, tip)], with
   `PRUNING_DEPTH` = 100
   ([`src/wallet/common.rs` § `AnchorConditions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L426);
   [`src/lib.rs` § `PRUNING_DEPTH`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L216)).
3. **Anchor in the note's pool and witness settled.** The note's own pool
   tree has a checkpoint at the anchor height
   ([`src/wallet/common.rs` § `anchor_frontier_available`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L400)).
   `witness_settled_height` is set, the note's transaction is linked to a
   scanned block at or below the anchor (`t.block <= anchor`), and the rest of
   the note's witness region, up to the anchor or the shard end, is either
   settled or scanned
   ([`src/wallet/common.rs` § `note_spendable_at_anchor_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L494)).
4. **[Confirmations](../glossary.md#confirmation).** `ConfirmationsPolicy::confirmations_until_spendable`
   returns 0. A note from a transaction marked trusted needs the trusted
   count. A note received with the internal scope needs the trusted count, except
   when it is the output of a [shielding transaction](../glossary.md#shielding) whose transparent input heights
   are known: its confirmations are then counted from the highest mined height
   of those inputs, with the trusted or untrusted count according to their
   aggregate trust. Any other note needs the untrusted count. The
   default policy is 3 trusted, 10 untrusted
   ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769),
   [§ `ConfirmationsPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L516)).
5. **Unspent.** The note is in no spends row of a mined or unexpired
   transaction.

[Notes and trees](../protocol/notes-and-trees.md) explains anchors and
witnesses; [Fees and policy](../protocol/fees-and-policy.md) explains the
[confirmation](../glossary.md#confirmation) rules of
[ZIP 315](https://zips.z.cash/zip-0315) (Draft).

### `get_wallet_summary` and the balance buckets

`WalletRead::get_wallet_summary(policy)` opens an unchecked read transaction,
so the whole summary is one snapshot
([`src/lib.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1547)). It returns
`None` when the scan queue is empty, when no account exists, or when neither
the Sapling nor the Orchard progress estimator yields a value; otherwise it
computes scan progress from Sapling and Orchard only (Ironwood outputs are not
counted) and attaches the balance snapshot
([`src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349)).

The snapshot gives every account an `AccountBalance` of six `Balance` values:
`sapling`, `orchard`, `ironwood`, `unshielded_regular`, `unshielded_coinbase`
and `pq`. Each `Balance` has five buckets, and `Balance::total()` is the sum of
all but the uneconomic one
([`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L245),
[§ `AccountBalance`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L379)).
Each unspent, unexpired note is placed in the first bucket whose condition it
meets
([`src/wallet.rs` § `with_pool_balances`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3048)):

| Order | Shielded note: condition | Bucket |
|---|---|---|
| 1 | `value <= zip317::marginal_fee(target)` | uneconomic ([uneconomic value](../glossary.md#uneconomic-value)) |
| 2 | spendable and locked (`lock_expiry_height >= target`) | locked |
| 3 | spendable (conditions 1 to 5 above) | spendable |
| 4 | `is_change` and (unmined or mined above `target − trusted`) | change pending confirmation |
| 5 | otherwise | value pending spendability |

Transparent outputs use a different order: uneconomic, then locked (before any
confirmation check), then outputs that wait on another condition (immature
[coinbase](../glossary.md#coinbase-transaction) under
[coinbase maturity](../glossary.md#coinbase-maturity), or a post-quantum coin
without a public key), then pending, then spendable
([`src/wallet/transparent.rs` § `add_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3106)).
An unconfirmed locked transparent output that is otherwise included and
economic is therefore `locked`, while an unconfirmed locked note is pending;
the comment beside the shielded code says that the two computations mirror
each other. For legacy transparent outputs the uneconomic test applies to the
sum of a group of outputs that share account, lock, coinbase, maturity,
confirmation and change attributes; for post-quantum coins it applies per
output. Likely-spent wallet-internal ephemeral outputs are excluded before
bucketing, and an unmined output counts only if its transaction is unexpired at
the target height with a known expiry
([`src/wallet/transparent.rs` § `get_transparent_balances`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3136)). Balance computation always passes
`SpendPurpose::Payment`, so `allow_zero_conf_shielding` never changes a
balance.

Four Zallet methods call `get_wallet_summary`. Their mapping of buckets to
response fields is:

| Bucket | `z_getbalances` | `z_getbalanceforaccount` | `z_gettotalbalance` |
|---|---|---|---|
| no summary (`None`) | error `InWarmup` "Wallet sync required" | error `InWarmup` | zero totals |
| shielded spendable | `{pool}.spendable`; `total.spendable` | `pools.{pool}.valueZat` | in `private` |
| shielded change pending + value pending | `{pool}.pending`; `total.pending` | none | in `private` |
| shielded locked | none (`locked` is always omitted) | none | in `private` |
| shielded uneconomic | `{pool}.dust`; `total.dust` | none | excluded |
| transparent regular and coinbase | `transparent.regular`, `transparent.coinbase`, and the totals | `pools.transparent.valueZat` (spendable only) | in `transparent` |
| `pq` | only its uneconomic part, in `total.dust` | none | excluded |

Sources:
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156),
[`z_get_balance_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs#L76),
[`z_get_total_balance.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L37).
`getwalletstatus` calls it with `ConfirmationsPolicy::MIN` and reads only the
progress
([`get_wallet_status.rs` § `get_wallet_summary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L144)).
The first three methods pass the [sync gate](../glossary.md#sync-gate)
`ensure_synced` first. They do not use the library's default policy of 3
trusted and 10 untrusted confirmations: an omitted `minconf` maps to a
symmetric policy of 1, and a `minconf` of 0 maps to a symmetric policy of 1
with zero-confirmation [shielding](../glossary.md#shielding) allowed, which by the rule above gives the same
balances as `minconf` 1 (`z_getbalanceforaccount` uses the latter for an
omitted `minconf` as well). `z_gettotalbalance` refuses unless
`include_watchonly` is `true`. `z_getbalances` omits a pool whose `spendable`,
`pending` and `dust` values are all zero, and omits a zero `pending` or `dust`
field; `z_getbalanceforaccount` omits a pool with zero spendable value.
[JSON-RPC](json-rpc.md) describes the methods.

### Note selection

`select_spendable_notes` returns nothing when there is no anchor height, and
otherwise branches on the target value
([`src/wallet/common.rs` § `select_spendable_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L523)):

- `TargetValue::AtLeast(v)`: the SQL filters on value above the
  [marginal fee](../glossary.md#marginal-fee), a known viewing key, a known
  scope and nullifier, unspent, not excluded, the anchor condition and the lock
  filter; orders candidates by tree position, with an optional lock tier first;
  and keeps those up to the first whose cumulative sum crosses `v`. The Rust
  side then drops notes whose confirmations are not met, so the returned notes
  can sum to less than `v`, and their order is not guaranteed to be the
  cumulative order
  ([§ `select_spendable_notes_matching_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L816)).
- `TargetValue::AllFunds(mode)`: delegates to `select_unspent_notes` with a
  request derived from the mode; according to that request an ineligible note
  is skipped, returned, or causes an error
  ([§ `select_unspent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L638)).
[Transaction construction](transaction-construction.md) describes
[input selection](../glossary.md#input-selection) as a whole.

### Output locks

Each received-output table carries `lock_expiry_height` and `lock_owner`. A
row is locked at a target height when `lock_expiry_height >= target`. The
default `LockedInputPolicy::Exclude` admits no locked row, including rows
locked by the caller; the `PreferUnlocked` and `PreferLocked` policies admit
rows locked by the owners they name. A query with `LockFilter::Unfiltered`
ignores locks
([`zcash_client_backend 0.26.0` `src/data_api/locking.rs` § `LockedInputPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/locking.rs#L442),
[`src/wallet/locking.rs` § `is_locked_at`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L242),
[§ `output_eligible_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L275)).
`lock_outputs` writes the two columns. `unlock_spent_notes` clears them when a
locally created spending transaction is stored through
`store_transactions_to_be_sent`; a spend observed by scanning leaves the lock
columns as they are, and the spends row it writes excludes the output
([`src/wallet/locking.rs` § `lock_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L75),
[§ `unlock_spent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L192)).

Upstream takes locks only when a propose function receives a lock request.
Zallet's two propose calls pass none: the comment gives as reason that Zallet
has no RPC to release a lock left by a failed operation
([`zallet-core/src/components/json_rpc/payments.rs` § `propose_transfer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L406)).
`DbConnection` forwards `OutputLockStore`, but no Zallet code calls
`lock_outputs`. Derived from source: the locked bucket is zero unless another
client wrote locks into the database. The inputs of a stored, unmined
transaction are excluded from selection by its spends rows while it is
unexpired at the target height, where an `expiry_height` of 0 never expires
and an unknown expiry is estimated from `min_observed_height` plus the default
[expiry delta](../glossary.md#expiry-height)
([`src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)).
After that transaction expires, another spends row, a lock or the ordinary
spendability conditions can still exclude the input.

## Transaction lifecycle in the database

### Receive path

The sync engine writes scanned blocks through `put_blocks`, one transaction
per batch ([`src/lib.rs` § `put_blocks`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2290)). For each
block, `put_blocks_rows` upserts the `blocks` row (and sets `block` on
transactions already mined at that height), upserts each relevant
`transactions` row with `mined_height` and `tx_index`, queues an enhancement
request, records [transparent address](../glossary.md#transparent-address) observations, marks spent notes, inserts
received notes and transparent outputs, and records the spends observed in
each block at or above the spend-tracking floor. A batch that does not extend
the contiguous fully scanned range, or is too short, derives no floor and
records the spends of every block; pruning of these records is a separate
operation
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `spend_tracking_floor`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1993)). It then updates each pool tree, writes checkpoints,
and calls `scan_complete`
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359),
[§ `put_blocks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L729)).
A batch whose block heights are not consecutive fails with
`NonSequentialBlocks`, and a block whose stored hash differs at the same height
fails, so replaying a range on a different chain requires a rewind first. On
the same chain, a received note is upserted: on conflict the nullifier,
[memo](../glossary.md#memo) and position keep any known value and `is_change`
takes the maximum
([`src/wallet/sapling.rs` § `put_received_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/sapling.rs#L377)).
[Sync engine](sync-engine.md) describes when these calls happen.

### Status and enhancement requests


The `transactions` row of a transaction moves through these database states.
`Expired` is derived by the `v_transactions` view, not stored.

| From | Event | To | Source |
|---|---|---|---|
| none | `store_transactions_to_be_sent`, or `store_decrypted_tx` without a height | unmined (`mined_height` `NULL`) | [`src/lib.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2315) |
| none | `store_decrypted_tx` with a height, or a block containing it scanned | mined at h | [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L988) |
| none | `store_decrypted_tx` of a transaction with no wallet involvement | no row; its retrieval requests deleted | same |
| unmined | block containing it scanned (`put_tx_meta`) | mined at h | [`src/wallet.rs` § `put_tx_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5746) |
| unmined | `set_transaction_status(Mined(h))`; the scan-queue tip is first extended to h, so the known tip can pass blocks not yet scanned ([`src/lib.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3136)) | mined at h | [`src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395) |
| unmined | `set_transaction_status(TxidNotRecognized` or `NotInMainChain)` | `confirmed_unmined_at_height` = tip | same |
| confirmed unmined | `put_tx_meta` | mined at h; `confirmed_unmined_at_height` cleared | [`src/wallet.rs` § `put_tx_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5746) |
| mined at h | `truncate_to_height(t)`, h > t | unmined; `block`, `mined_height`, `tx_index` and `confirmed_unmined_at_height` cleared; no request queued | [`src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804) |
| confirmed unmined above t | `truncate_to_height(t)` | status request restored; `confirmed_unmined_at_height` lowered to t | same |
| unmined | `MAX(blocks.height)` reaches a positive `expiry_height` | `expired_unmined` in `v_transactions` (derived) | [`src/wallet/db.rs` § `VIEW_TRANSACTIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1690) |

Three expiry tests coexist and can disagree. The history view's
`expired_unmined` compares a positive [expiry height](../glossary.md#expiry-height) with the highest scanned block.
The spend exclusion of [Output locks](#output-locks) compares it with the
target height, treats expiry 0 as never expiring, and estimates an unknown
expiry. Status polling, below, stops once the last confirmed absence reaches
the expiry, with its own cutoff for an unknown expiry.

`tx_retrieval_queue` drives the [transaction data requests](sync-engine.md)
that the sync engine services:

- `queue_tx_retrieval` inserts an enhancement request when no `transactions`
  row with `raw` exists; `queue_tx_status` inserts a status request, which
  survives changes of mined state
  ([`src/wallet.rs` § `queue_tx_retrieval`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5949),
  [§ `queue_tx_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5985)).
- `transaction_data_requests` returns every enhancement request and the status
  requests of transactions that are unmined and still possibly minable
  ([`src/wallet.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L6004)).
  The `WalletRead` method appends requests synthesized from the transparent
  tables and from post-quantum receiver state, which are not stored in the
  queue, and returns nothing while the chain tip is unknown
  ([`src/lib.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1859)).
- Storing the full transaction deletes its enhancement request
  ([`src/wallet.rs` § `delete_retrieval_queue_entries`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L6059)).
  `set_transaction_status` deletes the enhancement request in every case and
  the status request once the transaction can no longer be mined.

The sync engine's data-request task calls `set_transaction_status` with the
status reported by the [chain view](../glossary.md#chain-view) and `decrypt_and_store_transaction` for an
enhancement. A chain error of kind `InvalidData` ends the task; any other
chain error is logged and the request is retried on a later pass
([`zallet-core/src/components/sync.rs` § `transaction_data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1357)).
A stored transaction that is never mined keeps its inputs spent only while it
is unexpired at the target height (see [Output locks](#output-locks)); no row
is deleted. [Transaction construction](transaction-construction.md)
describes the send side.

### `truncate_to_height`

`WalletWrite::truncate_to_height(h)` runs in one transaction
([`src/lib.rs` § `truncate_to_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2337)). It is the
[wallet rewind](../glossary.md#wallet-rewind) used by the sync engine after a
[reorganization](../glossary.md#reorganization) and by
`zallet repair truncate-wallet`.

1. `select_truncation_height` picks the highest `blocks.height ≤ h` that every
   pool tree tolerates: the pool has a checkpoint there, retains no checkpoint
   above it (an empty or lagging tree), or retains checkpoints only above it
   and has no note witness at or below it that a reset would destroy. If there
   is none it fails with `RequestedRewindInvalid { safe_rewind_height }`, where
   `safe_rewind_height` is optional and, when present, is the lowest checkpoint
   height shared by the trees, which can lie above `h`
   ([`src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574)).
2. `truncate_to_height_internal`, at the chosen height t
   ([`src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804)):
   1. `trim_scan_queue_to(t)` deletes ranges starting above t and clamps the
      others to end at t + 1, which lowers the chain tip to t.
   2. For each `transparent_received_outputs` row whose
      `max_observed_unspent_height` is above t: sets it to t if the funding
      transaction is mined at or below t, otherwise to `NULL`.
   3. For transactions already unmined whose `confirmed_unmined_at_height` is
      above t: restores their status request (a no-op if one exists) and lowers
      `confirmed_unmined_at_height` to t.
   4. Sets `block`, `mined_height`, `tx_index` and
      `confirmed_unmined_at_height` to `NULL` for transactions mined above t.
      No status request is queued for them.
   5. If t is below the last scanned block: for each pool tree, according to
      its checkpoints, truncates it to its checkpoint at t, leaves it unchanged,
      or resets it to its [subtree roots](../glossary.md#subtree-root), and
      fails if the reset would destroy a witness or the checkpoints have
      diverged; deletes `blocks` above t; deletes `tx_locator_map` rows above
      t, which cascades to `nullifier_map` and `transparent_spend_locator_map`.
   6. Rewinds the pool-migration tables: every migration whose status is
      pending or `complete` is rolled back to t, so mined transfers above t
      revert to broadcast, chain-derived marks are cleared, and a `complete`
      migration whose transfers are unmined reopens. Migrations that are
      `failed`, `superseded` or `cancelled` keep their status. If a reopened
      migration's account already has another pending migration, the
      one-pending-per-account index fails and the whole rewind rolls back
      ([`src/pool_migration/store.rs` § `truncate_to_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/pool_migration/store.rs#L828)).
   7. Clears `witness_settled_height` above t in the three note tables.
   8. Re-runs `mark_anchor_priority_window`.
3. `truncate_pq_history_to(t)` lowers `addresses.pq_history_end`
   ([`src/lib.rs` § `truncate_pq_history_to`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2996)).

Received notes, sent notes, transparent outputs, `transparent_spend_map` and
`transparent_tx_address_observations` are not deleted; their transactions
become unmined, and are mined again only if the replacement chain includes
them when the blocks are scanned again. The two callers differ when step 1
fails: the sync engine retries once at `safe_rewind_height` when it is present
and otherwise returns the error
([`sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702)),
while `repair truncate-wallet` reports the error
([`zallet-core/src/commands/repair/truncate_wallet.rs` § `truncate_to_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/truncate_wallet.rs#L21)).
Both print or resume from the height actually reached, which can be below
the request or, after the sync engine's retry, above it; [repair truncate-wallet](../../cli/repair/truncate-wallet.md)
documents the command.

## Scan queue

`scan_queue` holds non-overlapping [scan ranges](../glossary.md#scan-range).
Every write keeps two invariants for the blocks from the wallet birthday to
the chain tip: exactly one range covers each block, and no such range is
`Ignored`. Below the birthday ranges can be `Ignored` or absent
([`src/wallet/db.rs` § `TABLE_SCAN_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1341)).
Priorities and their stored codes
([`src/wallet/scanning.rs` § `priority_code`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L38)):

| Priority | Code | Meaning |
|---|---|---|
| `Ignored` | 0 | Never scanned (below every birthday). |
| `Scanned` | 10 | Done. |
| `Historic` | 20 | Below the tip, no special urgency. |
| `OpenAdjacent` | 30 | Adjacent to a scanned range. |
| `FoundNote` | 40 | In a shard where a note was found. |
| `ChainTip` | 50 | Near the chain tip. |
| `Anchor` | 55 | Inside the window that anchors for spending depend on. |
| `Verify` | 60 | Re-scan above the last scanned block to verify continuity. |

| Writer | Effect | Source |
|---|---|---|
| `update_chain_tip(tip)` | Adds a `ChainTip` range from the last complete shard to tip + 1, and a range above the last scanned block: `Historic` from the birthday when nothing is scanned or no shard data exists, `ChainTip` to the tip when the last scanned block is above the stable height, otherwise a `Verify` range of at most `VERIFY_LOOKAHEAD` = 10 blocks, capped at the stable height. Then marks the anchor window. Does nothing below Sapling activation or below the maximum scanned height. | [`src/wallet/scanning.rs` § `update_chain_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L1009) |
| `mark_anchor_priority_window` | Raises ranges between `Scanned` and `Anchor` inside [max(floor + 1, birthday), tip] to `Anchor`. | [`src/wallet/scanning.rs` § `mark_anchor_priority_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L185) |
| `scan_complete` | Marks a scanned range `Scanned`, extends `FoundNote` to the shards containing found notes, and runs `mark_stabilized_notes`, which sets `witness_settled_height`. | [`src/wallet/scanning.rs` § `scan_complete`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L606) |
| `WalletDb::queue_rescans(ranges, priority)` | Replaces the queue entries over the given ranges with the given priority, in one transaction. `repair check-witnesses --queue-rescan` uses it with `Verify` for the ranges whose witnesses it cannot build; without the flag the command only prints them. | [`src/lib.rs` § `queue_rescans`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L872); [`zallet-core/src/commands/repair/check_witnesses.rs` § `queue_rescans`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L36) |
| `trim_scan_queue_to` | Deletes and clamps ranges above a truncation height. | [`src/wallet.rs` § `trim_scan_queue_to`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5514) |

`suggest_scan_ranges` returns ranges with priority at least `Historic`, highest
priority first
([`src/wallet/scanning.rs` § `suggest_scan_ranges`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L253)).
The sync engine calls `update_chain_tip` and then `suggest_scan_ranges` at
start-up
([`sync.rs` § `update_chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L355)).
In steady state it scans each streamed block and then calls
`update_chain_tip` with that block's height
([§ `update_chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1045)).
[History recovery](../glossary.md#history-recovery) asks `suggest_scan_ranges` for its next ranges independently
([§ `suggest_scan_ranges`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1150)).

## Commitment tree storage

`WalletDb` builds each pool tree as `ShardTree::new(SqliteShardStore, PRUNING_DEPTH)`,
so automatic pruning works to a budget of 100 ordinary checkpoints per tree;
checkpoints in the retention set are exempt from that budget and are never
pruned automatically
([`src/lib.rs` § `PRUNING_DEPTH`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3836);
[`shardtree 0.8.2` `src/lib.rs` § `prune_excess_checkpoints`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L934)). The shard store maps
tree operations to the group 5 tables
([`src/wallet/commitment_tree.rs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L545)):

| Operation | Rows |
|---|---|
| `put_shard` | Upsert (`shard_index`, `root_hash`, `shard_data`) after a continuity check. |
| `put_cap` | Upsert the `cap_id` = 0 row. |
| `truncate_shards(n)` | Delete shards with index ≥ n. |
| `add_checkpoint` | Insert (`checkpoint_id`, `position`) and one `marks_removed` row per removed mark. Replaying an identical checkpoint succeeds; a checkpoint at an existing height with a different position or different removed marks fails with `CheckpointConflict`, which signals an unhandled reorganization. |
| `put_shard_roots` | Upsert downloaded [subtree roots](../glossary.md#subtree-root) as shard rows and cap leaves. Zallet writes them at start-up from the chain view. |

Sources: [§ `put_shard`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L545),
[§ `put_cap`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L645),
[§ `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796),
[§ `put_shard_roots`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1204),
[`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30).

From [NU6.3](../glossary.md#network-upgrade) activation, `put_blocks` also
keeps checkpoints on anchor grids in `{pool}_tree_retained_checkpoints`: the
configured grid together with the grid of every in-flight pool migration
([`src/lib.rs` § `anchor_retention`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L722)).
The default interval is `AnchorBucketInterval::ZIP_318`, 144 reference blocks:
144 blocks before NU7 activation and 432 blocks from it
([`zcash_protocol 0.12.1` `src/zip318.rs` § `ZIP_318`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L641)).
Zallet never calls `with_anchor_retention_interval`, so
`WalletDb::from_connection` uses that default
([`src/lib.rs` § `from_connection`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L691)).
[Notes and trees](../protocol/notes-and-trees.md) explains shards, checkpoints
and rewinds.

## Zallet extension tables

![Entity-relationship diagram of the seven ext_zallet tables in two groups, those present in every build and the keystore tables created by wallet-build migrations; no table references another.](../diagrams/a7-er-zallet.svg)

*Figure A7-8. Zallet's extension tables. They have no foreign keys, no indexes
beyond their `UNIQUE` constraints and no views; the test `verify_schema` pins
their exact DDL. Shows all seven tables and their named columns; omits SQL
types and defaults, which the migration DDL gives.*

The names are reserved by the upstream contract: `zcash_client_sqlite` never
uses the `ext_` prefix, and an extension handle may write only to tables with
that prefix ([`src/lib.rs` § `ExtensionTransaction`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509)).
No column references a block height, so no extension row is touched by a
rewind. [Keystore](keystore.md) describes the use of the keystore tables.

| Table | Columns | Writers | Readers | Build |
|---|---|---|---|---|
| `ext_zallet_db_wallet_metadata` | `network_type` (one row) | ext `initial_setup` migration | `verify_wallet_network_type` | every |
| `ext_zallet_db_version_metadata` | `version`, `git_revision`, `clean`, `migrated` (append-only, ordered by `rowid`) | `Database::open` | `Database::open`; `latest_recorded_zallet_version` | every |
| `ext_zallet_keystore_age_recipients` | `recipient`, `added` | `initialize_recipients` | `initialize_recipients`; `maybe_encryptor` | wallet |
| `ext_zallet_keystore_mnemonics` | `hd_seed_fingerprint` (unique), `encrypted_mnemonic`, `backup_confirmed` | `encrypt_and_store_mnemonic`; `confirm_backup`; `delete_mnemonic` [`zcashd-import`] | `list_seed_fingerprints`; `select_seed`; `backup_confirmed`; `decrypt_mnemonic` | wallet |
| `ext_zallet_keystore_legacy_seeds` | `hd_seed_fingerprint` (unique), `encrypted_legacy_seed` | `encrypt_and_store_legacy_seed` [`zcashd-import`] | `list_legacy_seed_fingerprints`; `decrypt_legacy_seed` | wallet |
| `ext_zallet_keystore_standalone_sapling_keys` | `dfvk` (unique), `encrypted_sapling_extsk` | `EncryptedStandaloneSaplingKey::insert` (`z_importkey`); `store_standalone_sapling_key` [`zcashd-import`] | `decrypt_standalone_sapling_key` (`z_exportkey`) | wallet |
| `ext_zallet_keystore_standalone_transparent_keys` | `pubkey` (unique), `encrypted_transparent_privkey` | `store_encrypted_standalone_transparent_keys` [`zcashd-import`] | `decrypt_standalone_transparent_keys` [`transparent-key-import`] | wallet |

Sources:
[`zallet-core/src/components/database/ext.rs` § `TABLE_WALLET_METADATA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext.rs#L25),
[`zallet-core/src/components/keystore/db.rs` § `TABLE_AGE_RECIPIENTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L25),
[`keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482),
[§ `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638),
[§ `confirm_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L755),
[§ `encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L783),
[§ `store_encrypted_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L883),
[§ `decrypt_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L921),
[§ `decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047),
[§ `EncryptedStandaloneSaplingKey`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1306),
[`zallet-core/src/components/database/tests.rs` § `verify_schema`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/tests.rs#L18).

Key material in these tables is ciphertext encrypted with
[age](../glossary.md#age-encryption) to every stored
[age recipient](../glossary.md#age-recipient). [Seed fingerprints](../glossary.md#seed-fingerprint), Sapling
diversifiable [full viewing keys](../glossary.md#full-viewing-key), transparent public keys, recipients and the
[backup confirmation](../glossary.md#backup-confirmation) flags are plaintext.

## Schema migrations

Upstream and Zallet migrations form one graph that `schemerz` applies in
dependency order; each migration runs in its own transaction and is recorded
by identifier in `schemer_migrations`. An external migration that reads or
extends upstream schema must declare a dependency that orders it after the
migration that creates that schema; the dependency is a lower bound only, and
later upstream migrations can run before the external one
([`zcash_client_sqlite 0.24.0` `src/wallet/init/migrations.rs` § `ids`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L108)).

**Upstream.** `zcash_client_sqlite` 0.24.0 registers 88 migrations, identified
by UUID, with two current leaves, `v_transactions_pq` and `pq_spending_keys`
([`src/wallet/init/migrations.rs` § `all_migrations`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L223),
[§ `CURRENT_LEAF_MIGRATIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L82)). It names
32 release states, `V_0_4_0` to `V_0_22_0_RC6`, each the set of leaf
migrations of a published release; no state names 0.23 or 0.24, so the current
leaves belong to no named state
([§ `PUBLIC_MIGRATION_STATES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L522)).
A migration that needs the seed fails with `SeedRequired`, which Zallet turns
into a start-up error.

**Zallet.** Three migrations, registered by `all_external_migrations`
([`database.rs` § `all_external_migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L43)):

![Graph of the three Zallet migrations: the ext and keystore initial_setup migrations both depend on the two upstream migrations of release state V_0_15_0, and mnemonic_backup_confirmation depends on the keystore initial_setup.](../diagrams/a7-migrations.svg)

*Figure A7-9. Zallet-owned migrations and the upstream migrations they attach
to. Arrows point from a migration to its dependency. Omits all other upstream
migrations except one dependent, `fix_transparent_received_outputs`.*

| Migration | Identifier | Depends on | Effect | Build | Source |
|---|---|---|---|---|---|
| ext `initial_setup` | `a2b3f7ed-b2ec-4b92-a390-3f9bed3f0324` | `V_0_15_0` = {`fix_bad_change_flagging`, `v_transactions_additional_totals`} | Creates `ext_zallet_db_wallet_metadata` and `ext_zallet_db_version_metadata`; inserts the network row. `down` does nothing. | every | [`database/ext/migrations/initial_setup.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext/migrations/initial_setup.rs#L9) |
| keystore `initial_setup` | `adfd5ac7-927f-4288-9cca-55520c4b45d1` | `V_0_15_0` | Creates the five keystore tables. `down` does nothing. | wallet | [`keystore/db/migrations/initial_setup.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/initial_setup.rs#L7) |
| `mnemonic_backup_confirmation` | `f22680bc-a601-466f-b0d2-9328fe7c7298` | keystore `initial_setup` | Adds `backup_confirmed INTEGER NOT NULL DEFAULT FALSE`, so phrases stored earlier become unconfirmed. `down` drops the column. | wallet | [`keystore/db/migrations/mnemonic_backup_confirmation.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/mnemonic_backup_confirmation.rs#L9) |

The attachment point `V_0_15_0` is far older than most of the current schema.
This is sound only because the three migrations touch nothing but
`ext_zallet_*` tables. A contributor who adds a Zallet migration that reads
or references an upstream table MUST make it depend on an upstream migration
or release state that supplies the schema it needs, as the upstream contract
above states ([BCP 14](../references.md#bcp-14)). That dependency does not pin
the table to that revision: the migration has to work with any later revision
that the upstream graph can apply before it.

## Raw SQL against upstream tables

Every balance method goes through `get_wallet_summary`. Two RPC
implementations issue direct SQL against upstream objects: five read
statements, three in `z_viewtransaction` and two in `z_listtransactions`:

| Query | Objects | Caller | Source |
|---|---|---|---|
| Output, account and address of a received note with a given nullifier | `{pool}_received_notes`, `transactions`, `accounts`, `addresses` | `z_viewtransaction` | [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `output_with_nullifier`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L496) |
| Recipient address of a sent output | `sent_notes`, `transactions` | `z_viewtransaction` | [`view_transaction.rs` § `sent_to_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L542) |
| Balance delta per account of a transaction [wallet build] | `v_transactions` | `z_viewtransaction` | [`view_transaction.rs` § `v_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1057) |
| Filtered, paged transaction list, and the outputs of each transaction (two statements) | `v_transactions`, `v_tx_outputs` | `z_listtransactions` | [`zallet-core/src/components/json_rpc/methods/list_transactions.rs` § `query_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L232) |

`z_listtransactions` runs its queries inside `with_raw_mut` and an explicit
`conn.transaction()`, so the list and its outputs come from one snapshot, at
the cost of the write lock
([`list_transactions.rs` § `with_raw_mut`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L365)).
The first two queries depend on internal upstream tables, for which upstream
makes no stability statement; the others use the two documented public views.
In both cases a dependency update that changes a referenced column breaks the
query at run time, not at compile time.

## Atomicity

`rusqlite` commits every statement run outside an explicit transaction.
[`AGENTS.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L275)
requires a contributor who changes a database write to answer four questions:
how many writes the operation issues; whether they must land together; what a
retry does after a partial commit; and whether any read path sees only one
side.

### Primitives

| Primitive | Scope | Source |
|---|---|---|
| `WalletDb::transactionally(f)` | Opens a deferred `rusqlite` transaction, runs `f` on a `WalletDb<SqlTransaction>`, and commits only if `f` returns `Ok`. An error or a panic drops the transaction, which rolls back. Reached through `with_mut(|mut db| db.transactionally(..))`; `DbConnection` exposes no wrapper. | [`src/lib.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L773) |
| `WalletDb::transactionally_with_extension(f)` | As above, and also passes an `ExtensionTransaction` on the same transaction. Each statement it runs is checked by `extension_authorizer`: reads of any table are allowed; `INSERT`, `UPDATE` and `DELETE` are allowed only when the target table has the `ext_` prefix; schema changes, `PRAGMA`, `ATTACH`, transaction control and every other action are denied. See [Open questions](#open-questions) on `AUTOINCREMENT`. | [`src/lib.rs` § `transactionally_with_extension`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L825), [§ `extension_authorizer`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L528) |
| `conn.transaction()` on `with_raw_mut` | For writes confined to `ext_zallet_*` tables. | [`keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482) |
| Upstream `WalletWrite` method | The `WalletWrite` implementation for a `WalletDb` on a plain connection wraps each method (account creation and import, `put_blocks`, `store_decrypted_tx`, `store_transactions_to_be_sent`, `truncate_to_height`, [address reservation](../glossary.md#address-reservation)) in its own `transactionally`; `rewind_to_chain_state` opens and commits an explicit transaction of its own instead ([`src/lib.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2351)). Two such calls are two transactions. | [`src/lib.rs` § `create_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2147) |

A transaction cannot be held across an `.await`, so asynchronous work (key
encryption, chain queries, birthday lookups) happens before the transaction
opens. A check made then whose staleness would invalidate the write is
repeated inside it; `z_importkey` repeats the account-existence check and
deliberately leaves its other preliminary reads as independent snapshots
([`zallet-core/src/components/json_rpc/methods/import_key.rs` § `chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L109)).
The upstream implementations take no savepoint per method: inside a closure,
an error that is caught and discarded leaves the partial writes of the failed
call in the transaction, and they commit if the closure then returns `Ok`.

![Sequence of z_importkey: separate pooled handles for the chain-height read, the account lookup and the final write; the key is encrypted and the birthday resolved before the transaction; the account import and the key upsert run inside one SQLite transaction that commits or rolls back as a unit; reload_keys follows only a successful commit.](../diagrams/a7-atomic-write.svg)

*Figure A7-10. The atomic write of `z_importkey`. The two preliminary reads
and the final write each use their own pooled handle, because the key
encryption between them acquires one through the keystore. Omits argument
validation, error mapping and the derivation of the viewing key.*

### Multi-write operations in Zallet

Single-write operations (`encrypt_and_store_mnemonic` behind
`generate-mnemonic` and `import-mnemonic`, and `confirm_backup`) stop at the
first question and are omitted.

| Operation | 1. Writes | 2. Must land together | Primitive | 3. Retry after partial commit | 4. One-sided read paths |
|---|---|---|---|---|---|
| `Database::open` | All pending migrations (one transaction each), then the version row | The version row must follow the migrations | Separate | Existing database: the previous version row survives and the next open skips recorded migrations. First initialization: a stop after any migration commits and before the version row leaves a file that every later open refuses before migrating. The test `missing_legacy_version_is_rejected` covers that refusal; no test injects the interruption | none |
| `initialize_recipients` (`init-wallet-encryption`) | `COUNT` guard, then one insert per recipient | Yes: the guard is one-shot | One `conn.transaction()` holding the guard | Nothing committed: retry works. After success: "already initialized" | none |
| `z_getnewaccount` | `create_account` (account and address rows, scan-queue and tree changes) | Yes | One `transactionally` with the scanned-height check ([`get_new_account.rs` § `create_account_below_scanned_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L82)) | Atomic. A retry after a lost response creates another account at the next index | `reload_keys` after commit; if the sync engine has stopped, the account is not scanned until restart |
| `z_recoveraccounts` | One `import_account_hd` per entry | Each account alone is valid | One transaction per account ([`recover_accounts.rs` § `import_account_hd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L126)) | Every entry is validated, its birthday fetched and its seed decrypted before any write, so a failure there commits nothing. A failure at entry j of the write loop leaves earlier entries committed and returns an error that does not list them; repeating the list fails with `AccountCollision` on the first committed entry | The error path skips `reload_keys`; the committed accounts enter the [batch decryptor](../glossary.md#batch-decryptor) at its next reload or restart (derived from source) |
| `z_importkey` | Account import (several rows) and the key upsert | Yes: an account without its key, or a key without its account | One `transactionally_with_extension` ([`import_key.rs` § `transactionally_with_extension`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L193)) | Idempotent: a re-import finds the account and upserts the key again | `z_exportkey` reads the keystore table, scanning reads the account; both commit together |
| `z_importviewingkey` | `import_account_ufvk` | Yes | One upstream transaction ([`import_viewing_key.rs` § `import_account_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L155)) | An existing [view-only account](../glossary.md#view-only-account) returns success unchanged | `reload_keys` is not called. The batch decryptor loads every account's viewing key at each reload, so the account is scanned after the next reload requested by another operation, or after restart ([`sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467)) |
| `z_importaddress`, `import-address` [`transparent-key-import`] | Address import, which also reconciles already stored transparent observations and can upgrade an existing address row; then, when rescan is enabled, `rewind_to_chain_state` | No: the import alone is valid but its earlier history may be unscanned | Two transactions; the rewind runs only when the RPC's `rescan` is `true` (the default) or the command has no `--no-rescan` ([`z_import_address.rs` § `rewind_to_chain_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L99)) | The rewind can fail after the import committed. A re-import with rescan enabled rewinds the whole wallet again | none |
| `store_encrypted_standalone_transparent_keys` [`zcashd-import`] | One insert per key | Batch | One `conn.transaction()` | `ON CONFLICT DO NOTHING`: idempotent | see [zcashd migration](zcashd-migration.md) |
| `DbConnection::import_standalone_transparent_pubkeys` (inherent) [`zcashd-import`] | One import per public key | Batch | One `transactionally` ([`connection.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L278)). The `WalletWrite` method of the same name, if dispatched through the trait on `DbConnection`, commits one transaction per key | Idempotent | see [zcashd migration](zcashd-migration.md) |
| `z_sendmany`, `z_sendfromaccount`, `z_shieldcoinbase` | Address reservations when the proposal has transparent change or ephemeral outputs, each with the transaction's expiry; then all transactions of the proposal; then local verification; then, if `external.broadcast` is enabled, submission to the node in order | Transactions of one proposal: yes; reservations: no | Each reservation its own transaction; one `store_transactions_to_be_sent` for all transactions ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `store_transactions_to_be_sent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2251)) | Stored before verification and broadcast. Verification can fail after storage ([`z_send_many.rs` § `verify_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L317)). With broadcast disabled the call succeeds with `broadcast` `false`. A submission error returns at the first failing transaction, after earlier ones may have reached the node. Stored inputs stay excluded while their spending transactions are unexpired; reservations stay | The node's [mempool](../glossary.md#mempool) and the wallet differ until expiry or mining; the per-transaction node state is not recorded in the wallet |
| `pczt_extract` | For a [PCZT](../glossary.md#partially-created-zcash-transaction) carrying the wallet's proposal metadata: one `store_transactions_to_be_sent` of the extracted transaction, which marks its inputs pending-spent; then a read-back and serialization | Yes | One upstream transaction ([`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `extract_and_store_transaction_from_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L121); [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `store_transactions_to_be_sent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L5604)) | The transaction is not broadcast. A read-back or serialization error after the write returns an RPC error and does not undo it. A PCZT without that metadata is extracted raw and nothing is stored | none |
| Sync: `put_blocks` | All rows of a batch of blocks | Yes | One upstream transaction per batch | A same-chain replay enriches or preserves rows; a batch that conflicts with a stored block fails until a rewind | none |
| `truncate_to_height` (sync, `repair truncate-wallet`) | Statements of [`truncate_to_height`](#truncate_to_height) | Yes | One upstream transaction | Repeatable | none |
| `migrate-zcashd-wallet` | Keystore writes, one import transaction, three post-import steps | Partly | Several | The three post-import steps all run even when one fails, so an error can leave committed work behind; rerunning the same import is rejected and does not retry them ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `finish_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L563)). See [zcashd migration](zcashd-migration.md) | See [zcashd migration](zcashd-migration.md) |

Sources for the send row:
[`payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661);
[`src/lib.rs` § `reserve_next_n_ephemeral_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2377).
[End-to-end traces](end-to-end-traces.md) follows several of these operations
through failure points.

## State inventory

One row per piece of state in a running Zallet with the [Zebra](../glossary.md#zebra) backend.
"Reorganization" is the sync engine's rewind to the [fork point](../glossary.md#fork-point) through
`truncate_to_height`; "restart" is a clean stop and `zallet start`;
`repair truncate-wallet` runs with the wallet stopped (it takes the
[datadir lock](../glossary.md#datadir-lock)) and opens the database through
`Database::open`, so it can also apply migrations and append a version row.

| State | Owner symbol | Durable or volatile | Chain reorganization | Process restart | `repair truncate-wallet` |
|---|---|---|---|---|---|
| `accounts`, `addresses`, `zip48_account_descriptors` | `WalletDb` via `DbConnection` | durable | unchanged, except `addresses.pq_history_end` lowered | kept | as reorganization |
| `blocks` | `WalletDb` (`put_blocks`) | durable | rows above the landing height deleted | kept | rows above the landing height deleted |
| `transactions` | `WalletDb` | durable | rows kept; those mined above the landing height become unmined | kept | as reorganization |
| `sent_notes`, received notes, spends, `transparent_received_outputs` | `WalletDb` | durable | rows kept; `witness_settled_height` cleared above the landing height; `max_observed_unspent_height` above it clamped to it or cleared | kept | as reorganization |
| `transparent_spend_map`, `transparent_tx_address_observations` | `WalletDb` | durable | rows of retained transactions kept | kept | as reorganization |
| Note commitment trees and checkpoints (three pools) | `WalletDb` (`WalletCommitmentTrees`) | durable | per pool: truncated to the checkpoint at the landing height, unchanged, or reset to subtree roots | kept; subtree roots re-inserted from the chain view at start | as reorganization |
| `scan_queue` | `WalletDb` | durable | trimmed to the landing height; anchor window re-marked | kept; `update_chain_tip` adds ranges to the new tip | trimmed |
| `tx_locator_map`, `nullifier_map`, `transparent_spend_locator_map` | `WalletDb` | durable | rows above the landing height deleted | kept | as reorganization |
| `tx_retrieval_queue`, `transparent_spend_search_queue` | `WalletDb` | durable | status requests restored for transactions already unmined whose absence was last confirmed above the landing height | kept; serviced after start | as reorganization |
| Pool-migration tables | `WalletDb` | durable | pending and `complete` migrations rolled back to the landing height; the rewind fails if a reopened migration conflicts with a pending one | kept | as reorganization |
| `schemer_migrations` | upstream migrator | durable | unchanged | consulted on open; new migrations applied | consulted; new migrations applied |
| `sqlite_sequence` | SQLite | durable | unchanged | kept | unchanged |
| `ext_zallet_db_wallet_metadata` | ext `initial_setup` | durable, written once | unchanged | checked on open | checked on open |
| `ext_zallet_db_version_metadata` | `Database::open` | durable, append-only | unchanged | row appended if the build differs | row appended if the build differs |
| `ext_zallet_keystore_*` rows | `KeyStore` | durable | unchanged | kept | unchanged |
| Encryption identity file | operator; read by `KeyStore::new` | durable, outside the database | unchanged | re-read; changes take effect only at start | not read |
| Configuration file | `ZalletApp::config` | durable, operator | unchanged | re-read | read |
| `.lock` file and the lock on it | `fmutex::Guard` from `lock_datadir` | file persists; lock held by the process | unchanged | lock released and re-acquired | lock taken by the command |
| `.cookie` | `CookieGuard` from `generate_cookie` | file for the process lifetime, only when the RPC server is enabled (`rpc.bind` set) | unchanged | new cookie written if RPC is enabled; old file deleted on clean stop | not written |
| Connection pool and write lock | `Database`, `WalletManager.lock` | volatile | unchanged | rebuilt | own pool in the command |
| Operation queue | `OperationQueue.ops` in `WalletRpcImpl` | volatile | unchanged | lost; old [operation identifiers](../glossary.md#asynchronous-operation) unknown | n/a (not running) |
| Keystore unlock state | `KeyStore.identities`, `KeyStore.relock_task` | volatile | unchanged | encrypted identity: starts locked; plain identity: starts unlocked | n/a |
| [Sync status](../glossary.md#sync-status) | `SyncSignals` behind `SyncStatusWriter` | volatile | `recovering` set until the tip is reached | starts `CatchingUp` at tip 0 | n/a |
| [Sync boundary](../glossary.md#sync-boundary) | `current_boundary: Arc<AtomicU32>` in `WalletSync::spawn` | volatile | not lowered | recomputed as tip − 100 | n/a |
| Tree recovery progress | `TreeRecovery` in [steady-state sync](../glossary.md#steady-state-sync) | volatile | advanced on a [tree divergence](../glossary.md#tree-divergence) | reset | n/a |
| Decryptor keys | running decryptor engine of the upstream [batch decryptor](../glossary.md#batch-decryptor); `WalletDecryptorHandle` is the sender to its request queue | volatile | unchanged | reloaded from every account's viewing keys at start and at each reload request | n/a |
| Proving key caches | `PerCircuitVersion` statics and separate Sapling caches in `pczt_common` | volatile | unchanged | lost; best-effort background warmup for the circuit version of the next block, otherwise filled on first use | n/a |
| Authorized users | `AuthorizationLayer` | volatile | unchanged | rebuilt from configuration and the new cookie when RPC is enabled | n/a |
| Chain reader and pinned views | `ZebraChain`, which reads [zebrad](../glossary.md#zebrad)'s on-disk state as a RocksDB secondary and follows the non-finalized tip; each `ZebraChainView` is pinned to the chain data captured with its tip | volatile | the live reader follows the node; a pinned view whose blocks were reorganized away fails with a view-expired error | rebuilt | not built |
| Mempool seen set | per-stream `seen` set in the Zebra backend | volatile | new stream per tip | rebuilt; transactions fetched again | n/a |

Sources:
[`database.rs` § `open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66);
[`truncate_wallet.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/truncate_wallet.rs#L16);
[`keystore.rs` § `identities`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L199);
[`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58);
[`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L22);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationQueue`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L259);
[`zallet-core/src/components/sync/status.rs` § `channel`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L158);
[`sync.rs` § `AtomicU32`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L202);
[`sync.rs` § `TreeRecovery`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L840);
[`sync.rs` § `WalletDecryptorHandle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L90);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `spawn_proving_cache_warmer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L248);
[`zallet-core/src/components/json_rpc/server/authorization.rs` § `AuthorizationLayer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L150);
[`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59);
[§ `ZebraChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L239);
[`backends/zebra/src/read_state.rs` § `secondary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L156);
[`zallet-core/src/components/json_rpc.rs` § `bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L84);
[`backends/zebra/src/chain.rs` § `seen`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L454).
[Operations and diagnosis](operations-and-diagnosis.md) uses this table for
backup and recovery. [`zallet backup`](../../cli/backup.md) snapshots only the
configured wallet database (default `wallet.db`); restoring encrypted key
material also requires the encryption identity, which the backup excludes
([`zallet-core/src/commands/backup.rs` § `copy_into`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L287)).

## Open questions

- No test injects a process stop during first initialization of
  `Database::open`; the refusal of the resulting file is derived from source,
  and `missing_legacy_version_is_rejected` asserts the refusal of a file with
  an empty version table.
- Whether the empty `select_spendable_pq_outputs` of `DbConnection` is
  intended is not recorded.
- The `ExtensionTransaction` documentation states that an insert into an
  `AUTOINCREMENT` extension table is denied, because SQLite writes
  `sqlite_sequence`. In the bundled SQLite of `libsqlite3-sys` 0.35.0 the
  insert is authorized against its target table, and the `sqlite_sequence`
  update is generated without an authorizer call
  (`sqlite3AutoincrementEnd` in `sqlite3/sqlite3.c`). No test was found that
  exercises the case; Zallet's extension tables do not use `AUTOINCREMENT`.
- The pool-migration rewind can fail on a reopened migration whose account has
  a newer pending one; the upstream comment calls this a known sharp edge. No
  Zallet code creates pool migrations at this baseline.

## References

- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`schemerz`](../references.md#schemerz)
- [`rusqlite`](../references.md#rusqlite)
- [`shardtree`](../references.md#shardtree)
- [`age`](../references.md#age-crate)
- [ZIP 315](../references.md#zip-315)
- [ZIP 318](../references.md#zip-318)
- [ZIP 48](../references.md#zip-48)
- [BCP 14](../references.md#bcp-14)
