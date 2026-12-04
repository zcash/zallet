use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;
use zcash_address::{
    ConversionError, TryFromAddress, ZcashAddress,
    unified::{self, Container, Revision},
};
use zcash_keys::address::Address;
use zcash_protocol::{
    PoolType,
    consensus::{NetworkType, Parameters},
};

use crate::{components::json_rpc::server::LegacyCode, network::Network};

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

/// Validates a Zcash address of any kind.
pub(crate) fn call(params: &Network, address: &str) -> Response {
    let decoded = match decode(params.network_type(), address) {
        Ok(Some(decoded)) => decoded,
        Ok(None) => {
            return Ok(ZValidateAddress {
                isvalid: false,
                address: None,
                address_type: None,
                pools: None,
                revision: None,
            });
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

    Ok(ZValidateAddress {
        isvalid: true,
        address: Some(address.to_owned()),
        address_type: Some(decoded.address_type),
        pools: Some(pools),
        revision: decoded.revision.map(|r| r.number()),
    })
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
