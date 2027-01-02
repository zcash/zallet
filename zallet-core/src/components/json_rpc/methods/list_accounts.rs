use documented::Documented;
use jsonrpsee::{core::RpcResult, types::ErrorCode as RpcErrorCode};
use schemars::JsonSchema;
use serde::Serialize;
use transparent::bundle::pq::bonsai::KeyMode;
use zcash_client_backend::data_api::{Account as _, AddressSource, WalletRead};
use zcash_client_sqlite::AccountUuid;

use crate::components::{
    database::DbConnection,
    json_rpc::{server::LegacyCode, unified_encoding::encode_unified_address},
};

/// Response to a `z_listaccounts` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// A list of accounts.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
#[serde(transparent)]
pub(crate) struct ResultType(Vec<Account>);

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct Account {
    /// The account's UUID within this Zallet instance.
    account_uuid: String,

    /// The account name.
    ///
    /// Omitted if the account has no configured name.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,

    /// The account's seed fingerprint.
    ///
    /// Omitted if the account has no known derivation information.
    #[serde(skip_serializing_if = "Option::is_none")]
    seedfp: Option<String>,

    /// The account's ZIP 32 account index.
    ///
    /// Omitted if no derivation information is known or the account
    /// represents a legacy Sapling child key.
    #[serde(skip_serializing_if = "Option::is_none")]
    zip32_account_index: Option<u32>,

    /// The account's ZIP 32 account index.
    ///
    /// Omitted if no derivation information is known or the account
    /// represents a legacy Sapling child key.
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<u32>,

    /// The hardened child index of a legacy Sapling key.
    /// Omitted when no legacy address index is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    legacy_address_index: Option<u32>,

    /// The key mode of the account's post-quantum transparent keys: `regular` or
    /// `high_volume`.
    ///
    /// A restore of these keys needs the seed, the ZIP 32 account index and this mode.
    ///
    /// Omitted if the account has no post-quantum transparent key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pq_key_mode: Option<PqKeyMode>,

    /// The addresses known to the wallet for this account.
    ///
    /// Omitted if `include_addresses` is `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    addresses: Option<Vec<Address>>,
}

/// The key mode of the post-quantum transparent keys of an account, as specified in
/// [ZIP 274].
///
/// [ZIP 333] derives a different key for each mode from one seed and one account index.
/// The wallet database records the mode with each registered key.
///
/// [ZIP 274]: https://zips.z.cash/zip-0274
/// [ZIP 333]: https://zips.z.cash/zip-0333#key-origin
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum PqKeyMode {
    /// The regular mode. A key can make 2^21 signatures.
    Regular,
    /// The high-volume mode. A key can make 2^28 signatures.
    HighVolume,
}

impl From<KeyMode> for PqKeyMode {
    fn from(mode: KeyMode) -> Self {
        // This match has no wildcard arm. A new mode in the library stops the build here.
        match mode {
            KeyMode::Regular => Self::Regular,
            KeyMode::HighVolume => Self::HighVolume,
        }
    }
}

/// The post-quantum transparent keys of one account have different key modes.
///
/// [ZIP 333] requires one mode for all keys of an account.
///
/// [ZIP 333]: https://zips.z.cash/zip-0333#key-origin
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MixedPqKeyModes;

/// Returns the one key mode of the keys of an account.
///
/// `modes` holds the mode of each registered key. The result is:
/// - `Ok(None)` if `modes` is empty: the account has no registered key;
/// - `Ok(Some(mode))` if each key has `mode`;
/// - `Err(MixedPqKeyModes)` if two keys have different modes.
fn single_pq_key_mode(
    modes: impl IntoIterator<Item = KeyMode>,
) -> Result<Option<KeyMode>, MixedPqKeyModes> {
    let mut modes = modes.into_iter();
    let Some(first) = modes.next() else {
        return Ok(None);
    };
    if modes.all(|mode| mode == first) {
        Ok(Some(first))
    } else {
        Err(MixedPqKeyModes)
    }
}

/// Reads the key mode that the wallet database records for the post-quantum transparent
/// keys of an account.
///
/// Precondition: the account has a ZIP 32 derivation. The wallet database gives an error
/// for an account that has none, because a key origin contains the ZIP 32 account index.
fn recorded_pq_key_mode(
    wallet: &DbConnection,
    account_id: AccountUuid,
) -> RpcResult<Option<PqKeyMode>> {
    let origins = wallet
        .get_pq_spending_key_origins(account_id)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    single_pq_key_mode(origins.iter().map(|(_, origin)| origin.mode()))
        .map(|mode| mode.map(PqKeyMode::from))
        .map_err(|MixedPqKeyModes| {
            LegacyCode::Database.with_message(format!(
                "The post-quantum transparent keys of account {} have different key modes",
                account_id.expose_uuid(),
            ))
        })
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(super) struct Address {
    /// A diversifier index used in the account to derive this address.
    #[serde(skip_serializing_if = "Option::is_none")]
    diversifier_index: Option<u128>,

    /// The unified address.
    ///
    /// Omitted if this is not a unified address.
    #[serde(skip_serializing_if = "Option::is_none")]
    ua: Option<String>,

    /// The Sapling address.
    ///
    /// Omitted if this is not a Sapling address.
    #[serde(skip_serializing_if = "Option::is_none")]
    sapling: Option<String>,

    /// The transparent address.
    ///
    /// Omitted if this is not a transparent address.
    #[serde(skip_serializing_if = "Option::is_none")]
    transparent: Option<String>,
}

pub(super) const PARAM_INCLUDE_ADDRESSES_DESC: &str =
    "Also include the addresses known to the wallet for this account.";

pub(crate) fn call(wallet: &DbConnection, include_addresses: Option<bool>) -> Response {
    let include_addresses = include_addresses.unwrap_or(true);

    let accounts = wallet
        .get_account_ids()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        .into_iter()
        .map(|account_id| {
            account_details(
                wallet,
                account_id,
                include_addresses,
                |name,
                 seedfp,
                 zip32_account_index,
                 legacy_address_index,
                 pq_key_mode,
                 addresses| {
                    Account {
                        account_uuid: account_id.expose_uuid().to_string(),
                        name,
                        seedfp,
                        zip32_account_index,
                        account: zip32_account_index,
                        legacy_address_index,
                        pq_key_mode,
                        addresses,
                    }
                },
            )
        })
        .collect::<Result<_, _>>()?;

    Ok(ResultType(accounts))
}

pub(super) fn account_details<T>(
    wallet: &DbConnection,
    account_id: AccountUuid,
    include_addresses: bool,
    f: impl FnOnce(
        Option<String>,
        Option<String>,
        Option<u32>,
        Option<u32>,
        Option<PqKeyMode>,
        Option<Vec<Address>>,
    ) -> T,
) -> RpcResult<T> {
    let account = wallet
        .get_account(account_id)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        // This would be a race condition between this and account deletion.
        .ok_or(RpcErrorCode::InternalError)?;

    let name = account.name().map(String::from);

    let derivation = account.source().key_derivation();
    let seedfp = derivation.map(|derivation| derivation.seed_fingerprint().to_string());
    let legacy_address_index = derivation
        .and_then(|d| d.legacy_address_index())
        .map(u32::from);

    let account = derivation
        .filter(|_| legacy_address_index.is_none())
        .map(|d| u32::from(d.account_index()));

    // A key origin contains the ZIP 32 account index. An account without a ZIP 32
    // derivation thus has no key origin, and no key mode to report.
    let pq_key_mode = match derivation {
        Some(_) => recorded_pq_key_mode(wallet, account_id)?,
        None => None,
    };

    let addresses = wallet
        .list_addresses(account_id)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    let addresses = include_addresses.then(|| {
        addresses
            .into_iter()
            .map(|a| {
                let diversifier_index = match a.source() {
                    AddressSource::Derived {
                        diversifier_index, ..
                    } => Some(diversifier_index.into()),
                    #[cfg(feature = "transparent-key-import")]
                    AddressSource::Standalone => None,
                };
                let enc = a.address().to_zcash_address(wallet.params()).to_string();
                let (ua, sapling, transparent) = match a.address() {
                    zcash_keys::address::Address::Sapling(_) => (None, Some(enc), None),
                    zcash_keys::address::Address::Transparent(_) => (None, None, Some(enc)),
                    zcash_keys::address::Address::Unified(ua) => (
                        Some(encode_unified_address(ua, wallet.params())),
                        None,
                        None,
                    ),
                    zcash_keys::address::Address::Tex(_) => {
                        unreachable!("zcash_client_sqlite never stores these")
                    }
                };
                Address {
                    diversifier_index,
                    ua,
                    sapling,
                    transparent,
                }
            })
            .collect()
    });

    Ok(f(
        name,
        seedfp,
        account,
        legacy_address_index,
        pq_key_mode,
        addresses,
    ))
}

#[cfg(all(test, zallet_build = "wallet"))]
mod pq_key_mode_tests {
    use std::collections::{BTreeMap, HashSet};

    use proptest::prelude::*;
    use secrecy::SecretVec;
    use transparent::bundle::pq::{
        PqKeyIndex,
        bonsai::{KeyMode, PUBLIC_KEY_BYTES, PublicKey},
    };
    use zcash_client_backend::data_api::{
        Account as _, AccountBirthday, AccountPurpose, WalletWrite, chain::ChainState,
    };
    use zcash_keys::keys::{UnifiedSpendingKey, transparent::pq::pq_receiver};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::consensus::H0;
    use zip32::AccountId;

    use super::{MixedPqKeyModes, single_pq_key_mode};
    use crate::components::keystore::testing::{keystore_and_database_with_config, run_async};

    /// The name of the key mode field in the two account reports.
    const FIELD: &str = "pq_key_mode";

    /// The largest number of keys in a case of the pure property. ZIP 333 permits one key
    /// for each account at first. A larger number also gives cases with different modes.
    const MAX_KEYS: usize = 8;

    /// The number of cases of the database property. Each case makes a new wallet
    /// database and applies every migration, so the number is small.
    const DATABASE_CASES: u32 = 8;

    /// The length of a wallet seed in the tests: the shortest length that ZIP 32 permits.
    const SEED_BYTES: usize = 32;

    /// The ZIP 32 account index of the viewing key that the database property imports. It
    /// is not an index of the two accounts that the property derives, which are 0 and 1.
    const VIEW_ONLY_ACCOUNT_INDEX: u32 = 2;

    fn arb_key_mode() -> impl Strategy<Value = KeyMode> {
        prop_oneof![Just(KeyMode::Regular), Just(KeyMode::HighVolume)]
    }

    /// The name that the account reports give to a key mode. The tests state it again
    /// here, apart from the code, because an operator records this name with a backup.
    fn reported_name(mode: KeyMode) -> &'static str {
        match mode {
            KeyMode::Regular => "regular",
            KeyMode::HighVolume => "high_volume",
        }
    }

    proptest! {
        /// The result follows the set of modes of the keys. No key gives no mode, one
        /// mode gives that mode, and two modes give an error.
        #[test]
        fn single_pq_key_mode_follows_the_set_of_modes(
            modes in prop::collection::vec(arb_key_mode(), 0..=MAX_KEYS),
        ) {
            let distinct = modes.iter().copied().collect::<HashSet<_>>();
            let mut distinct = distinct.into_iter();
            let expected = match (distinct.next(), distinct.next()) {
                (None, _) => Ok(None),
                (Some(mode), None) => Ok(Some(mode)),
                (Some(_), Some(_)) => Err(MixedPqKeyModes),
            };

            prop_assert_eq!(single_pq_key_mode(modes), expected);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(DATABASE_CASES))]

        /// `z_listaccounts` and `z_getaccount` report the key mode that the wallet
        /// database records for a registered key. They report no mode for an account
        /// without a registered key, and for an account without a ZIP 32 derivation.
        #[test]
        fn account_reports_give_the_recorded_key_mode(
            seed in prop::array::uniform::<_, SEED_BYTES>(any::<u8>()),
            public_key in prop::array::uniform::<_, PUBLIC_KEY_BYTES>(any::<u8>()),
            mode in arb_key_mode(),
        ) {
            let datadir = tempfile::tempdir().unwrap();

            let (reported_by_list, reported_by_get, expected) = run_async(|| async {
                let (_, database) =
                    keystore_and_database_with_config(&datadir, None, |_| {}).await;
                let birthday =
                    AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None);
                let mut wallet = database.handle().await.unwrap();
                let secret_seed = SecretVec::new(seed.to_vec());

                // An account with a registered key. The calls are those that record the
                // mode in a wallet: they store the receiver, then register its key.
                let (with_key, _) = wallet
                    .create_account("With a key", &secret_seed, &birthday, None)
                    .unwrap();
                let public_key = PublicKey::from_array(public_key);
                wallet
                    .store_pq_p2sh_receivers(
                        with_key,
                        PqKeyIndex::ZERO,
                        &[pq_receiver(&public_key)],
                    )
                    .unwrap();
                wallet
                    .register_pq_spending_key(with_key, PqKeyIndex::ZERO, public_key, mode)
                    .unwrap();

                // An account of the same seed that has no registered key.
                let (without_key, _) = wallet
                    .create_account("Without a key", &secret_seed, &birthday, None)
                    .unwrap();

                // An account from a viewing key. It has no ZIP 32 derivation.
                let ufvk = UnifiedSpendingKey::from_seed(
                    wallet.params(),
                    &seed,
                    AccountId::try_from(VIEW_ONLY_ACCOUNT_INDEX).unwrap(),
                )
                .unwrap()
                .to_unified_full_viewing_key();
                let view_only = wallet
                    .import_account_ufvk(
                        "View only",
                        &ufvk,
                        &birthday,
                        AccountPurpose::ViewOnly,
                        None,
                    )
                    .unwrap()
                    .id();

                let expected = BTreeMap::from([
                    (
                        with_key.expose_uuid().to_string(),
                        Some(serde_json::Value::from(reported_name(mode))),
                    ),
                    (without_key.expose_uuid().to_string(), None),
                    (view_only.expose_uuid().to_string(), None),
                ]);

                let listed =
                    serde_json::to_value(super::call(wallet.as_ref(), Some(false)).unwrap())
                        .unwrap();
                let reported_by_list = listed
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|account| {
                        (
                            account["account_uuid"].as_str().unwrap().to_string(),
                            account.get(FIELD).cloned(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>();

                let reported_by_get = expected
                    .keys()
                    .map(|uuid| {
                        let details = serde_json::to_value(
                            super::super::get_account::call(wallet.as_ref(), uuid.clone())
                                .unwrap(),
                        )
                        .unwrap();
                        (uuid.clone(), details.get(FIELD).cloned())
                    })
                    .collect::<BTreeMap<_, _>>();

                (reported_by_list, reported_by_get, expected)
            });

            prop_assert_eq!(&reported_by_list, &expected);
            prop_assert_eq!(&reported_by_get, &expected);
        }
    }
}

#[cfg(all(test, zallet_build = "wallet"))]
mod legacy_account_tests {
    use zcash_client_backend::data_api::{AccountBirthday, WalletWrite, chain::ChainState};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::consensus::H0;
    use zip32::fingerprint::SeedFingerprint;

    use crate::components::{
        json_rpc::testing::import_legacy_sapling_child,
        keystore::testing::{keystore_and_database_with_config, run_async},
    };

    /// Seed of the ordinary HD account used for comparison.
    const NORMAL_ACCOUNT_SEED: [u8; 32] = [1; 32];

    /// Distinct seed of the imported legacy child accounts.
    const LEGACY_SEED: [u8; 32] = [2; 32];

    /// Cover both the first and a nonzero hardened child index.
    const LEGACY_CHILD_INDICES: [u32; 2] = [0, 5];

    #[test]
    fn legacy_sapling_child_reporting() {
        let datadir = tempfile::tempdir().unwrap();

        run_async(|| async {
            let (_, database) = keystore_and_database_with_config(&datadir, None, |_| {}).await;

            let birthday =
                AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None);

            let mut wallet = database.handle().await.unwrap();

            let (normal_account, _) = wallet
                .create_account(
                    "Normal account",
                    &secrecy::SecretVec::new(NORMAL_ACCOUNT_SEED.to_vec()),
                    &birthday,
                    None,
                )
                .unwrap();

            let seed_fp = SeedFingerprint::from_seed(&LEGACY_SEED).unwrap();

            let mut children = Vec::new();

            for index in LEGACY_CHILD_INDICES {
                let (account_id, _) = import_legacy_sapling_child(
                    &mut wallet,
                    &format!("Legacy Sapling child {index}"),
                    &LEGACY_SEED,
                    index,
                    &birthday,
                );

                children.push((account_id, index));
            }

            // z_listaccounts
            let listed =
                serde_json::to_value(super::call(wallet.as_ref(), Some(false)).unwrap()).unwrap();

            let accounts = listed.as_array().unwrap();
            assert_eq!(accounts.len(), 3);

            let normal_uuid = normal_account.expose_uuid().to_string();

            let normal = accounts
                .iter()
                .find(|a| a["account_uuid"].as_str() == Some(normal_uuid.as_str()))
                .unwrap();

            assert_eq!(normal["account"], 0);
            assert_eq!(normal["zip32_account_index"], 0);
            assert!(normal.get("legacy_address_index").is_none());

            // z_getaccount: normal account remains unchanged.
            let details = serde_json::to_value(
                super::super::get_account::call(wallet.as_ref(), normal_uuid).unwrap(),
            )
            .unwrap();

            assert_eq!(details["zip32_account_index"], 0);
            assert!(details.get("legacy_address_index").is_none());

            // Both legacy children expose their own index and no
            // misleading numeric account identifier.
            for (account_id, index) in children {
                let uuid = account_id.expose_uuid().to_string();

                let listed_child = accounts
                    .iter()
                    .find(|a| a["account_uuid"].as_str() == Some(uuid.as_str()))
                    .unwrap();

                let details = serde_json::to_value(
                    super::super::get_account::call(wallet.as_ref(), uuid).unwrap(),
                )
                .unwrap();

                for response in [listed_child, &details] {
                    assert_eq!(response["seedfp"], seed_fp.to_string());
                    assert_eq!(response["legacy_address_index"], index);
                    assert!(response.get("account").is_none());
                    assert!(response.get("zip32_account_index").is_none());
                }
            }

            // listaddresses
            let addresses =
                serde_json::to_value(super::super::list_addresses::call(wallet.as_ref()).unwrap())
                    .unwrap();

            let sources = addresses.as_array().unwrap();

            let mnemonic = sources
                .iter()
                .find(|s| s["source"] == "mnemonic_seed")
                .unwrap();

            let normal = &mnemonic["unified"][0];
            assert_eq!(normal["account"], 0);
            assert!(normal.get("legacy_address_index").is_none());

            let imported = sources
                .iter()
                .find(|s| s["source"] == "imported_watchonly")
                .unwrap();

            let unified = imported["unified"].as_array().unwrap();
            assert_eq!(unified.len(), 2);

            let mut indices = Vec::new();

            for entry in unified {
                assert_eq!(entry["seedfp"], seed_fp.to_string());
                assert!(entry.get("account").is_none());
                assert!(!entry["addresses"].as_array().unwrap().is_empty());

                indices.push(entry["legacy_address_index"].as_u64().unwrap());
            }

            indices.sort_unstable();
            assert_eq!(indices, LEGACY_CHILD_INDICES.map(u64::from).to_vec());
        });
    }
}
