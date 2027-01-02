//! The post-quantum transparent keys of the wallet's accounts, as specified in [ZIP 333].
//!
//! `zcash_client_sqlite` makes the key at key index 0 when it derives a new account from a
//! seed. An account from an earlier Zallet release has no key. Only the seed gives the key,
//! so Zallet makes it here when the keystore can decrypt the seed.
//!
//! [ZIP 333]: https://zips.z.cash/zip-0333

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::thread;

use futures::{StreamExt, stream};
use secrecy::SecretVec;
use tracing::{error, info};
use transparent::bundle::pq::{PqKeyIndex, Scheme, bonsai::KeyMode};
use zcash_client_backend::data_api::{Account as _, AccountSource, WalletRead, WalletWrite};
use zcash_client_sqlite::{AccountUuid, error::SqliteClientError};
use zcash_keys::keys::transparent::pq::{PqKeyOrigin, SeedPqSigner, pq_receiver};
use zcash_protocol::consensus::Parameters;
use zip32::{Scope, fingerprint::SeedFingerprint};

use super::KeyStore;
use crate::error::{Error, ErrorKind};

/// The key mode of each key that Zallet makes. Zallet supports the regular mode only.
const KEY_MODE: KeyMode = KeyMode::Regular;

impl KeyStore {
    /// Makes the key at key index 0 of each account that has none.
    ///
    /// This skips an account that the wallet did not derive from a seed of this keystore. It
    /// does nothing while the keystore is locked.
    ///
    /// A failure is logged and is not returned. The wallet can use its other funds without
    /// these keys, so a failure must not prevent an unlock or a start. The next call tries
    /// again.
    ///
    /// The caller must not hold a database connection (see
    /// [`Database::handle`](crate::components::database::Database::handle)).
    pub(crate) async fn make_missing_pq_keys(&self) {
        let pending = match self.pending_pq_keys().await {
            Ok(pending) => pending,
            Err(e) => {
                error!("Failed to find the accounts without a post-quantum transparent key: {e}");
                return;
            }
        };
        for (seed_fp, accounts) in pending {
            let result = match self.decrypt_seed(&seed_fp).await {
                Ok(seed) => self.make_pq_keys(seed, accounts).await,
                Err(e) => Err(e),
            };
            match result {
                Ok(made) => info!("Made the post-quantum transparent keys of {made} accounts"),
                Err(e) => error!(
                    "Failed to make the post-quantum transparent keys of the accounts of a seed. \
                     Zallet tries again at the next unlock or start: {e}"
                ),
            }
        }
    }

    /// Returns the accounts that need a key and whose seed this keystore can decrypt, with
    /// their ZIP 32 account indices. A locked keystore can decrypt no seed.
    async fn pending_pq_keys(
        &self,
    ) -> Result<BTreeMap<SeedFingerprint, Vec<(AccountUuid, zip32::AccountId)>>, Error> {
        if self.is_locked().await {
            return Ok(BTreeMap::new());
        }
        let seeds = self.list_seed_fingerprints().await?;
        self.db
            .handle()
            .await?
            .with(|wallet| {
                let mut accounts = BTreeMap::<_, Vec<_>>::new();
                for id in wallet.get_account_ids()? {
                    // This check is first because it is fast. The read of an account decodes
                    // its viewing key, and most unlocks find no missing key.
                    if !requests_first_receiver(&wallet, id)? {
                        continue;
                    }
                    let Some(account) = wallet.get_account(id)? else {
                        continue;
                    };
                    // The wallet derived a `Derived` account from the seed itself. An account
                    // of an imported viewing key can also name a seed, but nothing proves that
                    // the seed derives that viewing key.
                    //
                    // Several accounts with a legacy address index can share one ZIP 32
                    // account index, and thus one key.
                    if let AccountSource::Derived { derivation, .. } = account.source()
                        && derivation.legacy_address_index().is_none()
                        && seeds.contains(derivation.seed_fingerprint())
                    {
                        accounts
                            .entry(*derivation.seed_fingerprint())
                            .or_default()
                            .push((id, derivation.account_index()));
                    }
                }
                Ok::<_, SqliteClientError>(accounts)
            })
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    /// Makes the keys of `accounts`, which `seed` derives. Returns the number of keys that
    /// this call stored.
    ///
    /// Each key is stored soon after its derivation. A relock, an RPC timeout or a shutdown can
    /// thus stop the work at any time, and the next call continues. After a relock, this starts
    /// at most one more derivation for each CPU core.
    async fn make_pq_keys(
        &self,
        seed: SecretVec<u8>,
        accounts: Vec<(AccountUuid, zip32::AccountId)>,
    ) -> Result<usize, Error> {
        let signer = SeedPqSigner::new(seed).map_err(|e| ErrorKind::Generic.context(e))?;
        let signer = Arc::new(signer);
        let network = self.db.params().network_type();
        let parallelism = max_parallel_derivations();

        let mut derived_keys = stream::iter(accounts)
            .map(|(account, zip32_index)| {
                let signer = signer.clone();
                let origin = PqKeyOrigin::zip333(
                    network,
                    zip32_index,
                    Scope::External,
                    PqKeyIndex::ZERO,
                    Scheme::BONSAI,
                    KEY_MODE,
                );
                crate::spawn_blocking!("Post-quantum key derivation", move || {
                    signer.public_key(&origin).map(|key| (account, key))
                })
            })
            .buffer_unordered(parallelism)
            .ready_chunks(parallelism);

        let mut made = 0;
        while !self.is_locked().await
            && let Some(derived) = derived_keys.next().await
        {
            let keys = derived
                .into_iter()
                .map(|key| {
                    key.map_err(|e| ErrorKind::Generic.context(e))?
                        .map_err(|e| ErrorKind::Generic.context(e))
                })
                .collect::<Result<Vec<_>, _>>()?;
            made += self
                .db
                .handle()
                .await?
                .with_mut(|mut wallet| {
                    // A stored receiver without its key gets no second request. Thus the two
                    // writes of an account must land together.
                    wallet.transactionally(|wdb| {
                        let mut made = 0;
                        for (account, key) in keys {
                            // Another call can have made the key after this call read the
                            // accounts.
                            if requests_first_receiver(wdb, account)? {
                                wdb.store_pq_p2sh_receivers(
                                    account,
                                    PqKeyIndex::ZERO,
                                    &[pq_receiver(&key)],
                                )?;
                                wdb.register_pq_spending_key(
                                    account,
                                    PqKeyIndex::ZERO,
                                    key,
                                    KEY_MODE,
                                )?;
                                made += 1;
                            }
                        }
                        Ok::<_, SqliteClientError>(made)
                    })
                })
                .map_err(|e| ErrorKind::Generic.context(e))?;
        }
        Ok(made)
    }
}

/// Returns the largest number of keys that are derived at the same time: one for each CPU core.
fn max_parallel_derivations() -> usize {
    thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

/// Returns whether the wallet requests the receiver at key index 0 of `account`.
///
/// After a payment to that receiver, the wallet requests the receiver at the next key index.
/// Zallet does not answer that request: the initial restrictions of ZIP 333 permit key
/// index 0 only.
fn requests_first_receiver<W: WalletRead>(
    wallet: &W,
    account: W::AccountId,
) -> Result<bool, W::Error> {
    Ok(wallet
        .pq_p2sh_receiver_request(account)?
        .is_some_and(|request| *request.indices().start() == PqKeyIndex::ZERO))
}

/// Helpers for tests that need an account with or without a post-quantum key.
#[cfg(test)]
pub(crate) mod testing {
    use rusqlite::types::Value;
    use secrecy::{ExposeSecret, SecretVec};
    use transparent::bundle::pq::{PqKeyIndex, Scheme, bonsai::KeyMode};
    use zcash_client_backend::data_api::WalletRead;
    use zcash_client_sqlite::AccountUuid;
    use zcash_keys::keys::transparent::pq::{PqKeyOrigin, SeedPqSigner, pq_receiver};
    use zcash_protocol::consensus::Parameters;
    use zip32::{AccountId, Scope};

    use crate::components::database::Database;

    /// Removes the post-quantum receiver and key of each account.
    ///
    /// Each account is then as a Zallet release without these keys created it: the wallet
    /// library writes the key to this table row only.
    pub(crate) async fn remove_pq_keys(db: &Database) {
        db.handle().await.unwrap().with_raw_mut(|conn, _| {
            conn.execute("DELETE FROM addresses WHERE pq_key_index IS NOT NULL", [])
                .unwrap();
        });
    }

    /// Returns each address row of the wallet that `condition` selects, without its row ID.
    pub(crate) async fn address_rows(db: &Database, condition: &str) -> Vec<Vec<Value>> {
        db.handle().await.unwrap().with_raw(|conn, _| {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT * FROM addresses WHERE {condition}
                     ORDER BY account_id, key_scope, diversifier_index_be"
                ))
                .unwrap();
            let columns = stmt.column_count();
            assert_eq!(stmt.column_name(0).unwrap(), "id");
            stmt.query_map([], |row| (1..columns).map(|i| row.get(i)).collect())
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        })
    }

    /// Returns the number of post-quantum receivers that the wallet stores.
    pub(crate) async fn stored_pq_receivers(db: &Database) -> usize {
        address_rows(db, "pq_key_index IS NOT NULL").await.len()
    }

    /// Asserts that `account` has one post-quantum key. The key must be the key that `seed`
    /// derives in the regular mode, at key index 0 of the ZIP 32 account `zip32_index`.
    pub(crate) async fn assert_has_first_pq_key(
        db: &Database,
        account: AccountUuid,
        seed: &SecretVec<u8>,
        zip32_index: AccountId,
    ) {
        let origin = PqKeyOrigin::zip333(
            db.params().network_type(),
            zip32_index,
            Scope::External,
            PqKeyIndex::ZERO,
            Scheme::BONSAI,
            KeyMode::Regular,
        );
        let key = SeedPqSigner::new(SecretVec::new(seed.expose_secret().clone()))
            .unwrap()
            .public_key(&origin)
            .unwrap();

        let wallet = db.handle().await.unwrap();
        assert_eq!(
            wallet
                .get_pq_receiver_for_index(account, PqKeyIndex::ZERO)
                .unwrap(),
            Some(pq_receiver(&key)),
        );
        assert_eq!(
            wallet.get_pq_spending_key_origins(account).unwrap(),
            [(key, origin)],
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::num::NonZeroUsize;
    use std::pin::pin;

    use age::secrecy::SecretString;
    use proptest::prelude::*;
    use secrecy::SecretVec;
    use tempfile::{TempDir, tempdir};
    use transparent::bundle::{
        OutPoint,
        pq::{Commitment, Output, PqKeyIndex, Scheme},
    };
    use zcash_client_backend::{
        data_api::{
            Account as _, AccountBirthday, AccountPurpose, WalletRead, WalletWrite,
            Zip32Derivation, chain::ChainState,
        },
        wallet::WalletTransparentOutput,
    };
    use zcash_client_sqlite::AccountUuid;
    use zcash_keys::keys::{UnifiedFullViewingKey, UnifiedSpendingKey};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::{
        consensus::{H0, NetworkUpgrade, Parameters},
        value::Zatoshis,
    };
    use zip32::{AccountId, fingerprint::SeedFingerprint};

    use super::{
        max_parallel_derivations,
        testing::{address_rows, assert_has_first_pq_key, remove_pq_keys, stored_pq_receivers},
    };
    use crate::components::{
        database::Database,
        keystore::{
            BackupStatus, KeyStore,
            testing::{
                keystore_and_database_with_config, keystore_and_database_with_identity_file,
                locked_keystore_and_database, phrase, run_async,
            },
        },
    };

    /// The number of cases of the property. Each case makes a new wallet database and
    /// applies every migration, so the number is small.
    const DATABASE_CASES: u32 = 8;

    /// The largest number of accounts in a case of the property.
    const MAX_ACCOUNTS: usize = 3;

    /// The passphrase of a keystore that starts locked.
    const PASSPHRASE: &str = "passphrase";

    /// The time in seconds until the relock. It is longer than a test.
    const UNLOCK_SECONDS: u64 = 3600;

    /// Each ZIP 32 account index is less than this value.
    const ZIP32_ACCOUNT_END: u32 = 1 << 31;

    /// Makes a wallet whose connection pool has one connection. A call that holds the
    /// connection and acquires another one then does not complete.
    async fn wallet(datadir: &TempDir) -> (KeyStore, Database) {
        keystore_and_database_with_config(datadir, Some(NonZeroUsize::MIN), |_| {}).await
    }

    /// Stores the mnemonic of `entropy` in the keystore, and returns its seed.
    async fn store_seed(
        keystore: &KeyStore,
        entropy: [u8; 32],
    ) -> (SeedFingerprint, SecretVec<u8>) {
        let seed_fp = keystore
            .encrypt_and_store_mnemonic(phrase(entropy), BackupStatus::Confirmed)
            .await
            .unwrap();
        (seed_fp, keystore.decrypt_seed(&seed_fp).await.unwrap())
    }

    fn birthday() -> AccountBirthday {
        AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None)
    }

    /// Creates the account of `seed` at the next ZIP 32 account index.
    async fn create_account(db: &Database, seed: &SecretVec<u8>) -> AccountUuid {
        db.handle()
            .await
            .unwrap()
            .create_account("", seed, &birthday(), None)
            .unwrap()
            .0
    }

    /// Imports the viewing key of account 0 of the seed `[seed; 32]`.
    async fn import_viewing_key(db: &Database, seed: u8, purpose: AccountPurpose) {
        let ufvk: UnifiedFullViewingKey =
            UnifiedSpendingKey::from_seed(db.params(), &[seed; 32], AccountId::ZERO)
                .unwrap()
                .to_unified_full_viewing_key();
        db.handle()
            .await
            .unwrap()
            .import_account_ufvk("", &ufvk, &birthday(), purpose, None)
            .unwrap();
    }

    /// Returns the number of rows that the wallet's one connection has changed.
    async fn total_changes(db: &Database) -> u64 {
        db.handle()
            .await
            .unwrap()
            .with_raw(|conn, _| conn.total_changes())
    }

    async fn execute(db: &Database, sql: &str) {
        db.handle()
            .await
            .unwrap()
            .with_raw_mut(|conn, _| conn.execute_batch(sql).unwrap());
    }

    /// The ZIP 32 account index `index`.
    fn zip32(index: u32) -> AccountId {
        AccountId::try_from(index).unwrap()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(DATABASE_CASES))]

        /// An account from before these keys gets the same address rows as a new account of
        /// the same seed and ZIP 32 account index. After that, a call writes nothing.
        #[test]
        fn an_old_account_gets_the_key_of_a_new_account(
            entropy in any::<[u8; 32]>(),
            indices in prop::collection::btree_set(
                0..ZIP32_ACCOUNT_END,
                1..=MAX_ACCOUNTS,
            ),
        ) {
            let datadir = tempdir().unwrap();
            run_async(|| old_accounts_get_the_keys_of_new_accounts(&datadir, entropy, indices));
        }
    }

    async fn old_accounts_get_the_keys_of_new_accounts(
        datadir: &TempDir,
        entropy: [u8; 32],
        indices: BTreeSet<u32>,
    ) {
        let (keystore, db) = wallet(datadir).await;
        let (_, seed) = store_seed(&keystore, entropy).await;
        let mut accounts = vec![];
        for index in indices.into_iter().map(zip32) {
            let (account, _) = db
                .handle()
                .await
                .unwrap()
                .import_account_hd("", &seed, index, &birthday(), None)
                .unwrap();
            accounts.push((account.id(), index));
        }
        let new = address_rows(&db, "TRUE").await;
        remove_pq_keys(&db).await;
        assert_eq!(stored_pq_receivers(&db).await, 0);

        keystore.make_missing_pq_keys().await;

        assert_eq!(address_rows(&db, "TRUE").await, new);
        for (account, index) in accounts {
            assert_has_first_pq_key(&db, account, &seed, index).await;
        }

        assert!(keystore.pending_pq_keys().await.unwrap().is_empty());
        let changes = total_changes(&db).await;
        keystore.make_missing_pq_keys().await;
        assert_eq!(total_changes(&db).await, changes);
    }

    /// A locked keystore must not try to make a key. After an unlock, the account is pending.
    #[test]
    fn a_locked_keystore_has_no_pending_account() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = locked_keystore_and_database(&datadir, PASSPHRASE).await;
            let mnemonic = phrase([1; 32]);
            let seed = SecretVec::new(mnemonic.to_seed("").to_vec());
            keystore
                .encrypt_and_store_mnemonic(mnemonic, BackupStatus::Confirmed)
                .await
                .unwrap();
            let account = create_account(&db, &seed).await;
            remove_pq_keys(&db).await;
            assert!(keystore.pending_pq_keys().await.unwrap().is_empty());

            let passphrase = SecretString::from(PASSPHRASE.to_owned());
            keystore.unlock(passphrase, UNLOCK_SECONDS).await.unwrap();
            let pending = keystore.pending_pq_keys().await.unwrap();
            assert_eq!(
                pending.into_values().collect::<Vec<_>>(),
                [[(account, zip32(0))]],
            );
        });
    }

    /// A relock can occur while a call makes keys. The call must then start no more work.
    #[test]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the test holds the only connection on purpose, and drops it before it awaits \
                  the call"
    )]
    fn a_relock_stops_the_work() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = keystore_and_database_with_identity_file(
                &datadir,
                Some(NonZeroUsize::MIN),
                |_| {},
                Some(PASSPHRASE),
            )
            .await;
            keystore
                .unlock(SecretString::from(PASSPHRASE.to_owned()), UNLOCK_SECONDS)
                .await
                .unwrap();
            let in_flight = max_parallel_derivations();
            let mut accounts = vec![];
            for index in 0..=u32::try_from(in_flight).unwrap() {
                let seed = SecretVec::new(vec![1; 32]);
                accounts.push((create_account(&db, &seed).await, zip32(index)));
            }
            remove_pq_keys(&db).await;

            // The first poll passes the lock check and starts the first derivations. The call
            // stores no key yet, because the test holds the one connection of the pool.
            let connection = db.handle().await.unwrap();
            let mut call = pin!(keystore.make_pq_keys(SecretVec::new(vec![1; 32]), accounts));
            assert!(futures::poll!(&mut call).is_pending());
            keystore.lock().await;
            drop(connection);

            let made = call.await.unwrap();
            assert!((1..=in_flight).contains(&made), "{made} keys were made");
            assert_eq!(stored_pq_receivers(&db).await, made);
        });
    }

    /// The receiver and the key of an account are two writes. If the second write fails, the
    /// wallet must have neither, because it does not request a stored receiver again.
    #[test]
    fn a_fault_between_the_two_writes_leaves_no_row() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = wallet(&datadir).await;
            let (_, seed) = store_seed(&keystore, [1; 32]).await;
            let first = create_account(&db, &seed).await;
            let second = create_account(&db, &seed).await;
            remove_pq_keys(&db).await;
            execute(
                &db,
                "CREATE TRIGGER fault BEFORE UPDATE OF pq_public_key ON addresses
                 WHEN NEW.account_id = (SELECT MAX(id) FROM accounts)
                 BEGIN SELECT RAISE(ABORT, 'planted fault'); END",
            )
            .await;

            keystore.make_missing_pq_keys().await;
            let receiver = db
                .handle()
                .await
                .unwrap()
                .get_pq_receiver_for_index(second, PqKeyIndex::ZERO);
            assert_eq!(receiver.unwrap(), None);

            execute(&db, "DROP TRIGGER fault").await;
            keystore.make_missing_pq_keys().await;
            assert_eq!(stored_pq_receivers(&db).await, 2);
            assert_has_first_pq_key(&db, first, &seed, zip32(0)).await;
            assert_has_first_pq_key(&db, second, &seed, zip32(1)).await;
        });
    }

    /// The seed of one account can be unreadable. The accounts of another seed must still get
    /// their keys.
    #[test]
    fn a_seed_that_does_not_decrypt_does_not_stop_the_other_seeds() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = wallet(&datadir).await;
            let mut accounts = BTreeMap::new();
            for entropy in [[1; 32], [2; 32], [3; 32]] {
                let (seed_fp, seed) = store_seed(&keystore, entropy).await;
                accounts.insert(seed_fp, (create_account(&db, &seed).await, seed));
            }
            remove_pq_keys(&db).await;
            // The keystore uses the seeds in the order of their fingerprints, so this is the
            // first seed that it uses.
            let (unreadable, _) = accounts.pop_first().expect("the wallet has three seeds");
            db.handle().await.unwrap().with_raw_mut(|conn, _| {
                let changed = conn
                    .execute(
                        "UPDATE ext_zallet_keystore_mnemonics SET encrypted_mnemonic = X'00'
                         WHERE hd_seed_fingerprint = ?1",
                        [unreadable.to_bytes()],
                    )
                    .unwrap();
                assert_eq!(changed, 1);
            });

            keystore.make_missing_pq_keys().await;

            assert_eq!(stored_pq_receivers(&db).await, accounts.len());
            for (account, seed) in accounts.into_values() {
                assert_has_first_pq_key(&db, account, &seed, zip32(0)).await;
            }
        });
    }

    /// An account gets a key only if the wallet derived it from a seed in the keystore.
    #[test]
    fn accounts_that_cannot_have_a_key_are_skipped() {
        /// A seed for an imported viewing key. It is not in the keystore.
        const VIEW_ONLY_SEED: u8 = 11;
        /// The seed of a viewing key whose import names another seed.
        const MISATTRIBUTED_SEED: u8 = 12;
        /// A ZIP 32 account index that no other account of the test has.
        const MISATTRIBUTED_INDEX: u32 = 7;

        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = wallet(&datadir).await;
            let (seed_fp, seed) = store_seed(&keystore, [1; 32]).await;

            let legacy_child = create_account(&db, &seed).await;
            db.handle().await.unwrap().with_raw_mut(|conn, _| {
                conn.execute(
                    "UPDATE accounts SET zcashd_legacy_address_index = 0 WHERE uuid = ?1",
                    [legacy_child.expose_uuid()],
                )
                .unwrap();
            });
            create_account(&db, &SecretVec::new(vec![9; 32])).await;
            import_viewing_key(&db, VIEW_ONLY_SEED, AccountPurpose::ViewOnly).await;
            import_viewing_key(
                &db,
                MISATTRIBUTED_SEED,
                AccountPurpose::Spending {
                    derivation: Some(Zip32Derivation::new(
                        seed_fp,
                        zip32(MISATTRIBUTED_INDEX),
                        None,
                    )),
                },
            )
            .await;
            remove_pq_keys(&db).await;
            assert!(keystore.pending_pq_keys().await.unwrap().is_empty());
            keystore.make_missing_pq_keys().await;
            assert_eq!(stored_pq_receivers(&db).await, 0);

            // An ordinary account of the same seed gets its key in the same wallet.
            let ordinary = create_account(&db, &seed).await;
            remove_pq_keys(&db).await;
            keystore.make_missing_pq_keys().await;
            assert_eq!(stored_pq_receivers(&db).await, 1);
            assert_has_first_pq_key(&db, ordinary, &seed, zip32(MISATTRIBUTED_INDEX + 1)).await;
        });
    }

    /// After a payment to key index 0, the wallet requests key index 1. ZIP 333 permits key
    /// index 0 only, so Zallet must not answer.
    #[test]
    fn a_request_for_the_next_key_index_is_not_answered() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = wallet(&datadir).await;
            let (_, seed) = store_seed(&keystore, [1; 32]).await;
            let account = create_account(&db, &seed).await;
            let tip = db
                .params()
                .activation_height(NetworkUpgrade::Nu8)
                .expect("NU8 has a height on Testnet");
            {
                let mut wallet = db.handle().await.unwrap();
                wallet.update_chain_tip(tip).unwrap();
                let receiver = wallet
                    .get_pq_receiver_for_index(account, PqKeyIndex::ZERO)
                    .unwrap()
                    .unwrap();
                let coin = Output::new(
                    Zatoshis::const_from_u64(100_000),
                    Scheme::BONSAI,
                    Commitment::from_bytes(*receiver.commitment()),
                );
                let payment = WalletTransparentOutput::from_pq_coin(
                    OutPoint::new([9; 32], 0),
                    coin,
                    Some(tip),
                    Some(account),
                    None,
                    None,
                );
                wallet.put_received_transparent_utxo(&payment).unwrap();
                let request = wallet.pq_p2sh_receiver_request(account).unwrap().unwrap();
                assert_eq!(request.indices().start().to_u32(), 1);
            }

            let changes = total_changes(&db).await;
            keystore.make_missing_pq_keys().await;
            assert_eq!(total_changes(&db).await, changes);
        });
    }

    /// Two calls can run at the same time. The later one must find the keys of the earlier
    /// one, and write nothing.
    #[test]
    fn a_call_with_an_old_account_list_writes_nothing() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = wallet(&datadir).await;
            let (seed_fp, seed) = store_seed(&keystore, [1; 32]).await;
            let account = create_account(&db, &seed).await;
            remove_pq_keys(&db).await;

            let old_list = keystore.pending_pq_keys().await.unwrap();
            assert_eq!(old_list[&seed_fp], [(account, zip32(0))]);
            keystore.make_missing_pq_keys().await;
            assert_has_first_pq_key(&db, account, &seed, zip32(0)).await;

            let changes = total_changes(&db).await;
            let made = keystore
                .make_pq_keys(seed, old_list[&seed_fp].clone())
                .await
                .unwrap();
            assert_eq!((made, total_changes(&db).await), (0, changes));
        });
    }
}
