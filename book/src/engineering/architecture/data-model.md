# Data model

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Stores

Zallet keeps durable wallet state in one SQLite file, the wallet database
(`wallet.db` in the data directory unless
`database.wallet` names another path). The file holds two schemas side by
side:

- the schema of [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
  0.24.0, which Zallet does not modify and reaches through the data-access
  traits of [`zcash_client_backend`](../references.md#zcash_client_backend)
  0.26.0 and through a few read-only queries;
- [extension tables](../glossary.md#extension-tables) named `ext_zallet_*`, created by Zallet's own
  migrations: two registered in every build and five registered only in the
  [wallet build](../glossary.md#wallet-build)
  ([`zallet-core/src/components/database.rs` § `all_external_migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L43)).

The [encryption identity file](../glossary.md#encryption-identity-file) is a
second durable store, outside the database;
[Keystore](keystore.md) describes it. The
[state inventory](#state-inventory) lists every durable and volatile piece of
state. The upstream features that shape the
schema are `orchard` and `transparent-inputs`, which Zallet always enables, so
every statement below holds with both on
([`zallet-core/Cargo.toml`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L126)).

## The database layer

### `Database` and `DbHandle`

`Database` is a cloneable wrapper around one `deadpool` pool of `DbConnection`
values. `DbHandle` is
[`deadpool::managed::Object<WalletManager>`](https://docs.rs/crate/deadpool/0.12.3/source/src/managed/object.rs#L85), the
pool's guard over a `DbConnection`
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

`WalletManager::create` loads the SQLite `rarray` module on every pooled
connection
([`zallet-core/src/components/database/connection.rs` § `create`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L156)).
The pool size is chosen as follows
([`connection.rs` § `pool_max_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L76)):

| Configuration | Pool size |
|---|---|
| `database.max_connections` unset | `max(2 × logical CPUs, LONG_LIVED_SYNC_CONNECTIONS + MIN_FOREGROUND_CONNECTIONS)` = at least 4 + 4 = 8; the floor is applied by [`with_foreground_headroom`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L86) |
| `database.max_connections = n` | `n` (a `NonZeroUsize`), taken literally with no foreground headroom; [`Database::open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L97) selects `pool_with_size` |

`LONG_LIVED_SYNC_CONNECTIONS = 4` is the number of connections the
[sync engine](../glossary.md#sync-engine) holds for the life of the process
([`zallet-core/src/components/sync.rs` § `LONG_LIVED_SYNC_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L139)).
`MIN_FOREGROUND_CONNECTIONS = 4` equals the default `zcashd` RPC thread count
([`connection.rs` § `MIN_FOREGROUND_CONNECTIONS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L64)).
The sync engine acquires its four connections one at a time as it spawns its
tasks, and `Database::handle` waits without a timeout. Derived from source: a
configured size below 4 can stall sync while it starts; a size of exactly 4
leaves no connection for JSON-RPC requests or other
database users once sync has started
([`zallet-core/src/config.rs` § `max_connections`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L408)).
[Configuration](../../config/README.md) documents the option.

### `DbConnection` and the write lock

`DbConnection` owns one `rusqlite::Connection` and a clone of
`WalletManager.lock`, an `Arc<RwLock<()>>` that `WalletManager::from_config`
creates and every connection of the pool shares
([`connection.rs` § `from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L138)).
Its four accessors run a synchronous closure inside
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
Reads on different pooled connections can run concurrently with one another.

The lock exists because SQLite does not reliably honour the five-second busy
handler that `rusqlite` configures, so concurrent writers on separate pooled
connections could fail with `DatabaseBusy`
([`connection.rs` § `WalletManager`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L118)).
The lock is taken only inside the synchronous accessors, after a connection
has been acquired, and is never held across a pool acquisition. The keystore
writes through `with_raw_mut` as well, so every write made through the pool is
serialized, and no pooled read runs during a write. Connections opened outside
the pool, such as those of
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
These consequences are derived from source. `DbConnection` also forwards
`store_pq_p2sh_receivers`, which no Zallet code calls
([`zallet-core/src/components/database/connection.rs` § `store_pq_p2sh_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L966)).
The test
`db_connection_forwards_ironwood_reads_and_tree_ops` asserts that the
Ironwood pool tree methods are forwarded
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

After these checks, step 5 can still fail when an account's stored viewing key
is for another network or when an account has neither viewing key
([`zcash_client_sqlite 0.24.0` `src/wallet/init/migrations.rs` § `verify_network_compatibility`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L769)).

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

The doc comments of the `TABLE_*` and `VIEW_*` constants in
[`src/wallet/db.rs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs)
describe each table and column. `z_listtransactions` decodes the stored pool
codes itself: 0 transparent, 2 Sapling, 3 Orchard and 4 Ironwood
([`zallet-core/src/components/json_rpc/methods/list_transactions.rs` § `parse_pool_code`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L56)).
The wallet holds no Sprout or funding-lockbox state: the pinned pool types
have no variant for either
([`zcash_protocol 0.12.1` `src/lib.rs` § `ShieldedPool`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L72),
[`zcash_protocol 0.12.1` `src/lib.rs` § `PoolType`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L86);
[ADR 0008](../adr/0008-no-sprout.md)).
The entity-relationship diagrams show key columns only and draw only foreign
keys declared in the schema; grey entities belong to another group.

| Group | Definitions |
|---|---|
| [1 Accounts and addresses](#group-1-accounts-and-addresses) | [`src/wallet/db.rs` § `TABLE_ACCOUNTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L81) |
| [2 Blocks, transactions, sent outputs](#group-2-blocks-transactions-and-sent-outputs) | [`src/wallet/db.rs` § `TABLE_BLOCKS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L351), [§ `TABLE_SENT_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1043) |
| [3 Received shielded notes](#group-3-received-shielded-notes) | [`src/wallet/db.rs` § `TABLE_SAPLING_RECEIVED_NOTES`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L464) |
| [4 Transparent outputs](#group-4-transparent-outputs-and-spend-tracking) | [`src/wallet/db.rs` § `TABLE_TRANSPARENT_RECEIVED_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L920) |
| [5 Note commitment trees](#group-5-note-commitment-trees) | [`src/wallet/db.rs` § `TABLE_SAPLING_TREE_SHARDS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1128) |
| [6 Scan queue and request queue](#group-6-scan-queue-locators-and-request-queue) | [`src/wallet/db.rs` § `TABLE_SCAN_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1341), [§ `TABLE_TX_RETRIEVAL_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1083) |
| [7 Pool migration](#group-7-orchard-to-ironwood-migration) | [`src/wallet/db.rs` § `TABLE_ORCHARD_IRONWOOD_MIGRATIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L730) |

### Group 1: accounts and addresses

![Entity-relationship diagram of accounts, addresses and zip48_account_descriptors; each address and the optional descriptor belong to one account.](../diagrams/a7-er-accounts.svg)

*Figure A7-1. Group 1 tables and their foreign keys. Omits receiver caches,
post-quantum key columns and the per-pool incoming viewing key item caches.*

The RPC account identifier is `accounts.uuid`, assigned at account creation
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `add_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L481)).
`z_importaddress` and `z_getaccount` take only the UUID;
[JSON-RPC](json-rpc.md#method-specific-behaviour)
gives the methods that also accept an account number, and the rules for it
([`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307)).
`accounts.zcashd_legacy_address_index` is -1 except for a migrated
[legacy Sapling child account](../glossary.md#legacy-sapling-child-account).

The only persistent trigger in the schema, `reset_pq_history_on_birthday_change`,
clears `addresses.pq_history_end` when an account's birthday is lowered
([`src/wallet/init/migrations/pq_address_history.rs` § `reset_pq_history_on_birthday_change`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations/pq_address_history.rs#L43)).

The schema admits an account without a unified full viewing key
(incoming-only import), and the viewing-key loader skips it. No Zallet method
creates one
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_unified_full_viewing_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2050);
[`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80)).

#### Transparent addresses and gap limits

Seed-derived transparent addresses are pay-to-public-key-hash. A
pay-to-script-hash address enters the wallet only by import
[`transparent-key-import`]
([`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42)).
When the index-0 transparent address is not part of a derived unified address,
upstream derives it separately
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `uivk_legacy_transparent_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L508)).

Zallet does not call `with_gap_limits`, so its connections use the pinned
crate's
[default limits](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/gap_limits.rs#L27) for
[ZIP 333, Window](https://zips.z.cash/zip-0333#window) (Draft); upstream
generates the addresses
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `GapLimits`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L632),
[`src/wallet/transparent.rs` § `generate_gap_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1738)).
Deriving an address already recorded as standalone promotes that row in place:
it keeps its `id`, outputs and spend-search state. If the deriving account
differs from the recorded one, the row and its outputs move to the deriving
account
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `store_address_range`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1575)).

### Group 2: blocks, transactions and sent outputs

![Entity-relationship diagram of blocks, transactions and sent_notes; a transaction optionally references a block, and each sent output belongs to one transaction and one sending account.](../diagrams/a7-er-transactions.svg)

*Figure A7-2. Group 2 tables. Omits the note commitment tree sizes and counts
per pool in `blocks` beyond the three sizes shown, and the fee and creation
columns of `transactions`.*

The wallet identifies a coinbase transaction by `tx_index` 0
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `put_tx_data`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5827);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent/observations.rs` § `reconcile_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent/observations.rs#L374);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804)):

| Event | `tx_index` |
|---|---|
| Block scan | position in the block |
| Full coinbase transaction stored by any path | 0 |
| Full non-coinbase transaction stored outside the scan | unset |
| Output reconstructed from address observations | unset |
| Rewind below the transaction's height | cleared |

The coinbase-maturity condition and the coinbase filter treat an unset value
as non-coinbase
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `spendable_transparent_outputs_query`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2537)).

### Group 3: received shielded notes

![Entity-relationship diagram of the received-note and note-spend tables of the Sapling, Orchard and Ironwood pools, each linked to transactions, accounts and addresses.](../diagrams/a7-er-shielded-notes.svg)

*Figure A7-3. Group 3 tables. The right-hand `transactions` entity is the same
table as the left-hand one, drawn twice to show the spending transaction.
Omits `diversifier`, `rcm`, `memo` and the Orchard note fields.*

Several spends rows can name one note, one per unmined transaction that spends
it. Whether a note counts as spent is decided at query time: a note is spent
when a spends row links it to a transaction that is mined or not yet
expired at the target height
([`src/wallet/common.rs` § `spent_notes_clause`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L184),
[§ `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)).

### Group 4: transparent outputs and spend tracking

![Entity-relationship diagram of the six transparent tables and their links to transactions, accounts, addresses and tx_locator_map.](../diagrams/a7-er-transparent.svg)

*Figure A7-4. Group 4 tables. Omits `script`, `value_zat` and other
non-key columns, and the check constraints on post-quantum coins.*

A transparent output can remain under
[scan tracking](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L143) or
[spend-search tracking](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3711) after
[selection](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2112) has excluded it, because the
three test for a spend differently. An output at an ephemeral address that the
wallet did not fund, such as a returned payment, can be selected
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `excluding_wallet_internal_ephemeral_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2333)).
Selection also skips outputs of addresses imported without key material
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `spendable_transparent_outputs_query`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2537)).

### Group 5: note commitment trees

![Entity-relationship diagram of the five Sapling tree tables; only tree checkpoints and their removed marks are linked.](../diagrams/a7-er-trees.svg)

*Figure A7-5. The five tree tables of one pool, shown with the `sapling`
prefix. The `orchard` and `ironwood` prefixes have the same tables and the same
single foreign key.*

The shard writers do not maintain the nullable `contains_marked` column of
`{pool}_tree_shards`
([`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `put_shard`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L545)).
[Commitment tree storage](#commitment-tree-storage) describes the writes.

### Group 6: scan queue, locators and request queue

![Entity-relationship diagram of scan_queue, tx_locator_map, nullifier_map and tx_retrieval_queue; nullifier_map references tx_locator_map and tx_retrieval_queue optionally references transactions.](../diagrams/a7-er-scanning.svg)

*Figure A7-6. Group 6 tables. `scan_queue` has no foreign key: it covers block
heights logically, not by reference to `blocks`.*

In `tx_retrieval_queue`, the code maps `query_type` 0 to a status request and
1 to an enhancement request; the comment on the table constant states the
reverse
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `code`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5912),
[`src/wallet/db.rs` § `TABLE_TX_RETRIEVAL_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1083)).

### Group 7: Orchard-to-Ironwood migration

![Entity-relationship diagram of the eight orchard_ironwood_migration tables: a migration per account owns crossing values, preparation inputs and outputs, direct funding and transactions; each transaction owns dependencies and spend nullifiers.](../diagrams/a7-er-pool-migration.svg)

*Figure A7-7. Group 7 tables. Omits the fee, change and unsatisfiability
columns.*

These tables hold the state of the Orchard-to-Ironwood migration
engine of [ZIP 318](https://zips.z.cash/zip-0318) (Draft). Zallet calls no
pool-migration API at this baseline; `truncate_to_height` nevertheless rewinds
these tables.

### Views

Zallet's own SQL names two views, `v_transactions` and `v_tx_outputs`, which
upstream documents as part of its public API
([`src/wallet.rs` § `v_transactions`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L14)).
Other views are read only through upstream functions. The rows that
`z_listtransactions` returns are per (account, transaction) and each carries
the whole `fee_paid`, so a sum across accounts counts the fee once per
participating account
([`src/wallet/db.rs` § `VIEW_TRANSACTIONS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1690),
[§ `VIEW_TX_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1935)).

## The query side

### Heights the wallet derives

The wallet's chain tip comes from the scan queue, not from the stored blocks,
so it can be above the highest `blocks` row
([`src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712)). Besides
`update_chain_tip`, `store_decrypted_tx` extends it to the height of a mined
transaction
([`src/lib.rs` § `store_decrypted_tx`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2901)). Upstream defines
the [wallet birthday](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3588), the
[fully scanned height](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3891) and the
[target and anchor heights](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2738).

### Spendability

![State machine of a received note: it enters Unscanned from single-transaction decryption or from the wallet's own sent transaction, or Scanned from a block scan, possibly already Spent; Unscanned becomes Scanned when the block containing its transaction is scanned; Scanned becomes Settled at first settlement; Settled is Eligible for a request at a target height when the anchor, confirmation, value, spend, exclusion and lock conditions hold, and stops being eligible when they lapse; storing a spending transaction makes it Spend pending, which returns to Settled for re-evaluation when that transaction expires unmined; a spend in a scanned block makes it Spent; a rewind to the achieved height h returns notes above h to Unscanned, clears settlement above h, and returns a spend above h to Spend pending.](../diagrams/p3-note-lifecycle.svg)

*Figure A7-11. Lifecycle of a received note in the wallet database, with the
guard of each transition; `h` is the height that a truncation achieves.
"Eligible" is evaluated for one request, target height and confirmations
policy; it is not stored. Omits: change and value pending balances, notes at
or below the marginal fee, and the return of a spent note to an unspent state
when a rewind unmines a spend whose transaction has expired.*

Upstream decides whether a received note is spendable at a target height:
[anchor selection](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740), the
[pruning-window predicate](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L104), the
[settled-note predicate](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L494), the
[confirmations classifier](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769) and the
[unspent condition](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L184). Three outcomes affect Zallet:

- If the pool trees that have a checkpoint at or below the policy depth
  disagree on its height, there is no anchor: no note is spendable, and a
  proposal fails with −4.
- The anchor can lie below the policy depth when the blocks between them are
  scanned but not checkpointed. The doc comment of `get_anchor_height` says
  that it never substitutes an older tree state; the code permits this case
  ([`src/wallet/commitment_tree.rs` § `max_checkpoint_at_or_below`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L950)).
- When the policy depth is at or below the pruning floor, a single unscanned
  range that spans both still blocks spending
  ([`src/wallet/scanning.rs` § `prunable_window_fully_scanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L104)).

[Transaction construction](transaction-construction.md#confirmations)
describes the policies that Zallet passes and their relation to
[ZIP 315](https://zips.z.cash/zip-0315#trusted-and-untrusted-txos) (Draft).

### `get_wallet_summary` and the balance buckets

`WalletRead::get_wallet_summary(policy)` opens an unchecked read transaction,
so the whole summary is one snapshot
([`src/lib.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1547)). It returns
`None` when the scan queue is empty, when no account exists, or when neither
the Sapling nor the Orchard progress estimator yields a value; otherwise it
computes scan progress from Sapling and Orchard only (Ironwood outputs are not
counted) and attaches the balance snapshot
([`src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349)).

Upstream defines the buckets of
[`AccountBalance`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L379) and
[`Balance`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L245) and classifies
[notes](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3048) and
[transparent outputs](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3106) into them, with these
effects:

- An unconfirmed locked transparent output that is otherwise included and
  economic is `locked`, while an unconfirmed locked note is pending; the
  comment beside the shielded code says that the two computations mirror each
  other.
- For legacy transparent outputs the uneconomic test applies to the sum of a
  group of outputs that share account, lock, coinbase, maturity, confirmation
  and change attributes; for post-quantum coins it applies per output.
- The transparent query excludes likely-spent wallet-internal ephemeral
  outputs through the view `v_received_output_spends`
  ([`src/wallet/transparent.rs` § `get_transparent_balances`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3136),
  [§ `v_received_output_spends`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2347)).
- Balance computation always passes `SpendPurpose::Payment`, so
  `allow_zero_conf_shielding` never changes a balance.

Four Zallet methods call `get_wallet_summary`, which `DbConnection` forwards
under the read lock
([`connection.rs` § `get_wallet_summary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L373)). `z_getbalances`,
`z_getbalanceforaccount` and `z_gettotalbalance` read its balances;
`getwalletstatus` calls it with `ConfirmationsPolicy::MIN` and reads only the
progress
([`get_wallet_status.rs` § `get_wallet_summary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L144)).
[How read handlers obtain their data](json-rpc.md#how-read-handlers-obtain-their-data)
maps the buckets to response fields.
[Warm-up errors](operations-and-diagnosis.md#sync-gate) and
[Method-specific behaviour](json-rpc.md#method-specific-behaviour)
give the results without a summary.

### Note selection

`select_spendable_notes` returns nothing when there is no anchor height
([`src/wallet/common.rs` § `select_spendable_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L523)).
Upstream defines the treatment of ineligible notes
([`NoteRequest`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L363)) and
[selection by value](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L816). A caller can observe three
consequences:

- Every note selection query requires an account with a unified full viewing key and
  a note with a recorded key scope and nullifier, so a note known only from
  single-transaction decryption ([Receive path](#receive-path)) is not returned
  ([`src/wallet/common.rs` § `select_unspent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L638),
  [§ `select_spendable_notes_matching_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L816)).
- Selection by value drops notes whose confirmations are not met after it has
  chosen notes that reach the target, so the returned notes can sum to less
  than the target.
- Notes and transparent outputs are selected only when `value > marginal_fee`
  at the target height, so an output worth exactly the fee is excluded, unlike
  in [ZIP 315, Reporting of balances](https://zips.z.cash/zip-0315#reporting-of-balances)
  (Draft)
  ([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `min_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L689);
  [`src/wallet/transparent.rs` § `min_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2985);
  [`src/wallet.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3112)).

[Transaction construction](transaction-construction.md) describes
input selection as a whole.

### Output locks

Zallet passes no lock request to its propose calls
([The transaction proposal](transaction-construction.md#the-transaction-proposal))
and exposes no RPC to release a lock. `DbConnection` forwards
`OutputLockStore`, but no Zallet code calls `lock_outputs`. Derived from
source: a nonzero locked bucket requires locks written by another client.
Upstream defines how selection treats locked rows
([`LockedInputPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/locking.rs#L442)).

A lock is distinct from exclusion through a spends row. `unlock_spent_notes`
clears the lock columns when a locally created spending transaction is stored
through `store_transactions_to_be_sent`; a spend observed by scanning leaves
them as they are, and the spends row it writes excludes the output
([`src/wallet/locking.rs` § `lock_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L75),
[§ `unlock_spent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L192)). The inputs of a
stored, unmined transaction are excluded from selection by its spends rows
while it is unexpired at the target height, where an `expiry_height` of 0 never
expires and an unknown expiry is estimated from `min_observed_height` plus the
default expiry delta
([`src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)).
After that transaction expires, another spends row, a lock or the ordinary
spendability conditions can still exclude the input.

## Transaction lifecycle in the database

![State machine of a transparent output in the wallet database. A receipt is recorded unmined or, when mined, enters an evaluation of its depth, coinbase maturity and known spender. The mined receipt states are confirming, immature coinbase and eligible for selection. A wallet or external spender makes the spend pending, mining it makes the output spent, and expiry or a rewind moves it back.](../diagrams/p7-utxo-lifecycle.svg)

*Figure A7-12. The states of one transparent output. No column stores the
state: it is the result of a query over the row in
`transparent_received_outputs`, the row of its transaction and the rows in
`transparent_received_output_spends`, evaluated for a target height, a
confirmations policy and a spend purpose. Omits: output locks; the exclusion of
intermediate ephemeral outputs; outputs worth no more than the marginal fee and
outputs of addresses imported without key material, which selection skips; the
expiry of an unmined receipt; the re-evaluation of depth that a rewind causes
for a receipt that stays mined.*

### Receive path

Zallet submits one scan batch per `put_blocks` transaction
([`src/lib.rs` § `put_blocks`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2290)), which can link a
later-discovered receipt to an already recorded spend without another backend
request
([`src/wallet/transparent.rs` § `put_transparent_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L4452)).
Upstream defines the [row writes](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359) and the
[floor of the spend tracking](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1993).
Each batch also deletes the nullifier and transparent spend locators more than
`PRUNING_DEPTH` (100) blocks below the fully scanned height
([`src/lib.rs` § `prune_tracked_spends`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3661)).
A batch whose block heights are not consecutive fails with
`NonSequentialBlocks`, and a block whose stored hash differs at the same height
fails, so replaying a range on a different chain requires a rewind first. On
the same chain, a received note is upserted: on conflict the nullifier,
memo and position keep any known value and `is_change`
takes the maximum
([`src/wallet/sapling.rs` § `put_received_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/sapling.rs#L377)).

Block scanning supplies a note's position and nullifier but no memo.
Single-transaction decryption (mempool and enhancement) supplies the memo but
no position or nullifier, in any pool, even when the mined height is known:
enhancement can set `mined_height` before the block is scanned, and sets
`block` only when a `blocks` row exists
([`zcash_client_backend 0.26.0` `src/data_api/ll.rs` § `ReceivedShieldedOutput`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll.rs#L905);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395)).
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

`store_decrypted_tx` also records the fee, when the transaction is fully
shielded or its transparent inputs are known, and the transparent addresses that
the transaction pays or reveals
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `determine_fee`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1079),
[§ `put_transparent_address_observations`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1089)).

History display, input selection and status polling can disagree on expiry,
because they use different heights and handle an unknown expiry differently
([history view](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1690),
[selection](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161),
[status polling](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L6004)). Expiry deletes no row: a stored
transaction that is never mined stays, and keeps its inputs spent only while
it is unexpired at the target height (see [Output locks](#output-locks)).

`tx_retrieval_queue` drives the
[transaction data requests](sync-engine.md#transaction-data-requests) that the
sync engine services:

- An enhancement request is queued only when no `transactions` row with `raw`
  exists
  ([`src/wallet.rs` § `queue_tx_retrieval`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5949)). A status
  request follows the upstream
  [durable-request contract](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll.rs#L755).
- `WalletRead::transaction_data_requests` returns stored requests together with
  requests synthesized from the transparent tables and from post-quantum
  receiver state, which are not in the queue. It returns nothing while the
  chain tip is unknown
  ([`src/lib.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1859)).
- Storing the full transaction completes its enhancement request
  ([`src/wallet.rs` § `delete_retrieval_queue_entries`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L6059)).
  `set_transaction_status` also completes it in every case, so an enhancement
  of a transaction that the node does not find ends without raw bytes
  ([`src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395)).

[Transaction construction](transaction-construction.md) describes the send
side.

### `truncate_to_height`

`WalletWrite::truncate_to_height(h)` runs in one transaction
([`src/lib.rs` § `truncate_to_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2337)). It is the
wallet rewind used by the sync engine after a
reorganization and by
`zallet repair truncate-wallet`.

1. `select_truncation_height` picks the highest scanned block height at or below
   `h` at which step 2.5 can keep, truncate or reset every pool tree. If none
   qualifies it fails with `RequestedRewindInvalid { safe_rewind_height }`,
   where `safe_rewind_height` is optional and, when present, can lie above `h`
   ([`src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574)).
2. `truncate_to_height_internal`, at the chosen height t
   ([`src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804)):
   1. [Trims the scan queue](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5514), which lowers the chain tip
      to t.
   2. For each `transparent_received_outputs` row whose
      `max_observed_unspent_height` is above t: sets it to t if the funding
      transaction is mined at or below t, otherwise to `NULL`.
   3. For transactions already unmined whose `confirmed_unmined_at_height` is
      above t: restores their status request (a no-op if one exists) and lowers
      `confirmed_unmined_at_height` to t.
   4. Sets `block`, `mined_height`, `tx_index` and
      `confirmed_unmined_at_height` to `NULL` for transactions mined above t.
      No status request is queued for them.
   5. If t is below the last scanned block: brings each pool tree to t, and
      deletes the `blocks` and `tx_locator_map` rows above t; the latter
      cascades to `nullifier_map` and `transparent_spend_locator_map`. A tree
      with a checkpoint at t is truncated to it. A tree with no checkpoint
      above t is left unchanged. A tree whose checkpoints all lie above t is
      reset to its subtree roots, or the rewind fails if that would destroy the
      witness of a note mined at or below t. A tree with checkpoints on both
      sides of t but none at t also fails the rewind
      ([`src/wallet.rs` § `plan_tree_truncation`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4704)).
   6. Rewinds the pool-migration tables: every migration whose status is
      pending or `complete` is rolled back to t, so mined transfers above t
      revert to broadcast, chain-derived marks are cleared, and a `complete`
      migration whose transfers are unmined reopens. Migrations that are
      `failed`, `superseded` or `cancelled` keep their status. If a reopened
      migration's account already has another pending migration, the unique
      index on pending migrations fails and the whole rewind rolls back
      ([`src/pool_migration/store.rs` § `truncate_to_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/pool_migration/store.rs#L828),
      [`src/wallet/db.rs` § `INDEX_ORCHARD_IRONWOOD_MIGRATIONS_ACCOUNT`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L879)).
   7. Clears `witness_settled_height` above t in the three note tables, also
      for a note mined at or below t, which then waits for settlement again.
   8. Marks the anchor window of the scan queue again.
3. `truncate_pq_history_to(t)` lowers `addresses.pq_history_end`
   ([`src/lib.rs` § `truncate_pq_history_to`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2996)).

Received notes, sent notes, transparent outputs, `transparent_spend_map` and
`transparent_tx_address_observations` are not deleted; their transactions
become unmined, and are mined again only if the replacement chain includes
them when the blocks are scanned again.

`rewind_to_chain_state`, which the import paths use, does not truncate below the
pruning window: it truncates to the deepest checkpoint that any pool retains at
or above both its target and the lowest height of the window
(`PRUNING_DEPTH` = 100), and queues the blocks above the target for rescan. It
fails if that would leave a pool with diverged checkpoints or destroy a witness
that the rescan would not recreate
([`src/wallet.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5310)).

Sync and `repair truncate-wallet`
handle an unavailable rewind height differently: see
[Fork location](sync-engine.md#fork-location) and
[the repair command](operations-and-diagnosis.md#repair-truncate-wallet-max_height).

## Scan queue

Upstream defines the invariants of the queue
([`TABLE_SCAN_QUEUE`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1341)), the
[priorities](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/scanning.rs#L13) and their
[stored codes](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L38). Zallet writes it through these
functions:

| Writer | Reached from | Source |
|---|---|---|
| `update_chain_tip`, `mark_anchor_priority_window` | [`initialize`](sync-engine.md#initialization) and [each applied block](sync-engine.md#one-steady-state-iteration) | [`src/wallet/scanning.rs` § `update_chain_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L1009), [§ `mark_anchor_priority_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L185) |
| `scan_complete` | every `put_blocks`; it also sets `witness_settled_height` through [`mark_stabilized_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L780) | [`src/wallet/scanning.rs` § `scan_complete`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L606) |
| `WalletDb::queue_rescans` | [`repair check-witnesses --queue-rescan`](operations-and-diagnosis.md#repair-check-witnesses---queue-rescan) | [`src/lib.rs` § `queue_rescans`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L872); [`zallet-core/src/commands/repair/check_witnesses.rs` § `queue_rescans`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L36) |
| `trim_scan_queue_to` | [`truncate_to_height`](#truncate_to_height) | [`src/wallet.rs` § `trim_scan_queue_to`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5514) |

## Commitment tree storage

![Object diagram of one tree: a ShardTree of depth 32 and shard height 16 with a pruning budget of 100 ordinary checkpoints holds a cap, shard rows 0 (a root imported from the node), k and n (end height unknown), a marked leaf for a wallet note inside shard k, a checkpoint row per scanned height above the checkpoint floor and per retained height, and a retained checkpoint on an anchor grid.](../diagrams/p3-tree-structure.svg)

*Figure A7-13. The wallet's copy of one note commitment tree. The three pools
have the same structure in separate tables. Omits: the
`*_tree_checkpoint_marks_removed` rows and the in-memory pruning of leaves.*

Upstream defines the [shard store](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L545), the
[checkpoint floor](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2226) and the
[checkpoints of a batch](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2285). In addition:

- Zallet inserts the subtree roots from the [chain view](../glossary.md#chain-view) at start-up, through
  `put_shard_roots`
  ([`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30),
  [`src/wallet/commitment_tree.rs` § `put_shard_roots`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1204)).
- Replaying an identical checkpoint succeeds; a checkpoint at an existing
  height with a different position or different removed marks fails with
  `CheckpointConflict`
  ([`src/wallet/commitment_tree.rs` § `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796)).
- The pruning budget of `PRUNING_DEPTH` = 100 ordinary checkpoints does not
  give the exact number of rows: `put_blocks` stores checkpoints after the tree
  insertion without a further prune, so older ones can survive
  ([`src/lib.rs` § `PRUNING_DEPTH`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3836);
  [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `update_tree`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137)).

From NU6.3 activation, `put_blocks` also keeps checkpoints on anchor grids, by
the [retention policy](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L722) of the pinned wallet. Zallet does not
override its default interval,
[`AnchorBucketInterval::ZIP_318`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L641)
([ZIP 318](https://zips.z.cash/zip-0318), Draft)
([`src/lib.rs` § `from_connection`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L691)).

## Zallet extension tables

![Entity-relationship diagram of the seven ext_zallet tables in two groups, those present in every build and the keystore tables created by wallet-build migrations; no table references another.](../diagrams/a7-er-zallet.svg)

*Figure A7-8. Zallet's extension tables. They have no foreign keys, no indexes
beyond their `UNIQUE` constraints and no views; the test `verify_schema` pins
their exact DDL. Shows all seven tables and their named columns; omits SQL
types and defaults, which the migration DDL gives.*

The `ext_` prefix is the one that upstream
[reserves for extensions](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509). No table uses `AUTOINCREMENT`,
and no column references a block height, so no extension row is touched by a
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

The `encrypted_*` columns hold ciphertext
([What is stored where](keystore.md#what-is-stored-where)); every other column
is plaintext.

## Schema migrations

Zallet's three migrations touch only `ext_zallet_*` tables and attach to the
upstream graph through `V_0_15_0`
([`database.rs` § `all_external_migrations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L43)).
The [external-migration contract](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/init/migrations.rs#L108) governs
how they are ordered against upstream migrations.

![Graph of the three Zallet migrations: the ext and keystore initial_setup migrations both depend on the two upstream migrations of release state V_0_15_0, and mnemonic_backup_confirmation depends on the keystore initial_setup.](../diagrams/a7-migrations.svg)

*Figure A7-9. Zallet-owned migrations and the upstream migrations they attach
to. Arrows point from a migration to its dependency. Omits all other upstream
migrations except one dependent, `fix_transparent_received_outputs`.*

| Migration | Identifier | Depends on | Effect | Build | Source |
|---|---|---|---|---|---|
| ext `initial_setup` | `a2b3f7ed-b2ec-4b92-a390-3f9bed3f0324` | `V_0_15_0` = {`fix_bad_change_flagging`, `v_transactions_additional_totals`} | Creates `ext_zallet_db_wallet_metadata` and `ext_zallet_db_version_metadata`; inserts the network row. `down` does nothing. | every | [`database/ext/migrations/initial_setup.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext/migrations/initial_setup.rs#L9) |
| keystore `initial_setup` | `adfd5ac7-927f-4288-9cca-55520c4b45d1` | `V_0_15_0` | Creates the five keystore tables. `down` does nothing. | wallet | [`keystore/db/migrations/initial_setup.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/initial_setup.rs#L7) |
| `mnemonic_backup_confirmation` | `f22680bc-a601-466f-b0d2-9328fe7c7298` | keystore `initial_setup` | Adds `backup_confirmed INTEGER NOT NULL DEFAULT FALSE`, so phrases stored earlier become unconfirmed. `down` drops the column (test: [`the_column_is_added_and_removed_again`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/mnemonic_backup_confirmation.rs#L84)). | wallet | [`keystore/db/migrations/mnemonic_backup_confirmation.rs` § `MIGRATION_ID`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/mnemonic_backup_confirmation.rs#L9) |

## Raw SQL against upstream tables

Two RPC implementations issue direct SQL against upstream objects: five read
statements, three in `z_viewtransaction` and two in `z_listtransactions`:

| Query | Objects | Caller | Source |
|---|---|---|---|
| Output, account and address of a received note with a given nullifier | `{pool}_received_notes`, `transactions`, `accounts`, `addresses` | `z_viewtransaction` | [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `output_with_nullifier`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L496) |
| Recipient address of a sent output, looked up by (`transaction_id`, `output_pool`, `output_index`), which is [unique in `sent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1043) | `sent_notes`, `transactions` | `z_viewtransaction` | [`view_transaction.rs` § `sent_to_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L542) |
| Balance delta per account of a transaction [wallet build] | `v_transactions` | `z_viewtransaction` | [`view_transaction.rs` § `v_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1057) |
| Filtered, paged transaction list, and the outputs of each transaction (two statements). `v_transactions` supplies the note counts and the block time | `v_transactions`, `v_tx_outputs` | `z_listtransactions` | [`zallet-core/src/components/json_rpc/methods/list_transactions.rs` § `query_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L232) |

`z_listtransactions` runs its queries inside `with_raw_mut` and an explicit
`conn.transaction()`, so the list and its outputs come from one snapshot and
the call holds the write lock
([`list_transactions.rs` § `with_raw_mut`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L365)).
The first two queries name internal tables, while the remaining three
statements use the two public [views](#views).

## Atomicity

The numbered columns of the matrix below are the four questions of the
repository's
[Database Write Atomicity policy](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L275).

### Primitives

| Primitive | Scope | Source |
|---|---|---|
| `WalletDb::transactionally(f)` | Several wallet operations. Reached through `with_mut(|mut db| db.transactionally(..))`; `DbConnection` exposes no wrapper. | [`src/lib.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L773) |
| `WalletDb::transactionally_with_extension(f)` | As above, together with writes to `ext_zallet_*` tables through an `ExtensionTransaction`, under its [authorization policy](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509). | [`src/lib.rs` § `transactionally_with_extension`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L825) |
| `conn.transaction()` on `with_raw_mut` | For writes confined to `ext_zallet_*` tables. | [`keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482) |
| Upstream `WalletWrite` method | The `WalletWrite` implementation for a `WalletDb` on a plain connection wraps each method (account creation and import, `put_blocks`, `store_decrypted_tx`, `store_transactions_to_be_sent`, `truncate_to_height`, address reservation) in its own `transactionally`; `rewind_to_chain_state` opens and commits an explicit transaction of its own instead ([`src/lib.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2351)). Two such calls are two transactions. | [`src/lib.rs` § `create_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2147) |

Asynchronous work (key encryption, chain queries, birthday lookups) happens
before the transaction opens. A check made then whose staleness would
invalidate the write is
repeated inside it; `z_importkey` repeats the account-existence check and
deliberately leaves its other preliminary reads as independent snapshots
([`zallet-core/src/components/json_rpc/methods/import_key.rs` § `chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L109)).
The upstream implementations take no savepoint per method: inside a closure,
an error that is caught and discarded leaves the partial writes of the failed
call in the transaction, and they commit if the closure then returns `Ok`.
[`AGENTS.md`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#which-primitive-to-use) therefore requires `?` on every
fallible call in the closure.

![Sequence of z_importkey: separate pooled handles for the chain-height read, the account lookup and the final write; the key is encrypted and the birthday resolved before the transaction; the account import and the key upsert run inside one SQLite transaction that commits or rolls back as a unit; reload_keys follows only a successful commit.](../diagrams/a7-atomic-write.svg)

*Figure A7-10. The atomic write of `z_importkey`. The two preliminary reads
and the final write each use their own pooled handle, because the key
encryption between them acquires one through the keystore. Omits argument
validation, error mapping and the derivation of the viewing key.*

### Multi-write operations in Zallet

The single-write operations are `encrypt_and_store_mnemonic` (behind
`generate-mnemonic` and `import-mnemonic`) and `confirm_backup`.

| Operation | 1. Writes | 2. Must land together | Primitive | 3. Retry after partial commit | 4. One-sided read paths |
|---|---|---|---|---|---|
| `Database::open` | All pending migrations (one transaction each), then the version row | The version row must follow the migrations | Separate | See [Opening the database](#opening-the-database): recoverable for an existing database, refused after an interrupted first initialization | none |
| `initialize_recipients` (`init-wallet-encryption`) | `COUNT` guard, then one insert per recipient | Yes: the guard is one-shot | One `conn.transaction()` holding the guard | Nothing committed: retry works. After success: "already initialized" | none |
| `z_getnewaccount` | `create_account` (account and address rows, scan-queue and tree changes) | Yes | One `transactionally` with the scanned-height check ([`get_new_account.rs` § `create_account_below_scanned_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L82)) | Atomic. A retry after a lost response creates another account at the next index | `reload_keys` after commit; if the sync engine has stopped, the account is not scanned until restart |
| `z_recoveraccounts` | One `import_account_hd` per entry | Each account alone is valid | One transaction per account ([`recover_accounts.rs` § `import_account_hd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L126)) | A failure at entry j of the write loop leaves the earlier entries committed; repeating the list fails with `AccountCollision` on the first of them ([Account creation and key import](keystore.md#account-creation-and-key-import)) | The error path skips `reload_keys`; the committed accounts enter the [batch decryptor](../glossary.md#batch-decryptor) at its next reload or restart (derived from source) |
| `z_importkey` | Account import (several rows) and the key upsert | Yes: an account without its key, or a key without its account | One `transactionally_with_extension` ([`import_key.rs` § `transactionally_with_extension`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L193)) | Idempotent: a re-import finds the account and upserts the key again | `z_exportkey` reads the keystore table, scanning reads the account; both commit together |
| `z_importviewingkey` | `import_account_ufvk` | Yes | One upstream transaction ([`import_viewing_key.rs` § `import_account_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L155)) | An existing view-only account returns success unchanged | `reload_keys` is not called. The batch decryptor loads every account's viewing key at each reload, so the account is scanned after the next reload requested by another operation, or after restart ([`sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467)) |
| `z_importaddress`, `import-address` [`transparent-key-import`] | Address import, which also reconciles already stored transparent observations and can upgrade an existing address row; then, when rescan is enabled, `rewind_to_chain_state` | No: the import alone is valid but its earlier history may be unscanned | Two transactions; the rewind runs only when the RPC's `rescan` is `true` (the default) or the command has no `--no-rescan` ([`z_import_address.rs` § `rewind_to_chain_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L99)) | The rewind can fail after the import committed. A re-import with rescan enabled rewinds the whole wallet again | none |
| `store_encrypted_standalone_transparent_keys` [`zcashd-import`] | One insert per key | Batch | One `conn.transaction()` | `ON CONFLICT DO NOTHING`: idempotent | see [zcashd migration](zcashd-migration.md) |
| `DbConnection::import_standalone_transparent_pubkeys` (inherent) [`zcashd-import`] | One import per public key | Batch | One `transactionally` ([`connection.rs` § `import_standalone_transparent_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L278)). The `WalletWrite` method of the same name, if dispatched through the trait on `DbConnection`, commits one transaction per key | Idempotent | see [zcashd migration](zcashd-migration.md) |
| `z_sendmany`, `z_sendfromaccount`, `z_shieldcoinbase` | Address reservations when the proposal has transparent change or ephemeral outputs; then all transactions of the proposal | Transactions of one proposal: yes; reservations: no | Each reservation its own transaction; one `store_transactions_to_be_sent` for all transactions ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `store_transactions_to_be_sent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2251)) | The store commits before verification and broadcast, so a later failure leaves the transactions stored and their inputs excluded while they are unexpired; reservations stay ([Storing and broadcasting](transaction-construction.md#storing-and-broadcasting)) | The node's mempool and the wallet differ until expiry or mining; the per-transaction node state is not recorded in the wallet |
| `pczt_extract` | For a PCZT carrying the wallet's proposal metadata: one `store_transactions_to_be_sent` of the extracted transaction, which marks its inputs pending-spent; otherwise none | Yes | One upstream transaction ([`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `extract_and_store_transaction_from_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L121); [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `store_transactions_to_be_sent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L5604)) | A read-back or serialization error after the store does not undo it ([Storing and broadcasting](transaction-construction.md#storing-and-broadcasting)) | none |
| Sync: `put_blocks` | All rows of a batch of blocks | Yes | One upstream transaction per batch | A same-chain replay enriches or preserves rows; a batch that conflicts with a stored block fails until a rewind | none |
| `truncate_to_height` (sync, `repair truncate-wallet`) | Statements of [`truncate_to_height`](#truncate_to_height) | Yes | One upstream transaction | Repeatable | none |
| `migrate-zcashd-wallet` | Keystore writes, one import transaction, three post-import steps | Partly | Several | The three post-import steps all run even when one fails, so an error can leave committed work behind ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `finish_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L563)); [Failure and retry](zcashd-migration.md#failure-and-retry) gives the outcome of a rerun | See [zcashd migration](zcashd-migration.md#atomicity) |

Upstream tests cover a repeated `import_account_hd`
([`src/lib.rs` § `import_account_hd_1_then_conflicts`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L5405)),
the rollback of `transactionally_with_extension`
([`src/lib.rs` § `transactionally_with_extension_rolls_back_on_error`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L5073))
and a repeated public key import
([`src/wallet/transparent.rs` § `import_standalone_transparent_pubkey_returns_rows_inserted`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L7112)).

Source for the reservations of the send row:
[`src/lib.rs` § `reserve_next_n_ephemeral_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2377).
[End-to-end traces](end-to-end-traces.md) follows several of these operations
across components.

## State inventory

One row per piece of state in a running Zallet with the Zebra backend.
"Reorganization" is the sync engine's rewind to the [fork point](../glossary.md#fork-point) through
`truncate_to_height`; "restart" is a clean stop and `zallet start`;
`repair truncate-wallet` runs with the wallet stopped (it takes the
datadir lock) and opens the database through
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
| [Sync status](../glossary.md#sync-status) | `SyncSignals` behind `SyncStatusWriter` | volatile | `recovering` set until the tip is reached | starts `CatchingUp` at tip 0, even for a wallet that was `Recovering` | n/a |
| [Sync boundary](../glossary.md#sync-boundary) | `current_boundary: Arc<AtomicU32>` in `WalletSync::spawn` | volatile | not lowered | recomputed as tip − 100 | n/a |
| Tree recovery progress | `TreeRecovery` in [steady-state sync](../glossary.md#steady-state-sync) | volatile | advanced on a [tree divergence](../glossary.md#tree-divergence) | reset | n/a |
| Decryptor keys | running decryptor engine of the upstream [batch decryptor](../glossary.md#batch-decryptor); `WalletDecryptorHandle` is the sender to its request queue | volatile | unchanged | reloaded from every account's viewing keys at start and at each reload request | n/a |
| Proving key caches | `PerCircuitVersion` statics and separate Sapling caches in `pczt_common` | volatile | unchanged | lost; refilled by the [warm-up](transaction-construction.md#building-and-proving) or on first use | n/a |
| Authorized users | `AuthorizationLayer` | volatile | unchanged | rebuilt from configuration and the new cookie when RPC is enabled | n/a |
| Chain reader and pinned views | `ZebraChain`; each `ZebraChainView` | volatile | the live reader follows the node; [Snapshots and height resolution](chain-interface.md#snapshots-and-height-resolution) gives what a pinned view returns for replaced blocks | rebuilt | not built |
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
[Backup](operations-and-diagnosis.md#backup) and
[Restore as implemented](operations-and-diagnosis.md#restore-as-implemented)
give the state that a backup covers and that a restore needs.

## Open questions

- `missing_legacy_version_is_rejected` tests the refusal of a file without a
  version row, as an interrupted first initialization leaves, but no test
  injects the interruption.
- Whether the empty `select_spendable_pq_outputs` of `DbConnection` is
  intended is not recorded.

## References

- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`schemerz`](../references.md#schemerz)
- [`rusqlite`](../references.md#rusqlite)
- [`shardtree`](../references.md#shardtree)
- [ZIP 315](../references.md#zip-315)
- [ZIP 318](../references.md#zip-318)
- [ZIP 333](../references.md#zip-333)
