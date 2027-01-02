use std::collections::HashSet;

use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;
use zcash_client_backend::data_api::{
    Account, AccountBirthday, AccountPurpose, WalletRead, WalletWrite, error::RewindError,
};
use zcash_client_sqlite::{
    AccountUuid, ExtensionTransaction, WalletDb, error::SqliteClientError, util::SystemClock,
};
use zcash_keys::{encoding::decode_extended_spending_key, keys::UnifiedFullViewingKey};
use zcash_protocol::consensus::{BlockHeight, Parameters};

use crate::components::{
    chain::Chain,
    database::{Database, WalletRng},
    json_rpc::{
        server::LegacyCode,
        utils::{fetch_account_birthday, wallet_handle},
    },
    keystore::KeyStore,
    sync::WalletDecryptorHandle,
};
use crate::network::Network;

/// Response to a `z_importkey` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// Result of importing a spending key.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct ResultType {
    /// The type of the imported address (always "sapling").
    address_type: String,

    /// The Sapling payment address corresponding to the imported key.
    address: String,
}

pub(super) const PARAM_KEY_DESC: &str =
    "The spending key (only Sapling extended spending keys are supported).";
pub(super) const PARAM_RESCAN_DESC: &str = "Whether to rescan the blockchain for transactions (\"yes\", \"no\", or \"whenkeyisnew\"; default is \"whenkeyisnew\"). When rescan is enabled, the wallet's background sync engine will scan for historical transactions from the given start height.";
pub(super) const PARAM_START_HEIGHT_DESC: &str = "Block height from which to begin the rescan (default is 0). Only used when rescan is \"yes\" or \"whenkeyisnew\" (for a new key).";

/// Validates the `rescan` parameter.
///
/// Returns the validated rescan value, or an RPC error if the value is invalid.
fn validate_rescan(rescan: Option<&str>) -> RpcResult<&str> {
    match rescan {
        None | Some("whenkeyisnew") => Ok("whenkeyisnew"),
        Some("yes") => Ok("yes"),
        Some("no") => Ok("no"),
        Some(_) => Err(LegacyCode::InvalidParameter
            .with_static("Invalid rescan value. Must be \"yes\", \"no\", or \"whenkeyisnew\".")),
    }
}

/// Whether re-importing an already-known key should rewind the wallet to rescan.
///
/// A new key needs no rewind: its account import already queues the birthday range.
fn should_rescan_existing_key(is_new_key: bool, rescan: &str) -> bool {
    !is_new_key && rescan == "yes"
}

/// Decodes a Sapling extended spending key and derives the default payment address.
///
/// Returns the decoded key and the encoded payment address string.
fn decode_key_and_address(
    hrp_spending_key: &str,
    hrp_payment_address: &str,
    key: &str,
) -> RpcResult<(sapling::zip32::ExtendedSpendingKey, String)> {
    let extsk = decode_extended_spending_key(hrp_spending_key, key).map_err(|e| {
        LegacyCode::InvalidAddressOrKey.with_message(format!("Invalid spending key: {e}"))
    })?;

    let (_, payment_address) = extsk.default_address();

    let address =
        zcash_keys::encoding::encode_payment_address(hrp_payment_address, &payment_address);

    Ok((extsk, address))
}

/// Error from the atomic import transaction, tracking which step failed so each failure keeps
/// its distinct RPC error code: wallet-database problems map to `Database`, a failure to
/// persist the encrypted spending key maps to `Wallet`, and a rewind keeps its own cause.
#[derive(Debug)]
enum ImportError {
    Database(SqliteClientError),
    Keystore(rusqlite::Error),
    Rewind(RewindError<AccountUuid, SqliteClientError>),
}

impl From<rusqlite::Error> for ImportError {
    fn from(e: rusqlite::Error) -> Self {
        // `transactionally_with_extension` surfaces begin/commit failures as `rusqlite::Error`;
        // treat those as wallet-database failures.
        ImportError::Database(e.into())
    }
}

/// Imports the key's account, or rewinds the wallet to rescan it, and stores the key, in one
/// wallet-database transaction.
///
/// `birthday` is the chain state before the height to scan from. Whether the key is known
/// is decided here rather than by the caller, so that a concurrent import of the same key
/// cannot drop a requested rescan.
///
/// A rescan rewinds every account, because the note commitment trees are shared, but
/// lowers only this account's birthday. `truncate_to_height` cannot do this: scan ranges
/// are floored at the minimum birthday across all accounts.
fn store_key_with_account(
    mut db_data: WalletDb<&mut rusqlite::Connection, Network, SystemClock, WalletRng>,
    ufvk: &UnifiedFullViewingKey,
    account_name: &str,
    birthday: Option<&AccountBirthday>,
    rescan: &str,
    store_key: impl FnOnce(&ExtensionTransaction<'_>) -> rusqlite::Result<()>,
) -> Result<(), ImportError> {
    db_data.transactionally_with_extension(|wdb, ext| {
        let existing_account = wdb
            .get_account_for_ufvk(ufvk)
            .map_err(ImportError::Database)?;

        match (existing_account, birthday) {
            (None, Some(birthday)) => {
                wdb.import_account_ufvk(
                    account_name,
                    ufvk,
                    birthday,
                    AccountPurpose::Spending { derivation: None },
                    None,
                )
                .map_err(ImportError::Database)?;
            }
            (Some(account), Some(birthday)) if should_rescan_existing_key(false, rescan) => {
                wdb.rewind_to_chain_state(
                    birthday.prior_chain_state().clone(),
                    HashSet::from([account.id()]),
                )
                .map_err(ImportError::Rewind)?;
            }
            _ => {}
        }

        store_key(ext).map_err(ImportError::Keystore)
    })
}

pub(crate) async fn call<C: Chain>(
    wallet: &Database,
    keystore: &KeyStore,
    chain: C,
    decryptor: &WalletDecryptorHandle,
    key: &str,
    rescan: Option<&str>,
    start_height: Option<u64>,
) -> Response {
    let rescan = validate_rescan(rescan)?;

    // Resolve and validate start_height, defaulting to 0 (genesis).
    let start_height = BlockHeight::from_u32(
        u32::try_from(start_height.unwrap_or(0))
            .map_err(|_| LegacyCode::InvalidParameter.with_static("Block height out of range."))?,
    );

    // Each wallet read below takes its own scoped connection, because the key
    // encryption between them acquires a connection via the keystore (see
    // `Database::handle`). The reads therefore see independent snapshots, which is
    // deliberate: the only check whose staleness would matter (whether the key is
    // already imported) is re-checked inside the import transaction below.
    let chain_tip = wallet_handle(wallet)
        .await?
        .as_ref()
        .chain_height()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    // `start_height` is only used as the rescan start when rescanning; for rescan="no"
    // it is ignored entirely, so there is no point validating it against the chain tip.
    if rescan != "no"
        && let Some(tip) = chain_tip
        && start_height > tip
    {
        return Err(LegacyCode::InvalidParameter.with_static("Block height out of range."));
    }

    let hrp =
        zcash_keys::constants::hrp_sapling_extended_spending_key(wallet.params().network_type());
    let hrp_addr =
        zcash_address::constants::hrp_sapling_payment_address(wallet.params().network_type());
    let (extsk, address) = decode_key_and_address(hrp, hrp_addr, key)?;

    // Encrypt the spending key up front. Encryption is the only step needing the keystore
    // encryptor (unavailable while the wallet is locked) and is async, so it happens before
    // and outside the wallet transaction; the ciphertext is persisted inside it below.
    let encrypted_key = keystore
        .encrypt_standalone_sapling_key(&extsk)
        .await
        .map_err(|e| LegacyCode::Wallet.with_message(e.to_string()))?;

    // Derive the UFVK from the spending key so the wallet can track its addresses.
    #[allow(deprecated)]
    let extfvk = extsk.to_extended_full_viewing_key();
    let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
        .map_err(|e| LegacyCode::Wallet.with_message(e.to_string()))?;

    // Check if the key is already known to the wallet.
    let is_new_key = wallet_handle(wallet)
        .await?
        .as_ref()
        .get_account_for_ufvk(&ufvk)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        .is_none();

    // Resolve the chain state the transaction may need before opening it, since the fetch is
    // async and may query the chain. A new key needs it as its birthday; a known key needs it
    // as the rewind target of a forced rescan.
    let effective_height = match (is_new_key, rescan) {
        // - "yes" or "whenkeyisnew" → use start_height so the sync engine scans
        //   historical blocks from that point.
        (_, "yes") | (true, "whenkeyisnew") => Some(start_height),
        // - "no" → use the current chain tip so the sync engine only tracks new
        //   transactions going forward.
        (true, "no") => Some(chain_tip.unwrap_or_else(|| {
            tracing::warn!(
                "z_importkey with rescan=\"no\" but no chain tip is known yet; \
                 using genesis (height 0) as the imported key's birthday"
            );
            BlockHeight::from_u32(0)
        })),
        (false, "whenkeyisnew" | "no") => None,
        _ => unreachable!(),
    };
    let birthday = match effective_height {
        Some(height) => {
            let chain_view = chain.snapshot().await.map_err(|e| {
                LegacyCode::Database.with_message(format!("Failed to obtain a chain snapshot: {e}"))
            })?;
            Some(fetch_account_birthday(&chain_view, height, None).await?)
        }
        None => None,
    };

    wallet_handle(wallet)
        .await?
        .with_mut(|db_data| {
            store_key_with_account(
                db_data,
                &ufvk,
                &format!("Imported Sapling key {}", &address[..16]),
                birthday.as_ref(),
                rescan,
                |ext| encrypted_key.insert(ext),
            )
        })
        .map_err(|e| match e {
            ImportError::Database(e) => LegacyCode::Database.with_message(e.to_string()),
            ImportError::Keystore(e) => LegacyCode::Wallet.with_message(e.to_string()),
            ImportError::Rewind(RewindError::RewindBeyondBirthdays(_)) => {
                LegacyCode::InvalidParameter
                    .with_message(format!("Cannot rescan from height {start_height}."))
            }
            ImportError::Rewind(RewindError::DataSource(e)) => {
                LegacyCode::Database.with_message(format!("Rescan failed: {e}"))
            }
            // `RewindError` is `#[non_exhaustive]`; don't blame the caller for new variants.
            ImportError::Rewind(_) => LegacyCode::Database.with_static("Rescan failed."),
        })?;

    // Reload viewing keys so the key is scanned without a restart. Run this unconditionally:
    // a re-import must be able to repair an account the sync engine never loaded. Don't wait
    // for the reload to be processed; the marker is queued behind any blocks already in the
    // decryptor, so awaiting it could block this call for a long time during sync.
    if decryptor.reload_keys().await.is_none() {
        tracing::warn!("sync engine has shut down; imported key won't be scanned until restart");
    }

    Ok(ResultType {
        address_type: "sapling".to_string(),
        address,
    })
}

#[cfg(test)]
mod tests {
    use sapling::zip32::ExtendedSpendingKey;
    use tempfile::{TempDir, tempdir};
    use zcash_address::constants as address_constants;
    use zcash_client_backend::data_api::{chain::ChainState, scanning::ScanRange};
    use zcash_keys::constants as key_constants;
    use zcash_keys::encoding::encode_extended_spending_key;
    use zcash_primitives::block::BlockHash;

    use super::*;
    use crate::components::keystore::testing::{keystore_and_database_with_config, run_async};

    // Test vector: ExtendedSpendingKey derived from master key with seed [0; 32].
    // From zcash_keys::encoding tests.
    const MAINNET_ENCODED_EXTSK: &str = "secret-extended-key-main1qqqqqqqqqqqqqq8n3zjjmvhhr854uy3qhpda3ml34haf0x388z5r7h4st4kpsf6qysqws3xh6qmha7gna72fs2n4clnc9zgyd22s658f65pex4exe56qjk5pqj9vfdq7dfdhjc2rs9jdwq0zl99uwycyrxzp86705rk687spn44e2uhm7h0hsagfvkk4n7n6nfer6u57v9cac84t7nl2zth0xpyfeg0w2p2wv2yn6jn923aaz0vdaml07l60ahapk6efchyxwysrvjs87qvlj";
    const TESTNET_ENCODED_EXTSK: &str = "secret-extended-key-test1qqqqqqqqqqqqqq8n3zjjmvhhr854uy3qhpda3ml34haf0x388z5r7h4st4kpsf6qysqws3xh6qmha7gna72fs2n4clnc9zgyd22s658f65pex4exe56qjk5pqj9vfdq7dfdhjc2rs9jdwq0zl99uwycyrxzp86705rk687spn44e2uhm7h0hsagfvkk4n7n6nfer6u57v9cac84t7nl2zth0xpyfeg0w2p2wv2yn6jn923aaz0vdaml07l60ahapk6efchyxwysrvjsvzyw8j";

    // -- validate_rescan tests --

    #[test]
    fn rescan_none_defaults_to_whenkeyisnew() {
        assert_eq!(validate_rescan(None).unwrap(), "whenkeyisnew");
    }

    #[test]
    fn rescan_whenkeyisnew() {
        assert_eq!(
            validate_rescan(Some("whenkeyisnew")).unwrap(),
            "whenkeyisnew"
        );
    }

    #[test]
    fn rescan_yes() {
        assert_eq!(validate_rescan(Some("yes")).unwrap(), "yes");
    }

    #[test]
    fn rescan_no() {
        assert_eq!(validate_rescan(Some("no")).unwrap(), "no");
    }

    #[test]
    fn rescan_invalid_value() {
        assert!(validate_rescan(Some("always")).is_err());
        assert!(validate_rescan(Some("")).is_err());
        assert!(validate_rescan(Some("true")).is_err());
    }

    // -- should_rescan_existing_key tests --

    // The only combination that rewinds; the other arms keep the prior no-op behaviour.
    #[test]
    fn known_key_with_rescan_yes_rewinds() {
        assert!(should_rescan_existing_key(false, "yes"));
    }

    #[test]
    fn new_key_never_rewinds() {
        for rescan in ["yes", "no", "whenkeyisnew"] {
            assert!(
                !should_rescan_existing_key(true, rescan),
                "a new key must not rewind (rescan={rescan})",
            );
        }
    }

    #[test]
    fn known_key_without_rescan_yes_does_not_rewind() {
        assert!(!should_rescan_existing_key(false, "no"));
        assert!(!should_rescan_existing_key(false, "whenkeyisnew"));
    }

    // Guards the matrix above against `validate_rescan` accepting a new value.
    #[test]
    fn every_validated_rescan_value_is_covered() {
        for rescan in [None, Some("yes"), Some("no"), Some("whenkeyisnew")] {
            let validated = validate_rescan(rescan).unwrap();
            assert!(
                ["yes", "no", "whenkeyisnew"].contains(&validated),
                "unhandled rescan value {validated:?}",
            );
        }
    }

    // -- store_key_with_account tests --

    /// Seed of the Sapling key the transaction tests import.
    const SEED: [u8; 32] = [7; 32];

    /// Birthday the account is first imported with.
    const BIRTHDAY: BlockHeight = BlockHeight::from_u32(2_000_000);
    /// Height a rescan is requested from, below `BIRTHDAY` so that it lowers the birthday.
    const RESCAN_FROM: BlockHeight = BlockHeight::from_u32(1_999_000);
    /// Chain tip the wallet knows of, above `BIRTHDAY` so that there is a range to rescan.
    const CHAIN_TIP: BlockHeight = BlockHeight::from_u32(2_000_500);

    /// The birthday of an account whose first block is `height`.
    fn birthday_at(height: BlockHeight) -> AccountBirthday {
        AccountBirthday::from_parts(ChainState::empty(height - 1, BlockHash([0; 32])), None)
    }

    /// What a rescan may change in the wallet, read back through the wallet API.
    #[derive(Debug, PartialEq)]
    struct WalletState {
        birthday: Option<BlockHeight>,
        scan_ranges: Vec<ScanRange>,
        key: Option<String>,
    }

    struct Fixture {
        keystore: KeyStore,
        db: Database,
        extsk: ExtendedSpendingKey,
        ufvk: UnifiedFullViewingKey,
    }

    impl Fixture {
        async fn new(datadir: &TempDir) -> Self {
            let (keystore, db) = keystore_and_database_with_config(datadir, None, |_| {}).await;
            let extsk = ExtendedSpendingKey::master(&SEED).expect("the seed yields a valid key");
            #[allow(deprecated)]
            let extfvk = extsk.to_extended_full_viewing_key();
            let ufvk =
                UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk).unwrap();
            Self {
                keystore,
                db,
                extsk,
                ufvk,
            }
        }

        /// Runs the import transaction, storing the key and then failing if `fail` is set.
        async fn import(
            &self,
            birthday: Option<&AccountBirthday>,
            rescan: &str,
            fail: bool,
        ) -> Result<(), ImportError> {
            let encrypted_key = self
                .keystore
                .encrypt_standalone_sapling_key(&self.extsk)
                .await
                .unwrap();
            self.db.handle().await.unwrap().with_mut(|db_data| {
                store_key_with_account(db_data, &self.ufvk, "test", birthday, rescan, |ext| {
                    encrypted_key.insert(ext)?;
                    if fail {
                        Err(rusqlite::Error::InvalidQuery)
                    } else {
                        Ok(())
                    }
                })
            })
        }

        async fn state(&self) -> WalletState {
            let (birthday, scan_ranges) = {
                let handle = self.db.handle().await.unwrap();
                let wallet = handle.as_ref();
                let birthday = wallet
                    .get_account_for_ufvk(&self.ufvk)
                    .unwrap()
                    .map(|account| wallet.get_account_birthday(account.id()).unwrap());
                (birthday, wallet.suggest_scan_ranges().unwrap())
            };
            let (_, address) = self.extsk.default_address();
            let key = self
                .keystore
                .decrypt_standalone_sapling_key(&address)
                .await
                .unwrap()
                .map(|extsk| {
                    encode_extended_spending_key(
                        key_constants::testnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
                        &extsk,
                    )
                });
            WalletState {
                birthday,
                scan_ranges,
                key,
            }
        }

        /// Imports the account at `BIRTHDAY` and tells the wallet of `CHAIN_TIP`.
        async fn import_known_account(&self) {
            self.import(Some(&birthday_at(BIRTHDAY)), "no", false)
                .await
                .unwrap();
            self.db
                .handle()
                .await
                .unwrap()
                .with_mut(|mut db_data| db_data.update_chain_tip(CHAIN_TIP))
                .unwrap();
        }
    }

    #[test]
    fn failed_import_of_a_new_key_persists_nothing() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let fixture = Fixture::new(&datadir).await;
            let before = fixture.state().await;

            let result = fixture
                .import(Some(&birthday_at(BIRTHDAY)), "whenkeyisnew", true)
                .await;

            assert!(matches!(result, Err(ImportError::Keystore(_))));
            assert_eq!(fixture.state().await, before);
        });
    }

    #[test]
    fn failed_rescan_of_a_known_key_persists_nothing() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let fixture = Fixture::new(&datadir).await;
            fixture.import_known_account().await;
            let before = fixture.state().await;

            let result = fixture
                .import(Some(&birthday_at(RESCAN_FROM)), "yes", true)
                .await;

            assert!(matches!(result, Err(ImportError::Keystore(_))));
            assert_eq!(fixture.state().await, before);
        });
    }

    #[test]
    fn rescan_of_a_known_key_lowers_its_birthday_and_queues_the_range() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let fixture = Fixture::new(&datadir).await;
            fixture.import_known_account().await;
            let before = fixture.state().await;
            assert_eq!(before.birthday, Some(BIRTHDAY));

            fixture
                .import(Some(&birthday_at(RESCAN_FROM)), "yes", false)
                .await
                .unwrap();

            let after = fixture.state().await;
            assert_eq!(after.birthday, Some(RESCAN_FROM));
            assert_eq!(after.key, before.key);
            let queued_from = after
                .scan_ranges
                .iter()
                .map(|range| range.block_range().start)
                .min();
            assert_eq!(queued_from, Some(RESCAN_FROM));
        });
    }

    #[test]
    fn known_key_is_not_rewound_unless_rescan_is_yes() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let fixture = Fixture::new(&datadir).await;
            fixture.import_known_account().await;
            let before = fixture.state().await;

            for rescan in ["no", "whenkeyisnew"] {
                fixture
                    .import(Some(&birthday_at(RESCAN_FROM)), rescan, false)
                    .await
                    .unwrap();
                assert_eq!(fixture.state().await, before, "rescan={rescan}");
            }
        });
    }

    // -- decode_key_and_address tests --

    #[test]
    fn decode_valid_mainnet_key() {
        let (_, address) = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            MAINNET_ENCODED_EXTSK,
        )
        .unwrap();

        // The address should be a valid Sapling address starting with "zs1".
        assert!(address.starts_with("zs1"));
    }

    #[test]
    fn decode_valid_testnet_key() {
        let (_, address) = decode_key_and_address(
            key_constants::testnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::testnet::HRP_SAPLING_PAYMENT_ADDRESS,
            TESTNET_ENCODED_EXTSK,
        )
        .unwrap();

        // Testnet Sapling addresses start with "ztestsapling1".
        assert!(address.starts_with("ztestsapling1"));
    }

    #[test]
    fn decode_same_key_produces_same_address_across_calls() {
        let (_, addr1) = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            MAINNET_ENCODED_EXTSK,
        )
        .unwrap();

        let (_, addr2) = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            MAINNET_ENCODED_EXTSK,
        )
        .unwrap();

        assert_eq!(addr1, addr2);
    }

    #[test]
    fn decode_roundtrip_mainnet() {
        let (extsk, _) = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            MAINNET_ENCODED_EXTSK,
        )
        .unwrap();

        let re_encoded = encode_extended_spending_key(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            &extsk,
        );
        assert_eq!(re_encoded, MAINNET_ENCODED_EXTSK);
    }

    #[test]
    fn decode_invalid_key() {
        let result = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            "not-a-valid-key",
        );
        assert!(result.is_err());
    }

    #[test]
    fn decode_wrong_network_key() {
        // Try to decode a testnet key with mainnet HRP — should fail.
        let result = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            TESTNET_ENCODED_EXTSK,
        );
        assert!(result.is_err());
    }

    #[test]
    fn decode_empty_key() {
        let result = decode_key_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            "",
        );
        assert!(result.is_err());
    }
}
