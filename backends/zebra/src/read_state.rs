//! Construction of a read-only Zebra [`ReadStateService`] over a local zebrad.
//!
//! The backend reads finalized chain state directly from a co-located zebrad's state
//! database (opened read-only as a RocksDB secondary) and follows the non-finalized
//! tip over zebrad's gRPC indexer interface.
//!
//! This module lives in the backend rather than in a shared crate: a shared crate's
//! single manifest would bind every backend that uses it to one zebra-state semver
//! range (`[patch.crates-io]` cannot apply across a semver boundary, and
//! librocksdb-sys's `links = "rocksdb"` forbids two zebra-state versions in one
//! graph), recreating the coupling the split-workspace design (see
//! <https://github.com/zcash/zallet/issues/540>) exists to remove.

use std::fmt;
use std::path::PathBuf;

use jsonrpsee::tracing::info;
use tokio::net::lookup_host;
use tokio::task::JoinHandle;
use zcash_protocol::consensus::{NetworkType, NetworkUpgrade, Parameters};
use zebra_rpc::sync::init_read_state_with_syncer;
use zebra_state::ReadStateService;

/// A boxed error from the zebra crates.
type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Errors that can occur while initializing the read state service.
#[derive(Debug)]
pub enum ReadStateError {
    /// The configured gRPC indexer address could not be resolved to an IP address.
    ResolveGrpcAddress {
        /// The configured `host:port` address.
        address: String,
        /// The resolution failure, if resolution itself errored (rather than
        /// returning no addresses).
        source: Option<std::io::Error>,
    },
    /// The version of the on-disk zebra-state database could not be read.
    DatabaseVersion {
        /// The configured state cache directory.
        path: PathBuf,
        /// The underlying failure.
        source: BoxError,
    },
    /// No compatible zebra-state database was found at the configured path.
    DatabaseMissing {
        /// The database format major version this build requires.
        major: u64,
        /// The configured state cache directory.
        path: PathBuf,
    },
    /// Read-state initialization failed.
    Init(BoxError),
}

impl fmt::Display for ReadStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadStateError::ResolveGrpcAddress { address, source } => match source {
                Some(e) => write!(
                    f,
                    "failed to resolve indexer.read_state_service.grpc_address '{address}': {e}",
                ),
                None => write!(
                    f,
                    "indexer.read_state_service.grpc_address '{address}' resolved to no IP addresses",
                ),
            },
            ReadStateError::DatabaseVersion { path, source } => write!(
                f,
                "failed to read the zebra-state database version at '{}': {source}",
                path.display(),
            ),
            ReadStateError::DatabaseMissing { major, path } => write!(
                f,
                "no zebra-state v{major} database found under '{}'; check that \
                 indexer.read_state_service.zebra_state_path points at zebrad's \
                 state cache directory, and that zebrad's on-disk state format \
                 matches Zallet's zebra-state version",
                path.display(),
            ),
            ReadStateError::Init(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReadStateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReadStateError::ResolveGrpcAddress { source, .. } => source
                .as_ref()
                .map(|e| -> &(dyn std::error::Error + 'static) { e }),
            ReadStateError::DatabaseVersion { source, .. } | ReadStateError::Init(source) => {
                Some(source.as_ref())
            }
            ReadStateError::DatabaseMissing { .. } => None,
        }
    }
}

/// Converts the wallet's consensus parameters into the corresponding
/// `zebra-chain` network.
///
/// For regtest, a Zebra Regtest network is constructed whose network-upgrade
/// activation heights mirror the wallet's configured `regtest_nuparams` (read
/// through the [`Parameters`] trait), so the on-disk state produced by the
/// co-located zebrad is interpreted under matching consensus rules. The pre-NU5
/// upgrades default to height 1 (filled by zebra's regtest parameter builder),
/// so only the configured heights need to be supplied.
pub fn network_to_zebra<P: Parameters>(
    params: &P,
) -> Result<zebra_chain::parameters::Network, ReadStateError> {
    use zebra_chain::parameters::{Network as ZebraNetwork, testnet::ConfiguredActivationHeights};
    match params.network_type() {
        NetworkType::Main => Ok(ZebraNetwork::Mainnet),
        NetworkType::Test => Ok(ZebraNetwork::new_default_testnet()),
        NetworkType::Regtest => {
            let height = |nu: NetworkUpgrade| params.activation_height(nu).map(u32::from);
            let heights = ConfiguredActivationHeights {
                before_overwinter: Some(1),
                overwinter: height(NetworkUpgrade::Overwinter),
                sapling: height(NetworkUpgrade::Sapling),
                blossom: height(NetworkUpgrade::Blossom),
                heartwood: height(NetworkUpgrade::Heartwood),
                canopy: height(NetworkUpgrade::Canopy),
                nu5: height(NetworkUpgrade::Nu5),
                nu6: height(NetworkUpgrade::Nu6),
                nu6_1: height(NetworkUpgrade::Nu6_1),
                nu6_2: height(NetworkUpgrade::Nu6_2),
                nu6_3: height(NetworkUpgrade::Nu6_3),
                nu7: height(NetworkUpgrade::Nu7),
                nu8: height(NetworkUpgrade::Nu8),
            };
            Ok(ZebraNetwork::new_regtest(heights.into()))
        }
    }
}

/// Aborts the wrapped syncer task when the last owner is dropped, so the non-finalized
/// syncer never outlives the chain data source it feeds.
pub struct AbortOnDrop(JoinHandle<()>);

impl AbortOnDrop {
    /// Wraps a task handle so the task is aborted when the last owner is dropped.
    pub fn new(handle: JoinHandle<()>) -> Self {
        Self(handle)
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Opens zebrad's on-disk state read-only (a secondary) and starts a syncer that follows
/// the non-finalized tip over zebrad's gRPC indexer interface.
///
/// `zebra_state_path` must already be resolved (relative to the Zallet datadir if the
/// configured path was relative). Returns the [`ReadStateService`] plus the syncer task
/// handle; wrap the handle in an [`AbortOnDrop`] held for the lifetime of the data
/// source so the syncer is torn down with it.
pub async fn init_read_state_service(
    zebra_network: &zebra_chain::parameters::Network,
    grpc_address: &str,
    zebra_state_path: PathBuf,
) -> Result<(ReadStateService, JoinHandle<()>), ReadStateError> {
    // Resolve the gRPC indexer address used by the non-finalized syncer.
    let grpc_addr = lookup_host(grpc_address)
        .await
        .map_err(|e| ReadStateError::ResolveGrpcAddress {
            address: grpc_address.into(),
            source: Some(e),
        })?
        .next()
        .ok_or_else(|| ReadStateError::ResolveGrpcAddress {
            address: grpc_address.into(),
            source: None,
        })?;

    let zebra_config = zebra_state::Config {
        cache_dir: zebra_state_path,
        // The standalone read state service cannot use ephemeral state; it reads
        // zebrad's on-disk database in place.
        ephemeral: false,
        // We are a read-only secondary; never delete or back up zebrad's database.
        delete_old_database: false,
        should_backup_non_finalized_state: false,
        ..Default::default()
    };

    // Fail fast with an actionable error if there is no compatible zebra-state database at
    // the configured path, rather than letting zebra-state silently create a new (empty)
    // database there.
    match zebra_state::state_database_format_version_on_disk(&zebra_config, zebra_network).map_err(
        |e| ReadStateError::DatabaseVersion {
            path: zebra_config.cache_dir.clone(),
            source: e,
        },
    )? {
        Some(_) => {}
        None => {
            return Err(ReadStateError::DatabaseMissing {
                major: zebra_state::state_database_format_version_in_code().major,
                path: zebra_config.cache_dir.clone(),
            });
        }
    }

    info!("Initializing read-only Zebra state service");
    let (read_state_service, _latest_tip, _tip_change, sync_task) =
        init_read_state_with_syncer(zebra_config, zebra_network, grpc_addr)
            .await
            // Outer JoinError from the spawned init task.
            .map_err(|e| ReadStateError::Init(e.into()))?
            // Inner BoxError from read-state initialization.
            .map_err(ReadStateError::Init)?;

    Ok((read_state_service, sync_task))
}

#[cfg(test)]
mod tests {
    use zallet_core::network::{Network, RegTestNuParam};
    use zcash_protocol::consensus::{
        BranchId, NetworkType, NetworkUpgrade as WalletUpgrade, Parameters, UPGRADES_IN_ORDER,
    };
    use zebra_chain::{block::Height, parameters::NetworkUpgrade};

    use super::network_to_zebra;

    /// Regtest activation height configured for NU6.3.
    const NU6_3_HEIGHT: u32 = 50;
    /// Regtest activation height configured for NU7.
    const NU7_HEIGHT: u32 = 60;

    fn nuparam(branch: BranchId, height: u32) -> RegTestNuParam {
        RegTestNuParam::try_from(format!("{:08x}:{height}", u32::from(branch)))
            .expect("well-formed regtest nuparam")
    }

    #[test]
    fn regtest_activation_heights_are_forwarded_to_zebra() {
        let nuparams = [
            nuparam(BranchId::Nu6_3, NU6_3_HEIGHT),
            nuparam(BranchId::Nu7, NU7_HEIGHT),
        ];
        let params = Network::from_type(NetworkType::Regtest, &nuparams)
            .expect("the heights ascend with the upgrades");
        let zebra_network = network_to_zebra(&params).expect("regtest maps to a Zebra network");
        let activations = zebra_network.activation_list();

        assert_eq!(
            activations.get(&Height(NU6_3_HEIGHT)),
            Some(&NetworkUpgrade::Nu6_3)
        );
        assert_eq!(
            activations.get(&Height(NU7_HEIGHT)),
            Some(&NetworkUpgrade::Nu7)
        );
    }

    /// On Mainnet and Testnet, every network upgrade activates at the same height in the
    /// wallet's consensus parameters and in the Zebra network the state reader uses, so
    /// both interpret each block under the same consensus rules.
    #[test]
    fn public_network_activation_heights_match_zebra() {
        for network_type in [NetworkType::Main, NetworkType::Test] {
            let params =
                Network::from_type(network_type, &[]).expect("public networks take no nuparams");
            assert!(
                params.activation_height(WalletUpgrade::Nu7).is_some(),
                "NU7 is scheduled on {network_type:?}",
            );

            let zebra_network =
                network_to_zebra(&params).expect("public networks map to a Zebra network");
            let wallet_heights: Vec<_> = UPGRADES_IN_ORDER
                .iter()
                .map(|&nu| (nu, params.activation_height(nu).map(u32::from)))
                .collect();
            let zebra_heights: Vec<_> = UPGRADES_IN_ORDER
                .iter()
                .map(|&nu| {
                    (
                        nu,
                        NetworkUpgrade::from(nu)
                            .activation_height(&zebra_network)
                            .map(|height| height.0),
                    )
                })
                .collect();
            assert_eq!(wallet_heights, zebra_heights, "{network_type:?}");
        }
    }
}
