use std::{collections::HashSet, fmt};

use abscissa_core::tracing::info;
use rand::{rand_core::UnwrapErr, rngs::SysRng};
use rusqlite::{OptionalExtension, named_params};
use schemerz_rusqlite::RusqliteMigration;
use semver::Version;
use tokio::fs;

use zcash_client_sqlite::{
    WalletDb,
    util::SystemClock,
    wallet::init::{WalletMigrationError, WalletMigrator},
};
use zcash_protocol::consensus::{self, NetworkType, Parameters};

use crate::{
    config::ZalletConfig,
    error::{Error, ErrorKind},
    fl,
    network::Network,
};

#[cfg(zallet_build = "wallet")]
use super::keystore;

mod connection;
pub(crate) use connection::{DbConnection, WalletRng};

mod ext;

#[cfg(zallet_build = "wallet")]
mod unspent_notes;
#[cfg(zallet_build = "wallet")]
pub(crate) use unspent_notes::NoteRecipient;

#[cfg(test)]
mod tests;

/// Creates an index on the height at which a transaction was mined.
///
/// `zcash_client_sqlite` updates the transactions at the height of each block that it stores.
/// It has no index for this, so without ours it reads the complete table for each block, and
/// the time to sync grows with the product of the blocks and the transactions.
///
/// This runs each time the wallet is opened, and is not a migration. A migration of
/// `zcash_client_sqlite` that replaces the table also removes the index, and the next start
/// then creates it again.
const CREATE_MINED_HEIGHT_INDEX: &str = "CREATE INDEX IF NOT EXISTS
    ext_zallet_transactions_mined_height ON transactions (mined_height)";

/// Creates an index on the mined transactions that the wallet does not have the data of, for
/// `DbConnection::unrequested_transactions`. The index is small, because the wallet gets the data
/// of each transaction soon after it finds the transaction.
///
/// This is not a migration, for the same reason as [`CREATE_MINED_HEIGHT_INDEX`].
const CREATE_WITHOUT_DATA_INDEX: &str = "CREATE INDEX IF NOT EXISTS
    ext_zallet_transactions_without_data ON transactions (mined_height) WHERE raw IS NULL";

pub(crate) type DbHandle = deadpool::managed::Object<connection::WalletManager>;

// Old databases are accepted only if the last recorded Zallet version is at
// least the oldest release whose wallet database this binary accepts.
//
// Bumped to 0.1.0-alpha.4 because the Zaino chain indexer then embedded in Zallet
// made a backwards-incompatible change to its database format
// (zingolabs/zaino#914), pulled in by that release. Wallet databases last
// touched by 0.1.0-alpha.3 or earlier must be recreated from scratch. See
// zcash/zallet#394.
const MIN_COMPATIBLE_ZALLET_VERSION: &str = "0.1.0-alpha.4";

/// Returns the full list of migrations defined in Zallet, to be applied alongside the
/// migrations internal to `zcash_client_sqlite`.
fn all_external_migrations(
    network_type: NetworkType,
) -> Vec<Box<dyn RusqliteMigration<Error = WalletMigrationError>>> {
    let migrations = ext::migrations::all(network_type);

    #[cfg(zallet_build = "wallet")]
    let migrations = migrations.chain(keystore::db::migrations::all());

    migrations.collect()
}

#[derive(Clone)]
pub(crate) struct Database {
    db_data_pool: connection::WalletPool,
}

impl fmt::Debug for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    pub(crate) async fn open(config: &ZalletConfig) -> Result<Self, Error> {
        let path = config.wallet_db_path();
        // `database.max_connections` overrides the automatic sizing when set; otherwise
        // the pool is sized by the production policy (see `connection::pool`). The
        // override is taken literally, so a value at or below the connections sync
        // retains will starve foreground operations (documented on the config field),
        // and is what lets the saturated-pool regression tests force a small pool.
        let max_connections = config.database.max_connections;

        // A zero-length file is not yet a SQLite database (SQLite initializes it
        // on first write), so treat it like a missing one.
        let db_exists = match fs::metadata(&path).await {
            Ok(meta) => meta.len() > 0,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(ErrorKind::Init.context(e).into()),
        };

        // Keep the wallet database private to the owner. This must happen before
        // SQLite opens it: on Unix, SQLite creates its journal files (which contain
        // database content) with the database file's permissions. A missing
        // database is created up front so it never exists with wider permissions,
        // and an existing one is tightened in case it predates this restriction.
        crate::fs::create_or_restrict_private_file(&path).map_err(|e| {
            ErrorKind::Init.context(fl!(
                "err-init-failed-to-restrict-permissions",
                path = path.display().to_string(),
                error = e.to_string(),
            ))
        })?;

        let params = config.consensus.network()?;
        let db_data_pool = match max_connections {
            None => connection::pool(&path, params)?,
            Some(max_size) => connection::pool_with_size(&path, params, max_size)?,
        };

        let database = Self { db_data_pool };

        let handle = database.handle().await?;

        if db_exists {
            // Verify that the database matches the configured network type and was
            // last opened by a compatible alpha before we make any changes (including
            // migrations, some of which make use of the network params), to avoid
            // leaving the database in an inconsistent state. We can assume the network
            // metadata table is present, as it's added by the initial migrations.
            handle.with_raw(|conn, _| verify_existing_database(conn, config, &path))?;

            info!("Applying latest database migrations");
        } else {
            info!("Creating empty database");
        }

        // Initialize the database before we go any further.
        handle.with_mut(|mut db_data| {
            match WalletMigrator::new()
                .with_external_migrations(all_external_migrations(db_data.params().network_type()))
                .init_or_migrate(&mut db_data)
            {
                Ok(()) => Ok(()),
                // TODO: KeyStore depends on Database, but we haven't finished
                // initializing both yet. We might need to write logic to either
                // defer initialization until later, or expose enough of the
                // keystore read logic to let us parse the keystore database here
                // before the KeyStore component is initialized.
                //       https://github.com/zcash/zallet/issues/18
                // TODO: Support multi-seed or seed-absent migrations.
                //       https://github.com/zcash/librustzcash/issues/1284
                Err(schemerz::MigratorError::Migration {
                    error: WalletMigrationError::SeedRequired,
                    ..
                }) => Err(ErrorKind::Init.context("TODO: Support seed-required migrations")),
                Err(e) => Err(ErrorKind::Init.context(e)),
            }?;

            Ok::<(), Error>(())
        })?;

        handle.with_raw_mut(|conn, _| {
            conn.execute(CREATE_MINED_HEIGHT_INDEX, [])
                .and_then(|_| conn.execute(CREATE_WITHOUT_DATA_INDEX, []))
                .map_err(|e| ErrorKind::Init.context(e))
        })?;

        let now = ::time::OffsetDateTime::now_utc();

        // Record that we migrated the database using this Zallet version. We don't have
        // an easy way to detect whether any migrations actually ran, so we check whether
        // the most recent entry matches the current version tuple, and only record an
        // entry if it doesn't.
        handle.with_raw_mut(|conn, _| {
            #[allow(clippy::const_is_empty)]
            let (git_revision, clean) = (!crate::build::COMMIT_HASH.is_empty())
                .then_some((crate::build::COMMIT_HASH, crate::build::GIT_CLEAN))
                .unzip();

            match conn
                .query_row(
                    "SELECT version, git_revision, clean
                    FROM ext_zallet_db_version_metadata
                    ORDER BY rowid DESC
                    LIMIT 1",
                    [],
                    |row| {
                        Ok(
                            row.get::<_, String>("version")? == crate::build::PKG_VERSION
                                && row.get::<_, Option<String>>("git_revision")?.as_deref()
                                    == git_revision
                                && row.get::<_, Option<bool>>("clean")? == clean,
                        )
                    },
                )
                .optional()
                .map_err(|e| ErrorKind::Init.context(e))?
            {
                Some(true) => (),
                None | Some(false) => {
                    conn.execute(
                        "INSERT INTO ext_zallet_db_version_metadata
                        VALUES (:version, :git_revision, :clean, :migrated)",
                        named_params! {
                            ":version": crate::build::PKG_VERSION,
                            ":git_revision": git_revision,
                            ":clean": clean,
                            ":migrated": now,
                        },
                    )
                    .map_err(|e| ErrorKind::Init.context(e))?;
                }
            }

            Ok::<(), Error>(())
        })?;

        Ok(database)
    }

    /// Acquires a database connection from the pool, waiting (without limit) for one to
    /// become available.
    ///
    /// # Deadlock avoidance
    ///
    /// The wallet sync tasks retain
    /// [`sync::LONG_LIVED_SYNC_CONNECTIONS`](crate::components::sync::LONG_LIVED_SYNC_CONNECTIONS)
    /// of the pool's connections for the lifetime of the process, so the remaining
    /// connections must keep circulating. A task that holds a [`DbHandle`] MUST NOT
    /// await anything that acquires another pooled connection: not this method, and not
    /// any [`KeyStore`](crate::components::keystore::KeyStore) method that touches key
    /// material, since those acquire their own connection internally. Instead, stage the
    /// database reads the operation needs, drop the handle, perform the keystore work,
    /// and reacquire a handle for the remaining database work (see zcash/zallet#708).
    ///
    /// This rule is enforced by `clippy::await_holding_invalid_type` (see `clippy.toml`
    /// at the repository root): holding a pooled connection across any await is a
    /// warning unless `#[expect]`ed with a justification.
    ///
    /// One-shot CLI commands are exempt: they run as a single task against an otherwise
    /// idle pool, whose automatic sizing is always at least
    /// [`sync::LONG_LIVED_SYNC_CONNECTIONS`](crate::components::sync::LONG_LIVED_SYNC_CONNECTIONS)
    /// plus `MIN_FOREGROUND_CONNECTIONS` (see `connection::pool`), so a nested
    /// acquisition there cannot exhaust the pool. The `database.max_connections` config
    /// override can shrink the pool below that floor; its documentation warns that such
    /// a value starves wallet operations, and it exists for the saturated-pool
    /// regression tests rather than for deployment.
    pub(crate) async fn handle(&self) -> Result<DbHandle, Error> {
        self.db_data_pool
            .get()
            .await
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    /// Returns the network parameters the wallet database was opened with.
    ///
    /// Reading them never touches the connection pool, so unlike [`Self::handle`] this
    /// cannot block behind other database users.
    pub(crate) fn params(&self) -> &Network {
        self.db_data_pool.manager().params()
    }
}

fn verify_existing_database(
    conn: &rusqlite::Connection,
    config: &ZalletConfig,
    db_path: &std::path::Path,
) -> Result<(), Error> {
    verify_alpha_db_compatibility(conn)?;
    verify_no_unknown_migrations(conn, config.consensus.network)?;
    verify_wallet_network_type(conn, config, db_path)
}

fn verify_wallet_network_type(
    conn: &rusqlite::Connection,
    config: &ZalletConfig,
    db_path: &std::path::Path,
) -> Result<(), Error> {
    let wallet_network_type = conn
        .query_row(
            "SELECT network_type FROM ext_zallet_db_wallet_metadata",
            [],
            |row| row.get::<_, crate::network::kind::Sql>("network_type"),
        )
        .map_err(|e| ErrorKind::Init.context(e))?;

    if wallet_network_type.0 == config.consensus.network {
        Ok(())
    } else {
        Err(ErrorKind::Init
            .context(fl!(
                "err-init-config-db-mismatch",
                db_path = db_path.display().to_string(),
                db_network_type = crate::network::kind::type_to_str(&wallet_network_type.0),
                config_network_type = crate::network::kind::type_to_str(&config.consensus.network),
            ))
            .into())
    }
}

fn verify_alpha_db_compatibility(conn: &rusqlite::Connection) -> Result<(), Error> {
    let latest_version = latest_recorded_zallet_version(conn)?;
    let latest_version = Version::parse(&latest_version)
        .map_err(|e| invalid_zallet_version_error(&latest_version, e))?;
    let minimum_version = Version::parse(MIN_COMPATIBLE_ZALLET_VERSION)
        .expect("minimum compatible Zallet version is valid SemVer");

    if latest_version >= minimum_version {
        Ok(())
    } else {
        Err(incompatible_alpha_database_error())
    }
}

/// Refuses a database that records migrations this binary doesn't have, which means a
/// newer release wrote it. The migrator would skip them and run against a schema that
/// this binary wasn't built for.
fn verify_no_unknown_migrations(
    conn: &rusqlite::Connection,
    network_type: NetworkType,
) -> Result<(), Error> {
    let known = known_migration_ids(network_type)?;
    let applied = applied_migration_ids(conn)?;

    if applied.is_subset(&known) {
        Ok(())
    } else {
        Err(ErrorKind::Init
            .context(fl!(
                "err-init-db-newer-version",
                version = latest_recorded_zallet_version(conn)?,
            ))
            .into())
    }
}

/// Returns the IDs of every migration this binary applies.
///
/// `zcash_client_sqlite` doesn't expose its own list, so this migrates an empty
/// in-memory database and reads back what was recorded.
fn known_migration_ids(network_type: NetworkType) -> Result<HashSet<Vec<u8>>, Error> {
    let mut conn =
        rusqlite::Connection::open_in_memory().map_err(|e| ErrorKind::Init.context(e))?;
    // Migration IDs depend only on the network type, not on the exact network.
    let params = match network_type {
        NetworkType::Main => Network::Consensus(consensus::Network::MainNetwork),
        _ => Network::Consensus(consensus::Network::TestNetwork),
    };
    let mut db_data = WalletDb::from_connection(&mut conn, params, SystemClock, UnwrapErr(SysRng));
    WalletMigrator::new()
        .with_external_migrations(all_external_migrations(network_type))
        .init_or_migrate(&mut db_data)
        .map_err(|e| ErrorKind::Init.context(e))?;

    applied_migration_ids(&conn)
}

fn applied_migration_ids(conn: &rusqlite::Connection) -> Result<HashSet<Vec<u8>>, Error> {
    conn.prepare("SELECT id FROM schemer_migrations")
        .and_then(|mut stmt| stmt.query_map([], |row| row.get(0))?.collect())
        .map_err(|e| ErrorKind::Init.context(e).into())
}

fn latest_recorded_zallet_version(conn: &rusqlite::Connection) -> Result<String, Error> {
    conn.query_row(
        "SELECT version
         FROM ext_zallet_db_version_metadata
         ORDER BY rowid DESC
         LIMIT 1",
        [],
        |row| row.get("version"),
    )
    .optional()
    .map_err(|_| incompatible_alpha_database_error())?
    .ok_or_else(incompatible_alpha_database_error)
}

fn incompatible_alpha_database_error() -> Error {
    ErrorKind::Init
        .context(fl!("err-init-db-incompatible-alpha"))
        .into()
}

fn invalid_zallet_version_error(version: &str, err: semver::Error) -> Error {
    ErrorKind::Init
        .context(fl!(
            "err-init-db-invalid-zallet-version",
            version = version,
            err = err.to_string(),
        ))
        .into()
}
