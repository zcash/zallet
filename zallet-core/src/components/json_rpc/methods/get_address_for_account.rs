use documented::Documented;
use jsonrpsee::{
    core::{JsonValue, RpcResult},
    types::{ErrorCode as RpcErrorCode, ErrorObjectOwned},
};
use schemars::JsonSchema;
use serde::Serialize;
use zcash_address::unified;
#[cfg(zallet_build = "wallet")]
use zcash_client_backend::data_api::Account as _;
use zcash_client_backend::{
    data_api::{WalletRead, WalletWrite},
    keys::{AddressGenerationError, ReceiverRequirement, UnifiedAddressRequest},
};
use zcash_client_sqlite::error::SqliteClientError;
use zcash_protocol::consensus::{BlockHeight, NetworkUpgrade, Parameters};

use crate::components::{
    database::Database,
    json_rpc::{
        server::LegacyCode,
        unified_encoding::encode_unified_address,
        utils::{parse_account_parameter, parse_diversifier_index, wallet_handle},
    },
};

#[cfg(zallet_build = "wallet")]
use crate::components::{json_rpc::utils::ensure_seed_is_backed_up, keystore::KeyStore};

/// Response to a `z_getaddressforaccount` RPC request.
pub(crate) type Response = RpcResult<ResultType>;
pub(crate) type ResultType = Address;

/// Information about a derived Unified Address.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct Address {
    /// The account's UUID within this Zallet instance.
    account_uuid: String,

    /// The ZIP 32 account ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<u64>,

    /// The diversifier index specified or chosen.
    diversifier_index: u128,

    /// The receiver types that the UA contains (valid values are "p2pkh", "sapling", "orchard").
    receiver_types: Vec<String>,

    /// The unified address corresponding to the diversifier.
    address: String,
}

pub(super) const PARAM_ACCOUNT_DESC: &str =
    "Either the UUID or ZIP 32 account index of the account to derive from.";
pub(super) const PARAM_RECEIVER_TYPES_DESC: &str =
    "Receiver types to include in the derived address. \"sapling\" is rejected from NU8 (ZIP 219).";
pub(super) const PARAM_DIVERSIFIER_INDEX_DESC: &str = "A specific diversifier index to derive at.";

pub(crate) async fn call(
    wallet: &Database,
    #[cfg(zallet_build = "wallet")] keystore: KeyStore,
    account: JsonValue,
    receiver_types: Option<Vec<String>>,
    diversifier_index: Option<u128>,
) -> Response {
    let account_id = parse_account_parameter(
        #[cfg(zallet_build = "wallet")]
        wallet,
        #[cfg(zallet_build = "wallet")]
        &keystore,
        &account,
    )
    .await?;

    // Deriving a fresh address invites new funds into the account, so it is gated on the
    // account's seed having a confirmed backup just as account creation is.
    //
    // Since accounts can no longer be created from an unconfirmed seed at all, in practice
    // this catches new usage of accounts that already existed before that gate was added:
    // a wallet whose phrase Zallet generated, and whose operator never recorded it.
    // Accounts with no key derivation (an imported viewing key, say) are not covered by
    // any mnemonic, so there is nothing to have backed up and nothing to check.
    #[cfg(zallet_build = "wallet")]
    {
        // The wallet connection is scoped to this read and released before the backup
        // check, which queries the keystore on its own connection (see
        // `Database::handle`).
        let seed_fp = wallet_handle(wallet)
            .await?
            .as_ref()
            .get_account(account_id)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            .and_then(|account| {
                account
                    .source()
                    .key_derivation()
                    .map(|derivation| *derivation.seed_fingerprint())
            });
        if let Some(seed_fp) = seed_fp {
            ensure_seed_is_backed_up(&keystore, &seed_fp).await?;
        }
    }

    let diversifier_index = diversifier_index.map(parse_diversifier_index).transpose()?;

    // The checks above are complete; reacquire a connection to derive the address.
    let mut wallet = wallet_handle(wallet).await?;

    // An unknown chain tip is treated as before NU8.
    let next_height = wallet
        .as_ref()
        .chain_height()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        .map(|tip| tip + 1);
    let (receiver_types, request) = receiver_set(wallet.params(), next_height, receiver_types)?;

    let (address, diversifier_index) = if let Some(diversifier_index) = diversifier_index {
        match wallet
            .as_mut()
            .get_address_for_index(account_id, diversifier_index, request)
            .map_err(|e| map_sqlite_error(e, &account))?
        {
            Some(address) => Ok((address, diversifier_index)),
            // zcash_client_sqlite only returns `Ok(None)` if the diversifier index is
            // invalid for one of the requested receiver types.
            None => Err(LegacyCode::Wallet.with_message(format!(
                "Error: diversifier index {} cannot generate an address with the requested receivers.",
                u128::from(diversifier_index),
            ))),
        }
    } else {
        wallet
            .as_mut()
            .get_next_available_address(account_id, request)
            .map_err(|e| map_sqlite_error(e, &account))?
            // This would be a race condition between this and account deletion.
            .ok_or(RpcErrorCode::InternalError.into())
    }?;

    // Only include `account` in the response if it was provided in the request. We rely
    // on the checks performed in `parse_account_parameter`.
    let account = match account {
        JsonValue::Number(n) => n.as_u64(),
        _ => None,
    };

    Ok(Address {
        account_uuid: account_id.expose_uuid().to_string(),
        account,
        diversifier_index: diversifier_index.into(),
        receiver_types,
        address: encode_unified_address(&address, wallet.params()),
    })
}

/// Chooses the receivers of the address to derive, as their names and the matching request.
///
/// From NU8 activation, ZIP 219 says wallets should not create Unified Addresses with a
/// Sapling receiver.
fn receiver_set(
    params: &impl Parameters,
    next_height: Option<BlockHeight>,
    receiver_types: Option<Vec<String>>,
) -> RpcResult<(Vec<String>, UnifiedAddressRequest)> {
    let nu8_active =
        next_height.is_some_and(|height| params.is_nu_active(NetworkUpgrade::Nu8, height));

    match receiver_types {
        Some(receiver_types) if !receiver_types.is_empty() => {
            let mut orchard = ReceiverRequirement::Omit;
            let mut sapling = ReceiverRequirement::Omit;
            let mut p2pkh = ReceiverRequirement::Omit;
            let mut invalid_receivers = vec![];
            for receiver_type in &receiver_types {
                match receiver_type.as_str() {
                    "orchard" => orchard = ReceiverRequirement::Require,
                    "sapling" if nu8_active => {
                        return Err(LegacyCode::InvalidParameter.with_static(
                            "Error: ZIP 219 does not allow new addresses with a Sapling receiver from NU8.",
                        ));
                    }
                    "sapling" => sapling = ReceiverRequirement::Require,
                    "p2sh" => {
                        return Err(LegacyCode::Wallet.with_static(
                            "Error: P2SH addresses can not be created using this RPC method.",
                        ));
                    }
                    "p2pkh" => p2pkh = ReceiverRequirement::Require,
                    _ => invalid_receivers.push(receiver_type),
                }
            }

            if invalid_receivers.is_empty() {
                UnifiedAddressRequest::custom(orchard, sapling, p2pkh)
                    .map(|request| (receiver_types, request))
                    .map_err(|_| {
                        LegacyCode::InvalidParameter.with_static(
                            "Error: cannot generate an address containing no shielded receivers.",
                        )
                    })
            } else {
                Err(LegacyCode::InvalidParameter.with_message(format!(
                    "{:?} {}. Arguments must be “p2pkh”, “sapling”, or “orchard”",
                    // TODO: Format nicely (matching zcashd).
                    invalid_receivers,
                    if invalid_receivers.len() == 1 {
                        "is an invalid receiver type"
                    } else {
                        "are invalid receiver types"
                    }
                )))
            }
        }
        _ => {
            // zcashd default is the best and second-best shielded receiver types, and the
            // transparent (P2PKH) receiver type. From NU8, Sapling is left out.
            let (sapling, names): (_, &[&str]) = if nu8_active {
                (ReceiverRequirement::Omit, &["orchard", "p2pkh"])
            } else {
                (
                    ReceiverRequirement::Require,
                    &["orchard", "sapling", "p2pkh"],
                )
            };
            let request = UnifiedAddressRequest::unsafe_custom(
                ReceiverRequirement::Require,
                sapling,
                ReceiverRequirement::Require,
            );
            Ok((names.iter().map(|name| name.to_string()).collect(), request))
        }
    }
}

fn map_address_generation_error(
    e: AddressGenerationError,
    account: &JsonValue,
) -> ErrorObjectOwned {
    match e {
        AddressGenerationError::InvalidTransparentChildIndex(diversifier_index) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: diversifier index {} cannot generate an address with a transparent receiver.",
                u128::from(diversifier_index),
            ))
        }
        AddressGenerationError::InvalidSaplingDiversifierIndex(diversifier_index) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: diversifier index {} cannot generate an address with a Sapling receiver.",
                u128::from(diversifier_index),
            ))
        }
        AddressGenerationError::DiversifierSpaceExhausted => LegacyCode::Wallet.with_static(
            "Error: ran out of diversifier indices. Generate a new account with z_getnewaccount"
        ),
        AddressGenerationError::ReceiverTypeNotSupported(typecode) => match typecode {
            unified::Typecode::P2SH =>  LegacyCode::Wallet.with_static(
                "Error: P2SH addresses can not be created using this RPC method.",
            ),
            _ => LegacyCode::Wallet.with_message(format!(
                "Error: receiver type {typecode:?} is not supported.",
            ))
        }
        AddressGenerationError::KeyNotAvailable(typecode) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: account {account} cannot generate a receiver component with type {typecode:?}.",
            ))
        }
        AddressGenerationError::NoSatisfiableReceiver => {
            LegacyCode::Wallet.with_static(
                "Error: cannot generate an address containing no shielded receivers."
            )
        }
        AddressGenerationError::UnsupportedTransparentKeyScope(s) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: Address generation is not supported for transparent key scope {s:?}", 
            ))
        }
        AddressGenerationError::Bip32DerivationError(e) => {
            LegacyCode::Wallet.with_message(format!(
                "An error occurred in BIP 32 address derivation: {e}"
            ))
        }
        AddressGenerationError::PqP2shIndexOutOfRange(diversifier_index) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: diversifier index {} has no post-quantum P2SH receiver in account {account}'s viewing key.",
                u128::from(diversifier_index),
            ))
        }
    }
}

fn map_sqlite_error(e: SqliteClientError, account: &JsonValue) -> ErrorObjectOwned {
    match e {
        SqliteClientError::TransparentDerivation(error) => LegacyCode::Wallet.with_message(format!(
            "Error: failed to derive a transparent component: {error}",
        )),
        SqliteClientError::AddressGeneration(e) => map_address_generation_error(e, account),
        SqliteClientError::AccountUnknown => LegacyCode::Wallet.with_message(format!(
            "Error: account {account} has not been generated by z_getnewaccount."
        )),
        SqliteClientError::ChainHeightUnknown => LegacyCode::Wallet.with_static(
            "Error: chain height is unknown. Wait for syncing to progress and then try again."
        ),
        SqliteClientError::ReachedGapLimit(_, index) => LegacyCode::Wallet.with_message(format!(
            "Error: reached the transparent gap limit while attempting to generate a new address at index {index}.",
        )),
        SqliteClientError::DiversifierIndexReuse(diversifier_index, _) => {
            LegacyCode::Wallet.with_message(format!(
                "Error: address at diversifier index {} was already generated with different receiver types.",
                u128::from(diversifier_index),
            ))
        }
        _ => LegacyCode::Database.with_message(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use zcash_protocol::{
        consensus::{BlockHeight, NetworkUpgrade},
        local_consensus::LocalNetwork,
    };

    use super::receiver_set;

    const NU8: u32 = 100;

    fn network() -> LocalNetwork {
        LocalNetwork::new(&[
            (NetworkUpgrade::Nu7, BlockHeight::from_u32(1)),
            (NetworkUpgrade::Nu8, BlockHeight::from_u32(NU8)),
        ])
        .unwrap()
    }

    fn names(height: u32, requested: Option<&[&str]>) -> Option<Vec<String>> {
        let requested = requested.map(|r| r.iter().map(|s| s.to_string()).collect());
        receiver_set(&network(), Some(BlockHeight::from_u32(height)), requested)
            .ok()
            .map(|(names, _)| names)
    }

    #[test]
    fn default_receivers_drop_sapling_at_nu8() {
        assert_eq!(
            names(NU8 - 1, None).unwrap(),
            ["orchard", "sapling", "p2pkh"]
        );
        assert_eq!(names(NU8, None).unwrap(), ["orchard", "p2pkh"]);
        assert_eq!(names(NU8, Some(&[])).unwrap(), ["orchard", "p2pkh"]);
    }

    #[test]
    fn explicit_sapling_is_rejected_from_nu8() {
        assert!(names(NU8 - 1, Some(&["sapling"])).is_some());
        assert!(names(NU8, Some(&["sapling"])).is_none());
        assert!(names(NU8, Some(&["orchard", "sapling"])).is_none());
        assert!(names(NU8, Some(&["orchard"])).is_some());
    }

    #[test]
    fn unknown_chain_tip_is_treated_as_before_nu8() {
        let (names, _) = receiver_set(&network(), None, None).unwrap();
        assert_eq!(names, ["orchard", "sapling", "p2pkh"]);
    }

    #[cfg(zallet_build = "wallet")]
    #[test]
    fn call_applies_the_rules_of_the_next_block() {
        use secrecy::SecretVec;
        use zcash_client_backend::data_api::{AccountBirthday, WalletWrite, chain::ChainState};
        use zcash_primitives::block::BlockHash;
        use zcash_protocol::consensus::{BranchId, H0, NetworkType};

        use crate::components::keystore::testing::{keystore_and_database_with_config, run_async};

        let datadir = tempfile::tempdir().unwrap();

        run_async(|| async {
            let (keystore, database) =
                keystore_and_database_with_config(&datadir, None, |config| {
                    config.consensus.network = NetworkType::Regtest;
                    config.consensus.regtest_nuparams = [(BranchId::Nu7, 1), (BranchId::Nu8, NU8)]
                        .map(|(branch, height)| {
                            format!("{:08x}:{height}", u32::from(branch))
                                .try_into()
                                .unwrap()
                        })
                        .to_vec();
                    config.keystore.require_backup = Some(false);
                })
                .await;

            let account = database
                .handle()
                .await
                .unwrap()
                .create_account(
                    "test",
                    &SecretVec::new(vec![0; 32]),
                    &AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None),
                    None,
                )
                .unwrap()
                .0
                .expose_uuid()
                .to_string();

            for (tip, expected) in [
                (NU8 - 2, &["orchard", "sapling", "p2pkh"][..]),
                (NU8 - 1, &["orchard", "p2pkh"][..]),
            ] {
                database
                    .handle()
                    .await
                    .unwrap()
                    .update_chain_tip(BlockHeight::from_u32(tip))
                    .unwrap();

                let address = super::call(
                    &database,
                    keystore.clone(),
                    account.clone().into(),
                    None,
                    None,
                )
                .await
                .unwrap();
                assert_eq!(address.receiver_types, expected, "tip {tip}");
            }
        });
    }
}
