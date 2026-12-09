use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;
use transparent::{
    address::TransparentAddress,
    keys::{IncomingViewingKey, NonHardenedChildIndex},
};
use zcash_address::{
    ConversionError, TryFromAddress, ZcashAddress,
    unified::{self, Container, Revision},
};
use zcash_client_backend::{
    data_api::{Account, AccountPurpose, WalletRead},
    wallet::TransparentAddressSource,
};
use zcash_keys::{
    address::{Address, UnifiedAddress},
    keys::UnifiedIncomingViewingKey,
};
use zcash_protocol::{
    PoolType,
    consensus::{NetworkType, Parameters},
};
#[cfg(feature = "transparent-key-import")]
use zcash_script::{script, solver, solver::ScriptKind};

#[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))]
use crate::components::keystore::KeyStore;
use crate::{
    components::{
        database::{Database, DbConnection},
        json_rpc::{server::LegacyCode, utils::wallet_handle},
    },
    network::Network,
};

pub(crate) type Response = RpcResult<ResultType>;
pub(crate) type ResultType = ZValidateAddress;

/// The result of validating a Zcash address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Documented, JsonSchema)]
pub(crate) struct ZValidateAddress {
    /// Whether the string is a valid Zcash address for this network.
    isvalid: bool,

    /// The address, as given.
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,

    /// The kind of address.
    #[serde(skip_serializing_if = "Option::is_none")]
    address_type: Option<AddressType>,

    /// The value pools the address can receive funds in.
    ///
    /// Empty for a Sprout address: no pool can pay one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pools: Option<Vec<String>>,

    /// The ZIP 316 revision of a Unified Address.
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<u32>,

    /// Whether the wallet can spend funds received by this address.
    #[serde(skip_serializing_if = "Option::is_none")]
    ismine: Option<bool>,

    /// Whether the wallet tracks this address without being able to spend from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    iswatchonly: Option<bool>,
}

/// The kinds of Zcash address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AddressType {
    P2pkh,
    P2sh,
    /// A ZIP 320 transparent-source-only address.
    Tex,
    Sprout,
    Sapling,
    Unified,
}

/// The wallet's relationship to an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ownership {
    /// The wallet does not track the address.
    NotOwned,
    /// The wallet tracks the address but holds no key that can spend from it.
    WatchOnly,
    /// The wallet can spend funds received by the address.
    Spendable,
}

impl Ownership {
    fn of_account(purpose: &AccountPurpose) -> Self {
        match purpose {
            AccountPurpose::Spending { .. } => Self::Spendable,
            AccountPurpose::ViewOnly => Self::WatchOnly,
        }
    }
}

/// What the wallet database alone can say about who controls an address.
enum Controller {
    /// The answer does not depend on the keystore.
    Known(Ownership),
    /// The address was imported with the public keys that can sign for it, and is
    /// spendable only if the keystore holds the private keys of at least `required` of
    /// them.
    #[cfg(feature = "transparent-key-import")]
    #[cfg_attr(
        not(zallet_build = "wallet"),
        expect(
            dead_code,
            reason = "the fields are read only where there is a keystore to consult"
        )
    )]
    StandaloneKeys {
        pubkeys: Vec<secp256k1::PublicKey>,
        required: usize,
    },
}

pub(super) const PARAM_ADDRESS_DESC: &str = "The address to validate.";

/// The pools for which receive capability is reported.
const POOLS: [PoolType; 4] = [
    PoolType::TRANSPARENT,
    PoolType::SAPLING,
    PoolType::ORCHARD,
    PoolType::IRONWOOD,
];

/// A parsed address whose receivers have all been checked by `zcash_keys`.
#[derive(Debug, PartialEq)]
struct Decoded {
    address_type: AddressType,
    /// Set for a Unified Address.
    revision: Option<Revision>,
    /// `None` for a Sprout address, which `zcash_keys` cannot represent.
    recipient: Option<Address>,
}

impl Decoded {
    fn supported(address_type: AddressType, recipient: Address) -> Self {
        Self {
            address_type,
            revision: None,
            recipient: Some(recipient),
        }
    }
}

impl TryFromAddress for Decoded {
    type Error = <Address as TryFromAddress>::Error;

    fn try_from_sprout(
        _net: NetworkType,
        _data: [u8; 64],
    ) -> Result<Self, ConversionError<Self::Error>> {
        Ok(Self {
            address_type: AddressType::Sprout,
            revision: None,
            recipient: None,
        })
    }

    fn try_from_sapling(
        net: NetworkType,
        data: [u8; 43],
    ) -> Result<Self, ConversionError<Self::Error>> {
        Address::try_from_sapling(net, data).map(|a| Self::supported(AddressType::Sapling, a))
    }

    fn try_from_unified(
        net: NetworkType,
        data: unified::Address,
    ) -> Result<Self, ConversionError<Self::Error>> {
        let revision = data.revision();
        Address::try_from_unified(net, data).map(|a| Self {
            revision: Some(revision),
            ..Self::supported(AddressType::Unified, a)
        })
    }

    fn try_from_transparent_p2pkh(
        net: NetworkType,
        data: [u8; 20],
    ) -> Result<Self, ConversionError<Self::Error>> {
        Address::try_from_transparent_p2pkh(net, data)
            .map(|a| Self::supported(AddressType::P2pkh, a))
    }

    fn try_from_transparent_p2sh(
        net: NetworkType,
        data: [u8; 20],
    ) -> Result<Self, ConversionError<Self::Error>> {
        Address::try_from_transparent_p2sh(net, data).map(|a| Self::supported(AddressType::P2sh, a))
    }

    fn try_from_tex(
        net: NetworkType,
        data: [u8; 20],
    ) -> Result<Self, ConversionError<Self::Error>> {
        Address::try_from_tex(net, data).map(|a| Self::supported(AddressType::Tex, a))
    }
}

/// A well-formed address that belongs to a different network than the one in use.
// TODO(#987): replace with the shared address-decoding helper.
#[derive(Debug, PartialEq, Eq)]
struct NetworkMismatch {
    expected: NetworkType,
    actual: NetworkType,
}

/// Decodes `address` for `net`.
///
/// Returns `Ok(None)` if `address` is not a well-formed Zcash address on any network.
fn decode(net: NetworkType, address: &str) -> Result<Option<Decoded>, NetworkMismatch> {
    let Ok(parsed) = address.parse::<ZcashAddress>() else {
        return Ok(None);
    };

    // Check the receivers before the network, so that only a valid address of another
    // network is reported as a mismatch.
    if parsed.clone().convert::<Decoded>().is_err() {
        return Ok(None);
    }

    match parsed.convert_if_network::<Decoded>(net) {
        Ok(decoded) => Ok(Some(decoded)),
        Err(ConversionError::IncorrectNetwork { expected, actual }) => {
            Err(NetworkMismatch { expected, actual })
        }
        Err(_) => Ok(None),
    }
}

fn network_name(net: NetworkType) -> &'static str {
    match net {
        NetworkType::Main => "mainnet",
        NetworkType::Test => "testnet",
        NetworkType::Regtest => "regtest",
    }
}

/// Validates a Zcash address of any kind, without reference to the wallet.
///
/// Returns the response with the ownership fields unset, and the recipient that
/// ownership is determined for. The recipient is `None` for an invalid address and for
/// a Sprout address.
fn validate(params: &Network, address: &str) -> RpcResult<(ZValidateAddress, Option<Address>)> {
    let decoded = match decode(params.network_type(), address) {
        Ok(Some(decoded)) => decoded,
        Ok(None) => {
            return Ok((
                ZValidateAddress {
                    isvalid: false,
                    address: None,
                    address_type: None,
                    pools: None,
                    revision: None,
                    ismine: None,
                    iswatchonly: None,
                },
                None,
            ));
        }
        Err(NetworkMismatch { expected, actual }) => {
            return Err(LegacyCode::InvalidAddressOrKey.with_message(format!(
                "Network mismatch: the address is for {}, but Zallet is running on {}",
                network_name(actual),
                network_name(expected),
            )));
        }
    };

    // TODO(#985): librustzcash does not expose its ZIP 316 address expiry check, so an
    // address carrying expiry metadata cannot be evaluated against the chain tip yet.
    if let Some(Address::Unified(ua)) = &decoded.recipient
        && (ua.expiry_height().is_some() || ua.expiry_time().is_some())
    {
        return Err(
            LegacyCode::Misc.with_static("Expiration Date can't be determined at this moment")
        );
    }

    let pools = POOLS
        .into_iter()
        .filter(|pool| {
            decoded
                .recipient
                .as_ref()
                .is_some_and(|recipient| recipient.can_receive_as(*pool))
        })
        .map(|pool| pool.to_string().to_lowercase())
        .collect();

    Ok((
        ZValidateAddress {
            isvalid: true,
            address: Some(address.to_owned()),
            address_type: Some(decoded.address_type),
            pools: Some(pools),
            revision: decoded.revision.map(|r| r.number()),
            ismine: None,
            iswatchonly: None,
        },
        decoded.recipient,
    ))
}

/// Validates a Zcash address of any kind and reports whether it belongs to the wallet.
pub(crate) async fn call(
    wallet: &Database,
    #[cfg(all(zallet_build = "wallet", feature = "transparent-key-import"))] keystore: &KeyStore,
    address: &str,
) -> Response {
    let (response, recipient) = validate(wallet.params(), address)?;
    if !response.isvalid {
        return Ok(response);
    }

    let ownership = match recipient {
        // No account can hold a Sprout address.
        None => Ownership::NotOwned,
        Some(recipient) => {
            // The connection is released before the keystore is consulted below, which
            // acquires its own (see `Database::handle`).
            let controller = controller(wallet_handle(wallet).await?.as_ref(), &recipient)?;

            #[cfg_attr(
                not(feature = "transparent-key-import"),
                expect(
                    clippy::infallible_destructuring_match,
                    reason = "the keystore-dependent arm exists only with imported transparent keys"
                )
            )]
            let ownership = match controller {
                Controller::Known(ownership) => ownership,
                #[cfg(all(feature = "transparent-key-import", zallet_build = "wallet"))]
                Controller::StandaloneKeys { pubkeys, required } => {
                    let held = keystore
                        .count_standalone_transparent_keys(&pubkeys)
                        .await
                        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
                    if held >= required {
                        Ownership::Spendable
                    } else {
                        Ownership::WatchOnly
                    }
                }
                // Without a keystore there is no private key to spend with.
                #[cfg(all(feature = "transparent-key-import", not(zallet_build = "wallet")))]
                Controller::StandaloneKeys { .. } => Ownership::WatchOnly,
            };
            ownership
        }
    };

    Ok(ZValidateAddress {
        ismine: Some(ownership == Ownership::Spendable),
        iswatchonly: Some(ownership == Ownership::WatchOnly),
        ..response
    })
}

/// Determines who controls `address`, as far as the wallet database can tell.
fn controller(wallet: &DbConnection, address: &Address) -> RpcResult<Controller> {
    match address {
        Address::Transparent(taddr) => transparent_controller(wallet, taddr),
        // A TEX address pays the P2PKH address with the same public key hash.
        Address::Tex(pubkey_hash) => {
            transparent_controller(wallet, &TransparentAddress::PublicKeyHash(*pubkey_hash))
        }
        // A unified address with no shielded receiver has nothing to tie it to a viewing
        // key, so its transparent receiver is looked up like a bare transparent address.
        Address::Unified(ua) if !ua.has_sapling() && !ua.has_orchard() => {
            match (ua.transparent(), ua.unknown().is_empty()) {
                (Some(taddr), true) => transparent_controller(wallet, taddr),
                _ => Ok(Controller::Known(Ownership::NotOwned)),
            }
        }
        Address::Sapling(_) | Address::Unified(_) => {
            for account_id in wallet
                .get_account_ids()
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            {
                let account = wallet
                    .get_account(account_id)
                    .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                    .ok_or_else(|| LegacyCode::Database.with_static("Account not found"))?;
                if uivk_derives(&account.uivk(), address) {
                    return Ok(Controller::Known(Ownership::of_account(&account.purpose())));
                }
            }
            Ok(Controller::Known(Ownership::NotOwned))
        }
    }
}

/// Looks up a transparent address among those the wallet tracks.
///
/// A transparent address cannot be tied to a viewing key without knowing its index, so
/// only addresses the wallet has already derived or imported are recognised.
fn transparent_controller(
    wallet: &DbConnection,
    address: &TransparentAddress,
) -> RpcResult<Controller> {
    for account_id in wallet
        .get_account_ids()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
    {
        let Some(metadata) = wallet
            .get_transparent_address_metadata(account_id, address)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        else {
            continue;
        };

        return Ok(match metadata.source() {
            TransparentAddressSource::Derived { .. } => {
                let account = wallet
                    .get_account(account_id)
                    .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
                    .ok_or_else(|| LegacyCode::Database.with_static("Account not found"))?;
                Controller::Known(Ownership::of_account(&account.purpose()))
            }
            #[cfg(feature = "transparent-key-import")]
            TransparentAddressSource::StandalonePubkey(pubkey) => Controller::StandaloneKeys {
                pubkeys: vec![*pubkey],
                required: 1,
            },
            #[cfg(feature = "transparent-key-import")]
            TransparentAddressSource::StandaloneScript(redeem) => multisig_controller(redeem),
            // An address-only import says nothing about which key spends from it.
            #[cfg(feature = "transparent-key-import")]
            TransparentAddressSource::StandaloneAddress => Controller::Known(Ownership::WatchOnly),
        });
    }

    Ok(Controller::Known(Ownership::NotOwned))
}

/// Determines who controls an imported redeem script.
///
/// Zallet signs only for multisig redeem scripts, so any other script is watch-only.
#[cfg(feature = "transparent-key-import")]
fn multisig_controller(redeem: &script::Redeem) -> Controller {
    let Some(ScriptKind::MultiSig { required, pubkeys }) = solver::standard(redeem) else {
        return Controller::Known(Ownership::WatchOnly);
    };

    // A member that is not a valid public key has no private key, so it is left out
    // and cannot count towards the threshold.
    Controller::StandaloneKeys {
        pubkeys: pubkeys
            .iter()
            .filter_map(|pubkey| secp256k1::PublicKey::from_slice(pubkey.as_slice()).ok())
            .collect(),
        required: usize::from(required),
    }
}

/// Returns whether `address` is one that `uivk` derives.
///
/// Only Sapling and unified addresses with a shielded receiver can be answered this way;
/// every other address returns `false`.
fn uivk_derives(uivk: &UnifiedIncomingViewingKey, address: &Address) -> bool {
    match address {
        Address::Sapling(receiver) => uivk
            .sapling()
            .as_ref()
            .is_some_and(|ivk| ivk.decrypt_diversifier(receiver).is_some()),
        Address::Unified(ua) => uivk_derives_unified_address(uivk, ua),
        Address::Transparent(_) | Address::Tex(_) => false,
    }
}

/// Returns whether every receiver of `ua` is the one `uivk` derives at a single
/// diversifier index.
///
/// Matching one receiver is not enough: an address that pairs a receiver of this wallet
/// with a receiver of someone else's would otherwise be reported as the wallet's own,
/// while a sender that picks the other receiver pays someone else.
fn uivk_derives_unified_address(uivk: &UnifiedIncomingViewingKey, ua: &UnifiedAddress) -> bool {
    // A receiver of a type this wallet does not understand cannot be attributed.
    if !ua.unknown().is_empty() {
        return false;
    }

    let mut indices = uivk.decrypt_diversifiers(ua).into_iter();
    let (Some(index), None) = (indices.next(), indices.next()) else {
        return false;
    };

    let sapling_matches = ua.sapling().is_none_or(|receiver| {
        uivk.sapling()
            .as_ref()
            .is_some_and(|ivk| ivk.decrypt_diversifier(receiver) == Some(index))
    });
    let orchard_matches = ua.orchard().is_none_or(|receiver| {
        uivk.orchard()
            .as_ref()
            .is_some_and(|ivk| ivk.diversifier_index(receiver) == Some(index))
    });
    let transparent_matches = ua.transparent().is_none_or(|receiver| {
        u32::try_from(index)
            .ok()
            .and_then(NonHardenedChildIndex::from_index)
            .zip(uivk.p2pkh())
            .and_then(|(child, ivk)| ivk.derive_address(child).ok())
            .is_some_and(|derived| derived == *receiver)
    });

    sapling_matches && orchard_matches && transparent_matches
}

#[cfg(all(test, zallet_build = "wallet"))]
mod ownership_tests {
    use proptest::prelude::*;
    use tempfile::TempDir;
    use zcash_client_backend::data_api::{AccountBirthday, WalletWrite, chain::ChainState};
    use zcash_client_sqlite::AccountUuid;
    use zcash_keys::keys::{UnifiedAddressRequest, UnifiedSpendingKey};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::consensus::{self, BlockHeight, NetworkUpgrade, Parameters};
    use zip32::DiversifierIndex;

    use super::*;
    use crate::components::keystore::{
        BackupStatus, KeyStore,
        testing::{keystore_and_database_with_config, phrase, run_async},
    };

    /// Entropy of the mnemonic behind the wallet's spending account.
    const WALLET_ENTROPY: [u8; 32] = [7; 32];
    /// Seed of an account imported into the wallet as a viewing key only.
    const VIEW_ONLY_SEED: [u8; 32] = [8; 32];
    /// Seed of an account the wallet knows nothing about.
    const FOREIGN_SEED: [u8; 32] = [9; 32];
    /// A diversifier index well beyond any address the tests ask the wallet to issue.
    const UNISSUED_INDEX: u32 = 1_000;

    fn usk(params: &impl Parameters, seed: &[u8]) -> UnifiedSpendingKey {
        UnifiedSpendingKey::from_seed(params, seed, zip32::AccountId::ZERO).unwrap()
    }

    /// The first unified address with every receiver at or after `index`.
    fn full_address(usk: &UnifiedSpendingKey, index: u32) -> (UnifiedAddress, DiversifierIndex) {
        usk.to_unified_full_viewing_key()
            .find_address(index.into(), UnifiedAddressRequest::AllAvailableKeys)
            .unwrap()
    }

    fn unified(
        orchard: Option<&orchard::Address>,
        sapling: Option<&sapling::PaymentAddress>,
        transparent: Option<&TransparentAddress>,
    ) -> Address {
        Address::Unified(Box::new(
            UnifiedAddress::from_receivers(
                orchard.copied(),
                sapling.copied(),
                transparent.copied(),
                None,
                None,
            )
            .unwrap(),
        ))
    }

    /// Every address that can be formed from a non-empty subset of `ua`'s receivers and
    /// that carries a shielded receiver.
    fn shielded_subsets(ua: &UnifiedAddress) -> Vec<Address> {
        let (o, s, t) = (ua.orchard(), ua.sapling(), ua.transparent());
        vec![
            unified(o, s, t),
            unified(o, s, None),
            unified(o, None, t),
            unified(None, s, t),
            unified(o, None, None),
            unified(None, s, None),
            Address::Sapling(Box::new(*s.unwrap())),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]

        #[test]
        fn a_viewing_key_derives_exactly_its_own_addresses(
            seed in any::<[u8; 32]>(),
            other_seed in any::<[u8; 32]>(),
            index in 0..=NonHardenedChildIndex::MAX.index(),
        ) {
            prop_assume!(seed != other_seed);
            let params = consensus::Network::TestNetwork;
            let own = usk(&params, &seed);
            let other = usk(&params, &other_seed);
            let uivk = own
                .to_unified_full_viewing_key()
                .to_unified_incoming_viewing_key();

            let (ua, found) = full_address(&own, index);
            let (other_ua, _) = full_address(&other, index);

            for address in shielded_subsets(&ua) {
                prop_assert!(uivk_derives(&uivk, &address));
            }
            for address in shielded_subsets(&other_ua) {
                prop_assert!(!uivk_derives(&uivk, &address));
            }

            // One receiver of this key paired with receivers of another key, or with a
            // receiver of this key at a different index, is not this key's address.
            let next = u32::try_from(found).unwrap().checked_add(1);
            prop_assume!(next.is_some_and(|n| n <= NonHardenedChildIndex::MAX.index()));
            let (later_ua, _) = full_address(&own, next.unwrap());
            for foreign in [&other_ua, &later_ua] {
                let (o, s, t) = (ua.orchard(), ua.sapling(), ua.transparent());
                let (fo, fs, ft) = (foreign.orchard(), foreign.sapling(), foreign.transparent());
                for address in [
                    unified(o, fs, None),
                    unified(fo, s, None),
                    unified(o, None, ft),
                    unified(None, s, ft),
                    unified(o, s, ft),
                    unified(fo, s, t),
                    unified(o, fs, t),
                ] {
                    prop_assert!(!uivk_derives(&uivk, &address));
                }
            }
        }
    }

    /// A wallet holding one spending account and one account imported as a viewing key.
    struct Wallet {
        #[cfg_attr(not(feature = "transparent-key-import"), allow(dead_code))]
        keystore: KeyStore,
        db: Database,
        spending_account: AccountUuid,
        spending: UnifiedSpendingKey,
        view_only: UnifiedSpendingKey,
        foreign: UnifiedSpendingKey,
    }

    impl Wallet {
        async fn new(datadir: &TempDir) -> Self {
            let (keystore, db) = keystore_and_database_with_config(datadir, None, |_| {}).await;
            let params = *db.params();
            let birthday = AccountBirthday::from_parts(
                ChainState::empty(BlockHeight::from_u32(0), BlockHash([0; 32])),
                None,
            );

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase(WALLET_ENTROPY), BackupStatus::Confirmed)
                .await
                .unwrap();
            let seed = keystore.decrypt_seed(&seed_fp).await.unwrap();
            let view_only = usk(&params, &VIEW_ONLY_SEED);

            let mut handle = db.handle().await.unwrap();
            let (spending_account, spending) = handle
                .as_mut()
                .create_account("spending", &seed, &birthday, None)
                .unwrap();
            handle
                .as_mut()
                .import_account_ufvk(
                    "view only",
                    &view_only.to_unified_full_viewing_key(),
                    &birthday,
                    AccountPurpose::ViewOnly,
                    None,
                )
                .unwrap();
            drop(handle);

            Self {
                keystore,
                db,
                spending_account,
                spending,
                view_only,
                foreign: usk(&params, &FOREIGN_SEED),
            }
        }

        fn params(&self) -> Network {
            *self.db.params()
        }

        async fn validate(&self, address: &str) -> ZValidateAddress {
            call(
                &self.db,
                #[cfg(feature = "transparent-key-import")]
                &self.keystore,
                address,
            )
            .await
            .unwrap()
        }

        async fn ownership(&self, address: &Address) -> (AddressType, Ownership) {
            let encoded = address.encode(&self.params());
            let result = self.validate(&encoded).await;
            let (unowned, _) = validate(&self.params(), &encoded).unwrap();
            let ownership = match (result.ismine, result.iswatchonly) {
                (Some(true), Some(false)) => Ownership::Spendable,
                (Some(false), Some(true)) => Ownership::WatchOnly,
                (Some(false), Some(false)) => Ownership::NotOwned,
                other => panic!("inconsistent ownership flags {other:?}"),
            };
            // Ownership adds to the wallet-independent response and changes none of it.
            assert_eq!(
                ZValidateAddress {
                    ismine: None,
                    iswatchonly: None,
                    ..result.clone()
                },
                unowned
            );
            (result.address_type.unwrap(), ownership)
        }
    }

    fn address_type(address: &Address) -> AddressType {
        match address {
            Address::Transparent(TransparentAddress::PublicKeyHash(_)) => AddressType::P2pkh,
            Address::Transparent(TransparentAddress::ScriptHash(_)) => AddressType::P2sh,
            Address::Sapling(_) => AddressType::Sapling,
            Address::Unified(_) => AddressType::Unified,
            Address::Tex(_) => AddressType::Tex,
        }
    }

    #[test]
    fn ownership_is_reported_only_for_a_valid_address() {
        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let (own, _) = full_address(&wallet.spending, 0);

            for address in [String::new(), "not an address".into(), {
                let mut truncated =
                    Address::Unified(Box::new(own.clone())).encode(&wallet.params());
                truncated.pop();
                truncated
            }] {
                assert_eq!(
                    serde_json::to_value(wallet.validate(&address).await).unwrap(),
                    serde_json::json!({ "isvalid": false }),
                    "{address}"
                );
            }

            // The wallet's own addresses, encoded for another network, are an error.
            let mainnet = consensus::Network::MainNetwork;
            for address in [
                Address::Unified(Box::new(own.clone())).encode(&mainnet),
                Address::Sapling(Box::new(*own.sapling().unwrap())).encode(&mainnet),
                Address::Transparent(*own.transparent().unwrap()).encode(&mainnet),
            ] {
                let error = call(
                    &wallet.db,
                    #[cfg(feature = "transparent-key-import")]
                    &wallet.keystore,
                    &address,
                )
                .await
                .unwrap_err();
                assert_eq!(
                    error.code(),
                    LegacyCode::InvalidAddressOrKey as i32,
                    "{address}"
                );
            }
        });
    }

    #[test]
    fn a_sprout_address_is_not_owned() {
        use zcash_address::ToAddress;

        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let address =
                ZcashAddress::from_sprout(wallet.params().network_type(), [0; 64]).encode();
            let result = wallet.validate(&address).await;
            assert_eq!(
                (result.address_type, result.ismine, result.iswatchonly),
                (Some(AddressType::Sprout), Some(false), Some(false))
            );
        });
    }

    #[test]
    fn shielded_addresses_follow_the_purpose_of_their_account() {
        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;

            // None of these addresses has been issued by the wallet.
            for (usk, expected) in [
                (&wallet.spending, Ownership::Spendable),
                (&wallet.view_only, Ownership::WatchOnly),
                (&wallet.foreign, Ownership::NotOwned),
            ] {
                for index in [0, UNISSUED_INDEX] {
                    let (ua, _) = full_address(usk, index);
                    for address in shielded_subsets(&ua) {
                        assert_eq!(
                            wallet.ownership(&address).await,
                            (address_type(&address), expected),
                            "{address:?}"
                        );
                    }
                }
            }
        });
    }

    /// Ownership does not depend on the ZIP 316 revision an address is encoded at.
    #[test]
    fn ownership_is_the_same_at_every_revision() {
        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;

            for (usk, ismine, iswatchonly) in [
                (&wallet.spending, true, false),
                (&wallet.view_only, false, true),
                (&wallet.foreign, false, false),
            ] {
                let (ua, _) = full_address(usk, 0);
                for revision in [Revision::R0, Revision::R2] {
                    let encoded = ua.encode_revision(&wallet.params(), revision).unwrap();
                    let result = wallet.validate(&encoded).await;
                    assert_eq!(
                        (result.revision, result.ismine, result.iswatchonly),
                        (Some(revision.number()), Some(ismine), Some(iswatchonly)),
                        "{encoded}"
                    );
                }
            }
        });
    }

    #[test]
    fn a_unified_address_mixing_accounts_is_not_owned() {
        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let (own, _) = full_address(&wallet.spending, 0);
            let (watched, _) = full_address(&wallet.view_only, 0);
            let (foreign, _) = full_address(&wallet.foreign, 0);

            for address in [
                unified(own.orchard(), foreign.sapling(), None),
                unified(foreign.orchard(), own.sapling(), None),
                unified(own.orchard(), own.sapling(), foreign.transparent()),
                unified(own.orchard(), watched.sapling(), None),
                unified(watched.orchard(), None, foreign.transparent()),
            ] {
                assert_eq!(
                    wallet.ownership(&address).await,
                    (AddressType::Unified, Ownership::NotOwned),
                    "{address:?}"
                );
            }
        });
    }

    #[test]
    fn transparent_addresses_are_recognised_once_tracked() {
        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let (unissued, _) = full_address(&wallet.spending, UNISSUED_INDEX);
            let unissued = *unissued.transparent().unwrap();
            let (foreign, _) = full_address(&wallet.foreign, 0);
            let foreign = *foreign.transparent().unwrap();

            // Record a chain height, without which the wallet refuses to issue addresses.
            // Nothing is recorded for a tip below Sapling activation.
            let tip = wallet
                .params()
                .activation_height(NetworkUpgrade::Sapling)
                .unwrap();
            let issued = {
                let mut handle = wallet.db.handle().await.unwrap();
                handle.as_mut().update_chain_tip(tip).unwrap();
                let (issued, _) = handle
                    .as_mut()
                    .get_next_available_address(
                        wallet.spending_account,
                        UnifiedAddressRequest::AllAvailableKeys,
                    )
                    .unwrap()
                    .unwrap();
                *issued.transparent().unwrap()
            };

            let TransparentAddress::PublicKeyHash(issued_hash) = issued else {
                panic!("derived addresses are P2PKH");
            };
            let TransparentAddress::PublicKeyHash(foreign_hash) = foreign else {
                panic!("derived addresses are P2PKH");
            };

            for (address, expected) in [
                (
                    Address::Transparent(issued),
                    (AddressType::P2pkh, Ownership::Spendable),
                ),
                (
                    Address::Tex(issued_hash),
                    (AddressType::Tex, Ownership::Spendable),
                ),
                (
                    unified(None, None, Some(&issued)),
                    (AddressType::Unified, Ownership::Spendable),
                ),
                (
                    Address::Transparent(unissued),
                    (AddressType::P2pkh, Ownership::NotOwned),
                ),
                (
                    Address::Transparent(foreign),
                    (AddressType::P2pkh, Ownership::NotOwned),
                ),
                (
                    Address::Tex(foreign_hash),
                    (AddressType::Tex, Ownership::NotOwned),
                ),
                (
                    unified(None, None, Some(&foreign)),
                    (AddressType::Unified, Ownership::NotOwned),
                ),
                (
                    Address::Transparent(TransparentAddress::ScriptHash(foreign_hash)),
                    (AddressType::P2sh, Ownership::NotOwned),
                ),
            ] {
                assert_eq!(wallet.ownership(&address).await, expected, "{address:?}");
            }
        });
    }

    /// An imported transparent address is spendable only once the keystore holds its
    /// private key; the address or its public key alone is watch-only.
    #[cfg(feature = "zcashd-import")]
    #[test]
    fn standalone_transparent_imports_are_spendable_only_with_their_key() {
        use zcash_keys::keys::transparent::Key;

        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let secret = secp256k1::SecretKey::from_secret_bytes([1; 32]).unwrap();
            let pubkey = secret.public_key();
            let address = TransparentAddress::from_pubkey(&pubkey);
            let p2pkh = Address::Transparent(address);
            let script_hash = match address {
                TransparentAddress::PublicKeyHash(hash) => TransparentAddress::ScriptHash(hash),
                TransparentAddress::ScriptHash(_) => unreachable!(),
            };

            assert_eq!(
                wallet.ownership(&p2pkh).await,
                (AddressType::P2pkh, Ownership::NotOwned)
            );

            // Holding the private key without tracking the address is not ownership.
            wallet
                .keystore
                .encrypt_and_store_standalone_transparent_key(&Key::new(secret, true))
                .await
                .unwrap();
            assert_eq!(
                wallet.ownership(&p2pkh).await,
                (AddressType::P2pkh, Ownership::NotOwned)
            );

            let other_secret = secp256k1::SecretKey::from_secret_bytes([2; 32]).unwrap();
            let other_pubkey = other_secret.public_key();
            let other = Address::Transparent(TransparentAddress::from_pubkey(&other_pubkey));

            {
                let mut handle = wallet.db.handle().await.unwrap();
                handle
                    .import_standalone_transparent_address(wallet.spending_account, address)
                    .unwrap();
                handle
                    .import_standalone_transparent_address(wallet.spending_account, script_hash)
                    .unwrap();
                handle
                    .import_standalone_transparent_pubkey(wallet.spending_account, other_pubkey)
                    .unwrap();
            }

            for (address, expected) in [
                // Imported as an address only, so the wallet cannot tell which key spends
                // from it.
                (&p2pkh, (AddressType::P2pkh, Ownership::WatchOnly)),
                (
                    &Address::Transparent(script_hash),
                    (AddressType::P2sh, Ownership::WatchOnly),
                ),
                // Imported as a public key whose private key the keystore lacks.
                (&other, (AddressType::P2pkh, Ownership::WatchOnly)),
            ] {
                assert_eq!(wallet.ownership(address).await, expected, "{address:?}");
            }

            wallet
                .db
                .handle()
                .await
                .unwrap()
                .import_standalone_transparent_pubkey(wallet.spending_account, pubkey)
                .unwrap();
            assert_eq!(
                wallet.ownership(&p2pkh).await,
                (AddressType::P2pkh, Ownership::Spendable)
            );
            assert_eq!(
                wallet.ownership(&other).await,
                (AddressType::P2pkh, Ownership::WatchOnly)
            );
        });
    }

    /// An imported multisig script is spendable once the keystore holds as many member
    /// keys as the script requires.
    #[cfg(feature = "zcashd-import")]
    #[test]
    fn standalone_scripts_are_spendable_at_their_signature_threshold() {
        use zcash_keys::keys::transparent::Key;
        use zcash_script::{
            pattern::{check_multisig, pay_to_script_hash},
            script::Component,
        };

        /// Signatures the multisig script requires, out of its three members.
        const REQUIRED: u8 = 2;

        let datadir = tempfile::tempdir().unwrap();
        run_async(|| async {
            let wallet = Wallet::new(&datadir).await;
            let secrets =
                [1, 2, 3].map(|byte| secp256k1::SecretKey::from_secret_bytes([byte; 32]).unwrap());
            let serialized = secrets.map(|sk| sk.public_key().serialize());
            let members = serialized.each_ref().map(|pk| &pk[..]);

            let multisig = Component(check_multisig(REQUIRED, &members, false).unwrap());
            // The wallet refuses to import any other kind of redeem script, so that
            // case is checked without one.
            assert!(matches!(
                multisig_controller(&Component(pay_to_script_hash(&multisig))),
                Controller::Known(Ownership::WatchOnly)
            ));

            let address =
                TransparentAddress::from_script_pubkey(&Component(pay_to_script_hash(&multisig)))
                    .unwrap();
            wallet
                .db
                .handle()
                .await
                .unwrap()
                .import_standalone_transparent_script(wallet.spending_account, multisig)
                .unwrap();
            let multisig = Address::Transparent(address);

            for (held, secret) in secrets.into_iter().enumerate() {
                let expected = if held >= usize::from(REQUIRED) {
                    Ownership::Spendable
                } else {
                    Ownership::WatchOnly
                };
                assert_eq!(
                    wallet.ownership(&multisig).await,
                    (AddressType::P2sh, expected),
                    "{held} keys held"
                );
                wallet
                    .keystore
                    .encrypt_and_store_standalone_transparent_key(&Key::new(secret, true))
                    .await
                    .unwrap();
            }

            assert_eq!(
                wallet.ownership(&multisig).await,
                (AddressType::P2sh, Ownership::Spendable)
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::Value;
    use zcash_address::{
        ToAddress,
        unified::{Encoding, Receiver, Uitem},
    };

    const NETWORKS: [NetworkType; 3] = [NetworkType::Main, NetworkType::Test, NetworkType::Regtest];

    fn network(net: NetworkType) -> Network {
        Network::from_type(net, &[])
    }

    fn mainnet() -> Network {
        network(NetworkType::Main)
    }

    /// The part of the response that does not depend on the wallet.
    fn call(params: &Network, address: &str) -> Response {
        validate(params, address).map(|(response, _)| response)
    }

    /// A table from <https://github.com/zcash/zcash-test-vectors>; see `test_vectors/README.md`.
    struct Vectors {
        columns: Vec<String>,
        rows: Vec<Vec<Value>>,
    }

    impl Vectors {
        /// The rows preceding the vectors: a provenance row and a column-name row.
        const HEADER_ROWS: usize = 2;

        fn parse(json: &str) -> Self {
            let mut rows: Vec<Vec<Value>> = serde_json::from_str(json).unwrap();
            let vectors = rows.split_off(Self::HEADER_ROWS);
            let columns = rows[Self::HEADER_ROWS - 1][0]
                .as_str()
                .unwrap()
                .split(", ")
                .map(String::from)
                .collect();
            assert!(!vectors.is_empty());
            Self {
                columns,
                rows: vectors,
            }
        }

        fn rows(&self) -> impl Iterator<Item = Row<'_>> {
            self.rows.iter().map(|values| Row {
                columns: &self.columns,
                values,
            })
        }
    }

    struct Row<'a> {
        columns: &'a [String],
        values: &'a [Value],
    }

    impl Row<'_> {
        fn get(&self, column: &str) -> &Value {
            let index = self.columns.iter().position(|c| c == column).unwrap();
            &self.values[index]
        }

        fn str(&self, column: &str) -> &str {
            self.get(column).as_str().unwrap()
        }

        fn bytes(&self, column: &str) -> Vec<u8> {
            hex::decode(self.str(column)).unwrap()
        }
    }

    fn valid(
        address: &str,
        address_type: AddressType,
        pools: &[PoolType],
        revision: Option<Revision>,
    ) -> ZValidateAddress {
        ZValidateAddress {
            isvalid: true,
            address: Some(address.to_owned()),
            address_type: Some(address_type),
            pools: Some(pools.iter().map(|p| p.to_string().to_lowercase()).collect()),
            revision: revision.map(|r| r.number()),
            ismine: None,
            iswatchonly: None,
        }
    }

    /// The pools that a Unified Address vector's receivers can be paid in.
    fn unified_pools(row: &Row<'_>) -> Vec<PoolType> {
        let has = |column| !row.get(column).is_null();
        let transparent = has("p2pkh_bytes") || has("p2sh_bytes");
        POOLS
            .into_iter()
            .filter(|pool| match *pool {
                PoolType::TRANSPARENT => transparent,
                PoolType::SAPLING => has("sapling_raw_addr"),
                _ => has("orchard_raw_addr"),
            })
            .collect()
    }

    #[test]
    fn unified_address_vectors() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/unified_address.json"
        ));
        for row in vectors.rows() {
            let ua = row.str("unified_addr");
            assert_eq!(
                call(&mainnet(), ua).unwrap(),
                valid(
                    ua,
                    AddressType::Unified,
                    &unified_pools(&row),
                    Some(Revision::R0)
                ),
            );
        }
    }

    #[test]
    fn unified_address_r2_vectors() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/unified_address_r2.json"
        ));
        for row in vectors.rows() {
            let ua = row.str("unified_addr");

            let decoded = decode(NetworkType::Main, ua).unwrap().unwrap();
            assert_eq!(decoded.revision, Some(Revision::R2));
            let Some(Address::Unified(recipient)) = decoded.recipient else {
                panic!("{ua} did not decode as a Unified Address");
            };
            let expiry_height = row.get("expiry_height").as_u64();
            let expiry_time = row.get("expiry_time").as_u64();
            assert_eq!(
                recipient.expiry_height().map(|h| u64::from(u32::from(h))),
                expiry_height,
            );
            assert_eq!(recipient.expiry_time(), expiry_time);

            if expiry_height.is_none() && expiry_time.is_none() {
                assert_eq!(
                    call(&mainnet(), ua).unwrap(),
                    valid(
                        ua,
                        AddressType::Unified,
                        &unified_pools(&row),
                        Some(Revision::R2)
                    ),
                );
            }
        }
    }

    #[test]
    fn zip_320_vectors() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/zip_0320.json"
        ));
        for row in vectors.rows() {
            for (column, address_type) in [
                ("t_addr", AddressType::P2pkh),
                ("tex_addr", AddressType::Tex),
            ] {
                let address = row.str(column);
                assert_eq!(
                    call(&mainnet(), address).unwrap(),
                    valid(address, address_type, &[PoolType::TRANSPARENT], None),
                );
            }
        }
    }

    #[test]
    fn sapling_key_component_vectors() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/sapling_key_components.json"
        ));
        for row in vectors.rows() {
            let raw: [u8; 43] = [row.bytes("default_d"), row.bytes("default_pk_d")]
                .concat()
                .try_into()
                .unwrap();
            for net in NETWORKS {
                let address = ZcashAddress::from_sapling(net, raw).encode();
                assert_eq!(
                    call(&network(net), &address).unwrap(),
                    valid(&address, AddressType::Sapling, &[PoolType::SAPLING], None),
                );
            }
        }
    }

    #[test]
    fn orchard_key_component_vectors() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/orchard_key_components.json"
        ));
        for row in vectors.rows() {
            let raw: [u8; 43] = [row.bytes("default_d"), row.bytes("default_pk_d")]
                .concat()
                .try_into()
                .unwrap();
            for (net, revision) in NETWORKS
                .into_iter()
                .flat_map(|net| [(net, Revision::R0), (net, Revision::R2)])
            {
                let ua = unified::Address::try_from_items(
                    revision,
                    vec![Uitem::Data(Receiver::Orchard(raw))],
                )
                .unwrap();
                let address = ZcashAddress::from_unified(net, ua).encode();
                assert_eq!(
                    call(&network(net), &address).unwrap(),
                    valid(
                        &address,
                        AddressType::Unified,
                        &[PoolType::ORCHARD, PoolType::IRONWOOD],
                        Some(revision),
                    ),
                );
            }
        }
    }

    #[test]
    fn invalid_strings_report_only_isvalid() {
        let ua = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/unified_address.json"
        ));
        let ua = ua.rows().next().unwrap().str("unified_addr").to_owned();
        let truncated = &ua[..ua.len() - 1];

        for address in ["", "notanaddress", truncated] {
            let result = call(&mainnet(), address).unwrap();
            assert_eq!(
                serde_json::to_value(&result).unwrap(),
                serde_json::json!({ "isvalid": false }),
            );
        }
    }

    /// Every address string in the vector tables, all of which are mainnet encodings.
    fn vector_addresses() -> Vec<String> {
        [
            (
                include_str!("z_validate_address/test_vectors/unified_address.json"),
                "unified_addr",
            ),
            (
                include_str!("z_validate_address/test_vectors/unified_address_r2.json"),
                "unified_addr",
            ),
            (
                include_str!("z_validate_address/test_vectors/zip_0320.json"),
                "t_addr",
            ),
            (
                include_str!("z_validate_address/test_vectors/zip_0320.json"),
                "tex_addr",
            ),
        ]
        .into_iter()
        .flat_map(|(json, column)| {
            Vectors::parse(json)
                .rows()
                .map(|row| row.str(column).to_owned())
                .collect::<Vec<_>>()
        })
        .collect()
    }

    #[test]
    fn vector_addresses_mismatch_other_networks() {
        for address in vector_addresses() {
            for net in [NetworkType::Test, NetworkType::Regtest] {
                assert_eq!(
                    call(&network(net), &address).unwrap_err().code(),
                    LegacyCode::InvalidAddressOrKey as i32,
                    "{address} on {net:?}",
                );
            }
        }
    }

    #[test]
    fn sapling_vectors_mismatch_other_networks() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/sapling_key_components.json"
        ));
        for row in vectors.rows() {
            let raw: [u8; 43] = [row.bytes("default_d"), row.bytes("default_pk_d")]
                .concat()
                .try_into()
                .unwrap();
            for actual in NETWORKS {
                let address = ZcashAddress::from_sapling(actual, raw).encode();
                for expected in NETWORKS.into_iter().filter(|net| *net != actual) {
                    assert_eq!(
                        call(&network(expected), &address).unwrap_err().code(),
                        LegacyCode::InvalidAddressOrKey as i32,
                    );
                }
            }
        }
    }

    #[test]
    fn testnet_transparent_encoding_is_valid_on_regtest() {
        let vectors = Vectors::parse(include_str!(
            "z_validate_address/test_vectors/zip_0320.json"
        ));
        for row in vectors.rows() {
            let hash: [u8; 20] = row.bytes("p2pkh_bytes").try_into().unwrap();
            let address = ZcashAddress::from_transparent_p2pkh(NetworkType::Test, hash).encode();
            for net in [NetworkType::Test, NetworkType::Regtest] {
                assert_eq!(
                    call(&network(net), &address).unwrap(),
                    valid(&address, AddressType::P2pkh, &[PoolType::TRANSPARENT], None),
                );
            }
        }
    }

    proptest! {
        #[test]
        fn sprout_is_valid_but_cannot_be_paid(
            a_pk in any::<[u8; 32]>(),
            pk_enc in any::<[u8; 32]>(),
        ) {
            let raw: [u8; 64] = [a_pk, pk_enc].concat().try_into().unwrap();
            for net in [NetworkType::Main, NetworkType::Test] {
                let address = ZcashAddress::from_sprout(net, raw).encode();
                prop_assert_eq!(
                    call(&network(net), &address).unwrap(),
                    valid(&address, AddressType::Sprout, &[], None),
                );
            }
        }
    }
}
