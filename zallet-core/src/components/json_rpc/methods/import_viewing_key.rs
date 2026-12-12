use std::collections::HashSet;

use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;
use zcash_address::unified::{self, Encoding};
use zcash_client_backend::data_api::{Account, AccountPurpose, WalletRead, WalletWrite};
use zcash_keys::{
    encoding::{UnifiedDecodingError, decode_extended_full_viewing_key, encode_payment_address},
    keys::{UnifiedAddressRequest, UnifiedFullViewingKey},
};
use zcash_protocol::consensus::{BlockHeight, Parameters};

use crate::components::{
    chain::Chain,
    database::Database,
    json_rpc::{
        server::LegacyCode,
        unified_encoding::encode_unified_address,
        utils::{fetch_account_birthday, wallet_handle},
    },
    sync::WalletSyncReconfiguration,
};

/// Response to a `z_importviewingkey` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// Result of importing a viewing key.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct ResultType {
    /// The type of the imported address: "sapling" for a Sapling extended full viewing
    /// key, or "unified" for a unified full viewing key.
    address_type: String,

    /// The default address of the imported viewing key: its default Sapling payment
    /// address, or its default unified address with a receiver for each of its
    /// components.
    address: String,
}

pub(super) const PARAM_VKEY_DESC: &str = "The viewing key: a unified full viewing key, or a Sapling extended full viewing key. Unified incoming viewing keys are not supported.";

/// The `address_type` reported for a Sapling extended full viewing key, as in `zcashd`.
const ADDRESS_TYPE_SAPLING: &str = "sapling";
/// The `address_type` reported for a unified full viewing key, as in `zcashd`.
const ADDRESS_TYPE_UNIFIED: &str = "unified";
pub(super) const PARAM_RESCAN_DESC: &str = "Whether to rescan the blockchain for transactions (\"yes\", \"no\", or \"whenkeyisnew\"; default is \"whenkeyisnew\"). When rescan is enabled, the wallet's background sync engine will scan for historical transactions from the given start height.";
pub(super) const PARAM_START_HEIGHT_DESC: &str = "Block height from which to begin the rescan (default is 0). Only used when rescan is \"yes\" or \"whenkeyisnew\" (for a new key).";

/// Parsed `rescan` parameter for key-import RPCs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RescanPolicy {
    Yes,
    No,
    WhenKeyIsNew,
}

impl RescanPolicy {
    /// Parses the `rescan` parameter string.
    ///
    /// Returns the parsed policy, or an RPC error if the value is invalid.
    fn parse(rescan: Option<&str>) -> RpcResult<Self> {
        match rescan {
            None | Some("whenkeyisnew") => Ok(Self::WhenKeyIsNew),
            Some("yes") => Ok(Self::Yes),
            Some("no") => Ok(Self::No),
            Some(_) => Err(LegacyCode::InvalidParameter.with_static(
                "Invalid rescan value. Must be \"yes\", \"no\", or \"whenkeyisnew\".",
            )),
        }
    }
}

/// Decodes a Sapling extended full viewing key and derives the default payment address.
///
/// Returns the decoded extended full viewing key and the encoded payment address string.
fn decode_vkey_and_address(
    hrp_fvk: &str,
    hrp_payment_address: &str,
    vkey: &str,
) -> RpcResult<(sapling::zip32::ExtendedFullViewingKey, String)> {
    let extfvk = decode_extended_full_viewing_key(hrp_fvk, vkey).map_err(|e| {
        LegacyCode::InvalidAddressOrKey.with_message(format!("Invalid viewing key: {e}"))
    })?;

    let (_, payment_address) = extfvk.default_address();

    let address = encode_payment_address(hrp_payment_address, &payment_address);

    Ok((extfvk, address))
}

/// The encoding a viewing key was supplied in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewingKeyKind {
    /// A Sapling extended full viewing key.
    Sapling,
    /// A unified full viewing key.
    Unified,
}

impl ViewingKeyKind {
    /// The `address_type` the RPC reports for a key of this kind.
    fn address_type(self) -> &'static str {
        match self {
            Self::Sapling => ADDRESS_TYPE_SAPLING,
            Self::Unified => ADDRESS_TYPE_UNIFIED,
        }
    }

    /// How a key of this kind is described in the name of the account it is imported as.
    fn account_label(self) -> &'static str {
        match self {
            Self::Sapling => "Sapling viewing key",
            Self::Unified => "unified viewing key",
        }
    }
}

/// A viewing key accepted by `z_importviewingkey`.
#[derive(Debug)]
struct DecodedViewingKey {
    kind: ViewingKeyKind,
    /// The key the wallet tracks. A Sapling extended full viewing key is wrapped in a
    /// unified full viewing key with that single component.
    ufvk: UnifiedFullViewingKey,
    /// The encoded default address of the key.
    address: String,
}

impl DecodedViewingKey {
    fn result(&self) -> ResultType {
        ResultType {
            address_type: self.kind.address_type().to_string(),
            address: self.address.clone(),
        }
    }

    /// Checks that importing this key over `account`, which shares a component with it,
    /// leaves the wallet tracking everything the key can see.
    fn ensure_tracked_by(&self, account: &impl Account) -> RpcResult<()> {
        if matches!(account.purpose(), AccountPurpose::Spending { .. }) {
            return Err(LegacyCode::Wallet.with_message(format!(
                "The wallet already contains the private key for this viewing key (address: {})",
                self.address,
            )));
        }

        // An account's viewing key cannot gain components. If the account covers only
        // part of this key, reporting the key as imported would leave the rest untracked.
        let tracked = account.ufvk().is_some_and(|existing| {
            existing.subsumes_uivk(&self.ufvk.to_unified_incoming_viewing_key())
        });
        if tracked {
            Ok(())
        } else {
            Err(LegacyCode::Wallet.with_message(format!(
                "The wallet already tracks part of this viewing key as an account with fewer components, and cannot add the remaining ones to it (address: {})",
                self.address,
            )))
        }
    }
}

/// Decodes a viewing key for the wallet's network and derives its default address.
///
/// Accepts a unified full viewing key at any ZIP 316 revision, or a Sapling extended
/// full viewing key. A unified incoming viewing key is rejected: the wallet has no way to
/// track an account from one.
fn decode_viewing_key(params: &impl Parameters, vkey: &str) -> RpcResult<DecodedViewingKey> {
    match UnifiedFullViewingKey::decode(params, vkey) {
        Ok(ufvk) => {
            if ufvk.expiry_height().is_some() || ufvk.expiry_time().is_some() {
                return Err(LegacyCode::InvalidAddressOrKey.with_static(
                    "Invalid viewing key: unified full viewing keys with expiry metadata are not supported",
                ));
            }
            // The same request the wallet database uses for the default address it
            // records for the account.
            let (ua, _) = ufvk
                .default_address(UnifiedAddressRequest::AllAvailableKeys)
                .map_err(|e| {
                    LegacyCode::InvalidAddressOrKey.with_message(format!(
                        "Invalid viewing key: cannot derive its default address: {e}"
                    ))
                })?;
            let address = encode_unified_address(&ua, params);
            Ok(DecodedViewingKey {
                kind: ViewingKeyKind::Unified,
                ufvk,
                address,
            })
        }
        // The string is not a unified full viewing key at all.
        Err(UnifiedDecodingError::Parse(_)) => {
            if unified::Uivk::decode(vkey).is_ok() {
                return Err(LegacyCode::InvalidAddressOrKey.with_static(
                    "Invalid viewing key: unified incoming viewing keys are not supported; import the unified full viewing key instead",
                ));
            }

            let network = params.network_type();
            let (extfvk, address) = decode_vkey_and_address(
                zcash_keys::constants::hrp_sapling_extended_full_viewing_key(network),
                zcash_address::constants::hrp_sapling_payment_address(network),
                vkey,
            )?;
            // Wrap the key so the wallet can track transactions to and from its
            // addresses.
            let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
                .map_err(|e| LegacyCode::Wallet.with_message(e.to_string()))?;
            Ok(DecodedViewingKey {
                kind: ViewingKeyKind::Sapling,
                ufvk,
                address,
            })
        }
        Err(e) => {
            Err(LegacyCode::InvalidAddressOrKey.with_message(format!("Invalid viewing key: {e}")))
        }
    }
}

pub(crate) async fn call<C: Chain>(
    wallet: &Database,
    chain: C,
    reconfiguration: &WalletSyncReconfiguration,
    vkey: &str,
    rescan: Option<&str>,
    start_height: Option<u64>,
) -> Response {
    enum ViewingKeyImportEffect {
        KeyImported,
        RescanScheduled,
        Unchanged,
    }

    let rescan = RescanPolicy::parse(rescan)?;

    // Parse start_height if provided, keeping it as Option so we can
    // distinguish "not supplied" from "explicitly set to 0" below.
    let start_height = start_height
        .map(|h| {
            u32::try_from(h)
                .map(BlockHeight::from_u32)
                .map_err(|_| LegacyCode::InvalidParameter.with_static("Block height out of range."))
        })
        .transpose()?;

    // Each wallet read below takes its own scoped connection, released before the chain
    // query and the reconfiguration admission. The existence check is repeated after
    // admission, where its result decides the import.
    let chain_tip = wallet_handle(wallet)
        .await?
        .as_ref()
        .chain_height()
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    if let (Some(height), Some(tip)) = (start_height, chain_tip)
        && height > tip
    {
        return Err(LegacyCode::InvalidParameter.with_static("Block height out of range."));
    }

    let key = decode_viewing_key(wallet.params(), vkey)?;
    let ufvk = &key.ufvk;

    // Check if the key is already known to the wallet.
    let existing_account = wallet_handle(wallet)
        .await?
        .as_ref()
        .get_account_for_ufvk(ufvk)
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
    let birthday_height = match existing_account {
        Some(account) => {
            key.ensure_tracked_by(&account)?;
            match rescan {
                // Rescan the existing key from `start_height`, as zcashd does.
                RescanPolicy::Yes => start_height.unwrap_or(BlockHeight::from_u32(0)),
                RescanPolicy::No | RescanPolicy::WhenKeyIsNew => return Ok(key.result()),
            }
        }
        // new key
        None => match rescan {
            RescanPolicy::Yes | RescanPolicy::WhenKeyIsNew => {
                start_height.unwrap_or(BlockHeight::from_u32(0))
            }
            RescanPolicy::No => {
                start_height.unwrap_or_else(|| chain_tip.unwrap_or(BlockHeight::from_u32(0)))
            }
        },
    };

    let chain_view = chain.snapshot().await.map_err(|e| {
        LegacyCode::Database.with_message(format!("Failed to obtain a chain snapshot: {e}"))
    })?;
    let birthday = fetch_account_birthday(&chain_view, birthday_height, None).await?;

    // Exclude block scans before acquiring the connection for the import, so sync cannot
    // commit a block that misses the imported key. Re-check existence there: a concurrent
    // import of the same key may have created the account since the check above.
    let admitted = reconfiguration.admit_reconfiguration().await;
    let effect = {
        let mut wallet = wallet_handle(wallet).await?;
        match wallet
            .as_ref()
            .get_account_for_ufvk(ufvk)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        {
            Some(account) => {
                key.ensure_tracked_by(&account)?;
                if rescan == RescanPolicy::Yes {
                    wallet
                        .as_mut()
                        .rewind_to_chain_state(
                            birthday.prior_chain_state().clone(),
                            HashSet::from([account.id()]),
                        )
                        .map_err(|e| {
                            LegacyCode::Misc.with_message(format!("Rescan failed: {e}"))
                        })?;
                    ViewingKeyImportEffect::RescanScheduled
                } else {
                    ViewingKeyImportEffect::Unchanged
                }
            }
            None => {
                wallet
                    .as_mut()
                    .import_account_ufvk(
                        &format!("Imported {} {}", key.kind.account_label(), key.address),
                        ufvk,
                        &birthday,
                        AccountPurpose::ViewOnly,
                        None,
                    )
                    .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
                ViewingKeyImportEffect::KeyImported
            }
        }
    };

    match effect {
        ViewingKeyImportEffect::RescanScheduled => admitted.wake_wallet_recovery(),
        ViewingKeyImportEffect::KeyImported => {
            if !admitted.reload_keys_and_wake_wallet_recovery().await {
                tracing::warn!(
                    "sync engine has shut down; imported viewing key won't be scanned until restart"
                );
            }
        }
        ViewingKeyImportEffect::Unchanged => {}
    }

    Ok(key.result())
}

#[cfg(test)]
mod tests {
    use std::{ops::Range, sync::Arc, time::Duration};

    use super::*;
    use crate::{
        components::{
            chain::{
                BlockLocator, Chain, ChainBlock, ChainError, ChainTx, ChainView, MockChain,
                ReportedUpgrade,
            },
            database::DbHandle,
            sync::{WalletSync, WalletSyncReconfiguration, status},
        },
        config::ZalletConfig,
        error::Error,
        network::Network,
    };
    use futures::{
        StreamExt as _,
        stream::{self, BoxStream},
    };
    #[cfg(not(feature = "spend-index"))]
    use transparent::address::TransparentAddress;
    #[cfg(feature = "spend-index")]
    use transparent::bundle::OutPoint;
    use transparent::{
        builder::Coinbase,
        bundle::{Bundle, TxIn},
    };
    use zcash_address::{constants as address_constants, unified::Container as _};
    use zcash_client_backend::data_api::{
        AccountBirthday, ScannedBlock, TransactionStatus, WalletRead, WalletWrite,
        chain::{ChainState, CommitmentTreeRoot},
        scanning::{ScanPriority, ScanRange},
    };
    use zcash_client_backend::{
        proto::compact_formats::{ChainMetadata, CompactBlock},
        scanning::{ScanningKeys, SpendIdentifiers, scan_block},
    };
    use zcash_client_sqlite::AccountUuid;
    use zcash_encoding::CompactSize;
    use zcash_keys::constants as key_constants;
    use zcash_keys::encoding::encode_extended_full_viewing_key;
    use zcash_primitives::{
        block::{Block, BlockHash, BlockHeader, BlockHeaderData},
        transaction::{Authorized, Transaction, TransactionData, TxVersion},
    };
    use zcash_protocol::{
        TxId,
        consensus::{BranchId, Network as ConsensusNetwork},
    };

    const FIXED_TIP: u32 = 3;

    #[derive(Clone)]
    struct FixedTipChain {
        network: Network,
        mempool_follow_started: Arc<tokio::sync::Notify>,
    }

    impl FixedTipChain {
        fn new(network: Network) -> Self {
            Self {
                network,
                mempool_follow_started: Arc::new(tokio::sync::Notify::new()),
            }
        }
    }

    #[derive(Clone)]
    struct FixedTipView {
        mempool_follow_started: Arc<tokio::sync::Notify>,
    }

    impl Chain for FixedTipChain {
        type View = FixedTipView;

        fn params(&self) -> &Network {
            &self.network
        }

        async fn reported_upgrades(&self) -> Result<Vec<ReportedUpgrade>, Error> {
            Ok(Vec::new())
        }

        async fn broadcast_transaction(&self, _tx: &Transaction) -> Result<(), ChainError> {
            Err(ChainError::backend(
                "fixed-tip test chain does not broadcast transactions",
            ))
        }

        async fn get_sapling_subtree_roots(
            &self,
        ) -> Result<Vec<CommitmentTreeRoot<sapling::Node>>, ChainError> {
            Ok(Vec::new())
        }

        async fn get_orchard_subtree_roots(
            &self,
        ) -> Result<Vec<CommitmentTreeRoot<orchard::tree::MerkleHashOrchard>>, ChainError> {
            Ok(Vec::new())
        }

        async fn get_ironwood_subtree_roots(
            &self,
        ) -> Result<Vec<CommitmentTreeRoot<orchard::tree::MerkleHashOrchard>>, ChainError> {
            Ok(Vec::new())
        }

        async fn snapshot(&self) -> Result<Self::View, ChainError> {
            Ok(FixedTipView {
                mempool_follow_started: self.mempool_follow_started.clone(),
            })
        }
    }

    impl ChainView for FixedTipView {
        async fn tip(&self) -> Result<ChainBlock, ChainError> {
            Ok(chain_block(height(FIXED_TIP)))
        }

        async fn find_fork_point(
            &self,
            locator: &BlockLocator,
        ) -> Result<Option<ChainBlock>, ChainError> {
            Ok((0..=FIXED_TIP).rev().find_map(|value| {
                let block = chain_block(height(value));
                locator.hashes().contains(&block.hash()).then_some(block)
            }))
        }

        async fn tree_state_as_of(
            &self,
            height: BlockHeight,
        ) -> Result<Option<ChainState>, ChainError> {
            Ok((height <= BlockHeight::from_u32(FIXED_TIP))
                .then(|| ChainState::empty(height, fixed_header(height).hash())))
        }

        async fn get_block_header(
            &self,
            height: BlockHeight,
        ) -> Result<Option<BlockHeader>, ChainError> {
            Ok((height <= BlockHeight::from_u32(FIXED_TIP)).then(|| fixed_header(height)))
        }

        async fn get_block(&self, height: BlockHeight) -> Result<Option<Block>, ChainError> {
            Ok((height <= BlockHeight::from_u32(FIXED_TIP)).then(|| fixed_block(height)))
        }

        fn stream_blocks_to_tip(
            &self,
            start: BlockHeight,
        ) -> BoxStream<'_, Result<Block, ChainError>> {
            stream::iter(
                (u32::from(start)..=FIXED_TIP)
                    .map(|value| Ok(fixed_block(height(value))))
                    .collect::<Vec<_>>(),
            )
            .boxed()
        }

        fn stream_blocks(
            &self,
            range: &Range<BlockHeight>,
        ) -> BoxStream<'_, Result<Block, ChainError>> {
            stream::iter(
                (u32::from(range.start)..u32::from(range.end))
                    .map(|value| Ok(fixed_block(height(value))))
                    .collect::<Vec<_>>(),
            )
            .boxed()
        }

        async fn get_mempool_stream(
            &self,
        ) -> Result<Option<BoxStream<'_, Result<Transaction, ChainError>>>, ChainError> {
            self.mempool_follow_started.notify_one();
            Ok(Some(stream::pending().boxed()))
        }

        async fn get_transaction(&self, _txid: TxId) -> Result<Option<ChainTx>, ChainError> {
            Ok(None)
        }

        async fn get_transaction_status(
            &self,
            _txid: TxId,
        ) -> Result<TransactionStatus, ChainError> {
            Ok(TransactionStatus::TxidNotRecognized)
        }

        #[cfg(feature = "spend-index")]
        async fn outpoint_spend_status(
            &self,
            _outpoint: &OutPoint,
        ) -> Result<crate::components::chain::SpendStatus, ChainError> {
            Ok(crate::components::chain::SpendStatus::Unspent)
        }

        #[cfg(not(feature = "spend-index"))]
        async fn get_address_unspent_outpoints(
            &self,
            _address: &TransparentAddress,
        ) -> Result<Vec<(TxId, u32)>, ChainError> {
            Ok(Vec::new())
        }

        #[cfg(not(feature = "spend-index"))]
        async fn get_address_tx_ids(
            &self,
            _address: &TransparentAddress,
            _range: Range<BlockHeight>,
        ) -> Result<Vec<TxId>, ChainError> {
            Ok(Vec::new())
        }

        #[cfg(all(zallet_build = "wallet", feature = "zcashd-import"))]
        async fn block_height(&self, _hash: &BlockHash) -> Result<Option<BlockHeight>, ChainError> {
            Ok(None)
        }
    }

    fn chain_block(height: BlockHeight) -> ChainBlock {
        ChainBlock::new(height, fixed_header(height).hash())
    }

    fn fixed_header(height: BlockHeight) -> BlockHeader {
        let value = u32::from(height);
        BlockHeaderData {
            version: 4,
            prev_block: if value == 0 {
                BlockHash([0; 32])
            } else {
                fixed_header(BlockHeight::from_u32(value - 1)).hash()
            },
            merkle_root: [0; 32],
            final_sapling_root: [0; 32],
            time: 0,
            bits: 0,
            nonce: [u8::try_from(value).expect("test height fits in one byte"); 32],
            solution: vec![],
        }
        .freeze()
        .expect("test block header is structurally valid")
    }

    fn fixed_block(height: BlockHeight) -> Block {
        let header = fixed_header(height);
        let coinbase_authorization = Coinbase;
        let transparent_bundle = Bundle {
            vin: vec![
                TxIn::<Coinbase>::coinbase(height, None)
                    .expect("test coinbase height is structurally valid"),
            ],
            vout: Vec::new(),
            authorization: coinbase_authorization.clone(),
        }
        .map_authorization(coinbase_authorization);
        let transaction = TransactionData::<Authorized>::from_parts(
            TxVersion::suggested_for_branch(BranchId::Sprout),
            BranchId::Sprout,
            0,
            height,
            Some(transparent_bundle),
            None,
            None,
            None,
        )
        .freeze()
        .expect("test transaction is structurally valid");

        let mut bytes = Vec::new();
        header
            .write(&mut bytes)
            .expect("serializes test block header");
        CompactSize::write(&mut bytes, 1).expect("serializes test transaction count");
        transaction
            .write(&mut bytes)
            .expect("serializes test coinbase transaction");

        Block::read(bytes.as_slice(), &ConsensusNetwork::MainNetwork)
            .expect("test block is structurally valid")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn hot_viewing_key_import_scans_to_an_unchanged_near_tip() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        let chain = FixedTipChain::new(config.consensus.network());
        let (decryptor, decryptor_engine) = WalletSync::build_decryptor();
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);
        let (sync_status, _sync_status_reader) = status::channel(config.sync.lock_threshold());
        let (steady_state, recover_history, batch_decryptor, data_requests) = WalletSync::spawn(
            &config,
            database.clone(),
            chain.clone(),
            None,
            reconfiguration.clone(),
            decryptor_engine,
            sync_status,
        )
        .await
        .expect("starts wallet sync against the fixed-tip chain");

        tokio::time::timeout(
            Duration::from_secs(1),
            chain.mempool_follow_started.notified(),
        )
        .await
        .expect("steady-state sync reaches stable mempool follow");

        call(
            &database,
            chain,
            &reconfiguration,
            &encoded_mainnet_extfvk(),
            Some("yes"),
            Some(0),
        )
        .await
        .expect("imports viewing key while wallet sync is running");

        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                let (pending_ranges, wallet_height) = {
                    let wallet = database
                        .handle()
                        .await
                        .expect("opens wallet while waiting for near-tip recovery");
                    (
                        wallet
                            .suggest_scan_ranges()
                            .expect("reads suggested scan ranges"),
                        wallet.chain_height().expect("reads wallet chain height"),
                    )
                };
                if pending_ranges.is_empty() {
                    assert_eq!(wallet_height, Some(height(FIXED_TIP)));
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("hot viewing-key import is scanned through the unchanged tip");

        for task in [
            steady_state,
            recover_history,
            batch_decryptor,
            data_requests,
        ] {
            task.abort();
            let error = task.await.expect_err("aborted wallet-sync test task stops");
            assert!(error.is_cancelled());
        }
    }

    /// Derives a test extended full viewing key from seed [0; 32] and encodes it.
    fn encoded_mainnet_extfvk() -> String {
        encoded_mainnet_extfvk_for_seed([0; 32])
    }

    fn encoded_mainnet_extfvk_for_seed(seed: [u8; 32]) -> String {
        let extsk = sapling::zip32::ExtendedSpendingKey::master(&seed)
            .expect("the test seed derives a valid master key");
        #[allow(deprecated)]
        let extfvk = extsk.to_extended_full_viewing_key();
        encode_extended_full_viewing_key(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            &extfvk,
        )
    }

    /// Derives a test extended full viewing key from seed [0; 32] and encodes it for testnet.
    fn encoded_testnet_extfvk() -> String {
        let extsk = sapling::zip32::ExtendedSpendingKey::master(&[0; 32])
            .expect("the test seed derives a valid master key");
        #[allow(deprecated)]
        let extfvk = extsk.to_extended_full_viewing_key();
        encode_extended_full_viewing_key(
            key_constants::testnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            &extfvk,
        )
    }

    fn height(value: u32) -> BlockHeight {
        BlockHeight::from_u32(value)
    }

    fn empty_birthday(value: u32) -> AccountBirthday {
        AccountBirthday::from_parts(
            ChainState::empty(height(value - 1), BlockHash([0; 32])),
            None,
        )
    }

    fn seed_retained_scanned_blocks(wallet: &mut DbHandle) -> Vec<BlockHeight> {
        let scanning_keys = ScanningKeys::<AccountUuid, ()>::empty();
        let spend_ids = SpendIdentifiers::<AccountUuid>::empty();
        let mut retained_blocks: Vec<ScannedBlock<AccountUuid>> = Vec::new();
        for value in 500_048_u32..=500_100 {
            let hash_byte =
                u8::try_from(value - 500_047).expect("retained block offset fits in hash byte");
            let predecessor_hash_byte = u8::try_from(value - 500_048)
                .expect("retained predecessor offset fits in hash byte");
            let scanned = scan_block(
                wallet.params(),
                CompactBlock {
                    height: u64::from(value),
                    hash: vec![hash_byte; 32],
                    prev_hash: vec![predecessor_hash_byte; 32],
                    chain_metadata: Some(ChainMetadata {
                        sapling_commitment_tree_size: 0,
                        orchard_commitment_tree_size: 0,
                        ironwood_commitment_tree_size: 0,
                    }),
                    ..Default::default()
                },
                &scanning_keys,
                &spend_ids,
                retained_blocks
                    .last()
                    .map(|block| block.to_block_metadata())
                    .as_ref(),
                |_| Ok::<_, std::convert::Infallible>(None),
            )
            .expect("scans an empty retained block");
            retained_blocks.push(scanned);
        }
        wallet
            .put_blocks(
                &ChainState::empty(height(500_047), BlockHash([0; 32])),
                retained_blocks,
            )
            .expect("seeds retained scanned blocks");
        (500_048..=500_100).map(height).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the setup connection is dropped before `call`; clippy's await analysis \
                  does not track the explicit drop"
    )]
    async fn existing_viewing_key_rescan_rewinds_wallet_wide_scan_queue() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        let mut wallet = database.handle().await.expect("reserves wallet database");
        let encoded = encoded_mainnet_extfvk();
        let (extfvk, _) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .expect("decodes viewing key");
        let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
            .expect("constructs unified viewing key");
        wallet
            .import_account_ufvk(
                "existing viewing-only account",
                &ufvk,
                &empty_birthday(500_050),
                AccountPurpose::ViewOnly,
                None,
            )
            .expect("imports viewing-only account");
        wallet
            .update_chain_tip(height(500_100))
            .expect("records chain tip");
        let (decryptor, engine) = WalletSync::build_decryptor();
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);

        drop(wallet);
        call(
            &database,
            MockChain::reporting(Vec::new(), 500_100),
            &reconfiguration,
            &encoded,
            Some("yes"),
            Some(0),
        )
        .await
        .expect("existing viewing key rescan succeeds");

        let wallet = database.handle().await.expect("reopens wallet database");
        let account = wallet
            .get_account_for_ufvk(&ufvk)
            .expect("reads viewing-only account")
            .expect("viewing-only account remains present");
        assert_eq!(
            wallet
                .get_account_birthday(account.id())
                .expect("reads rescan birthday"),
            height(1)
        );
        assert_eq!(
            wallet.suggest_scan_ranges().expect("reads scan queue"),
            vec![ScanRange::from_parts(
                height(1)..height(500_101),
                ScanPriority::Historic,
            )],
        );
        drop(engine);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the setup connection is dropped before `call`; clippy's await analysis \
                  does not track the explicit drop"
    )]
    async fn existing_viewing_key_rescan_preserves_unrelated_account_birthdays() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        let mut wallet = database.handle().await.expect("reserves wallet database");
        let selected_encoded = encoded_mainnet_extfvk();
        let unrelated_encoded = encoded_mainnet_extfvk_for_seed([1; 32]);
        let mut account_ids = Vec::new();
        for (name, encoded, birthday) in [
            ("selected viewing-only account", &selected_encoded, 500_050),
            (
                "unrelated viewing-only account",
                &unrelated_encoded,
                500_070,
            ),
        ] {
            let (extfvk, _) = decode_vkey_and_address(
                key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
                address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
                encoded,
            )
            .expect("decodes viewing key");
            let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
                .expect("constructs unified viewing key");
            account_ids.push(
                wallet
                    .import_account_ufvk(
                        name,
                        &ufvk,
                        &empty_birthday(birthday),
                        AccountPurpose::ViewOnly,
                        None,
                    )
                    .expect("imports viewing-only account")
                    .id(),
            );
        }
        wallet
            .update_chain_tip(height(500_100))
            .expect("records chain tip");
        let (decryptor, engine) = WalletSync::build_decryptor();
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);

        drop(wallet);
        call(
            &database,
            MockChain::reporting(Vec::new(), 500_100),
            &reconfiguration,
            &selected_encoded,
            Some("yes"),
            Some(0),
        )
        .await
        .expect("existing viewing key rescan succeeds");

        let wallet = database.handle().await.expect("reopens wallet database");
        assert_eq!(
            wallet
                .get_account_birthday(account_ids[0])
                .expect("reads selected birthday"),
            height(1)
        );
        assert_eq!(
            wallet
                .get_account_birthday(account_ids[1])
                .expect("reads unrelated birthday"),
            height(500_070)
        );
        drop(engine);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the setup connection is dropped before `call`; clippy's await analysis \
                  does not track the explicit drop"
    )]
    async fn existing_viewing_key_predecessor_failure_leaves_wallet_unchanged() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        let mut wallet = database.handle().await.expect("reserves wallet database");
        let encoded = encoded_mainnet_extfvk();
        let (extfvk, _) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .expect("decodes viewing key");
        let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
            .expect("constructs unified viewing key");
        let account_id = wallet
            .import_account_ufvk(
                "existing viewing-only account",
                &ufvk,
                &empty_birthday(500_050),
                AccountPurpose::ViewOnly,
                None,
            )
            .expect("imports viewing-only account")
            .id();
        wallet
            .update_chain_tip(height(500_100))
            .expect("records chain tip");
        let retained_heights = seed_retained_scanned_blocks(&mut wallet);
        let birthday_before = wallet
            .get_account_birthday(account_id)
            .expect("reads birthday before failed predecessor fetch");
        let ranges_before = wallet
            .suggest_scan_ranges()
            .expect("reads scan ranges before failed predecessor fetch");
        let hashes_before = retained_heights
            .iter()
            .map(|height| {
                wallet
                    .get_block_hash(*height)
                    .expect("snapshots retained block hash")
            })
            .collect::<Vec<_>>();
        let (decryptor, engine) = WalletSync::build_decryptor();
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);

        drop(wallet);
        let error = call(
            &database,
            MockChain::reporting(Vec::new(), 500_100),
            &reconfiguration,
            &encoded,
            Some("yes"),
            Some(10),
        )
        .await
        .expect_err("missing predecessor state rejects the rescan");
        assert_eq!(
            error.code(),
            jsonrpsee::types::ErrorCode::InternalError.code()
        );
        assert_eq!(error.message(), "No treestate available at height 9");

        let wallet = database.handle().await.expect("reopens wallet database");
        assert_eq!(
            wallet
                .get_account_birthday(account_id)
                .expect("reads unchanged birthday"),
            birthday_before
        );
        assert_eq!(
            wallet
                .suggest_scan_ranges()
                .expect("reads unchanged scan ranges"),
            ranges_before
        );
        assert_eq!(
            retained_heights
                .iter()
                .map(|height| {
                    wallet
                        .get_block_hash(*height)
                        .expect("reads unchanged retained block hash")
                })
                .collect::<Vec<_>>(),
            hashes_before
        );
        drop(engine);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the setup connection is dropped before `call`; clippy's await analysis \
                  does not track the explicit drop"
    )]
    async fn existing_viewing_key_rescan_failure_rolls_back_birthdays_scan_ranges_and_blocks() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        let mut wallet = database.handle().await.expect("reserves wallet database");
        let encoded = encoded_mainnet_extfvk();
        let unrelated_encoded = encoded_mainnet_extfvk_for_seed([1; 32]);
        let mut account_ids = Vec::new();
        for (name, encoded, birthday) in [
            ("selected viewing-only account", &encoded, 500_050),
            (
                "unrelated viewing-only account",
                &unrelated_encoded,
                500_070,
            ),
        ] {
            let (extfvk, _) = decode_vkey_and_address(
                key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
                address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
                encoded,
            )
            .expect("decodes viewing key");
            let ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
                .expect("constructs unified viewing key");
            account_ids.push(
                wallet
                    .import_account_ufvk(
                        name,
                        &ufvk,
                        &empty_birthday(birthday),
                        AccountPurpose::ViewOnly,
                        None,
                    )
                    .expect("imports viewing-only account")
                    .id(),
            );
        }
        let retained_heights = seed_retained_scanned_blocks(&mut wallet);
        wallet
            .update_chain_tip(height(500_100))
            .expect("records chain tip");
        let birthdays_before = account_ids
            .iter()
            .map(|account_id| {
                wallet
                    .get_account_birthday(*account_id)
                    .expect("snapshots account birthday")
            })
            .collect::<Vec<_>>();
        let ranges_before = wallet
            .suggest_scan_ranges()
            .expect("snapshots suggested scan ranges");
        let hashes_before = retained_heights
            .iter()
            .map(|height| {
                wallet
                    .get_block_hash(*height)
                    .expect("snapshots retained block hash")
            })
            .collect::<Vec<_>>();
        wallet
            .with_raw(|connection, _| {
                connection.execute_batch(
                    "CREATE TRIGGER fail_viewing_key_birthday_rewind
                     AFTER UPDATE OF birthday_height ON accounts
                     BEGIN
                         SELECT RAISE(ABORT, 'injected birthday update failure');
                     END;",
                )
            })
            .expect("installs persistent birthday failure trigger");
        let (decryptor, engine) = WalletSync::build_decryptor();
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);

        drop(wallet);
        let error = call(
            &database,
            MockChain::reporting(Vec::new(), 500_100),
            &reconfiguration,
            &encoded,
            Some("yes"),
            Some(0),
        )
        .await
        .expect_err("injected rewind failure reaches the RPC");
        assert_eq!(error.code(), LegacyCode::Misc as i32);
        assert!(error.message().contains("Rescan failed"));
        assert!(error.message().contains("injected birthday update failure"));

        let wallet = database.handle().await.expect("reopens wallet database");
        wallet
            .with_raw(|connection, _| {
                connection.execute_batch("DROP TRIGGER fail_viewing_key_birthday_rewind;")
            })
            .expect("removes persistent birthday failure trigger");
        assert_eq!(
            account_ids
                .iter()
                .map(|account_id| {
                    wallet
                        .get_account_birthday(*account_id)
                        .expect("reads rolled-back account birthday")
                })
                .collect::<Vec<_>>(),
            birthdays_before
        );
        assert_eq!(
            wallet
                .suggest_scan_ranges()
                .expect("reads rolled-back scan ranges"),
            ranges_before
        );
        assert_eq!(
            retained_heights
                .iter()
                .map(|height| {
                    wallet
                        .get_block_hash(*height)
                        .expect("reads rolled-back retained block hash")
                })
                .collect::<Vec<_>>(),
            hashes_before
        );
        drop(engine);
    }

    // -- RescanPolicy::parse tests --

    #[test]
    fn rescan_none_defaults_to_whenkeyisnew() {
        assert_eq!(
            RescanPolicy::parse(None).unwrap(),
            RescanPolicy::WhenKeyIsNew
        );
    }

    #[test]
    fn rescan_whenkeyisnew() {
        assert_eq!(
            RescanPolicy::parse(Some("whenkeyisnew")).unwrap(),
            RescanPolicy::WhenKeyIsNew
        );
    }

    #[test]
    fn rescan_yes() {
        assert_eq!(RescanPolicy::parse(Some("yes")).unwrap(), RescanPolicy::Yes);
    }

    #[test]
    fn rescan_no() {
        assert_eq!(RescanPolicy::parse(Some("no")).unwrap(), RescanPolicy::No);
    }

    #[test]
    fn rescan_invalid_value() {
        assert!(RescanPolicy::parse(Some("always")).is_err());
        assert!(RescanPolicy::parse(Some("")).is_err());
        assert!(RescanPolicy::parse(Some("true")).is_err());
    }

    // -- decode_vkey_and_address tests --

    #[test]
    fn decode_valid_mainnet_vkey() {
        let encoded = encoded_mainnet_extfvk();
        let (_, address) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .unwrap();

        // Mainnet Sapling addresses start with "zs1".
        assert!(address.starts_with("zs1"));
    }

    #[test]
    fn decode_valid_testnet_vkey() {
        let encoded = encoded_testnet_extfvk();
        let (_, address) = decode_vkey_and_address(
            key_constants::testnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::testnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .unwrap();

        // Testnet Sapling addresses start with "ztestsapling1".
        assert!(address.starts_with("ztestsapling1"));
    }

    #[test]
    fn decode_same_key_produces_same_address_across_calls() {
        let encoded = encoded_mainnet_extfvk();

        let (_, addr1) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .unwrap();

        let (_, addr2) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .unwrap();

        assert_eq!(addr1, addr2);
    }

    #[test]
    fn decode_roundtrip() {
        let encoded = encoded_mainnet_extfvk();
        let (extfvk, _) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .unwrap();

        let re_encoded = encode_extended_full_viewing_key(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            &extfvk,
        );
        assert_eq!(re_encoded, encoded);
    }

    #[test]
    fn decode_invalid_vkey() {
        let result = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            "not-a-valid-key",
        );
        assert!(result.is_err());
    }

    #[test]
    fn decode_wrong_network_vkey() {
        // Testnet viewing key decoded with mainnet HRP should fail.
        let testnet_encoded = encoded_testnet_extfvk();
        let result = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &testnet_encoded,
        );
        assert!(result.is_err());
    }

    #[test]
    fn decode_empty_vkey() {
        let result = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            "",
        );
        assert!(result.is_err());
    }

    #[test]
    fn decode_spending_key_rejected_as_viewing_key() {
        // A spending key string should be rejected when decoded as a viewing key,
        // since the HRP will not match.
        let extsk = sapling::zip32::ExtendedSpendingKey::master(&[0; 32])
            .expect("the test seed derives a valid master key");
        let spending_key_encoded = zcash_keys::encoding::encode_extended_spending_key(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_SPENDING_KEY,
            &extsk,
        );

        let result = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &spending_key_encoded,
        );
        assert!(result.is_err());
    }

    // -- decode_viewing_key tests --

    /// Expiry height attached to a test viewing key.
    const UFVK_EXPIRY_HEIGHT: u32 = 3_000_000;

    fn test_ufvk_for_seed(params: &ConsensusNetwork, seed: [u8; 32]) -> UnifiedFullViewingKey {
        zcash_keys::keys::UnifiedSpendingKey::from_seed(params, &seed, zip32::AccountId::ZERO)
            .expect("the test seed derives a spending key")
            .to_unified_full_viewing_key()
    }

    fn test_ufvk() -> UnifiedFullViewingKey {
        test_ufvk_for_seed(&ConsensusNetwork::MainNetwork, [7; 32])
    }

    fn encoded_ufvk(params: &ConsensusNetwork, ufvk: &UnifiedFullViewingKey) -> String {
        ufvk.encode(params).expect("the test UFVK has an encoding")
    }

    /// The Sapling component of `ufvk` alone, as the unified key the wallet tracks for an
    /// imported Sapling extended full viewing key.
    fn sapling_only(ufvk: &UnifiedFullViewingKey) -> UnifiedFullViewingKey {
        let encoded = encoded_ufvk(&ConsensusNetwork::MainNetwork, ufvk);
        let (network, revision, container) =
            unified::Ufvk::decode(&encoded).expect("the test UFVK decodes");
        let items = container
            .items_as_parsed()
            .iter()
            .filter(|item| matches!(item, unified::Uitem::Data(unified::Fvk::Sapling(_))))
            .cloned()
            .collect();
        let reduced = unified::Ufvk::try_from_items(revision, items)
            .expect("a Sapling-only UFVK is valid")
            .encode(&network);
        UnifiedFullViewingKey::decode(&ConsensusNetwork::MainNetwork, &reduced)
            .expect("the Sapling-only UFVK decodes")
    }

    /// The error a call is expected to fail with.
    fn rpc_error(code: LegacyCode, message: &str) -> (i32, String) {
        (code as i32, message.to_string())
    }

    fn observed_error<T: std::fmt::Debug>(result: RpcResult<T>) -> (i32, String) {
        let error = result.expect_err("the call is rejected");
        (error.code(), error.message().to_string())
    }

    #[test]
    fn decode_ufvk_reports_unified_default_address() {
        for params in [ConsensusNetwork::MainNetwork, ConsensusNetwork::TestNetwork] {
            let ufvk = test_ufvk_for_seed(&params, [7; 32]);
            let expected_address = ufvk
                .default_address(UnifiedAddressRequest::AllAvailableKeys)
                .expect("the test UFVK has a default address")
                .0;
            // Every component of the key has a receiver in the reported address.
            assert!(
                expected_address.has_orchard()
                    && expected_address.has_sapling()
                    && expected_address.has_transparent()
            );

            let key = decode_viewing_key(&params, &encoded_ufvk(&params, &ufvk))
                .expect("a UFVK for the wallet's network decodes");

            assert_eq!(key.kind, ViewingKeyKind::Unified);
            assert_eq!(
                encoded_ufvk(&params, &key.ufvk),
                encoded_ufvk(&params, &ufvk)
            );
            assert_eq!(
                serde_json::to_value(key.result()).expect("the result serializes"),
                serde_json::json!({
                    "address_type": "unified",
                    "address": expected_address.encode(&params),
                }),
            );
        }
    }

    #[test]
    fn decode_sapling_extfvk_reports_sapling_default_address() {
        let encoded = encoded_mainnet_extfvk();
        let (extfvk, expected_address) = decode_vkey_and_address(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
            &encoded,
        )
        .expect("decodes viewing key");
        let expected_ufvk = UnifiedFullViewingKey::from_sapling_extended_full_viewing_key(extfvk)
            .expect("constructs unified viewing key");

        let key = decode_viewing_key(&ConsensusNetwork::MainNetwork, &encoded)
            .expect("a Sapling extended full viewing key decodes");

        assert_eq!(key.kind, ViewingKeyKind::Sapling);
        assert_eq!(
            encoded_ufvk(&ConsensusNetwork::MainNetwork, &key.ufvk),
            encoded_ufvk(&ConsensusNetwork::MainNetwork, &expected_ufvk),
        );
        assert_eq!(
            serde_json::to_value(key.result()).expect("the result serializes"),
            serde_json::json!({
                "address_type": "sapling",
                "address": expected_address,
            }),
        );
    }

    #[test]
    fn decode_ufvk_for_another_network_is_rejected() {
        let testnet = encoded_ufvk(
            &ConsensusNetwork::TestNetwork,
            &test_ufvk_for_seed(&ConsensusNetwork::TestNetwork, [7; 32]),
        );
        assert_eq!(
            observed_error(decode_viewing_key(&ConsensusNetwork::MainNetwork, &testnet)),
            rpc_error(
                LegacyCode::InvalidAddressOrKey,
                "Invalid viewing key: Unified encoding is for network Test but Main was expected",
            ),
        );
    }

    #[test]
    fn decode_sapling_extfvk_for_another_network_is_rejected() {
        let (code, message) = observed_error(decode_viewing_key(
            &ConsensusNetwork::MainNetwork,
            &encoded_testnet_extfvk(),
        ));
        assert_eq!(code, LegacyCode::InvalidAddressOrKey as i32);
        assert!(message.starts_with("Invalid viewing key: "), "{message}");
    }

    #[test]
    fn decode_uivk_is_rejected_on_every_network() {
        for (uivk_params, wallet_params) in [
            (ConsensusNetwork::MainNetwork, ConsensusNetwork::MainNetwork),
            (ConsensusNetwork::TestNetwork, ConsensusNetwork::MainNetwork),
        ] {
            let uivk = test_ufvk_for_seed(&uivk_params, [7; 32])
                .to_unified_incoming_viewing_key()
                .encode(&uivk_params)
                .expect("the test UIVK has an encoding");
            assert_eq!(
                observed_error(decode_viewing_key(&wallet_params, &uivk)),
                rpc_error(
                    LegacyCode::InvalidAddressOrKey,
                    "Invalid viewing key: unified incoming viewing keys are not supported; import the unified full viewing key instead",
                ),
            );
        }
    }

    #[test]
    fn decode_ufvk_with_expiry_is_rejected() {
        let encoded = encoded_ufvk(&ConsensusNetwork::MainNetwork, &test_ufvk());
        let (network, _, container) =
            unified::Ufvk::decode(&encoded).expect("the test UFVK decodes");
        for expiry in [
            unified::MetadataItem::ExpiryHeight(UFVK_EXPIRY_HEIGHT),
            unified::MetadataItem::ExpiryTime(u64::from(UFVK_EXPIRY_HEIGHT)),
        ] {
            let mut items = container.items_as_parsed().to_vec();
            items.push(unified::Uitem::Metadata(expiry));
            let expiring = unified::Ufvk::try_from_items(unified::Revision::R2, items)
                .expect("a UFVK with expiry metadata is valid at Revision 2")
                .encode(&network);
            assert_eq!(
                observed_error(decode_viewing_key(
                    &ConsensusNetwork::MainNetwork,
                    &expiring
                )),
                rpc_error(
                    LegacyCode::InvalidAddressOrKey,
                    "Invalid viewing key: unified full viewing keys with expiry metadata are not supported",
                ),
            );
        }
    }

    #[test]
    fn decode_rejects_strings_that_are_not_viewing_keys() {
        let ufvk = test_ufvk();
        let unified_address = ufvk
            .default_address(UnifiedAddressRequest::AllAvailableKeys)
            .expect("the test UFVK has a default address")
            .0
            .encode(&ConsensusNetwork::MainNetwork);
        let mut truncated = encoded_ufvk(&ConsensusNetwork::MainNetwork, &ufvk);
        truncated.pop();

        for input in ["", "not-a-valid-key", &unified_address, &truncated] {
            let (code, message) =
                observed_error(decode_viewing_key(&ConsensusNetwork::MainNetwork, input));
            assert_eq!(code, LegacyCode::InvalidAddressOrKey as i32, "{input}");
            assert!(message.starts_with("Invalid viewing key: "), "{message}");
        }
    }

    // -- unified full viewing key import tests --

    /// Tip of the mock chain the import tests run against.
    const IMPORT_TEST_TIP: u32 = 500_100;
    /// Birthday of accounts the import tests create before calling the RPC.
    const IMPORT_TEST_BIRTHDAY: u32 = 500_050;

    async fn import_test_database() -> (tempfile::TempDir, Database) {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config)
            .await
            .expect("creates wallet database");
        (datadir, database)
    }

    async fn import(
        database: &Database,
        vkey: &str,
        rescan: Option<&str>,
        start_height: Option<u64>,
    ) -> RpcResult<serde_json::Value> {
        // No sync engine runs in these tests. Dropping its half up front makes the key
        // reload after a new import report a stopped engine instead of waiting for one.
        let (decryptor, engine) = WalletSync::build_decryptor();
        drop(engine);
        let reconfiguration = WalletSyncReconfiguration::new(decryptor);
        let result = call(
            database,
            MockChain::reporting(Vec::new(), IMPORT_TEST_TIP),
            &reconfiguration,
            vkey,
            rescan,
            start_height,
        )
        .await;
        result.map(|r| serde_json::to_value(r).expect("the result serializes"))
    }

    /// Everything the wallet records about its accounts and pending scans that an import
    /// can change.
    #[derive(Debug, PartialEq)]
    struct WalletState {
        accounts: Vec<(Option<String>, bool, BlockHeight)>,
        scan_ranges: Vec<ScanRange>,
    }

    async fn wallet_state(database: &Database) -> WalletState {
        let wallet = database.handle().await.expect("opens wallet database");
        let mut accounts = wallet
            .get_account_ids()
            .expect("lists accounts")
            .into_iter()
            .map(|id| {
                let account = wallet
                    .get_account(id)
                    .expect("reads account")
                    .expect("listed account exists");
                (
                    account
                        .ufvk()
                        .map(|ufvk| encoded_ufvk(&ConsensusNetwork::MainNetwork, ufvk)),
                    matches!(account.purpose(), AccountPurpose::ViewOnly),
                    wallet
                        .get_account_birthday(id)
                        .expect("reads account birthday"),
                )
            })
            .collect::<Vec<_>>();
        accounts.sort();
        WalletState {
            accounts,
            scan_ranges: wallet.suggest_scan_ranges().expect("reads scan queue"),
        }
    }

    async fn seed_account(
        database: &Database,
        ufvk: &UnifiedFullViewingKey,
        purpose: AccountPurpose,
    ) {
        let mut wallet = database.handle().await.expect("opens wallet database");
        wallet
            .import_account_ufvk(
                "existing account",
                ufvk,
                &empty_birthday(IMPORT_TEST_BIRTHDAY),
                purpose,
                None,
            )
            .expect("imports account");
        wallet
            .update_chain_tip(height(IMPORT_TEST_TIP))
            .expect("records chain tip");
    }

    fn unified_result(ufvk: &UnifiedFullViewingKey) -> serde_json::Value {
        serde_json::json!({
            "address_type": "unified",
            "address": ufvk
                .default_address(UnifiedAddressRequest::AllAvailableKeys)
                .expect("the test UFVK has a default address")
                .0
                .encode(&ConsensusNetwork::MainNetwork),
        })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ufvk_import_creates_one_view_only_account_and_is_idempotent() {
        let (_datadir, database) = import_test_database().await;
        let ufvk = test_ufvk();
        let encoded = encoded_ufvk(&ConsensusNetwork::MainNetwork, &ufvk);

        let first = import(&database, &encoded, None, None)
            .await
            .expect("imports a new UFVK");
        assert_eq!(first, unified_result(&ufvk));

        let imported = wallet_state(&database).await;
        assert_eq!(
            imported.accounts,
            vec![(Some(encoded.clone()), true, height(1))],
        );

        // Neither the default policy nor `no` touches a key the wallet already has.
        for rescan in [None, Some("whenkeyisnew"), Some("no")] {
            let again = import(&database, &encoded, rescan, Some(0))
                .await
                .expect("re-importing a known UFVK succeeds");
            assert_eq!(again, first);
            assert_eq!(wallet_state(&database).await, imported);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn existing_ufvk_rescan_yes_rewinds_to_start_height() {
        let (_datadir, database) = import_test_database().await;
        let ufvk = test_ufvk();
        let encoded = encoded_ufvk(&ConsensusNetwork::MainNetwork, &ufvk);
        seed_account(&database, &ufvk, AccountPurpose::ViewOnly).await;

        let result = import(&database, &encoded, Some("yes"), Some(0))
            .await
            .expect("rescans a known UFVK");
        assert_eq!(result, unified_result(&ufvk));

        assert_eq!(
            wallet_state(&database).await,
            WalletState {
                accounts: vec![(Some(encoded), true, height(1))],
                scan_ranges: vec![ScanRange::from_parts(
                    height(1)..height(IMPORT_TEST_TIP + 1),
                    ScanPriority::Historic,
                )],
            },
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sapling_extfvk_of_an_imported_ufvk_is_already_tracked() {
        let (_datadir, database) = import_test_database().await;
        let ufvk = test_ufvk();
        seed_account(&database, &ufvk, AccountPurpose::ViewOnly).await;
        let before = wallet_state(&database).await;

        let extfvk = sapling_only(&ufvk);
        let dfvk = extfvk.sapling().expect("the reduced key has Sapling");
        let (_, expected_address) = dfvk.default_address();

        // The wallet has no Sapling extended full viewing key for the account, so derive
        // the one the test seed's unified spending key holds.
        let usk = zcash_keys::keys::UnifiedSpendingKey::from_seed(
            &ConsensusNetwork::MainNetwork,
            &[7; 32],
            zip32::AccountId::ZERO,
        )
        .expect("the test seed derives a spending key");
        #[allow(deprecated)]
        let encoded = encode_extended_full_viewing_key(
            key_constants::mainnet::HRP_SAPLING_EXTENDED_FULL_VIEWING_KEY,
            &usk.sapling().to_extended_full_viewing_key(),
        );

        let result = import(&database, &encoded, None, None)
            .await
            .expect("a component of a tracked UFVK is already tracked");
        assert_eq!(
            result,
            serde_json::json!({
                "address_type": "sapling",
                "address": encode_payment_address(
                    address_constants::mainnet::HRP_SAPLING_PAYMENT_ADDRESS,
                    &expected_address,
                ),
            }),
        );
        assert_eq!(wallet_state(&database).await, before);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ufvk_extending_a_tracked_account_is_rejected_without_changes() {
        let (_datadir, database) = import_test_database().await;
        let ufvk = test_ufvk();
        seed_account(&database, &sapling_only(&ufvk), AccountPurpose::ViewOnly).await;
        let before = wallet_state(&database).await;
        let address = unified_result(&ufvk)["address"]
            .as_str()
            .expect("the address is a string")
            .to_string();

        for rescan in [None, Some("yes"), Some("no")] {
            assert_eq!(
                observed_error(
                    import(
                        &database,
                        &encoded_ufvk(&ConsensusNetwork::MainNetwork, &ufvk),
                        rescan,
                        None,
                    )
                    .await
                ),
                rpc_error(
                    LegacyCode::Wallet,
                    &format!(
                        "The wallet already tracks part of this viewing key as an account with fewer components, and cannot add the remaining ones to it (address: {address})"
                    ),
                ),
            );
            assert_eq!(wallet_state(&database).await, before);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ufvk_of_a_spending_account_is_rejected_without_changes() {
        let (_datadir, database) = import_test_database().await;
        let ufvk = test_ufvk();
        seed_account(
            &database,
            &ufvk,
            AccountPurpose::Spending { derivation: None },
        )
        .await;
        let before = wallet_state(&database).await;
        let address = unified_result(&ufvk)["address"]
            .as_str()
            .expect("the address is a string")
            .to_string();

        for rescan in [None, Some("yes"), Some("no")] {
            assert_eq!(
                observed_error(
                    import(
                        &database,
                        &encoded_ufvk(&ConsensusNetwork::MainNetwork, &ufvk),
                        rescan,
                        None,
                    )
                    .await
                ),
                rpc_error(
                    LegacyCode::Wallet,
                    &format!(
                        "The wallet already contains the private key for this viewing key (address: {address})"
                    ),
                ),
            );
            assert_eq!(wallet_state(&database).await, before);
        }
    }
}
