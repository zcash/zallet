use documented::Documented;
use jsonrpsee::{core::RpcResult, types::ErrorCode as RpcErrorCode};
use schemars::JsonSchema;
use serde::Serialize;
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

    /// The addresses known to the wallet for this account.
    ///
    /// Omitted if `include_addresses` is `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    addresses: Option<Vec<Address>>,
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
                |name, seedfp, zip32_account_index, legacy_address_index, addresses| Account {
                    account_uuid: account_id.expose_uuid().to_string(),
                    name,
                    seedfp,
                    zip32_account_index,
                    account: zip32_account_index,
                    legacy_address_index,
                    addresses,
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
    f: impl FnOnce(Option<String>, Option<String>, Option<u32>, Option<u32>, Option<Vec<Address>>) -> T,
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

    Ok(f(name, seedfp, account, legacy_address_index, addresses))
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
