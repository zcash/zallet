use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::io;
use std::path::{Path, PathBuf};

use abscissa_core::Runnable;

use bip0039::{Count, English, Mnemonic};
use rand::{Rng, rand_core::UnwrapErr, rngs::SysRng};
use secp256k1::PublicKey;
use secrecy::{SecretVec, Zeroize};
use transparent::address::TransparentAddress;
use zcash_client_backend::data_api::{
    Account as _, AccountSource, WalletRead, WalletWrite as _, chain::ChainState,
};
use zcash_client_backend::wallet::{
    Exposure, TransparentAddressMetadata, TransparentAddressSource,
};
use zcash_client_sqlite::error::SqliteClientError;
use zcash_client_sqlite::zewif::{
    AccountSkipReason, DiscardSecrets, SecretSink, SkippedAccount, SkippedTransparentKey,
    TransparentKeySkipReason, ZewifImportError, ZewifImportReport,
};
use zcash_keys::{address::TransparentReceiver, encoding::AddressCodec};
use zcash_primitives::block::BlockHash;
use zcash_protocol::consensus::{BlockHeight, H0, NetworkType, Parameters, UPGRADES_IN_ORDER};
use zewif_zcashd::{
    BDBDump, BdbDumpError, EncryptedKeyPolicy, ParseOptions, ZcashdDump, ZcashdParser,
    ZcashdWallet, parser::ParseError,
};
use zip32::fingerprint::SeedFingerprint;

use crate::{
    cli::MigrateZcashdWalletCmd,
    components::{
        chain::{Chain, ChainError, ChainFactory, ChainView},
        database::{Database, DbHandle},
        keystore::{
            KeyStore,
            zewif::{KeyStoreSecretSink, SecretSinkError, decode_seed_fingerprint},
        },
    },
    error::{Error, ErrorKind},
    fl,
    prelude::*,
};

use super::{AsyncRunnable, migrate_zcash_conf};

/// The ZIP 32 account identifier of the zcashd account used for maintaining legacy
/// `getnewaddress` and `z_getnewaddress` semantics after the zcashd v4.7.0 upgrade to
/// support using mnemonic-sourced HD derivation for all addresses in the wallet.
pub const ZCASHD_LEGACY_ACCOUNT_INDEX: u32 = 0x7FFFFFFF;
/// The key-source string with which `zewif-zcashd` labels the synthesized legacy
/// account, and with which the previous migration implementation labeled accounts
/// containing imported key material.
pub const ZCASHD_LEGACY_SOURCE: &str = "zcashd_legacy";
/// The key-source string with which `zewif-zcashd` labels accounts derived from the
/// mnemonic HD seed used for key derivation after the zcashd v4.7.0 upgrade.
pub const ZCASHD_MNEMONIC_SOURCE: &str = "zcashd_mnemonic";

impl MigrateZcashdWalletCmd {
    /// Runs the zcashd-wallet migration against the chain backend produced by
    /// `factory`.
    pub(crate) async fn run_with<F: ChainFactory>(&self, factory: &F) -> Result<(), Error> {
        let config = APP.config();

        // Hold the data directory lock for the whole migration. This command writes
        // accounts, transparent key material and exposure information into the same
        // wallet database that `zallet start` uses, so running the two concurrently
        // would interleave writes into a wallet neither had exclusive use of.
        let _lock = config.lock_datadir()?;

        if !self.this_is_beta_code_and_you_will_need_to_redo_the_migration_later {
            return Err(ErrorKind::Generic.context(fl!("migrate-beta-code")).into());
        }

        // Start monitoring the chain (skip if --no-scan).
        let (chain, _chain_indexer_task_handle) = if self.no_scan {
            (None, None)
        } else {
            let (c, h) = factory.build(&config).await?;
            (Some(c), Some(h))
        };
        let db = Database::open(&config).await?;
        let keystore = KeyStore::new(&config, db.clone())?;

        info!("Dumping zcashd wallet");
        let wallet = self.dump_wallet(config.consensus.network)?;
        info!("Wallet dumped");

        Self::migrate_zcashd_wallet(
            db,
            keystore,
            chain,
            wallet,
            self.allow_multiple_wallet_imports,
            self.allow_partial_import,
        )
        .await?;

        Ok(())
    }
}

impl AsyncRunnable for MigrateZcashdWalletCmd {
    async fn run(&self) -> Result<(), Error> {
        crate::application::chain_runtime()
            .run_migrate_zcashd_wallet(self)
            .await
    }
}

/// Installed packages keep libexec beside bin. A portable archive keeps it
/// beside the backend itself, even if unpacked into a directory named bin.
fn bundled_db_dump_prefix(exe: &Path) -> io::Result<PathBuf> {
    let dir = exe
        .parent()
        .filter(|dir| dir.is_absolute())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let prefix = if let Some(prefix) = dir.parent()
        && dir.ends_with("bin")
        && (prefix == Path::new("/usr")
            || prefix == Path::new("/usr/local")
            || prefix.parent() == Some(Path::new("/nix/store")))
    {
        prefix
    } else {
        dir
    };
    Ok(prefix.to_path_buf())
}

/// The `db_dump` utility that the migration runs.
#[derive(Debug, PartialEq, Eq)]
enum DbDumpSource {
    /// The utility at this path: the explicit installation, or the bundle.
    Path(PathBuf),
    /// The lookup of ZeWIF: the build-time path, then `PATH`.
    ZewifLookup {
        /// The bundle path that is absent. `None` on a platform with no bundle.
        absent_bundle: Option<PathBuf>,
    },
}

/// Only a missing bundle permits ZeWIF's build-time path and PATH lookup.
/// An explicit installation is authoritative even if its helper is missing.
fn db_dump_path(
    install_dir: Option<&Path>,
    current_exe: impl FnOnce() -> io::Result<PathBuf>,
) -> Result<DbDumpSource, MigrateError> {
    let lookup_error = |path: &Path, error| MigrateError::DbDumpLookup {
        path: path.to_path_buf(),
        error,
    };
    let entry_type = |path: &Path| match path.symlink_metadata() {
        Ok(entry) => Ok(Some(entry.file_type())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(lookup_error(path, e)),
    };

    let path = match install_dir {
        Some(dir) => dir.join("zcutil").join("bin").join("db_dump"),
        None if cfg!(target_os = "linux") => {
            let mut dir = current_exe()
                .and_then(|exe| bundled_db_dump_prefix(&exe))
                .map_err(MigrateError::BackendLocation)?;
            let helper = dir.join("libexec").join("zallet").join("db_dump");
            // A lookup of the leaf alone would mistake a dangling directory
            // symlink for an absent helper. Check each bundle directory first.
            for name in ["libexec", "zallet"] {
                dir.push(name);
                let Some(entry) = entry_type(&dir)? else {
                    return Ok(DbDumpSource::ZewifLookup {
                        absent_bundle: Some(helper),
                    });
                };
                if entry.is_symlink() {
                    dir.metadata().map_err(|e| lookup_error(&dir, e))?;
                }
            }
            helper
        }
        None => {
            return Ok(DbDumpSource::ZewifLookup {
                absent_bundle: None,
            });
        }
    };

    // Let ZeWIF report execution errors even for a dangling helper symlink.
    match entry_type(&path)? {
        Some(_) => Ok(DbDumpSource::Path(path)),
        None if install_dir.is_some() => Err(MigrateError::DbDumpNotInInstallDir(path)),
        None => Ok(DbDumpSource::ZewifLookup {
            absent_bundle: Some(path),
        }),
    }
}

fn db_dump_error(
    error: BdbDumpError,
    wallet_path: &Path,
    on_path: impl FnOnce(&Path) -> bool,
) -> MigrateError {
    // Even ENOENT can mean the executable exists but its interpreter is missing.
    if let BdbDumpError::DbDumpExec {
        db_dump_path,
        source,
        ..
    } = &error
        && db_dump_path == Path::new("db_dump")
        && source.kind() == io::ErrorKind::NotFound
        && !on_path(db_dump_path)
    {
        return MigrateError::DbDumpNotFound;
    }

    MigrateError::Zewif {
        error_type: ZewifError::BdbDump,
        wallet_path: wallet_path.to_path_buf(),
        error: error.into(),
    }
}

/// Collects the records of a `wallet.dat` dump. A database key that cannot be parsed
/// is an error unless `allow_warnings` is set, in which case it is reported and skipped.
fn collect_records(db_dump: &BDBDump, allow_warnings: bool) -> Result<ZcashdDump, ParseError> {
    ZcashdDump::from_bdb_dump(db_dump, !allow_warnings)
}

impl MigrateZcashdWalletCmd {
    fn dump_wallet(&self, network_type: NetworkType) -> Result<ZcashdWallet, MigrateError> {
        let wallet_path = if self.path.is_relative() {
            if let Some(datadir) = self.zcashd_datadir.as_ref() {
                datadir.join(&self.path)
            } else {
                migrate_zcash_conf::zcashd_default_data_dir()
                    .ok_or(MigrateError::Wrapped(ErrorKind::Generic.into()))?
                    .join(&self.path)
            }
        } else {
            self.path.to_path_buf()
        };

        let db_dump =
            match db_dump_path(self.zcashd_install_dir.as_deref(), std::env::current_exe)? {
                DbDumpSource::Path(path) => BDBDump::from_file_with_path(&path, &wallet_path),
                DbDumpSource::ZewifLookup { absent_bundle } => {
                    // ZeWIF does not report the utility that it runs. Name the
                    // absent bundle, so that the fallback is visible.
                    if let Some(path) = absent_bundle {
                        warn!(
                            "No bundled db_dump utility at '{}'. Zallet uses the db_dump \
                             from its build if that file is present, and otherwise the \
                             db_dump on the system `PATH`.",
                            path.display(),
                        );
                    }
                    BDBDump::from_file(&wallet_path)
                }
            }
            .map_err(|e| db_dump_error(e, &wallet_path, |path| which::which(path).is_ok()))?;

        let zcashd_dump =
            collect_records(&db_dump, self.allow_warnings).map_err(|e| MigrateError::Zewif {
                error_type: ZewifError::ZcashdDump,
                wallet_path: wallet_path.clone(),
                error: e.into(),
            })?;

        // A pre-Sapling wallet (zcashd < 5.0.0) has no `networkinfo` record;
        // the parser requires a fallback network to identify its chain. For
        // regtest, supply the wallet database's configured network. Mainnet
        // and testnet wallets carry `networkinfo` from zcashd 2.0.0 onwards,
        // so no fallback is needed for them, but supplying one is harmless
        // (the wallet's own `networkinfo` record is authoritative when present).
        let fallback_network = match network_type {
            NetworkType::Regtest => Some(zewif::Network::Regtest(zewif::RegtestParams::default())),
            NetworkType::Main | NetworkType::Test => None,
        };

        let base_options = ParseOptions::new().strict(!self.allow_warnings);
        let base_options = if let Some(net) = fallback_network.clone() {
            base_options.fallback_network(net)
        } else {
            base_options
        };

        let parse_result = match ZcashdParser::parse_dump_with_options(&zcashd_dump, base_options) {
            // The wallet's key material is encrypted; interactively request the wallet
            // passphrase and retry.
            Err(zewif_zcashd::Error::EncryptedWalletRequiresPassphrase) => {
                let mut attempts = 0;
                loop {
                    let passphrase =
                        rpassword::prompt_password(fl!("cmd-migrate-wallet-passphrase-prompt"))
                            .map_err(|e| ErrorKind::Generic.context(e))?;
                    attempts += 1;
                    let mut options = ParseOptions::new()
                        .strict(!self.allow_warnings)
                        .encrypted_key_policy(EncryptedKeyPolicy::Decrypt(SecretVec::new(
                            passphrase.into_bytes(),
                        )));
                    if let Some(net) = fallback_network.clone() {
                        options = options.fallback_network(net);
                    }
                    match ZcashdParser::parse_dump_with_options(&zcashd_dump, options) {
                        Err(zewif_zcashd::Error::WrongWalletPassphrase) if attempts < 3 => {
                            eprintln!("{}", fl!("cmd-migrate-wallet-passphrase-wrong"));
                        }
                        result => break result,
                    }
                }
            }
            result => result,
        };
        let (zcashd_wallet, _unparsed_keys) = parse_result.map_err(|e| MigrateError::Zewif {
            error_type: ZewifError::ZcashdDump,
            wallet_path,
            error: e.into(),
        })?;

        Ok(zcashd_wallet)
    }

    fn check_network(
        zewif_network: &zewif::Network,
        network_type: NetworkType,
    ) -> Result<(), MigrateError> {
        match (zewif_network, network_type) {
            (zewif::Network::Mainnet, NetworkType::Main) => Ok(()),
            (zewif::Network::Testnet, NetworkType::Test) => Ok(()),
            // The ZeWIF export derives the document's regtest activation schedule
            // from the wallet database's configured parameters (see
            // `derive_regtest_activations`), so the two agree by construction.
            (zewif::Network::Regtest(_), NetworkType::Regtest) => Ok(()),
            (wallet_network, db_network) => Err(MigrateError::NetworkMismatch {
                wallet_network: wallet_network.clone(),
                db_network,
            }),
        }
    }

    #[expect(
        clippy::await_holding_invalid_type,
        reason = "one-shot CLI command: the only task on an otherwise idle pool, which \
                  automatic sizing keeps large enough that a nested acquisition cannot \
                  exhaust it (see `Database::handle`)"
    )]
    async fn migrate_zcashd_wallet<C: Chain>(
        db: Database,
        keystore: KeyStore,
        chain: Option<C>,
        wallet: ZcashdWallet,
        allow_multiple_wallet_imports: bool,
        allow_partial_import: bool,
    ) -> Result<(), MigrateError> {
        let mut db_data = db.handle().await?;
        let network_params = *db_data.params();
        Self::check_network(wallet.network(), network_params.network_type())?;

        // Obtain information about the current state of the chain, so that we can set
        // the recovery height properly.
        let (chain_view, chain_tip) = if let Some(chain) = &chain {
            let chain_view = chain.snapshot().await?;
            let tip = chain_view.tip().await?;
            // A chain tip at height zero means the chain consists of only the genesis
            // block, and contains no usable tree state.
            let tip_height = (tip.height() > BlockHeight::from_u32(0)).then_some(tip.height());
            (Some(chain_view), tip_height)
        } else {
            info!("No-scan mode: skipping chain scanning");
            (None, None)
        };
        // The export height records the chain tip at export time. Without a chain
        // backend, approximate it with the wallet's maximum transaction expiry height
        // (expiry heights are near the height at which a transaction was created).
        let export_height = chain_tip
            .or_else(|| {
                wallet
                    .transactions()
                    .values()
                    .map(|tx| u32::from(tx.transaction().expiry_height()))
                    .filter(|&h| h > 0)
                    .max()
                    .map(BlockHeight::from_u32)
            })
            .unwrap_or(H0);

        // Export the parsed wallet to a ZeWIF document. Everything below operates on
        // the document alone.
        info!("Exporting the zcashd wallet to a ZeWIF document");
        // Mainnet and testnet activation schedules are fixed by the protocol, so
        // only a regtest export needs one supplied.
        let regtest_activations = match network_params.network_type() {
            NetworkType::Regtest => Some(derive_regtest_activations(&network_params)),
            NetworkType::Main | NetworkType::Test => None,
        };
        let mut document = zewif_zcashd::migrate_to_zewif(
            &wallet,
            zewif::BlockHeight::from_u32(u32::from(export_height)),
            regtest_activations,
        )
        .map_err(MigrateError::Export)?;
        drop(wallet);

        info!(
            "Wallet document contains {} transactions",
            document.transactions().len(),
        );

        // The document's mnemonic is the wallet's own, or for a pre-v4.7.0 wallet the
        // one zcashd would have derived from its legacy seed on upgrade. The exporter
        // withholds the latter when the wallet's records name a different seed, so it
        // is not reconstructed here.
        let secret_store = match document.secrets() {
            Some(zewif::Secrets::Plain(store)) => Some(store.clone()),
            Some(zewif::Secrets::Encrypted(_)) => return Err(MigrateError::EncryptedSecrets),
            None => None,
        };
        let mnemonic_fp = secret_store.as_ref().and_then(mnemonic_fingerprint);

        // A wallet with no HD seed material at all (created before zcashd had HD
        // support, holding only standalone keys and watch-only addresses) gives its
        // legacy account no derivation root; the importer would then skip that
        // account and drop every standalone transparent key as unowned. Mint a fresh
        // mnemonic to serve as the account's derivation root, creating a secret
        // store to hold it if the wallet had no secrets at all.
        let minted_seed = mnemonic_fp.is_none() && has_seedless_legacy_account(&document);
        let (secret_store, mnemonic_fp) = if minted_seed {
            let mut store = secret_store.unwrap_or_else(zewif::SecretStore::new);
            let fp = mint_legacy_mnemonic(&mut store);
            (Some(store), Some(fp))
        } else {
            (secret_store, mnemonic_fp)
        };

        // Check whether this wallet (identified by its mnemonic seed fingerprint) has
        // already been imported, and whether additional wallet imports are permitted.
        let existing_zcashd_sourced_accounts = db_data.get_account_ids()?.into_iter().try_fold(
            HashSet::new(),
            |mut found, account_id| {
                let account = db_data
                    .get_account(account_id)?
                    .expect("account exists for just-retrieved id");

                if let AccountSource::Derived {
                    derivation,
                    key_source,
                } = account.source()
                    && matches!(
                        key_source.as_deref(),
                        Some(ZCASHD_MNEMONIC_SOURCE) | Some(ZCASHD_LEGACY_SOURCE)
                    )
                {
                    found.insert(*derivation.seed_fingerprint());
                }

                Ok::<_, SqliteClientError>(found)
            },
        )?;
        check_reimport(
            &existing_zcashd_sourced_accounts,
            mnemonic_fp.as_ref().and_then(decode_seed_fingerprint),
            allow_multiple_wallet_imports,
        )?;

        // Determine the wallet's birthday from the earliest evidence of wallet
        // activity among the document's transactions, un-mined ones included. With
        // a chain backend, resolve the block hashes recorded on the document's
        // transactions to main-chain heights first, and fetch the chain state
        // (including the note commitment tree frontiers) as of the block prior to
        // the birthday; the importer then constructs precise account birthdays
        // with no further chain access. In no-scan mode the estimate stands alone;
        // the importer will schedule a rescan from there.
        let (birthday_chain_state, recover_until) = if let Some(chain_view) = chain_view.as_ref() {
            let mut block_heights = HashMap::new();
            for tx in document.transactions().values() {
                if let Some(position) = tx.block_position() {
                    let block_hash = BlockHash(*position.block_hash().as_bytes());
                    if let Entry::Vacant(entry) = block_heights.entry(block_hash) {
                        // Ignore any blocks that are not in the main chain.
                        if let Some(height) = chain_view.block_height(&block_hash).await? {
                            entry.insert(height);
                        }
                    }
                }
            }
            backfill_mined_heights(&mut document, &block_heights);
            info!(
                "Wallet document references {} mined main-chain blocks",
                block_heights.len(),
            );

            let birthday_height = wallet_birthday(&document, chain_tip);

            // Fetch the tree state corresponding to the last block prior to the
            // wallet's birthday height.
            let treestate_height = birthday_height.saturating_sub(1);
            let chain_state = chain_view.tree_state_as_of(treestate_height).await?.ok_or(
                ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-invalid-chain-data",
                    err = format!("missing tree state for height {treestate_height}")
                )),
            )?;
            info!("Setting the wallet birthday to height {}", birthday_height);

            (Some(to_zewif_chain_state(&chain_state)), chain_tip)
        } else {
            (None, None)
        };
        let no_scan_birthday_estimate = if chain_view.is_none() {
            Some(wallet_birthday(&document, None))
        } else {
            None
        };

        let document = enriched_document(
            &document,
            secret_store,
            mnemonic_fp.as_ref(),
            birthday_chain_state.as_ref(),
            recover_until,
            no_scan_birthday_estimate,
        );

        // Persist all spending material in the keystore before any wallet-database
        // write occurs. This runs outside the wallet database's write lock: the
        // keystore shares that lock, so diverting secrets from within `import_wallet`
        // (which holds the write lock for its whole run) would deadlock.
        let mut sink = KeyStoreSecretSink::new(&keystore, network_params.network_type()).await?;
        let import_result = (|| -> Result<ZewifImportReport, MigrateError> {
            if let Some(zewif::Secrets::Plain(store)) = document.secrets() {
                info!(
                    "Storing {} seeds, {} transparent keys, and {} Sapling keys in the keystore",
                    store.seeds().len(),
                    store.transparent_keys().len(),
                    store.sapling_keys().len(),
                );
                for entry in store.seeds() {
                    sink.store_seed(entry).map_err(MigrateError::SecretSink)?;
                }
                for entry in store.transparent_keys() {
                    sink.store_transparent_key(entry)
                        .map_err(MigrateError::SecretSink)?;
                }
                for entry in store.sapling_keys() {
                    sink.store_sapling_key(entry)
                        .map_err(MigrateError::SecretSink)?;
                }
                for entry in store.sprout_keys() {
                    sink.store_sprout_key(entry)
                        .map_err(MigrateError::SecretSink)?;
                }
                for entry in store.unified_keys() {
                    sink.store_unified_key(entry)
                        .map_err(MigrateError::SecretSink)?;
                }
                if sink.sprout_keys_ignored() > 0 {
                    warn!(
                        "The wallet contains {} Sprout spending keys, which Zallet does not \
                         support; move any Sprout funds using zcashd before migrating.",
                        sink.sprout_keys_ignored(),
                    );
                }
                if sink.unified_keys_ignored() > 0 {
                    warn!(
                        "The wallet contains {} extracted unified spending keys, which \
                         Zallet does not support storing.",
                        sink.unified_keys_ignored(),
                    );
                }
            }
            // For a minted seed, defer this recommendation until the import has
            // succeeded: a failed import is retried with a freshly minted seed, so the
            // fingerprint is only meaningful once the account is actually imported.
            if !minted_seed && let Some(fp) = mnemonic_fp.as_ref() {
                println!(
                    "{}",
                    fl!("migrate-wallet-legacy-seed-fp", seed_fp = fp.encoding())
                );
            }

            // Import the document. All secret material was persisted above, so the
            // importer's sink discards its (repeated) deliveries.
            info!("Importing the ZeWIF document into the wallet database");
            db_data
                .with_mut(|mut wdb| {
                    zcash_client_sqlite::zewif::import_wallet(
                        &mut wdb,
                        &document,
                        &mut DiscardSecrets,
                    )
                })
                .map_err(MigrateError::Import)
        })();
        // A minted seed is provisional until the import commits the legacy account
        // that derives from it: if any step from keystore persistence through the
        // import fails, remove it so that a retried migration cannot accumulate
        // seeds in the keystore. Once the import has committed, the minted seed is
        // in use and must never be deleted, even if a later step fails.
        let report = match import_result {
            Ok(report) => report,
            Err(e) => {
                if minted_seed && let Some(fp) = mnemonic_fp.as_ref() {
                    remove_provisional_mnemonic(&db_data, &keystore, fp).await;
                }
                return Err(e);
            }
        };

        log_import_report(&report);

        if minted_seed {
            println!("{}", fl!("migrate-wallet-minted-seed"));
            if let Some(fp) = mnemonic_fp.as_ref() {
                println!(
                    "{}",
                    fl!("migrate-wallet-legacy-seed-fp", seed_fp = fp.encoding())
                );
            }
        }

        let exposure_height = birthday_chain_state
            .as_ref()
            .map(|cs| BlockHeight::from_u32(u32::from(cs.height()) + 1))
            .or(no_scan_birthday_estimate)
            .unwrap_or(H0);
        // The backup reminder is printed before propagating any error from the
        // post-import steps, as the minted-seed notice above refers to it.
        let post_import = finish_import(
            &mut db_data,
            &document,
            &report,
            exposure_height,
            allow_partial_import,
        );
        print_backup_reminder();
        post_import?;

        Ok(())
    }
}

/// Completes a committed import: registers the watch-only transparent material the
/// ZeWIF importer has no path for, exposes the addresses of the imported standalone
/// spending keys and redeem scripts, then evaluates the import report.
///
/// All of this must happen after the imported accounts are fully set up, so that a
/// failure here never leaves committed accounts half-configured. The steps run in
/// order because each reads back what the ones before it registered.
fn finish_import(
    db_data: &mut DbHandle,
    document: &zewif::Zewif,
    report: &ZewifImportReport,
    exposure_height: BlockHeight,
    allow_partial_import: bool,
) -> Result<(), MigrateError> {
    // The three steps are independent: the pubkey registration writes standalone
    // pubkey rows and their exposures, and each exposure step reads a disjoint set
    // of receivers, so none of them observes another's writes. Run all three even
    // when one fails. Nothing retries them -- the import has already committed, and
    // a re-run of the same wallet is rejected -- so a transient failure in one step
    // must not also cost the work the others would have done.
    let mut failures = Vec::new();
    if let Err(e) = register_watch_pubkeys(db_data, document, report, exposure_height) {
        failures.push(e);
    }
    if let Err(e) = expose_spending_key_addresses(db_data, document, report, exposure_height) {
        failures.push(e);
    }
    if let Err(e) = expose_registered_script_addresses(db_data, report, exposure_height) {
        failures.push(e);
    }

    // Only the first failure can be returned, so the rest are logged rather than
    // dropped: an operator who cannot retry needs to see every step that failed.
    let mut failures = failures.into_iter();
    if let Some(first) = failures.next() {
        for also in failures {
            error!("A further post-import step also failed: {also:?}");
        }
        return Err(first);
    }

    let document_account_count = document
        .wallets()
        .iter()
        .map(|wallet| wallet.accounts().len())
        .sum();
    check_import_report(report, document_account_count, allow_partial_import)
}

/// Derives the ZeWIF document's regtest activation schedule from the configured
/// network parameters.
///
/// A regtest chain's activation schedule lives in node configuration
/// (`regtest_nuparams`) rather than in the wallet, so it cannot be read out of
/// `wallet.dat`. Deriving it from the wallet database's own configured parameters
/// makes the document's schedule and the database's schedule agree by
/// construction, which the importer's `verify_regtest_activations` cross-check
/// then confirms.
///
/// The schedule carries every activation the wallet database's own parameters
/// define.
fn derive_regtest_activations(params: &impl Parameters) -> zewif_zcashd::RegtestActivations {
    zewif_zcashd::RegtestActivations::Schedule(zewif::RegtestParams::new(
        UPGRADES_IN_ORDER
            .iter()
            .filter_map(|nu| {
                params
                    .activation_height(*nu)
                    .map(|height| (u32::from(nu.branch_id()), u32::from(height)))
            })
            .collect(),
    ))
}

/// Collects the derived transparent receivers of every imported account.
///
/// Exposure marking excludes these: derived receivers keep the importer's
/// gap-inferred exposure, and force-exposing one beyond the gap could hide
/// funded addresses from seed recovery.
fn derived_transparent_receivers(
    db_data: &mut DbHandle,
    report: &ZewifImportReport,
) -> Result<HashSet<TransparentAddress>, MigrateError> {
    collect_transparent_receivers(
        db_data,
        report.imported_accounts.iter().map(|a| a.account_uuid),
        false,
    )
}

/// What the wallet already holds for a transparent address, as far as the watch-only
/// pubkey registration has to care.
///
/// The distinction matters because the two exclusions it drives are not the same
/// exclusion. A derived receiver must keep the exposure its derivation gives it. A
/// standalone row only blocks the registration when another account holds it, because
/// that is the case `import_standalone_transparent_pubkeys` rejects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackedReceiver {
    /// A derived receiver of some account.
    Derived,
    /// A standalone import held by the named account.
    Standalone(zcash_client_sqlite::AccountUuid),
}

/// Collects the transparent receivers of every account in the wallet, standalone
/// imports included.
///
/// [`register_watch_pubkeys`] checks its candidates against the whole wallet rather
/// than against the accounts this run imported. A migration can run against a wallet
/// that already holds accounts, and the wallet rejects an import of key material
/// another account already holds; an address that is a derived receiver of another
/// account must also keep the exposure its own derivation gives it, rather than be
/// force-exposed as an import.
fn tracked_transparent_receivers(
    db_data: &mut DbHandle,
) -> Result<HashMap<TransparentAddress, TrackedReceiver>, MigrateError> {
    let accounts = db_data.get_account_ids().map_err(MigrateError::Database)?;
    let mut tracked = HashMap::new();
    for account_uuid in accounts {
        for (receiver, meta) in db_data
            .get_transparent_receivers(account_uuid, true, true)
            .map_err(MigrateError::Database)?
        {
            // zcashd has no post-quantum receivers to collide with.
            let Some(&address) = receiver.legacy() else {
                continue;
            };
            // The wallet's unique index on the cached receiver address means an
            // address is held by at most one account, so this never overwrites a
            // different account's claim on the same address.
            tracked.insert(
                address,
                match meta.source() {
                    TransparentAddressSource::Derived { .. } => TrackedReceiver::Derived,
                    _ => TrackedReceiver::Standalone(account_uuid),
                },
            );
        }
    }
    Ok(tracked)
}

/// Collects the transparent receivers of `accounts` into a set, change addresses
/// included.
///
/// `include_standalone` selects whether imported standalone addresses count as
/// receivers of the account that holds them; the two callers differ on that, and on
/// which accounts they ask about, but not otherwise.
fn collect_transparent_receivers(
    db_data: &mut DbHandle,
    accounts: impl IntoIterator<Item = zcash_client_sqlite::AccountUuid>,
    include_standalone: bool,
) -> Result<HashSet<TransparentAddress>, MigrateError> {
    let mut receivers = HashSet::new();
    for account_uuid in accounts {
        receivers.extend(
            db_data
                .get_transparent_receivers(account_uuid, true, include_standalone)
                .map_err(MigrateError::Database)?
                .into_keys()
                .filter_map(|receiver| receiver.legacy().copied()),
        );
    }
    Ok(receivers)
}

/// Marks `to_expose` as exposed, doing nothing when there is nothing to mark.
///
/// Every caller assembles its addresses conditionally and several can end up with
/// none, which `mark_transparent_addresses_exposed` should not be troubled with.
fn mark_addresses_exposed(
    db_data: &mut DbHandle,
    to_expose: &[(TransparentAddress, BlockHeight)],
) -> Result<(), MigrateError> {
    if to_expose.is_empty() {
        return Ok(());
    }
    let to_expose = to_expose
        .iter()
        .map(|(address, height)| (TransparentReceiver::Legacy(*address), *height))
        .collect::<Vec<_>>();
    db_data
        .mark_transparent_addresses_exposed(&to_expose)
        .map_err(MigrateError::Database)
}

/// Selects the watch-only transparent pubkeys `account` records that the wallet does
/// not already track, with the number of them declined for their serialization:
/// uncompressed first, then unparsable.
///
/// zcashd recorded a watch-only pubkey (`importpubkey`) against the address it
/// controls and no spend authority. An entry carrying a spend authority is the
/// importer's to register; one carrying neither is not migrated at all, and the
/// importer counts it in `addresses_not_recognized`.
fn account_watch_pubkeys(
    account: &zewif::Account,
    account_uuid: zcash_client_sqlite::AccountUuid,
    tracked: &HashMap<TransparentAddress, TrackedReceiver>,
) -> (Vec<PublicKey>, usize, usize) {
    let mut to_import = Vec::new();
    let mut uncompressed = 0usize;
    let mut malformed = 0usize;
    for address in account.addresses() {
        if let zewif::ProtocolAddress::Transparent(t) = address.address()
            && t.spend_authority().is_none()
            && let Some(pubkey) = t.pubkey()
        {
            // `import_standalone_transparent_pubkeys` derives the stored P2PKH
            // address from the compressed pubkey serialization, so an uncompressed
            // pubkey would be tracked under a different address than zcashd had
            // on-chain. `PublicKey::from_slice` accepts either serialization, so the
            // form has to be checked before parsing rather than after.
            if !pubkey.is_compressed() {
                uncompressed += 1;
            } else if let Ok(pk) = PublicKey::from_slice(pubkey.as_slice()) {
                to_import.push(pk);
            } else {
                malformed += 1;
            }
        }
    }
    to_import.retain(
        |pubkey| match tracked.get(&TransparentAddress::from_pubkey(pubkey)) {
            // Not tracked at all: this step's to register.
            None => true,
            // A standalone row. One the importing account holds is what the wallet
            // supports registering against: the same pubkey is a no-op, and a row
            // imported by address alone is upgraded in place with the pubkey,
            // keeping its row id and whatever is attached to it. Excluding it would
            // leave an address the wallet watches without the key material it has
            // and -- since this step is also what exposes it -- absent from
            // `listaddresses`. One another account holds is the case to skip:
            // importing the pubkey reaches `StandaloneImportConflict`, after the
            // migration has committed.
            Some(TrackedReceiver::Standalone(holder)) => *holder == account_uuid,
            // A derived receiver keeps the exposure its derivation gives it; force
            // exposing it beyond the gap could hide funded addresses from recovery.
            Some(TrackedReceiver::Derived) => false,
        },
    );
    (to_import, uncompressed, malformed)
}

/// Registers watch-only transparent pubkeys (from zcashd's `importpubkey`) with the
/// accounts whose address lists carry them, exposing their addresses as of
/// `exposure_height`.
///
/// The ZeWIF importer registers spendable transparent keys from the secret store
/// and P2SH redeem scripts, but has no path for pubkey-only (watch) addresses.
///
/// A pubkey whose address the wallet already tracks is left alone. The wallet
/// rejects an import of a pubkey another
/// account holds, which would fail a migration that has already committed; one this
/// account holds is a no-op; and one held as a derived receiver — zcashd also stored
/// seed-derived keys as watch entries — must keep the importer's gap-inferred
/// exposure, as force-exposing it beyond the gap could hide funded addresses from
/// seed recovery. An address the wallet tracks is not this step's to expose either:
/// whatever exposure it carries was established by whatever registered it.
fn register_watch_pubkeys(
    db_data: &mut DbHandle,
    document: &zewif::Zewif,
    report: &ZewifImportReport,
    exposure_height: BlockHeight,
) -> Result<(), MigrateError> {
    let mut tracked = tracked_transparent_receivers(db_data)?;
    let mut skipped_uncompressed_watch_pubkeys = 0usize;
    let mut skipped_malformed_watch_pubkeys = 0usize;
    for (account_uuid, account) in imported_document_accounts(document, report) {
        let (watch_pubkeys, uncompressed, malformed) =
            account_watch_pubkeys(account, account_uuid, &tracked);
        skipped_uncompressed_watch_pubkeys += uncompressed;
        skipped_malformed_watch_pubkeys += malformed;
        if watch_pubkeys.is_empty() {
            continue;
        }
        info!(
            "Registering {} watch-only transparent pubkeys with account '{}'",
            watch_pubkeys.len(),
            account.name(),
        );
        let to_expose: Vec<(TransparentAddress, BlockHeight)> = watch_pubkeys
            .iter()
            .map(TransparentAddress::from_pubkey)
            .map(|address| (address, exposure_height))
            .collect();
        db_data
            .import_standalone_transparent_pubkeys(account_uuid, watch_pubkeys.into_iter())
            .map_err(MigrateError::Database)?;
        mark_addresses_exposed(db_data, &to_expose)?;
        // The snapshot above predates this loop's own writes. Fold each
        // registration into it as it happens, so a pubkey that two of the
        // document's accounts both record is imported once: the second import
        // would reach `StandaloneImportConflict` after the migration had
        // committed, which is the failure this filter exists to prevent. No
        // document produces that today -- `zewif-zcashd` attaches every
        // transparent address to the single legacy account -- but the walk over
        // `document.wallets()` is generic.
        tracked.extend(
            to_expose
                .iter()
                .map(|(address, _)| (*address, TrackedReceiver::Standalone(account_uuid))),
        );
    }
    if skipped_uncompressed_watch_pubkeys > 0 {
        warn!(
            "Skipped {} watch-only entries whose public keys zcashd stored in \
             uncompressed form; Zallet only supports compressed-form pubkey imports.",
            skipped_uncompressed_watch_pubkeys,
        );
    }
    if skipped_malformed_watch_pubkeys > 0 {
        warn!(
            "Skipped {} watch-only entries whose public keys could not be parsed.",
            skipped_malformed_watch_pubkeys,
        );
    }
    Ok(())
}

/// Pairs each of the document's accounts that the import created a wallet account
/// for with the UUID of that wallet account.
///
/// The document names accounts and the import report records the UUID each was
/// created as, so matching the two by name is what lets a step that reads the
/// document address the wallet rows it produced. An account the import did not
/// create — one it skipped — is left out, as there is nothing to register against.
fn imported_document_accounts<'a>(
    document: &'a zewif::Zewif,
    report: &ZewifImportReport,
) -> Vec<(zcash_client_sqlite::AccountUuid, &'a zewif::Account)> {
    let accounts_by_name: HashMap<&str, zcash_client_sqlite::AccountUuid> = report
        .imported_accounts
        .iter()
        .map(|a| (a.name.as_str(), a.account_uuid))
        .collect();
    document
        .wallets()
        .iter()
        .flat_map(|wallet| wallet.accounts())
        .filter_map(|account| {
            accounts_by_name
                .get(account.name())
                .map(|account_uuid| (*account_uuid, account))
        })
        .collect()
}

/// Computes the P2PKH addresses of the standalone transparent spending keys that
/// the ZeWIF importer registered as Foreign-scope (genuinely standalone) rows.
///
/// Keys the importer skipped are excluded: their addresses have no wallet rows,
/// which `mark_transparent_addresses_exposed` rejects. Addresses in
/// `derived_receivers` are excluded: zcashd also stored seed-derived keys as
/// standalone `key` records, and derived receivers keep the importer's
/// gap-inferred exposure — force-exposing one beyond the gap could hide funded
/// addresses from seed recovery.
fn registered_spending_key_addresses<P: Parameters>(
    store: &zewif::SecretStore,
    report: &ZewifImportReport,
    params: &P,
    derived_receivers: &HashSet<TransparentAddress>,
) -> Vec<TransparentAddress> {
    let skipped: HashSet<&str> = report
        .skipped_transparent_keys
        .iter()
        .filter_map(|k| k.address.as_deref())
        .collect();
    let mut seen = HashSet::new();
    let mut addresses = Vec::new();
    for entry in store.transparent_keys() {
        // The importer skips uncompressed pubkeys; mirror that rather than
        // derive an address zcashd never used.
        if !entry.pubkey().is_compressed() {
            continue;
        }
        // A malformed pubkey would have failed the import outright.
        let Ok(pubkey) = PublicKey::from_slice(entry.pubkey().as_slice()) else {
            continue;
        };
        let address = TransparentAddress::from_pubkey(&pubkey);
        if derived_receivers.contains(&address) {
            continue;
        }
        // Encoding is only needed to test against the report's skipped addresses,
        // which name theirs as strings.
        if seen.insert(address) && !skipped.contains(address.encode(params).as_str()) {
            addresses.push(address);
        }
    }
    addresses
}

/// Marks the P2PKH addresses of the imported standalone transparent spending keys
/// (from zcashd's `importprivkey`) as exposed as of `exposure_height`.
///
/// The ZeWIF importer registers these keys but only marks an address as exposed
/// if the document records an exposure for it, so an imported-but-never-used
/// key's address would remain unexposed and thus invisible to `listaddresses`,
/// which only surfaces exposed addresses. zcashd always listed such addresses.
fn expose_spending_key_addresses(
    db_data: &mut DbHandle,
    document: &zewif::Zewif,
    report: &ZewifImportReport,
    exposure_height: BlockHeight,
) -> Result<(), MigrateError> {
    let Some(zewif::Secrets::Plain(store)) = document.secrets() else {
        return Ok(());
    };
    let derived_receivers = derived_transparent_receivers(db_data, report)?;
    let params = *db_data.params();
    let to_expose: Vec<(TransparentAddress, BlockHeight)> =
        registered_spending_key_addresses(store, report, &params, &derived_receivers)
            .into_iter()
            .map(|address| (address, exposure_height))
            .collect();
    if to_expose.is_empty() {
        return Ok(());
    }
    info!(
        "Marking {} imported transparent spending-key addresses as exposed",
        to_expose.len(),
    );
    mark_addresses_exposed(db_data, &to_expose)
}

/// Selects the P2SH addresses among `receivers` that the wallet does not already
/// consider exposed.
///
/// A P2SH address registered from a redeem script carries no derivation, so the
/// child-index inference the ZeWIF importer uses to fill in unrecorded exposures
/// cannot reach it; an address the document's transactions never revealed is left
/// unexposed by the import and needs marking here.
///
/// The result is sorted, so that a migration run marks exposures in a deterministic
/// order regardless of the iteration order of the wallet's receiver map.
fn unexposed_script_addresses(
    receivers: impl IntoIterator<Item = (TransparentReceiver, TransparentAddressMetadata)>,
) -> Vec<TransparentAddress> {
    let mut addresses = receivers
        .into_iter()
        .filter(|(_, meta)| {
            matches!(meta.source(), TransparentAddressSource::StandaloneScript(_))
                && !matches!(meta.exposure(), Exposure::Exposed { .. })
        })
        .filter_map(|(receiver, _)| receiver.legacy().copied())
        .collect::<Vec<_>>();
    addresses.sort();
    addresses
}

/// Marks the P2SH addresses of the imported standalone redeem scripts (from zcashd's
/// `importaddress <redeemscript>` and `addmultisigaddress`) as exposed as of
/// `exposure_height`.
///
/// A redeem script reaches a zcashd wallet only because its P2SH address was already
/// in use outside that wallet, so the address has been disclosed by the time it is
/// migrated and the wallet's exposure metadata should say so. The importer cannot
/// establish that on its own — see [`unexposed_script_addresses`] — so such an address
/// reaches this step unexposed, and `listaddresses`, which reports only exposed
/// addresses, does not surface it.
///
/// The registered scripts are read back from the wallet rather than recomputed from
/// the document: the importer skips the redeem scripts the wallet cannot represent,
/// and the standalone-script receivers of the accounts this import created are exactly
/// the scripts it registered.
fn expose_registered_script_addresses(
    db_data: &mut DbHandle,
    report: &ZewifImportReport,
    exposure_height: BlockHeight,
) -> Result<(), MigrateError> {
    let mut to_expose = Vec::new();
    for account in &report.imported_accounts {
        let receivers = db_data
            .get_transparent_receivers(account.account_uuid, true, true)
            .map_err(MigrateError::Database)?;
        to_expose.extend(
            unexposed_script_addresses(receivers)
                .into_iter()
                .map(|address| (address, exposure_height)),
        );
    }
    if to_expose.is_empty() {
        return Ok(());
    }
    info!(
        "Marking {} imported P2SH redeem script addresses as exposed",
        to_expose.len(),
    );
    mark_addresses_exposed(db_data, &to_expose)
}

/// Best-effort removal of a provisionally stored mnemonic from the keystore, after
/// a failed wallet import.
///
/// A minted seed is provisional until an account has been imported under it; once
/// any account derives from it, it must never be removed. Callers must therefore
/// only pass the fingerprint of a mnemonic minted in this migration run, after the
/// import failed. Before deleting, the wallet database is checked to confirm that
/// the failed import committed no account deriving from the seed; if one exists (or
/// the check cannot be performed), the seed is left in place. If removal fails, a
/// warning names the fingerprint of the orphaned seed left in the keystore.
async fn remove_provisional_mnemonic(
    db_data: &DbHandle,
    keystore: &KeyStore,
    fp: &zewif::SeedFingerprint,
) {
    let orphaned_seed_warning = || {
        warn!(
            "The failed import left a provisional seed with fingerprint '{}' stored \
             in the keystore; no account references it.",
            fp.encoding(),
        );
    };
    let Some(decoded) = decode_seed_fingerprint(fp) else {
        orphaned_seed_warning();
        return;
    };
    match seed_is_referenced(db_data, &decoded) {
        Ok(false) => (),
        Ok(true) => {
            warn!(
                "The import failed after committing an account that derives from the \
                 seed with fingerprint '{}'; leaving the seed in the keystore.",
                fp.encoding(),
            );
            return;
        }
        Err(e) => {
            warn!("Failed to check the wallet database for accounts derived from the seed: {e}");
            orphaned_seed_warning();
            return;
        }
    }
    match keystore.delete_mnemonic(&decoded).await {
        Ok(true) => info!("Removed the provisional seed from the keystore"),
        // The mnemonic never reached the keystore, so there is nothing to remove.
        Ok(false) => (),
        Err(e) => {
            warn!("Failed to remove the provisional seed from the keystore: {e}");
            orphaned_seed_warning();
        }
    }
}

/// Returns whether any account in the wallet database derives from `seed_fp`.
fn seed_is_referenced(
    db_data: &DbHandle,
    seed_fp: &SeedFingerprint,
) -> Result<bool, SqliteClientError> {
    for account_id in db_data.get_account_ids()? {
        if let Some(account) = db_data.get_account(account_id)?
            && let AccountSource::Derived { derivation, .. } = account.source()
            && derivation.seed_fingerprint() == seed_fp
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn print_backup_reminder() {
    let bar = "*".repeat(72);
    println!("\n{bar}");
    println!("BACK UP YOUR WALLETS (there are two)");
    println!("{bar}");
    println!("1. Keep your original zcashd wallet.dat. Anything this migration could not");
    println!("   import (reported above) exists only there; if you lose wallet.dat, those");
    println!("   funds are unrecoverable. Keeping a secure backup of it is encouraged.");
    println!();
    println!("2. Back up your new Zallet wallet too. wallet.db can hold spending keys that a");
    println!("   mnemonic backup does NOT cover (keys imported with z_importkey, and other");
    println!("   standalone key material), so `zallet export-mnemonic` is not a complete");
    println!("   backup of it. There is currently no complete backup RPC or command: keep a");
    println!("   secure copy of BOTH the wallet.db file AND the age encryption identity file");
    println!("   (named by the keystore.encryption_identity config option). Those spending");
    println!("   keys are encrypted to that identity; if you lose it, or forget its");
    println!("   passphrase, they cannot be decrypted and those funds are unrecoverable.");
    println!("   Note that wallet.db itself is NOT encrypted (it also holds your transaction");
    println!("   history and viewing keys in the clear), so store the backup securely.");
    println!("{bar}\n");
}

/// Returns the fingerprint of the BIP 39 mnemonic seed in `store`, if it holds one.
fn mnemonic_fingerprint(store: &zewif::SecretStore) -> Option<zewif::SeedFingerprint> {
    store.seeds().iter().find_map(|entry| {
        matches!(entry.material(), zewif::SeedMaterial::Bip39Mnemonic(_))
            .then(|| entry.fingerprint().clone())
    })
}

/// Returns whether the document's synthesized legacy account lacks a seed-derivation
/// root, i.e. the source wallet contained neither a mnemonic nor a legacy HD seed.
fn has_seedless_legacy_account(document: &zewif::Zewif) -> bool {
    document
        .wallets()
        .iter()
        .flat_map(|wallet| wallet.accounts())
        .any(is_seedless_legacy_account)
}

/// Returns whether `account` is the synthesized zcashd legacy account and lacks a
/// seed-derivation root.
fn is_seedless_legacy_account(account: &zewif::Account) -> bool {
    account.provenance() == Some(ZCASHD_LEGACY_SOURCE)
        && matches!(
            account.viewing_key(),
            zewif::AccountViewingKey::TransparentAddressSet
        )
        && !matches!(account.key_source(), Some(zewif::KeySource::Derived(_)))
}

/// Generates a fresh 24-word English BIP 39 mnemonic, adds it to `store`, and
/// returns its seed fingerprint.
///
/// This provides a derivation root for wallets that never had one, so that the
/// legacy account — and the standalone key material attached to it — can be
/// imported as a seed-derived account.
fn mint_legacy_mnemonic(store: &mut zewif::SecretStore) -> zewif::SeedFingerprint {
    // Matches the entropy handling of the `generate-mnemonic` command.
    const BITS_PER_BYTE: usize = 8;
    const ENTROPY_BYTES: usize = Count::Words24.entropy_bit_length() / BITS_PER_BYTE;

    let mut entropy = [0u8; ENTROPY_BYTES];
    UnwrapErr(SysRng).fill_bytes(&mut entropy);
    // The mnemonic itself zeroizes its phrase and entropy on drop.
    let mnemonic = Mnemonic::<English>::from_entropy(entropy)
        .expect("valid entropy length won't fail to generate the mnemonic");
    entropy.zeroize();

    let mut seed_bytes = mnemonic.to_seed("");
    let fp = SeedFingerprint::from_seed(&seed_bytes).expect("BIP 39 seeds have a valid length");
    seed_bytes.zeroize();
    let fp = zewif_zcashd::zcashd_wallet::encode_seed_fingerprint(&fp.to_bytes());
    store.add_seed(zewif::SeedEntry::new(
        fp.clone(),
        zewif::SeedMaterial::Bip39Mnemonic(zewif::Bip39Mnemonic::new(
            mnemonic.phrase(),
            Some(zewif::MnemonicLanguage::English),
        )),
    ));
    fp
}

/// Converts a chain-backend `ChainState` into its ZeWIF representation, preserving
/// the note commitment tree frontiers of every shielded pool.
fn to_zewif_chain_state(chain_state: &ChainState) -> zewif::ChainState {
    let mut out = zewif::ChainState::new(zewif::BlockHeight::from_u32(u32::from(
        chain_state.block_height(),
    )));
    out.set_block_hash(zewif::BlockHash::from_bytes(chain_state.block_hash().0));
    out.set_sapling_tree(to_zewif_frontier(
        chain_state.final_sapling_tree(),
        |node| node.to_bytes(),
    ));
    out.set_orchard_tree(to_zewif_frontier(
        chain_state.final_orchard_tree(),
        |node| node.to_bytes(),
    ));
    out.set_ironwood_tree(to_zewif_frontier(
        chain_state.final_ironwood_tree(),
        |node| node.to_bytes(),
    ));
    out
}

/// Converts an `incrementalmerkletree` frontier into its ZeWIF representation.
fn to_zewif_frontier<H, const DEPTH: u8>(
    frontier: &incrementalmerkletree::frontier::Frontier<H, DEPTH>,
    node_bytes: impl Fn(&H) -> [u8; 32],
) -> zewif::Frontier {
    match frontier.value() {
        None => zewif::Frontier::Empty,
        Some(frontier) => zewif::Frontier::NonEmpty(zewif::FrontierData::from_parts(
            u64::from(frontier.position()),
            zewif::MerkleNode::new(node_bytes(frontier.leaf())),
            frontier
                .ommers()
                .iter()
                .map(|ommer| zewif::MerkleNode::new(node_bytes(ommer)))
                .collect(),
        )),
    }
}

/// Backfills the mined height of every document transaction whose block hash
/// resolved to a main-chain height.
///
/// zcashd records a per-transaction mined height only for transactions that
/// added notes to the Orchard note commitment tree, so transactions touching
/// only the transparent or Sapling pools never carry one in the exported
/// document. The importer needs either a mined height or a nonzero expiry
/// height to determine a transaction's consensus branch ID; a pre-NU5 coinbase
/// transaction has neither, and would abort the import with "Consensus branch
/// ID not known". Transactions recorded against blocks absent from
/// `block_heights` (blocks not in the main chain) are left untouched.
/// Margin subtracted from an un-mined transaction's expiry height to bound the
/// height of the wallet activity it evidences. Expiry heights are typically
/// `creation_height + 40` (zcashd's default `TX_EXPIRY_DELTA`); 1000 blocks is a
/// deliberately generous margin.
const EXPIRY_HEIGHT_MARGIN: u32 = 1000;

/// A conservative lower bound on the height of the wallet's earliest activity,
/// drawn from the document's transactions: recorded mined heights where present,
/// and expiry heights otherwise. A transaction that never reached the main chain
/// still marks its addresses as exposed around the time it was created, so
/// un-mined transactions bound the birthday too, via their expiry heights less
/// [`EXPIRY_HEIGHT_MARGIN`].
fn earliest_activity_estimate(document: &zewif::Zewif) -> Option<BlockHeight> {
    let mined = document
        .transactions()
        .values()
        .filter_map(|tx| tx.mined_height())
        .map(u32::from)
        .min();
    // An expiry height of zero means the transaction does not expire.
    let unmined = document
        .transactions()
        .values()
        .filter(|tx| tx.mined_height().is_none())
        .filter_map(|tx| tx.expiry_height())
        .map(u32::from)
        .filter(|&h| h > 0)
        .min()
        .map(|h| h.saturating_sub(EXPIRY_HEIGHT_MARGIN));
    [mined, unmined]
        .into_iter()
        .flatten()
        .min()
        .map(BlockHeight::from_u32)
}

/// The height the post-migration scan starts from: the wallet's earliest known
/// activity, capped at `chain_tip` if there is one.
///
/// A zcashd wallet may predate Sapling, so an estimate below Sapling activation stands
/// as-is. With no evidence of activity the birthday is genesis and not the tip: a
/// `wallet.dat` backed up before its addresses received anything records no transactions,
/// and starting from the tip would skip the funds they received since.
fn wallet_birthday(document: &zewif::Zewif, chain_tip: Option<BlockHeight>) -> BlockHeight {
    earliest_activity_estimate(document).map_or(H0, |estimate| {
        chain_tip.map_or(estimate, |tip| estimate.min(tip))
    })
}

fn backfill_mined_heights(
    document: &mut zewif::Zewif,
    block_heights: &HashMap<BlockHash, BlockHeight>,
) {
    let backfill: Vec<(zewif::TxId, BlockHeight)> = document
        .transactions()
        .iter()
        .filter(|(_, tx)| tx.mined_height().is_none())
        .filter_map(|(txid, tx)| {
            let block_hash = BlockHash(*tx.block_position()?.block_hash().as_bytes());
            block_heights
                .get(&block_hash)
                .map(|height| (*txid, *height))
        })
        .collect();
    for (txid, height) in backfill {
        let mut tx = document
            .get_transaction(txid)
            .expect("txid was iterated from this document")
            .clone();
        tx.set_mined_height(zewif::BlockHeight::from_u32(u32::from(height)));
        document.add_transaction(txid, tx);
    }
}

/// Rebuilds `document` with Zallet's enrichments applied.
///
/// The ZeWIF document model does not expose mutable access to the accounts of an
/// assembled document, so enrichment reassembles it:
///
/// * the (possibly normalized) secret store replaces the original;
/// * the legacy account's key source is re-pointed at the mnemonic seed, matching
///   zcashd's post-v4.7.0 derivation semantics (for a seedless wallet, this anchors
///   the legacy account to the freshly minted mnemonic);
/// * account birthdays are replaced with the chain-derived birthday state where one
///   was computed, and defaulted to the no-scan estimate where the document records
///   nothing.
///
/// All of the document's transactions are carried through unchanged, to be imported
/// directly rather than recovered by the post-import chain scan (which cannot recover
/// transactions that were never mined into a main-chain block).
fn enriched_document(
    document: &zewif::Zewif,
    secret_store: Option<zewif::SecretStore>,
    mnemonic_fp: Option<&zewif::SeedFingerprint>,
    birthday_chain_state: Option<&zewif::ChainState>,
    recover_until: Option<BlockHeight>,
    no_scan_birthday_estimate: Option<BlockHeight>,
) -> zewif::Zewif {
    let mut out = zewif::Zewif::new(
        document.export_height(),
        document.export_height_block_hash(),
    );

    for wallet in document.wallets() {
        let mut out_wallet = zewif::ZewifWallet::new(wallet.network().clone());
        let mut anchored_seedless_legacy = false;
        for account in wallet.accounts() {
            let mut account = account.clone();

            // Normalize the legacy account's derivation to the mnemonic seed.
            if let (Some(mnemonic_fp), Some(zewif::KeySource::Derived(derived))) =
                (mnemonic_fp, account.key_source())
                && derived.account_index() == ZCASHD_LEGACY_ACCOUNT_INDEX
                && derived.seed_fingerprint() != mnemonic_fp
            {
                let legacy_address_index = derived.legacy_address_index();
                account.set_key_source(zewif::KeySource::Derived(zewif::DerivedKeySource::new(
                    mnemonic_fp.clone(),
                    ZCASHD_LEGACY_ACCOUNT_INDEX,
                    legacy_address_index,
                )));
            } else if let Some(mnemonic_fp) = mnemonic_fp
                && !anchored_seedless_legacy
                && is_seedless_legacy_account(&account)
            {
                // A seedless wallet's legacy account arrives without a derivation
                // root; anchor it to the (minted) mnemonic so that it imports as a
                // seed-derived account and the standalone keys attached to it
                // retain an owning account. Anchor only the first matching
                // account per wallet to avoid duplicate derivations.
                account.set_key_source(zewif::KeySource::Derived(zewif::DerivedKeySource::new(
                    mnemonic_fp.clone(),
                    ZCASHD_LEGACY_ACCOUNT_INDEX,
                    None,
                )));
                anchored_seedless_legacy = true;
            }

            if let Some(chain_state) = birthday_chain_state {
                account.set_birthday_chain_state(chain_state.clone());
                if let Some(height) = recover_until {
                    account
                        .set_recover_until_height(zewif::BlockHeight::from_u32(u32::from(height)));
                }
            } else if account.birthday_height().is_none()
                && account.birthday_chain_state().is_none()
                && let Some(estimate) = no_scan_birthday_estimate
            {
                account.set_birthday_height(zewif::BlockHeight::from_u32(u32::from(estimate)));
            }

            out_wallet.add_account(account);
        }
        for entry in wallet.address_book() {
            out_wallet.add_address_book_entry(entry.clone());
        }
        *out_wallet.extensions_mut() = wallet.extensions().clone();
        out.add_wallet(out_wallet);
    }

    // Carry every transaction through to be imported directly. The post-import chain
    // scan only re-derives transactions from the main-chain blocks it scans, so it
    // cannot recover a transaction that was never mined (a still-unmined send) or one
    // recorded only against a non-main-chain block (a conflicted or reorged
    // transaction). Importing them all here is what preserves that history.
    //
    // Transactions whose block hash resolved to a main-chain height carry that
    // height (see `backfill_mined_heights`) and are stored as mined; the rest are
    // stored as unmined, and for one that was in fact mined, the scan later
    // re-encounters it and fills in its true height and block.
    out.set_transactions(document.transactions().clone());

    if let Some(store) = secret_store {
        out.set_secrets(zewif::Secrets::Plain(store));
    }

    *out.extensions_mut() = document.extensions().clone();
    out
}

/// Logs the outcome of a ZeWIF document import.
fn log_import_report(report: &ZewifImportReport) {
    for account in &report.imported_accounts {
        info!(
            "Imported account '{}' as {:?} (birthday basis: {:?})",
            account.name, account.account_uuid, account.birthday_basis,
        );
    }
    for skipped in &report.skipped_accounts {
        warn!(
            "Account '{}' was not imported: {:?}",
            skipped.name, skipped.reason,
        );
    }
    info!(
        "Registered {} standalone transparent keys and {} P2SH redeem scripts",
        report.transparent_keys_registered, report.redeem_scripts_registered,
    );
    if !report.skipped_transparent_keys.is_empty() {
        warn!(
            "{} transparent spending keys could not be registered with any account",
            report.skipped_transparent_keys.len(),
        );
    }
    if report.redeem_scripts_not_representable > 0 {
        warn!(
            "Skipped {} watch-only redeem scripts that the wallet cannot represent",
            report.redeem_scripts_not_representable,
        );
    }
    // Counts only document-recorded exposures; exposures inferred from stored
    // transactions or imported spending keys are logged where they happen.
    info!(
        "Marked {} transparent addresses with document-recorded exposures as exposed",
        report.addresses_marked_exposed,
    );
    if report.transactions_stored > 0 || report.transactions_without_wallet_relevance > 0 {
        info!(
            "Stored {} wallet transactions ({} were not relevant to any imported account)",
            report.transactions_stored, report.transactions_without_wallet_relevance,
        );
    }
    if report.transactions_without_raw_data > 0 {
        warn!(
            "{} transactions carried no raw data and were not stored",
            report.transactions_without_raw_data,
        );
    }
    if report.address_book_entries_not_imported > 0 {
        warn!(
            "The wallet's address book ({} entries) was not migrated; Zallet does not \
             yet store address book entries.",
            report.address_book_entries_not_imported,
        );
    }
}

/// Decides whether a migration may write into a wallet database that already holds
/// imported `zcashd` wallets.
///
/// `existing` holds the seed fingerprints of the `zcashd`-sourced accounts already in
/// the wallet database, and `incoming` the fingerprint of the mnemonic of the wallet
/// being migrated, if it has one that decodes.
///
/// A database with no imported `zcashd` wallet accepts any migration. Otherwise the
/// migration is refused with [`MigrateError::MultiImportDisabled`] unless multiple
/// imports are allowed, and even then with [`MigrateError::DuplicateImport`] if the
/// incoming fingerprint is already present.
///
/// This guard is what stops a re-run after a failed partial import from importing the
/// committed accounts a second time, which the migration guide relies on. Its
/// duplicate check compares mnemonic fingerprints only, so a wallet with no HD seed,
/// whose mnemonic is minted afresh on every run, is never recognised as a duplicate;
/// the guide warns operators not to re-run such a wallet with
/// `--allow-multiple-wallet-imports`.
fn check_reimport(
    existing: &HashSet<SeedFingerprint>,
    incoming: Option<SeedFingerprint>,
    allow_multiple_wallet_imports: bool,
) -> Result<(), MigrateError> {
    if existing.is_empty() {
        return Ok(());
    }
    if !allow_multiple_wallet_imports {
        return Err(MigrateError::MultiImportDisabled);
    }
    match incoming {
        Some(fp) if existing.contains(&fp) => Err(MigrateError::DuplicateImport(fp)),
        _ => Ok(()),
    }
}

/// Evaluates a ZeWIF import report against the number of accounts in the source
/// document, failing the migration when accounts or spending material were left
/// behind.
///
/// An import that creates no accounts from a document that contains some is
/// always an error. Skipped accounts and unregistered transparent spending keys
/// are errors unless partial imports are explicitly permitted; they concern
/// spendable material that would otherwise silently remain only in the source
/// `wallet.dat`. Representability limits that do not involve spendable key
/// material (unrepresentable watch-only redeem scripts, transactions without
/// raw data) remain warnings.
fn check_import_report(
    report: &ZewifImportReport,
    document_account_count: usize,
    allow_partial_import: bool,
) -> Result<(), MigrateError> {
    if document_account_count > 0 && report.imported_accounts.is_empty() {
        return Err(MigrateError::NothingImported {
            document_account_count,
        });
    }
    let material_left_behind =
        !report.skipped_accounts.is_empty() || !report.skipped_transparent_keys.is_empty();
    if material_left_behind && !allow_partial_import {
        return Err(MigrateError::PartialImport {
            skipped_accounts: report.skipped_accounts.clone(),
            skipped_transparent_keys: report.skipped_transparent_keys.clone(),
        });
    }
    Ok(())
}

/// Renders the items a partial import left behind, one per line, for inclusion
/// in the [`MigrateError::PartialImport`] message.
fn describe_skipped_items(
    skipped_accounts: &[SkippedAccount],
    skipped_transparent_keys: &[SkippedTransparentKey],
) -> String {
    skipped_accounts
        .iter()
        .map(|skipped| match skipped.reason {
            AccountSkipReason::SproutViewingKey => fl!(
                "migrate-wallet-skipped-account-sprout",
                name = skipped.name.as_str()
            ),
            AccountSkipReason::TransparentAddressSetWithoutSeed => fl!(
                "migrate-wallet-skipped-account-no-seed",
                name = skipped.name.as_str()
            ),
        })
        .chain(
            skipped_transparent_keys
                .iter()
                .map(|skipped| match skipped.reason {
                    TransparentKeySkipReason::UncompressedPubKey => {
                        fl!("migrate-wallet-skipped-key-uncompressed")
                    }
                    TransparentKeySkipReason::NoOwningAccount => fl!(
                        "migrate-wallet-skipped-key-no-account",
                        address = skipped
                            .address
                            .clone()
                            .unwrap_or_else(|| fl!("migrate-wallet-unknown-address"))
                    ),
                }),
        )
        .map(|item| format!("  - {item}"))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Runnable for MigrateZcashdWalletCmd {
    fn run(&self) {
        self.run_on_runtime();
    }
}

#[derive(Debug)]
pub(crate) enum ZewifError {
    BdbDump,
    ZcashdDump,
}

#[derive(Debug)]
pub(crate) enum MigrateError {
    /// The lookup of ZeWIF found no `db_dump`: no build-time copy, none on `PATH`.
    DbDumpNotFound,
    /// The explicit `zcashd` installation has no `db_dump` at this path.
    DbDumpNotInInstallDir(PathBuf),
    /// The file system gave an error for this path of the `db_dump` lookup.
    DbDumpLookup {
        path: PathBuf,
        error: io::Error,
    },
    /// The location of the running executable is not available.
    BackendLocation(io::Error),
    Wrapped(Error),
    Zewif {
        error_type: ZewifError,
        wallet_path: PathBuf,
        error: Box<dyn std::error::Error + Send + Sync>,
    },
    Export(zewif_zcashd::migrate::MigrateError),
    Import(ZewifImportError<std::convert::Infallible>),
    SecretSink(SecretSinkError),
    EncryptedSecrets,
    NetworkMismatch {
        wallet_network: zewif::Network,
        db_network: NetworkType,
    },
    Database(SqliteClientError),
    MultiImportDisabled,
    DuplicateImport(SeedFingerprint),
    NothingImported {
        document_account_count: usize,
    },
    PartialImport {
        skipped_accounts: Vec<SkippedAccount>,
        skipped_transparent_keys: Vec<SkippedTransparentKey>,
    },
}

impl From<MigrateError> for Error {
    fn from(value: MigrateError) -> Self {
        match value {
            MigrateError::DbDumpNotFound => {
                Error::from(ErrorKind::Generic.context(fl!("err-migrate-wallet-db-dump-not-found")))
            }
            MigrateError::DbDumpNotInInstallDir(path) => {
                Error::from(ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-db-dump-not-in-install-dir",
                    path = path.display().to_string()
                )))
            }
            MigrateError::DbDumpLookup { path, error } => {
                Error::from(ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-db-dump-lookup",
                    path = path.display().to_string(),
                    err = error.to_string()
                )))
            }
            MigrateError::BackendLocation(error) => Error::from(ErrorKind::Generic.context(fl!(
                "err-migrate-wallet-backend-location",
                err = error.to_string()
            ))),
            MigrateError::Wrapped(e) => e,
            MigrateError::Zewif {
                error_type,
                wallet_path,
                error,
            } => Error::from(match error_type {
                ZewifError::BdbDump => ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-bdb-parse",
                    path = wallet_path.to_str(),
                    err = error.to_string()
                )),
                ZewifError::ZcashdDump => ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-db-dump",
                    path = wallet_path.to_str(),
                    err = error.to_string()
                )),
            }),
            MigrateError::Export(e) => Error::from(
                ErrorKind::Generic.context(fl!("err-migrate-wallet-export", err = e.to_string())),
            ),
            MigrateError::Import(e) => Error::from(
                ErrorKind::Generic.context(fl!("err-migrate-wallet-import", err = e.to_string())),
            ),
            MigrateError::SecretSink(e) => Error::from(
                ErrorKind::Generic
                    .context(fl!("err-migrate-wallet-secret-store", err = e.to_string())),
            ),
            MigrateError::EncryptedSecrets => {
                Error::from(ErrorKind::Generic.context(fl!("err-migrate-wallet-encrypted-secrets")))
            }
            MigrateError::NetworkMismatch {
                wallet_network,
                db_network,
            } => Error::from(ErrorKind::Generic.context(fl!(
                "err-migrate-wallet-network-mismatch",
                wallet_network = match wallet_network {
                    zewif::Network::Mainnet => "main".to_string(),
                    zewif::Network::Testnet => "test".to_string(),
                    zewif::Network::Regtest(_) => "regtest".to_string(),
                },
                zallet_network = match db_network {
                    NetworkType::Main => "main",
                    NetworkType::Test => "test",
                    NetworkType::Regtest => "regtest",
                }
            ))),
            MigrateError::Database(sqlite_client_error) => {
                Error::from(ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-storage",
                    err = sqlite_client_error.to_string()
                )))
            }
            MigrateError::MultiImportDisabled => Error::from(
                ErrorKind::Generic.context(fl!("err-migrate-wallet-multi-import-disabled")),
            ),
            MigrateError::DuplicateImport(seed_fingerprint) => {
                Error::from(ErrorKind::Generic.context(fl!(
                    "err-migrate-wallet-duplicate-import",
                    seed_fp = format!("{}", seed_fingerprint)
                )))
            }
            MigrateError::NothingImported {
                document_account_count,
            } => Error::from(ErrorKind::Generic.context(fl!(
                "err-migrate-wallet-nothing-imported",
                account_count = document_account_count.to_string()
            ))),
            MigrateError::PartialImport {
                skipped_accounts,
                skipped_transparent_keys,
            } => Error::from(ErrorKind::Generic.context(fl!(
                "err-migrate-wallet-partial-import",
                skipped = describe_skipped_items(&skipped_accounts, &skipped_transparent_keys)
            ))),
        }
    }
}

impl From<SqliteClientError> for MigrateError {
    fn from(e: SqliteClientError) -> Self {
        Self::Database(e)
    }
}

impl From<Error> for MigrateError {
    fn from(value: Error) -> Self {
        MigrateError::Wrapped(value)
    }
}

impl From<abscissa_core::error::Context<ErrorKind>> for MigrateError {
    fn from(value: abscissa_core::error::Context<ErrorKind>) -> Self {
        MigrateError::Wrapped(value.into())
    }
}

impl From<ChainError> for MigrateError {
    fn from(value: ChainError) -> Self {
        MigrateError::Wrapped(value.into())
    }
}

#[cfg(test)]
mod tests {
    use std::{io, path::Path};

    use incrementalmerkletree::{Position, frontier::Frontier};
    use orchard::tree::MerkleHashOrchard;
    use proptest::prelude::*;
    use zcash_client_sqlite::{
        AccountUuid,
        zewif::{
            AccountSkipReason, BirthdayBasis, ImportedAccount, SkippedAccount,
            SkippedTransparentKey, TransparentKeySkipReason, ZewifImportReport,
        },
    };
    use zcash_keys::address::TransparentReceiver;
    use zcash_protocol::consensus::{BlockHeight, BranchId, NetworkType, NetworkUpgrade};

    use super::{
        BDBDump, BdbDumpError, BlockHash, DbDumpSource, EXPIRY_HEIGHT_MARGIN, H0, HashMap, HashSet,
        MigrateError, MigrateZcashdWalletCmd, SeedFingerprint, TrackedReceiver,
        ZCASHD_LEGACY_ACCOUNT_INDEX, ZCASHD_LEGACY_SOURCE, backfill_mined_heights,
        check_import_report, check_reimport, collect_records, derive_regtest_activations,
        describe_skipped_items, earliest_activity_estimate, enriched_document,
        has_seedless_legacy_account, mint_legacy_mnemonic, mnemonic_fingerprint, to_zewif_frontier,
        wallet_birthday,
    };

    /// Upper bound (exclusive) on how many `zcashd` wallets the generated wallet
    /// databases already hold. The guard's decision depends only on whether the set
    /// is empty and whether it contains the incoming fingerprint, so a handful is
    /// enough to exercise both.
    const MAX_IMPORTED_WALLETS: usize = 8;

    /// A non-empty set of distinct seed fingerprints, standing in for the `zcashd`
    /// wallets already imported into a wallet database.
    fn imported_fingerprints() -> impl Strategy<Value = HashSet<SeedFingerprint>> {
        proptest::collection::hash_set(any::<[u8; 32]>(), 1..MAX_IMPORTED_WALLETS)
            .prop_map(|set| set.into_iter().map(SeedFingerprint::from_bytes).collect())
    }

    proptest! {
        #[test]
        fn reimport_into_an_empty_wallet_is_allowed(
            incoming in proptest::option::of(any::<[u8; 32]>()),
            allow_multiple in any::<bool>(),
        ) {
            prop_assert!(check_reimport(
                &HashSet::new(),
                incoming.map(SeedFingerprint::from_bytes),
                allow_multiple,
            )
            .is_ok());
        }

        #[test]
        fn reimport_without_the_flag_is_refused_whatever_the_wallet(
            existing in imported_fingerprints(),
            incoming in proptest::option::of(any::<[u8; 32]>()),
        ) {
            prop_assert!(matches!(
                check_reimport(&existing, incoming.map(SeedFingerprint::from_bytes), false),
                Err(MigrateError::MultiImportDisabled)
            ));
        }

        #[test]
        fn reimport_of_an_already_imported_wallet_is_refused_as_a_duplicate(
            existing in imported_fingerprints(),
            pick in any::<proptest::sample::Index>(),
        ) {
            let fp = *pick.get(&existing.iter().copied().collect::<Vec<_>>());
            for allow_multiple in [false, true] {
                let result = check_reimport(&existing, Some(fp), allow_multiple);
                if allow_multiple {
                    prop_assert!(matches!(result, Err(MigrateError::DuplicateImport(d)) if d == fp));
                } else {
                    prop_assert!(matches!(result, Err(MigrateError::MultiImportDisabled)));
                }
            }
        }

        #[test]
        fn reimport_of_a_new_wallet_is_allowed_with_the_flag(
            existing in imported_fingerprints(),
            incoming in any::<[u8; 32]>(),
        ) {
            let incoming = SeedFingerprint::from_bytes(incoming);
            prop_assume!(!existing.contains(&incoming));
            prop_assert!(check_reimport(&existing, Some(incoming), true).is_ok());
        }

        /// The known limitation: with no decodable mnemonic fingerprint there is
        /// nothing to compare, so the duplicate check cannot fire. The migration
        /// guide warns operators about this case.
        #[test]
        fn reimport_without_a_fingerprint_is_not_detected_as_a_duplicate(
            existing in imported_fingerprints(),
        ) {
            prop_assert!(check_reimport(&existing, None, true).is_ok());
        }
    }

    fn node(byte: u8) -> MerkleHashOrchard {
        let mut bytes = [0u8; 32];
        bytes[0] = byte;
        MerkleHashOrchard::from_bytes(&bytes).expect("valid field element")
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn db_dump_layouts_are_relative_to_the_backend() {
        for (dir, prefix) in [
            ("/usr/bin", "/usr"),
            ("/usr/local/bin", "/usr/local"),
            ("/nix/store/hash-zallet/bin", "/nix/store/hash-zallet"),
            ("/opt/zallet", "/opt/zallet"),
            ("/tmp/bin", "/tmp/bin"),
            ("/nix/store/pkg/other/bin", "/nix/store/pkg/other/bin"),
        ] {
            let exe = Path::new(dir).join("zallet-zebra");
            assert_eq!(
                super::bundled_db_dump_prefix(&exe).expect("absolute backend path"),
                Path::new(prefix)
            );
        }
        assert!(super::bundled_db_dump_prefix(Path::new("zallet-zebra")).is_err());
    }

    #[test]
    fn db_dump_override_never_consults_the_bundle() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let resolve = || super::db_dump_path(Some(root.path()), || panic!("unexpected lookup"));
        let bin = root.path().join("zcutil/bin");
        let helper = bin.join("db_dump");
        assert!(matches!(
            resolve(),
            Err(MigrateError::DbDumpNotInInstallDir(path)) if path == helper
        ));

        std::fs::create_dir_all(&bin)?;
        std::fs::write(&helper, [])?;
        assert_eq!(
            resolve().expect("explicit helper present"),
            DbDumpSource::Path(helper)
        );
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn db_dump_has_no_bundle_on_other_platforms() {
        let source = super::db_dump_path(None, || panic!("unexpected lookup"));
        assert_eq!(
            source.expect("fallback"),
            DbDumpSource::ZewifLookup {
                absent_bundle: None
            }
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn db_dump_only_falls_back_for_an_absent_bundle() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let resolve = || super::db_dump_path(None, || Ok(root.path().join("zallet-zebra")));
        let libexec = root.path().join("libexec");
        let dir = libexec.join("zallet");
        let helper = dir.join("db_dump");
        // Each fallback names the full path of the absent helper.
        let fallback = || DbDumpSource::ZewifLookup {
            absent_bundle: Some(helper.clone()),
        };
        assert_eq!(resolve().expect("no bundle"), fallback());

        // A non-directory is a broken bundle. The error names the failed path.
        std::fs::write(&libexec, [])?;
        assert!(matches!(
            resolve(),
            Err(MigrateError::DbDumpLookup { path, .. }) if path == dir
        ));
        std::fs::remove_file(&libexec)?;

        std::fs::create_dir_all(&dir)?;
        assert_eq!(resolve().expect("no helper in the bundle"), fallback());
        std::fs::write(&helper, [])?;
        assert_eq!(
            resolve().expect("bundled helper present"),
            DbDumpSource::Path(helper.clone())
        );

        std::fs::remove_file(&helper)?;
        std::os::unix::fs::symlink("missing", &helper)?;
        assert_eq!(
            resolve().expect("dangling link is present"),
            DbDumpSource::Path(helper.clone())
        );

        assert!(matches!(
            super::db_dump_path(None, || Err(io::ErrorKind::PermissionDenied.into())),
            Err(MigrateError::BackendLocation(e)) if e.kind() == io::ErrorKind::PermissionDenied
        ));
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn db_dump_rejects_dangling_bundle_directories() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let resolve = || super::db_dump_path(None, || Ok(root.path().join("zallet-zebra")));
        let helper = root.path().join("libexec/zallet/db_dump");
        let fallback = || DbDumpSource::ZewifLookup {
            absent_bundle: Some(helper.clone()),
        };
        for (name, target) in [("libexec", "lib"), ("libexec/zallet", "helpers")] {
            assert_eq!(resolve().expect("missing directory"), fallback());
            let target = root.path().join(target);
            let link = root.path().join(name);
            std::os::unix::fs::symlink(&target, &link)?;
            assert!(
                matches!(
                    resolve(),
                    Err(MigrateError::DbDumpLookup { path, .. }) if path == link
                ),
                "dangling {name}"
            );
            std::fs::create_dir(target)?;
        }

        assert_eq!(resolve().expect("missing helper"), fallback());
        std::fs::write(&helper, [])?;
        assert_eq!(
            resolve().expect("working directory links"),
            DbDumpSource::Path(helper.clone())
        );
        Ok(())
    }

    #[test]
    fn db_dump_not_found_is_limited_to_failed_path_lookup() {
        let wallet = Path::new("wallet.dat");
        let exec = |path: &str, kind: io::ErrorKind| BdbDumpError::DbDumpExec {
            db_dump_path: path.into(),
            filepath: wallet.into(),
            source: kind.into(),
        };
        let missing = || exec("db_dump", io::ErrorKind::NotFound);
        assert!(matches!(
            super::db_dump_error(missing(), wallet, |_| false),
            MigrateError::DbDumpNotFound
        ));
        assert!(matches!(
            super::db_dump_error(missing(), wallet, |_| true),
            MigrateError::Zewif { .. }
        ));
        for failure in [
            exec("libexec/zallet/db_dump", io::ErrorKind::NotFound),
            exec("db_dump", io::ErrorKind::PermissionDenied),
            #[cfg(unix)]
            BdbDumpError::DbDumpFailed {
                status: std::os::unix::process::ExitStatusExt::from_raw(nix::libc::SIGTERM),
                stderr: String::new(),
            },
            BdbDumpError::UnmatchedKey,
            BdbDumpError::NonUniqueKeys,
        ] {
            let expected = std::mem::discriminant(&failure);
            let mapped =
                super::db_dump_error(failure, wallet, |_| panic!("unexpected PATH lookup"));
            let MigrateError::Zewif {
                error_type: super::ZewifError::BdbDump,
                error,
                ..
            } = mapped
            else {
                panic!("expected the original dump error");
            };
            let source = error
                .downcast_ref::<BdbDumpError>()
                .expect("typed dump error");
            assert_eq!(std::mem::discriminant(source), expected);
        }
    }

    /// A database key whose keyname length prefix promises more bytes than follow, so
    /// it cannot be parsed.
    const UNPARSABLE_DB_KEY: [u8; 2] = [0x05, b'a'];

    /// A dump holding a single record, stored under [`UNPARSABLE_DB_KEY`].
    fn dump_with_unparsable_key() -> BDBDump {
        BDBDump {
            header_records: HashMap::new(),
            data_records: HashMap::from([(
                zewif::Data::from_slice(&UNPARSABLE_DB_KEY),
                zewif::Data::new(),
            )]),
        }
    }

    #[test]
    fn unparsable_db_key_aborts_by_default() {
        assert!(collect_records(&dump_with_unparsable_key(), false).is_err());
    }

    #[test]
    fn unparsable_db_key_is_skipped_with_allow_warnings() {
        let dump = collect_records(&dump_with_unparsable_key(), true)
            .expect("an unparsable key is skipped when warnings are allowed");
        assert!(dump.records().is_empty());
    }

    #[test]
    fn check_network_accepts_matching_networks() {
        assert!(
            MigrateZcashdWalletCmd::check_network(&zewif::Network::Mainnet, NetworkType::Main)
                .is_ok()
        );
        assert!(
            MigrateZcashdWalletCmd::check_network(&zewif::Network::Testnet, NetworkType::Test)
                .is_ok()
        );
        assert!(
            MigrateZcashdWalletCmd::check_network(
                &zewif::Network::Regtest(zewif::RegtestParams::default()),
                NetworkType::Regtest,
            )
            .is_ok()
        );
    }

    #[test]
    fn check_network_rejects_mismatch() {
        assert!(matches!(
            MigrateZcashdWalletCmd::check_network(&zewif::Network::Testnet, NetworkType::Main),
            Err(MigrateError::NetworkMismatch { .. })
        ));
        assert!(matches!(
            MigrateZcashdWalletCmd::check_network(
                &zewif::Network::Regtest(zewif::RegtestParams::default()),
                NetworkType::Main,
            ),
            Err(MigrateError::NetworkMismatch { .. })
        ));
    }

    #[test]
    fn spending_key_addresses_follow_importer_registration() {
        use transparent::address::TransparentAddress;
        use zcash_client_sqlite::zewif::{
            SkippedTransparentKey, TransparentKeySkipReason, ZewifImportReport,
        };
        use zcash_keys::encoding::AddressCodec;
        use zcash_protocol::consensus::MAIN_NETWORK;

        let pubkey = |byte: u8| {
            secp256k1::SecretKey::from_secret_bytes([byte; 32])
                .expect("valid secret key")
                .public_key()
        };
        let entry = |pubkey_bytes: Vec<u8>| {
            zewif::TransparentKeyEntry::new(
                zewif::transparent::TransparentPubKey::from_bytes(pubkey_bytes)
                    .expect("valid pubkey bytes"),
                zewif::transparent::TransparentSpendingKey::new("unused"),
            )
        };

        let registered = pubkey(0x01);
        let unowned = pubkey(0x02);
        let uncompressed = pubkey(0x03);
        let derived = pubkey(0x04);

        let mut store = zewif::SecretStore::new();
        store.add_transparent_key(entry(registered.serialize().to_vec()));
        // Registered keys may repeat in the store; the address must not.
        store.add_transparent_key(entry(registered.serialize().to_vec()));
        store.add_transparent_key(entry(unowned.serialize().to_vec()));
        store.add_transparent_key(entry(uncompressed.serialize_uncompressed().to_vec()));
        // zcashd stored seed-derived keys as `key` records too; these must keep
        // the importer's gap-inferred exposure.
        store.add_transparent_key(entry(derived.serialize().to_vec()));

        let mut report = ZewifImportReport::default();
        report.skipped_transparent_keys.push(SkippedTransparentKey {
            address: Some(TransparentAddress::from_pubkey(&unowned).encode(&MAIN_NETWORK)),
            reason: TransparentKeySkipReason::NoOwningAccount,
        });
        report.skipped_transparent_keys.push(SkippedTransparentKey {
            address: None,
            reason: TransparentKeySkipReason::UncompressedPubKey,
        });

        let derived_receivers = HashSet::from([TransparentAddress::from_pubkey(&derived)]);

        assert_eq!(
            super::registered_spending_key_addresses(
                &store,
                &report,
                &MAIN_NETWORK,
                &derived_receivers,
            ),
            vec![TransparentAddress::from_pubkey(&registered)],
        );
    }

    /// Exposure marking after a migration covers exactly the P2SH addresses the
    /// importer registered a redeem script for and did not already expose: a
    /// standalone pubkey, a bare imported address and a derived receiver each belong
    /// to another step, an address the import exposed keeps the height its
    /// transactions established, and one the wallet cannot judge is marked, because
    /// the migration knows what the wallet does not. The selection is returned in
    /// address order, so a run does not depend on the iteration order of the wallet's
    /// receiver map.
    #[test]
    fn unexposed_script_addresses_selects_only_unexposed_p2sh() {
        use transparent::address::TransparentAddress;
        use zcash_client_backend::wallet::{Exposure, GapMetadata, TransparentAddressMetadata};
        use zcash_keys::keys::transparent::{NonHardenedChildIndex, TransparentKeyScope};
        use zcash_script::script::{Code, Redeem};

        // A P2PKH-shaped redeem script, with its hash varied per address so that no
        // two registered scripts are identical.
        let redeem = |byte: u8| {
            let mut script = hex::decode("76a91411695b6cd891484c2d49ec5aa738ec2b2f89777788ac")
                .expect("valid hex");
            script[3] = byte;
            Redeem::parse(&Code(script)).expect("valid redeem script")
        };
        let exposed = Exposure::Exposed {
            at_height: BlockHeight::from_u32(100),
            gap_metadata: GapMetadata::DerivationUnknown,
        };
        let pubkey = secp256k1::SecretKey::from_secret_bytes([0x01; 32])
            .expect("valid secret key")
            .public_key();

        let unexposed_high = TransparentAddress::ScriptHash([0x0b; 20]);
        let unexposed_low = TransparentAddress::ScriptHash([0x0a; 20]);
        let unknowable = TransparentAddress::ScriptHash([0x0f; 20]);

        let receivers = vec![
            (
                unexposed_high,
                TransparentAddressMetadata::standalone_script(
                    redeem(0x0b),
                    Exposure::Unknown,
                    None,
                ),
            ),
            (
                unexposed_low,
                TransparentAddressMetadata::standalone_script(
                    redeem(0x0a),
                    Exposure::Unknown,
                    None,
                ),
            ),
            // Already exposed by the import, at the height its transactions revealed.
            (
                TransparentAddress::ScriptHash([0x0c; 20]),
                TransparentAddressMetadata::standalone_script(redeem(0x0c), exposed, None),
            ),
            // The wallet cannot tell whether this one was exposed; the migration can.
            // A redeem script reached the zcashd wallet only because its address was
            // already in use outside it.
            (
                unknowable,
                TransparentAddressMetadata::standalone_script(
                    redeem(0x0f),
                    Exposure::CannotKnow,
                    None,
                ),
            ),
            // Handled by `register_watch_pubkeys` / `expose_spending_key_addresses`.
            (
                TransparentAddress::from_pubkey(&pubkey),
                TransparentAddressMetadata::standalone_p2pkh(pubkey, Exposure::Unknown, None),
            ),
            // A P2SH address imported without its redeem script: nothing to spend
            // with, and not something this migration path registers.
            (
                TransparentAddress::ScriptHash([0x0d; 20]),
                TransparentAddressMetadata::standalone_address(Exposure::Unknown, None),
            ),
            // Derived receivers keep the importer's gap-inferred exposure.
            (
                TransparentAddress::PublicKeyHash([0x0e; 20]),
                TransparentAddressMetadata::derived(
                    TransparentKeyScope::EXTERNAL,
                    NonHardenedChildIndex::ZERO,
                    Exposure::Unknown,
                    None,
                ),
            ),
        ];

        assert_eq!(
            super::unexposed_script_addresses(
                receivers
                    .into_iter()
                    .map(|(address, meta)| (TransparentReceiver::Legacy(address), meta)),
            ),
            vec![unexposed_low, unexposed_high, unknowable],
        );
    }

    /// A document address entry for `address`, as zcashd's `importaddress <address>`
    /// records one: watched, with no key material of any kind.
    fn watched_taddr(
        address: transparent::address::TransparentAddress,
    ) -> zewif::transparent::Address {
        use zcash_keys::encoding::AddressCodec;
        use zcash_protocol::consensus::MAIN_NETWORK;

        zewif::transparent::Address::new(address.encode(&MAIN_NETWORK))
    }

    /// Wraps a transparent address entry as the document records it on an account.
    fn document_address(taddr: zewif::transparent::Address) -> zewif::Address {
        zewif::Address::new(zewif::ProtocolAddress::Transparent(taddr))
    }

    /// A document account named `name`, recording `addresses`.
    fn account_with(name: &str, addresses: Vec<zewif::Address>) -> zewif::Account {
        let mut account = zewif::Account::new(zewif::AccountViewingKey::TransparentAddressSet);
        account.set_name(name);
        for address in addresses {
            account.add_address(address);
        }
        account
    }

    /// A watched pubkey whose address the wallet already tracks is not this step's to
    /// register: the wallet rejects an import of a pubkey another account holds, which
    /// would fail a migration that has already committed, and an address held as a
    /// derived receiver must keep the exposure its derivation gives it. An entry with a
    /// spend authority belongs to the importer and one with no key material at all is
    /// not migrated, while a pubkey zcashd stored uncompressed is counted
    /// rather than tracked under an address zcashd never used. Bytes of compressed
    /// length that do not decode to a point are counted apart from those, so the two
    /// reasons a watch-only entry was declined stay distinguishable in the warnings.
    #[test]
    fn watch_pubkeys_exclude_what_the_wallet_already_tracks() {
        use transparent::address::TransparentAddress;

        let key = |byte: u8| {
            secp256k1::SecretKey::from_secret_bytes([byte; 32])
                .expect("valid secret key")
                .public_key()
        };
        let fresh = key(0x01);
        let already_tracked = key(0x02);
        let uncompressed = key(0x03);
        let spendable = key(0x04);
        let unparsable = key(0x06);

        let pubkey_entry = |pubkey: &secp256k1::PublicKey, bytes: Vec<u8>| {
            let mut entry = watched_taddr(TransparentAddress::from_pubkey(pubkey));
            entry.set_pubkey(
                zewif::transparent::TransparentPubKey::from_bytes(bytes)
                    .expect("valid pubkey bytes"),
            );
            entry
        };

        let mut spendable_entry = pubkey_entry(&spendable, spendable.serialize().to_vec());
        spendable_entry
            .set_spend_authority(zewif::transparent::TransparentSpendAuthority::Imported);

        let account = account_with(
            "Legacy",
            vec![
                document_address(pubkey_entry(&fresh, fresh.serialize().to_vec())),
                document_address(pubkey_entry(
                    &already_tracked,
                    already_tracked.serialize().to_vec(),
                )),
                document_address(pubkey_entry(
                    &uncompressed,
                    uncompressed.serialize_uncompressed().to_vec(),
                )),
                // Compressed length, so `is_compressed` admits it, but `0x00` is not a
                // point encoding prefix, so parsing is what rejects it.
                document_address(pubkey_entry(&unparsable, vec![0x00; 33])),
                document_address(spendable_entry),
                document_address(watched_taddr(TransparentAddress::ScriptHash([0x05; 20]))),
            ],
        );

        assert_eq!(
            super::account_watch_pubkeys(
                &account,
                account_uuid(0),
                &HashMap::from([(
                    TransparentAddress::from_pubkey(&already_tracked),
                    TrackedReceiver::Derived,
                )]),
            ),
            (vec![fresh], 1, 1),
        );
    }

    /// An `AccountUuid` distinguishable by its last byte, for the tests that care
    /// which account holds a receiver rather than what its id is.
    fn account_uuid(byte: u8) -> AccountUuid {
        let mut bytes = [0u8; 16];
        bytes[15] = byte;
        AccountUuid::from_uuid(uuid::Uuid::from_bytes(bytes))
    }

    /// A standalone row is only another account's to keep. One the importing account
    /// already holds is still this step's to register: re-importing the same pubkey
    /// there is idempotent, and a row imported by address alone -- as `zallet
    /// import-address` creates -- is upgraded in place with the pubkey and then
    /// exposed. Skipping it would leave an address the wallet watches but
    /// `listaddresses` never reports. A derived receiver stays excluded either way,
    /// since it must keep the exposure its derivation gives it.
    #[test]
    fn watch_pubkeys_keep_a_standalone_row_held_by_the_importing_account() {
        use transparent::address::TransparentAddress;

        let key = |byte: u8| {
            secp256k1::SecretKey::from_secret_bytes([byte; 32])
                .expect("valid secret key")
                .public_key()
        };
        let ours = key(0x01);
        let theirs = key(0x02);
        let derived = key(0x03);

        let pubkey_entry = |pubkey: &secp256k1::PublicKey| {
            let mut entry = watched_taddr(TransparentAddress::from_pubkey(pubkey));
            entry.set_pubkey(
                zewif::transparent::TransparentPubKey::from_bytes(pubkey.serialize().to_vec())
                    .expect("valid pubkey bytes"),
            );
            entry
        };

        let account = account_with(
            "Legacy",
            vec![
                document_address(pubkey_entry(&ours)),
                document_address(pubkey_entry(&theirs)),
                document_address(pubkey_entry(&derived)),
            ],
        );

        let importing = account_uuid(0);
        let other = account_uuid(1);
        let tracked = HashMap::from([
            (
                TransparentAddress::from_pubkey(&ours),
                TrackedReceiver::Standalone(importing),
            ),
            (
                TransparentAddress::from_pubkey(&theirs),
                TrackedReceiver::Standalone(other),
            ),
            (
                TransparentAddress::from_pubkey(&derived),
                TrackedReceiver::Derived,
            ),
        ]);

        assert_eq!(
            super::account_watch_pubkeys(&account, importing, &tracked),
            (vec![ours], 0, 0),
        );
    }

    #[test]
    fn regtest_activations_mirror_configured_parameters() {
        // Distinct heights per upgrade, with NU6.1 onwards left unactivated, so that
        // each upgrade is checked against its own height.
        let params = zcash_protocol::local_consensus::LocalNetwork::new(&[
            (NetworkUpgrade::Overwinter, BlockHeight::from_u32(1)),
            (NetworkUpgrade::Sapling, BlockHeight::from_u32(2)),
            (NetworkUpgrade::Blossom, BlockHeight::from_u32(3)),
            (NetworkUpgrade::Heartwood, BlockHeight::from_u32(4)),
            (NetworkUpgrade::Canopy, BlockHeight::from_u32(5)),
            (NetworkUpgrade::Nu5, BlockHeight::from_u32(6)),
            (NetworkUpgrade::Nu6, BlockHeight::from_u32(7)),
        ])
        .expect("the heights ascend with the upgrades");

        let expected = zewif::RegtestParams::new(
            [
                (BranchId::Overwinter, 1),
                (BranchId::Sapling, 2),
                (BranchId::Blossom, 3),
                (BranchId::Heartwood, 4),
                (BranchId::Canopy, 5),
                (BranchId::Nu5, 6),
                (BranchId::Nu6, 7),
            ]
            .into_iter()
            .map(|(branch_id, height)| (u32::from(branch_id), height))
            .collect(),
        );
        match derive_regtest_activations(&params) {
            zewif_zcashd::RegtestActivations::Schedule(schedule) => {
                assert_eq!(schedule, expected)
            }
            _ => panic!("expected an activation schedule"),
        }
    }

    #[test]
    fn frontier_conversion_preserves_structure() {
        let empty: Frontier<MerkleHashOrchard, 32> = Frontier::empty();
        assert!(matches!(
            to_zewif_frontier(&empty, |n| n.to_bytes()),
            zewif::Frontier::Empty
        ));

        let frontier: Frontier<MerkleHashOrchard, 32> =
            Frontier::from_parts(Position::from(1), node(2), vec![node(3)])
                .expect("valid frontier");
        match to_zewif_frontier(&frontier, |n| n.to_bytes()) {
            zewif::Frontier::NonEmpty(data) => {
                assert_eq!(data.position(), 1);
                assert_eq!(data.leaf().as_bytes(), &node(2).to_bytes());
                assert_eq!(data.ommers().len(), 1);
                assert_eq!(data.ommers()[0].as_bytes(), &node(3).to_bytes());
            }
            zewif::Frontier::Empty => panic!("frontier should be non-empty"),
        }
    }

    fn imported_account(name: &str) -> ImportedAccount {
        ImportedAccount {
            name: name.into(),
            account_uuid: AccountUuid::from_uuid(uuid::Uuid::nil()),
            birthday_basis: BirthdayBasis::ChainState,
        }
    }

    fn skipped_account(name: &str) -> SkippedAccount {
        SkippedAccount {
            name: name.into(),
            reason: AccountSkipReason::SproutViewingKey,
        }
    }

    fn skipped_transparent_key() -> SkippedTransparentKey {
        SkippedTransparentKey {
            address: Some("t1ExampleAddress".into()),
            reason: TransparentKeySkipReason::NoOwningAccount,
        }
    }

    #[test]
    fn empty_import_from_nonempty_document_is_a_hard_error() {
        let report = ZewifImportReport::default();
        for allow_partial_import in [false, true] {
            assert!(matches!(
                check_import_report(&report, 1, allow_partial_import),
                Err(MigrateError::NothingImported {
                    document_account_count: 1
                })
            ));
        }
    }

    #[test]
    fn empty_import_from_empty_document_is_not_an_error() {
        assert!(check_import_report(&ZewifImportReport::default(), 0, false).is_ok());
    }

    #[test]
    fn skipped_accounts_fail_without_allow_partial_import() {
        let report = ZewifImportReport {
            imported_accounts: vec![imported_account("imported")],
            skipped_accounts: vec![skipped_account("sprout")],
            ..Default::default()
        };
        assert!(matches!(
            check_import_report(&report, 2, false),
            Err(MigrateError::PartialImport { .. })
        ));
        assert!(check_import_report(&report, 2, true).is_ok());
    }

    #[test]
    fn skipped_transparent_keys_fail_without_allow_partial_import() {
        let report = ZewifImportReport {
            imported_accounts: vec![imported_account("imported")],
            skipped_transparent_keys: vec![skipped_transparent_key()],
            ..Default::default()
        };
        assert!(matches!(
            check_import_report(&report, 1, false),
            Err(MigrateError::PartialImport { .. })
        ));
        assert!(check_import_report(&report, 1, true).is_ok());
    }

    #[test]
    fn all_skipped_report_fails_hard_despite_allow_partial_import() {
        let report = ZewifImportReport {
            skipped_accounts: vec![skipped_account("sprout")],
            ..Default::default()
        };
        assert!(matches!(
            check_import_report(&report, 1, true),
            Err(MigrateError::NothingImported {
                document_account_count: 1
            })
        ));
    }

    #[test]
    fn describe_skipped_items_renders_accounts_and_keys() {
        crate::i18n::load_languages(&[]);
        let skipped_accounts = vec![
            SkippedAccount {
                name: "sprout account".into(),
                reason: AccountSkipReason::SproutViewingKey,
            },
            SkippedAccount {
                name: "bare taddrs".into(),
                reason: AccountSkipReason::TransparentAddressSetWithoutSeed,
            },
        ];
        let skipped_transparent_keys = vec![
            SkippedTransparentKey {
                address: None,
                reason: TransparentKeySkipReason::UncompressedPubKey,
            },
            SkippedTransparentKey {
                address: Some("t1ExampleAddress".into()),
                reason: TransparentKeySkipReason::NoOwningAccount,
            },
            SkippedTransparentKey {
                address: None,
                reason: TransparentKeySkipReason::NoOwningAccount,
            },
        ];
        let rendered = describe_skipped_items(&skipped_accounts, &skipped_transparent_keys);
        // One bulleted item per skipped account or key.
        assert_eq!(rendered.matches("  - ").count(), 5);
        assert!(rendered.starts_with("  - "));
        assert!(rendered.contains("'sprout account'"));
        assert!(rendered.contains("'bare taddrs'"));
        assert!(rendered.contains("'t1ExampleAddress'"));
        assert!(rendered.contains("unknown address"));
    }

    #[test]
    fn clean_report_passes() {
        let report = ZewifImportReport {
            imported_accounts: vec![imported_account("imported")],
            // Representability limits do not fail the migration.
            redeem_scripts_not_representable: 2,
            transactions_without_raw_data: 3,
            ..Default::default()
        };
        assert!(check_import_report(&report, 1, false).is_ok());
    }

    fn test_document() -> (zewif::Zewif, zewif::SeedFingerprint, zewif::SeedFingerprint) {
        let legacy_fp = zewif_zcashd::zcashd_wallet::encode_seed_fingerprint(&[1u8; 32]);
        let mnemonic_fp = zewif_zcashd::zcashd_wallet::encode_seed_fingerprint(&[2u8; 32]);

        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(2_000_000),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );
        let mut wallet = zewif::ZewifWallet::new(zewif::Network::Testnet);

        let mut legacy = zewif::Account::new(zewif::AccountViewingKey::TransparentAddressSet);
        legacy.set_name("Legacy");
        legacy.set_key_source(zewif::KeySource::Derived(zewif::DerivedKeySource::new(
            legacy_fp.clone(),
            ZCASHD_LEGACY_ACCOUNT_INDEX,
            None,
        )));
        wallet.add_account(legacy);
        document.add_wallet(wallet);

        // A mined transaction: it carries a block position.
        let txid = zewif::TxId::from_bytes([4u8; 32]);
        let mut tx = zewif::Transaction::new(txid);
        tx.set_block_position(zewif::TxBlockPosition::new(
            zewif::BlockHash::from_bytes([7u8; 32]),
            0,
        ));
        document.add_transaction(txid, tx);

        (document, legacy_fp, mnemonic_fp)
    }

    #[test]
    fn enrichment_normalizes_legacy_derivation_and_retains_transactions() {
        let (mut document, _legacy_fp, mnemonic_fp) = test_document();

        // Add a never-mined transaction (no block position) alongside the mined one
        // from `test_document`; a chain scan cannot recover it, so enrichment must
        // keep it.
        let unmined_txid = zewif::TxId::from_bytes([5u8; 32]);
        document.add_transaction(unmined_txid, zewif::Transaction::new(unmined_txid));

        let enriched = enriched_document(
            &document,
            None,
            Some(&mnemonic_fp),
            None,
            None,
            Some(BlockHeight::from_u32(1_900_000)),
        );

        let account = &enriched.wallets()[0].accounts()[0];
        match account.key_source() {
            Some(zewif::KeySource::Derived(derived)) => {
                assert_eq!(derived.seed_fingerprint(), &mnemonic_fp);
                assert_eq!(derived.account_index(), ZCASHD_LEGACY_ACCOUNT_INDEX);
            }
            other => panic!("unexpected key source: {other:?}"),
        }
        // The no-scan estimate fills in the missing birthday.
        assert_eq!(
            account.birthday_height(),
            Some(zewif::BlockHeight::from_u32(1_900_000))
        );
        // Both the mined and the unmined transaction are retained for direct import.
        assert_eq!(enriched.transactions().len(), 2);
        assert!(enriched.transactions().contains_key(&unmined_txid));
    }

    #[test]
    fn enrichment_applies_chain_state_and_retains_transactions() {
        let (document, legacy_fp, _mnemonic_fp) = test_document();

        let mut chain_state = zewif::ChainState::new(zewif::BlockHeight::from_u32(1_500_000));
        chain_state.set_block_hash(zewif::BlockHash::from_bytes([8u8; 32]));

        let enriched = enriched_document(
            &document,
            None,
            None,
            Some(&chain_state),
            Some(BlockHeight::from_u32(2_000_000)),
            None,
        );

        let account = &enriched.wallets()[0].accounts()[0];
        // Without a mnemonic fingerprint the legacy derivation is untouched.
        match account.key_source() {
            Some(zewif::KeySource::Derived(derived)) => {
                assert_eq!(derived.seed_fingerprint(), &legacy_fp);
            }
            other => panic!("unexpected key source: {other:?}"),
        }
        assert_eq!(
            account
                .birthday_chain_state()
                .map(|cs| u32::from(cs.height())),
            Some(1_500_000)
        );
        assert_eq!(
            account.recover_until_height(),
            Some(zewif::BlockHeight::from_u32(2_000_000))
        );
        assert_eq!(enriched.transactions().len(), 1);
    }

    /// A document as produced from a wallet with no HD seed material: the legacy
    /// account arrives with `KeySource::Imported`, alongside an unrelated imported
    /// account.
    fn seedless_document() -> zewif::Zewif {
        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(2_000_000),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );
        let mut wallet = zewif::ZewifWallet::new(zewif::Network::Testnet);

        let mut legacy = zewif::Account::new(zewif::AccountViewingKey::TransparentAddressSet);
        legacy.set_name("Legacy");
        legacy.set_key_source(zewif::KeySource::Imported);
        legacy.set_provenance(ZCASHD_LEGACY_SOURCE);
        wallet.add_account(legacy);

        let mut other = zewif::Account::new(zewif::AccountViewingKey::TransparentAddressSet);
        other.set_name("Other");
        other.set_key_source(zewif::KeySource::Imported);
        wallet.add_account(other);

        document.add_wallet(wallet);
        document
    }

    /// An imported Sapling account carrying the legacy provenance used
    /// by earlier migration implementations.
    fn imported_legacy_sapling_account() -> zewif::Account {
        /// Deterministic seed for the standalone Sapling test key.
        const SEED: [u8; 32] = [0xAB; 32];

        let key = zcash_keys::keys::sapling::spending_key(
            &SEED,
            zcash_protocol::consensus::NetworkConstants::coin_type(&NetworkType::Test),
            zip32::AccountId::ZERO,
        )
        .expect("valid Sapling derivation");

        #[allow(deprecated)]
        let efvk = key.to_extended_full_viewing_key();

        let encoding = zcash_keys::encoding::encode_extended_full_viewing_key(
            zcash_keys::constants::testnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            &efvk,
        );

        let mut account = zewif::Account::new(zewif::AccountViewingKey::SaplingExtFvk(
            zewif::sapling::SaplingExtendedFullViewingKey::new(encoding),
        ));
        account.set_name("Imported Sapling");
        account.set_provenance(ZCASHD_LEGACY_SOURCE);
        account.set_key_source(zewif::KeySource::Imported);
        account
    }

    /// A test document containing the supplied accounts in one wallet.
    fn legacy_candidate_document(
        accounts: impl IntoIterator<Item = zewif::Account>,
    ) -> zewif::Zewif {
        let template = seedless_document();
        let mut document = zewif::Zewif::new(
            template.export_height(),
            template.export_height_block_hash(),
        );
        let mut wallet = zewif::ZewifWallet::new(zewif::Network::Testnet);

        for account in accounts {
            wallet.add_account(account);
        }

        document.add_wallet(wallet);
        document
    }

    /// Legacy provenance alone does not identify the synthesized account.
    #[test]
    fn seedless_legacy_regression_sapling_does_not_trigger_minting() {
        let document = legacy_candidate_document([imported_legacy_sapling_account()]);

        assert!(!has_seedless_legacy_account(&document));
    }

    /// An unrelated Sapling account must retain its imported key source,
    /// even when it precedes the actual synthesized legacy account.
    #[test]
    fn seedless_legacy_regression_only_transparent_set_is_anchored() {
        let template = seedless_document();
        let legacy = template.wallets()[0].accounts()[0].clone();

        let document = legacy_candidate_document([imported_legacy_sapling_account(), legacy]);

        assert!(has_seedless_legacy_account(&document));

        let mut store = zewif::SecretStore::new();
        let fp = mint_legacy_mnemonic(&mut store);
        let enriched = enriched_document(&document, Some(store), Some(&fp), None, None, None);

        let expected = zewif::KeySource::Derived(zewif::DerivedKeySource::new(
            fp,
            ZCASHD_LEGACY_ACCOUNT_INDEX,
            None,
        ));

        let accounts = enriched.wallets()[0].accounts();
        assert_eq!(accounts[0].key_source(), Some(&zewif::KeySource::Imported));
        assert_eq!(accounts[1].key_source(), Some(&expected));
    }

    /// Multiple matching accounts must not acquire the same derivation.
    #[test]
    fn seedless_legacy_regression_at_most_one_account_is_anchored() {
        let template = seedless_document();
        let legacy = template.wallets()[0].accounts()[0].clone();
        let mut duplicate = legacy.clone();
        duplicate.set_name("Second legacy candidate");

        let document = legacy_candidate_document([legacy, duplicate]);

        let mut store = zewif::SecretStore::new();
        let fp = mint_legacy_mnemonic(&mut store);
        let enriched = enriched_document(&document, Some(store), Some(&fp), None, None, None);

        let expected = zewif::KeySource::Derived(zewif::DerivedKeySource::new(
            fp,
            ZCASHD_LEGACY_ACCOUNT_INDEX,
            None,
        ));

        let key_sources: Vec<_> = enriched.wallets()[0]
            .accounts()
            .iter()
            .map(|account| account.key_source())
            .collect();

        assert_eq!(
            key_sources,
            vec![Some(&expected), Some(&zewif::KeySource::Imported)]
        );
    }

    #[test]
    fn minted_mnemonic_is_stored_and_its_fingerprint_round_trips() {
        let mut store = zewif::SecretStore::new();
        let fp = mint_legacy_mnemonic(&mut store);

        let entry = store
            .seeds()
            .iter()
            .find(|entry| entry.fingerprint() == &fp)
            .expect("minted seed is stored under its fingerprint");
        let phrase = match entry.material() {
            zewif::SeedMaterial::Bip39Mnemonic(m) => m.mnemonic().clone(),
            _ => panic!("minted seed material should be a BIP 39 mnemonic"),
        };

        // The stored phrase is a valid 24-word English mnemonic whose seed
        // reproduces the stored fingerprint (the importer verifies exactly this).
        let mnemonic = bip0039::Mnemonic::<bip0039::English>::from_phrase(&phrase)
            .expect("stored phrase is a valid English mnemonic");
        assert_eq!(phrase.split_whitespace().count(), 24);
        let expected = SeedFingerprint::from_seed(&mnemonic.to_seed(""))
            .expect("BIP 39 seeds have a valid length");
        assert_eq!(
            fp,
            zewif_zcashd::zcashd_wallet::encode_seed_fingerprint(&expected.to_bytes())
        );
    }

    proptest! {
        /// A document's mnemonic is found whatever other seeds the store holds.
        #[test]
        fn mnemonic_fingerprint_is_that_of_the_stored_mnemonic(
            legacy_seed in proptest::option::of(any::<[u8; 32]>()),
        ) {
            let mut store = zewif::SecretStore::new();
            if let Some(seed) = legacy_seed {
                store.add_seed(legacy_seed_entry(seed));
            }
            let fp = mint_legacy_mnemonic(&mut store);

            prop_assert_eq!(mnemonic_fingerprint(&store), Some(fp));
        }

        /// A legacy seed is not a mnemonic: the exporter supplies the mnemonic
        /// `zcashd` would derive from it, or withholds it deliberately.
        #[test]
        fn mnemonic_fingerprint_is_absent_for_a_legacy_seed_alone(seed in any::<[u8; 32]>()) {
            let mut store = zewif::SecretStore::new();
            store.add_seed(legacy_seed_entry(seed));

            prop_assert_eq!(mnemonic_fingerprint(&store), None);
        }
    }

    /// A secret-store entry for a pre-v4.7.0 legacy HD seed.
    fn legacy_seed_entry(seed: [u8; 32]) -> zewif::SeedEntry {
        let fp = SeedFingerprint::from_seed(&seed).expect("32-byte seeds have a valid length");
        zewif::SeedEntry::new(
            zewif_zcashd::zcashd_wallet::encode_seed_fingerprint(&fp.to_bytes()),
            zewif::SeedMaterial::LegacySeed(zewif::LegacySeed::new(seed)),
        )
    }

    #[test]
    fn minting_twice_yields_distinct_mnemonics() {
        let mut store = zewif::SecretStore::new();
        let fp_a = mint_legacy_mnemonic(&mut store);
        let fp_b = mint_legacy_mnemonic(&mut store);

        assert_ne!(fp_a, fp_b);
        let phrases: Vec<_> = store
            .seeds()
            .iter()
            .map(|entry| match entry.material() {
                zewif::SeedMaterial::Bip39Mnemonic(m) => m.mnemonic().clone(),
                _ => panic!("minted seed material should be a BIP 39 mnemonic"),
            })
            .collect();
        assert_eq!(phrases.len(), 2);
        assert_ne!(phrases[0], phrases[1]);
    }

    #[test]
    fn has_seedless_legacy_account_requires_missing_derivation_root() {
        let document = seedless_document();
        let accounts = document.wallets()[0].accounts();

        assert!(has_seedless_legacy_account(&document));
        assert!(super::is_seedless_legacy_account(&accounts[0]));
        assert!(!super::is_seedless_legacy_account(&accounts[1]));

        // Keep the legacy provenance and viewing-key type unchanged so that
        // only the presence of a derived key source determines the result.
        let (derived_document, _, _) = test_document();
        let mut derived = derived_document.wallets()[0].accounts()[0].clone();
        derived.set_provenance(ZCASHD_LEGACY_SOURCE);

        assert!(!has_seedless_legacy_account(&legacy_candidate_document([
            derived,
        ])));
    }

    #[test]
    fn has_seedless_legacy_account_accepts_absent_key_source() {
        let mut legacy = zewif::Account::new(zewif::AccountViewingKey::TransparentAddressSet);
        legacy.set_provenance(ZCASHD_LEGACY_SOURCE);

        assert!(legacy.key_source().is_none());
        assert!(has_seedless_legacy_account(&legacy_candidate_document([
            legacy,
        ])));
    }

    #[test]
    fn enrichment_anchors_seedless_legacy_account_to_minted_mnemonic() {
        let document = seedless_document();
        let mut store = zewif::SecretStore::new();
        let minted_fp = mint_legacy_mnemonic(&mut store);

        let enriched =
            enriched_document(&document, Some(store), Some(&minted_fp), None, None, None);

        let accounts = enriched.wallets()[0].accounts();
        // The legacy account is anchored to the minted mnemonic.
        match accounts[0].key_source() {
            Some(zewif::KeySource::Derived(derived)) => {
                assert_eq!(derived.seed_fingerprint(), &minted_fp);
                assert_eq!(derived.account_index(), ZCASHD_LEGACY_ACCOUNT_INDEX);
                assert_eq!(derived.legacy_address_index(), None);
            }
            other => panic!("unexpected key source: {other:?}"),
        }
        // A non-legacy imported account is left untouched.
        assert_eq!(accounts[1].key_source(), Some(&zewif::KeySource::Imported));
        // The minted seed travels with the document for the importer to resolve.
        match enriched.secrets() {
            Some(zewif::Secrets::Plain(store)) => assert_eq!(store.seeds().len(), 1),
            other => panic!("unexpected secrets: {other:?}"),
        }
    }

    #[test]
    fn backfill_sets_mined_height_from_resolved_blocks_only() {
        let (mut document, _legacy_fp, _mnemonic_fp) = test_document();

        // A transaction with a zcashd-recorded (Orchard-derived) mined height;
        // backfill must not override it even though its block hash resolves to a
        // different height.
        let orchard_txid = zewif::TxId::from_bytes([5u8; 32]);
        let mut orchard_tx = zewif::Transaction::new(orchard_txid);
        orchard_tx.set_block_position(zewif::TxBlockPosition::new(
            zewif::BlockHash::from_bytes([7u8; 32]),
            1,
        ));
        orchard_tx.set_mined_height(zewif::BlockHeight::from_u32(1_600_000));
        document.add_transaction(orchard_txid, orchard_tx);

        // A transaction recorded against a block that did not resolve to a
        // main-chain height (e.g. an orphaned block).
        let orphan_txid = zewif::TxId::from_bytes([6u8; 32]);
        let mut orphan_tx = zewif::Transaction::new(orphan_txid);
        orphan_tx.set_block_position(zewif::TxBlockPosition::new(
            zewif::BlockHash::from_bytes([13u8; 32]),
            0,
        ));
        document.add_transaction(orphan_txid, orphan_tx);

        // A never-mined transaction (no block position).
        let unmined_txid = zewif::TxId::from_bytes([12u8; 32]);
        document.add_transaction(unmined_txid, zewif::Transaction::new(unmined_txid));

        let block_heights =
            HashMap::from([(BlockHash([7u8; 32]), BlockHeight::from_u32(1_700_000))]);
        backfill_mined_heights(&mut document, &block_heights);

        let txs = document.transactions();
        // The height-less transaction mined in the resolved block gains its height.
        assert_eq!(
            txs[&zewif::TxId::from_bytes([4u8; 32])].mined_height(),
            Some(zewif::BlockHeight::from_u32(1_700_000))
        );
        // The zcashd-recorded mined height is untouched.
        assert_eq!(
            txs[&orchard_txid].mined_height(),
            Some(zewif::BlockHeight::from_u32(1_600_000))
        );
        // Transactions in unresolved blocks or never mined stay height-less.
        assert_eq!(txs[&orphan_txid].mined_height(), None);
        assert_eq!(txs[&unmined_txid].mined_height(), None);
    }

    #[test]
    fn activity_estimate_covers_mined_and_unmined_transactions() {
        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(2_000_000),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );
        assert_eq!(earliest_activity_estimate(&document), None);

        // A non-expiring un-mined transaction (expiry zero) contributes nothing.
        let no_expiry_txid = zewif::TxId::from_bytes([1u8; 32]);
        let mut tx = zewif::Transaction::new(no_expiry_txid);
        tx.set_expiry_height(zewif::BlockHeight::from_u32(0));
        document.add_transaction(no_expiry_txid, tx);
        assert_eq!(earliest_activity_estimate(&document), None);

        // An un-mined transaction bounds activity by its expiry, less the margin.
        let unmined_txid = zewif::TxId::from_bytes([2u8; 32]);
        let mut tx = zewif::Transaction::new(unmined_txid);
        tx.set_expiry_height(zewif::BlockHeight::from_u32(700_000));
        document.add_transaction(unmined_txid, tx);
        assert_eq!(
            earliest_activity_estimate(&document),
            Some(BlockHeight::from_u32(700_000 - EXPIRY_HEIGHT_MARGIN))
        );

        // An earlier mined height wins; its own expiry height is irrelevant.
        let mined_txid = zewif::TxId::from_bytes([3u8; 32]);
        let mut tx = zewif::Transaction::new(mined_txid);
        tx.set_mined_height(zewif::BlockHeight::from_u32(500_000));
        tx.set_expiry_height(zewif::BlockHeight::from_u32(500_040));
        document.add_transaction(mined_txid, tx);
        assert_eq!(
            earliest_activity_estimate(&document),
            Some(BlockHeight::from_u32(500_000))
        );
    }

    #[test]
    fn activity_estimate_saturates_at_zero() {
        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(50),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );
        let txid = zewif::TxId::from_bytes([1u8; 32]);
        let mut tx = zewif::Transaction::new(txid);
        tx.set_expiry_height(zewif::BlockHeight::from_u32(40));
        document.add_transaction(txid, tx);
        assert_eq!(
            earliest_activity_estimate(&document),
            Some(BlockHeight::from_u32(0))
        );
    }

    #[test]
    fn birthday_without_activity_evidence_is_genesis() {
        let tip = BlockHeight::from_u32(2_000_000);
        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(2_000_000),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );

        // A `wallet.dat` backed up before it received anything has no transactions. Its
        // addresses may have received funds since, so the tip must not be its birthday.
        assert_eq!(wallet_birthday(&document, Some(tip)), H0);
        assert_eq!(wallet_birthday(&document, None), H0);

        // The same holds if none of its transactions bounds the wallet's activity.
        let txid = zewif::TxId::from_bytes([1u8; 32]);
        let mut tx = zewif::Transaction::new(txid);
        tx.set_expiry_height(zewif::BlockHeight::from_u32(0));
        document.add_transaction(txid, tx);
        assert_eq!(wallet_birthday(&document, Some(tip)), H0);
    }

    #[test]
    fn birthday_is_the_activity_estimate_capped_at_the_tip() {
        let mut document = zewif::Zewif::new(
            zewif::BlockHeight::from_u32(2_000_000),
            zewif::BlockHash::from_bytes([9u8; 32]),
        );
        let txid = zewif::TxId::from_bytes([1u8; 32]);
        let mut tx = zewif::Transaction::new(txid);
        tx.set_mined_height(zewif::BlockHeight::from_u32(500_000));
        document.add_transaction(txid, tx);

        for (chain_tip, expected) in [
            (Some(2_000_000), 500_000),
            (Some(400_000), 400_000),
            (None, 500_000),
        ] {
            assert_eq!(
                wallet_birthday(&document, chain_tip.map(BlockHeight::from_u32)),
                BlockHeight::from_u32(expected),
            );
        }
    }
}
