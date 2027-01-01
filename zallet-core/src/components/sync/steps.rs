use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::ops::{ControlFlow, Range};
use std::sync::Arc;

use futures::{StreamExt as _, TryStreamExt as _, stream};
use jsonrpsee::tracing::info;
use tokio::sync::oneshot;
use transparent::bundle::OutPoint;
use zcash_client_backend::{
    address::TransparentReceiver,
    data_api::{
        BlockMetadata, ScannedBlock, WalletCommitmentTrees, WalletRead, WalletWrite,
        chain::ChainState, scanning::ScanRange,
    },
    scanning::{
        ScanningKeys, SpendIdentifiers,
        full::{self, BatchResult, ScanBlockError},
    },
};
use zcash_client_sqlite::AccountUuid;
use zcash_keys::keys::transparent::TransparentKeyScope;
use zcash_primitives::{
    block::{Block, BlockHash, BlockHeader},
    transaction::Transaction,
};
use zcash_protocol::consensus::BlockHeight;
use zip32::Scope;

use crate::{
    components::{
        chain::{Chain, ChainError, ChainView, READ_AHEAD},
        database::DbConnection,
    },
    network::Network,
};

use super::{SyncError, WalletDecryptorHandle, parallel_map};

pub(super) async fn update_subtree_roots<C: Chain>(
    chain: &C,
    db_data: &mut DbConnection,
) -> Result<(), SyncError> {
    // TODO: Query and insert only the subtree roots added since our last query (via the
    // `start_index` parameter of `get_*_subtree_roots`), instead of re-fetching and
    // re-inserting all historical roots on every call. Not urgent: the cost is small and
    // grows very slowly.
    let sapling_roots = chain
        .get_sapling_subtree_roots()
        .await
        .map_err(SyncError::Chain)?;

    info!("Sapling tree has {} subtrees", sapling_roots.len());
    db_data.put_sapling_subtree_roots(0, &sapling_roots)?;

    let orchard_roots = chain
        .get_orchard_subtree_roots()
        .await
        .map_err(SyncError::Chain)?;

    info!("Orchard tree has {} subtrees", orchard_roots.len());
    db_data.put_orchard_subtree_roots(0, &orchard_roots)?;

    // Ironwood (NU6.3) shares the Orchard tree shape. Inserting its subtree roots is what
    // lets received Ironwood notes become spendable; without them the tree never
    // stabilizes and the notes stay pending.
    let ironwood_roots = chain
        .get_ironwood_subtree_roots()
        .await
        .map_err(SyncError::Chain)?;

    info!("Ironwood tree has {} subtrees", ironwood_roots.len());
    db_data.put_ironwood_subtree_roots(0, &ironwood_roots)?;

    Ok(())
}

/// Maps the error type produced by [`full::scan_block`] into a [`SyncError`].
fn scan_block_error(e: ScanBlockError<Infallible>) -> SyncError {
    match e {
        ScanBlockError::Scan(e) => SyncError::Scan(e),
        // The address lookup is infallible, and `ScanBlockError` is non-exhaustive, so
        // map any future variants to a generic error rather than panicking.
        other => SyncError::Chain(ChainError::backend(other.to_string())),
    }
}

/// Clamps a scan `range` so it stops before a known consensus-divergence height: scanning at
/// or beyond that height would interpret the chain under rules this build does not follow.
///
/// The result distinguishes the three ways a range relates to the boundary:
///
/// * `Break(height)` — the whole range lies at or beyond the boundary; scan nothing and stop
///   at `height`.
/// * `Continue(Some(height))` — the range straddles the boundary; scan `range.start..height`,
///   then stop at `height`.
/// * `Continue(None)` — the range lies entirely below the boundary (or there is no boundary);
///   scan it in full and carry on.
///
/// A range whose exclusive end is exactly the boundary is *not* trimmed: its last block is
/// `boundary - 1`, which is still below the divergence height.
fn clamp_to_boundary(
    range: &Range<BlockHeight>,
    shutdown_height: Option<BlockHeight>,
) -> ControlFlow<BlockHeight, Option<BlockHeight>> {
    let end = shutdown_height.map_or(range.end, |h| h.min(range.end));
    if end <= range.start {
        ControlFlow::Break(end)
    } else if end < range.end {
        ControlFlow::Continue(Some(end))
    } else {
        ControlFlow::Continue(None)
    }
}

/// Loads a predecessor tree state and a complete contiguous block range from one chain
/// view.
///
/// The returned batch is all-or-nothing. If the view expires while its block stream is
/// in flight, the partial vector is dropped with the error before any block is queued for
/// decryption or written to the wallet database.
async fn collect_block_range<V: ChainView>(
    chain_view: &V,
    range: &Range<BlockHeight>,
) -> Result<Option<(ChainState, Vec<Block>)>, SyncError> {
    let Some(from_state) = chain_view
        .tree_state_as_of(range.start - 1)
        .await
        .map_err(SyncError::Chain)?
    else {
        return Ok(None);
    };

    let blocks = chain_view
        .stream_blocks(range)
        .try_collect()
        .await
        .map_err(SyncError::Chain)?;

    Ok(Some((from_state, blocks)))
}

/// The wallet state that a scan compares blocks with.
pub(super) struct ScanContext {
    /// The accounts that existed before the first block was fetched.
    accounts: Arc<HashSet<AccountUuid>>,
    /// The identifiers of the unspent outputs we are tracking.
    spend_ids: SpendIdentifiers<AccountUuid>,
    /// The transparent addresses we control.
    addresses: Arc<TransparentReceiverAccounts>,
}

type TransparentReceiverAccounts =
    HashMap<TransparentReceiver, (AccountUuid, Option<TransparentKeyScope>)>;

impl ScanContext {
    /// Reads the current state from the wallet database.
    ///
    /// Call this before you fetch the blocks to scan, so that `accounts` has no account whose
    /// keys were not used to decrypt them.
    pub(super) fn load(db_data: &DbConnection) -> Result<Self, SyncError> {
        Ok(Self {
            accounts: Arc::new(db_data.get_account_ids()?.into_iter().collect()),
            spend_ids: SpendIdentifiers::unspent(db_data)?,
            addresses: Arc::new(db_data.get_transparent_receiver_accounts()?),
        })
    }

    /// Records what `scanned_block` changes, so that the next block can be scanned before
    /// `scanned_block` is stored.
    fn update_with(&mut self, scanned_block: &ScannedBlock<AccountUuid>) {
        // An update reads the complete set of identifiers, and most blocks change nothing.
        if !scanned_block.transactions().is_empty() {
            self.spend_ids.update_with(scanned_block);
        }
    }
}

/// The parts of the wallet state that a scan uses, and that something other than the scan can
/// add to while the scan runs.
pub(super) struct ExternalState {
    /// The accounts whose viewing keys the scan uses.
    accounts: Arc<HashSet<AccountUuid>>,
    addresses: Arc<TransparentReceiverAccounts>,
    outpoints: HashSet<OutPoint>,
}

impl ExternalState {
    /// Records the state that a scan with `context` uses.
    fn of(context: &ScanContext) -> Self {
        Self {
            accounts: context.accounts.clone(),
            addresses: context.addresses.clone(),
            outpoints: context.spend_ids.transparent().keys().cloned().collect(),
        }
    }

    /// Returns whether the wallet database has an account, a transparent address, or an unspent
    /// transparent output that is not in this state.
    ///
    /// The scan can then have missed a payment or a spend. An output that is only in this state
    /// has no such effect.
    fn is_outdated<DbT>(&self, db_data: &DbT) -> Result<bool, DbT::Error>
    where
        DbT: WalletRead<AccountId = AccountUuid>,
    {
        Ok(db_data
            .get_account_ids()?
            .iter()
            .any(|account| !self.accounts.contains(account))
            || db_data.get_transparent_receiver_accounts()? != *self.addresses
            || db_data
                .get_unspent_transparent_outpoints()?
                .keys()
                .any(|outpoint| !self.outpoints.contains(outpoint)))
    }
}

/// Blocks that were scanned, but are not stored yet.
pub(super) struct ScannedRange {
    /// The blocks. `None` if there was nothing to scan.
    scanned: Option<ScannedBlocks>,
    outcome: ControlFlow<BlockHeight>,
}

struct ScannedBlocks {
    /// The chain state before the first block.
    from_state: ChainState,
    blocks: Vec<ScannedBlock<AccountUuid>>,
    /// The state that the scan used.
    external: ExternalState,
}

/// The result of [`ScannedRange::store`].
#[derive(Debug, PartialEq, Eq)]
pub(super) enum StoreOutcome {
    /// The blocks are stored. This has [`ControlFlow::Break`] if the scan stopped at a
    /// consensus-divergence height.
    Stored(ControlFlow<BlockHeight>),
    /// Nothing is stored, because the wallet changed during the scan. The blocks must be fetched
    /// and scanned again.
    Outdated,
}

impl ScannedRange {
    /// Stores the blocks in the wallet database, if the scan can not have missed something.
    pub(super) fn store(self, db_data: &mut DbConnection) -> Result<StoreOutcome, SyncError> {
        let Some(scanned) = self.scanned else {
            return Ok(StoreOutcome::Stored(self.outcome));
        };
        // The closure holds the wallet's write lock. Nothing can thus change the wallet between
        // the check and the write.
        db_data.with_mut(|mut db_data| {
            if scanned.external.is_outdated(&db_data)? {
                return Ok(StoreOutcome::Outdated);
            }
            db_data.put_blocks(&scanned.from_state, scanned.blocks)?;
            Ok(StoreOutcome::Stored(self.outcome))
        })
    }
}

/// Scans a contiguous sequence of blocks in the main chain, and stores the result.
pub(super) async fn scan_blocks<V: ChainView>(
    chain_view: V,
    db_data: &mut DbConnection,
    params: &Network,
    scan_range: &ScanRange,
    decryptor: &WalletDecryptorHandle,
    shutdown_height: Option<BlockHeight>,
) -> Result<ControlFlow<BlockHeight>, SyncError> {
    loop {
        let context = ScanContext::load(db_data)?;
        let fetched =
            fetch_range(chain_view.clone(), scan_range, decryptor, shutdown_height).await?;
        let (scanned, _) = scan_fetched(params, fetched, context).await?;
        if let StoreOutcome::Stored(outcome) = scanned.store(db_data)? {
            return Ok(outcome);
        }
        info!("The wallet changed during the scan of {scan_range}, scanning it again");
    }
}

/// Blocks whose decryption has started.
pub(super) struct FetchedRange<V> {
    /// The view that the blocks are from.
    chain_view: V,
    /// The chain state before the first block, and the blocks. `None` if there was nothing to
    /// fetch.
    fetched: Option<(ChainState, Vec<FetchedBlock>)>,
    outcome: ControlFlow<BlockHeight>,
}

struct FetchedBlock {
    id: BlockId,
    decrypted: PendingBlock,
}

/// What a scan must know about a block, except its contents.
#[derive(Clone, Copy)]
struct BlockId {
    height: BlockHeight,
    hash: BlockHash,
    /// The metadata of the block before this one.
    prior: BlockMetadata,
}

type WalletScanningKeys = ScanningKeys<AccountUuid, (AccountUuid, Scope)>;

/// A block after trial decryption: the keys that were used, the header, and the transactions.
type DecryptedBlock = (
    Arc<WalletScanningKeys>,
    BlockHeader,
    Vec<BatchResult<(AccountUuid, Scope)>>,
);

/// Receives a block when its decryption is complete.
type PendingBlock = oneshot::Receiver<DecryptedBlock>;

/// Returns the metadata of `block`, which is the next block after `prior`.
fn next_metadata(prior: &BlockMetadata, block: &Block) -> BlockMetadata {
    let outputs = |count: fn(&Transaction) -> usize| block.vtx().iter().map(count).sum::<usize>();
    let size = |prior: Option<u32>, added: usize| prior.map(|size| size + added as u32);
    BlockMetadata::from_parts(
        block.claimed_height(),
        block.header().hash(),
        size(
            prior.sapling_tree_size(),
            outputs(|tx| {
                tx.sapling_bundle()
                    .map_or(0, |b| b.shielded_outputs().len())
            }),
        ),
        size(
            prior.orchard_tree_size(),
            outputs(|tx| tx.orchard_bundle().map_or(0, |b| b.actions().len())),
        ),
        size(
            prior.ironwood_tree_size(),
            outputs(|tx| tx.ironwood_bundle().map_or(0, |b| b.actions().len())),
        ),
    )
}

/// Fetches a contiguous sequence of blocks in the main chain, and starts to decrypt them.
pub(super) async fn fetch_range<V: ChainView>(
    chain_view: V,
    scan_range: &ScanRange,
    decryptor: &WalletDecryptorHandle,
    shutdown_height: Option<BlockHeight>,
) -> Result<FetchedRange<V>, SyncError> {
    // Clamp the range to stop before any known consensus-divergence height (see
    // [`clamp_to_boundary`]). If the whole range is at or beyond the boundary there is nothing
    // left to scan; otherwise `boundary` is `Some(height)` when we trimmed, which we report
    // after scanning so the caller can shut down.
    let boundary = match clamp_to_boundary(scan_range.block_range(), shutdown_height) {
        ControlFlow::Break(end) => {
            return Ok(FetchedRange {
                chain_view,
                fetched: None,
                outcome: ControlFlow::Break(end),
            });
        }
        ControlFlow::Continue(boundary) => boundary,
    };
    let clamped;
    let scan_range = if let Some(end) = boundary {
        clamped = ScanRange::from_parts(scan_range.block_range().start..end, scan_range.priority());
        &clamped
    } else {
        scan_range
    };

    // Load the whole fixed-view batch before beginning decryption or database work. An
    // expired view therefore discards every block collected from that view.
    let Some((from_state, blocks_to_apply)) =
        collect_block_range(&chain_view, scan_range.block_range()).await?
    else {
        info!(
            "{} is greater than chain view's tip ({}), skipping",
            scan_range.block_range().start - 1,
            chain_view.tip().await.map_err(SyncError::Chain)?.height(),
        );
        // The range starts beyond the chain view's tip (a reorg race), so we scanned nothing
        // and have not reached the divergence boundary; let the caller retry.
        return Ok(FetchedRange {
            chain_view,
            fetched: None,
            outcome: ControlFlow::Continue(()),
        });
    };
    info!("Scanning blocks {}", scan_range);

    // Queue the blocks for batch decryption.
    let mut prior = BlockMetadata::from_parts(
        from_state.block_height(),
        from_state.block_hash(),
        Some(from_state.final_sapling_tree().tree_size() as u32),
        Some(from_state.final_orchard_tree().tree_size() as u32),
        Some(from_state.final_ironwood_tree().tree_size() as u32),
    );
    let mut batch = Vec::with_capacity(scan_range.len());
    for block in blocks_to_apply {
        let id = BlockId {
            height: block.claimed_height(),
            hash: block.header().hash(),
            prior,
        };
        prior = next_metadata(&prior, &block);
        let decrypted = decryptor
            .queue_block(block)
            .await
            .ok_or(SyncError::BatchDecryptorUnavailable)?;
        batch.push(FetchedBlock { id, decrypted });
    }

    Ok(FetchedRange {
        chain_view,
        fetched: Some((from_state, batch)),
        outcome: match boundary {
            Some(end) => ControlFlow::Break(end),
            None => ControlFlow::Continue(()),
        },
    })
}

/// Scans fetched blocks. This does not use the wallet database.
///
/// Returns the scanned blocks, and the context for a scan of the blocks that follow them.
pub(super) async fn scan_fetched<V: ChainView>(
    params: &Network,
    fetched: FetchedRange<V>,
    mut context: ScanContext,
) -> Result<(ScannedRange, ScanContext), SyncError> {
    let FetchedRange {
        chain_view,
        fetched,
        outcome,
    } = fetched;
    let external = ExternalState::of(&context);
    let Some((from_state, batch)) = fetched else {
        let nothing = ScannedRange {
            scanned: None,
            outcome,
        };
        return Ok((nothing, context));
    };

    let mut blocks = Vec::with_capacity(batch.len());
    let mut decrypted = Vec::with_capacity(batch.len());
    for block in batch {
        let contents = block
            .decrypted
            .await
            .map_err(|_| SyncError::BatchDecryptorUnavailable)?;
        blocks.push((block.id, contents.0.clone()));
        decrypted.push((block.id, contents));
    }

    // Scan all the blocks in parallel. This finds each spend of an output that the wallet had
    // before the first block.
    let mut scanned = tokio::task::block_in_place(|| {
        parallel_map(decrypted, |(id, contents)| {
            scan_decrypted(params, id, contents, &context)
        })
    })
    .into_iter()
    .collect::<Result<Vec<_>, _>>()?;

    // The wallet can also receive an output and spend it in the same range. The first scan does
    // not find these spends, and it consumed the blocks. Get the blocks with such spends again.
    let spending = spends_within_range(&scanned);
    let again = spending
        .iter()
        .map(|index| blocks[*index].clone())
        .collect::<Vec<_>>();
    let again = stream::iter(again)
        .map(move |(id, scanning_keys)| {
            let chain_view = chain_view.clone();
            async move {
                match chain_view.get_block(id.height).await? {
                    Some(block) if block.header().hash() == id.hash => {
                        Ok((id, scanning_keys, block))
                    }
                    _ => Err(ChainError::view_expired(format!(
                        "the block at height {} changed during its scan",
                        id.height
                    ))),
                }
            }
        })
        .buffered(READ_AHEAD)
        .try_collect::<Vec<_>>()
        .await
        .map_err(SyncError::Chain)?;
    tokio::task::block_in_place(|| {
        let again = parallel_map(again, |(id, scanning_keys, block)| {
            let (header, vtx) = full::decrypt_block(params, block, &scanning_keys);
            (id, (scanning_keys, header, vtx))
        });

        // Update the context in the order of the blocks. When a block is scanned again, the
        // context thus has each output from before the block that is not spent yet: the ones from
        // before the range, and the ones from the range.
        let mut again = spending.into_iter().zip(again).peekable();
        for (index, block) in scanned.iter_mut().enumerate() {
            if let Some((_, (id, contents))) = again.next_if(|(i, _)| *i == index) {
                *block = scan_decrypted(params, id, contents, &context)?;
            }
            context.update_with(block);
        }
        Ok::<_, SyncError>(())
    })?;

    let scanned = ScannedRange {
        scanned: Some(ScannedBlocks {
            from_state,
            blocks: scanned,
            external,
        }),
        outcome,
    };
    Ok((scanned, context))
}

/// Scans one decrypted block.
fn scan_decrypted(
    params: &Network,
    id: BlockId,
    (scanning_keys, header, vtx): DecryptedBlock,
    context: &ScanContext,
) -> Result<ScannedBlock<AccountUuid>, SyncError> {
    full::scan_block(
        params,
        id.height,
        &header,
        vtx,
        &scanning_keys,
        &context.spend_ids,
        Some(&id.prior),
        |address| {
            Ok::<_, Infallible>(
                context
                    .addresses
                    .get(&TransparentReceiver::Legacy(*address))
                    .copied(),
            )
        },
    )
    .map_err(scan_block_error)
}

/// Identifies an output by what a transaction reveals when it spends the output.
#[derive(PartialEq, Eq, Hash)]
enum SpendId {
    Sapling([u8; 32]),
    Orchard([u8; 32]),
    Ironwood([u8; 32]),
    Transparent(OutPoint),
}

/// Returns the indices of the blocks with a spend that did not match an unspent output, but that
/// matches an output that the wallet received in one of `blocks`.
fn spends_within_range(blocks: &[ScannedBlock<AccountUuid>]) -> Vec<usize> {
    let received = blocks
        .iter()
        .flat_map(|block| block.transactions())
        .flat_map(|tx| {
            let sapling = tx.sapling_outputs().iter().filter_map(|out| out.nf());
            let orchard = tx.orchard_outputs().iter().filter_map(|out| out.nf());
            let ironwood = tx.ironwood_outputs().iter().filter_map(|out| out.nf());
            sapling
                .map(|nf| SpendId::Sapling(nf.0))
                .chain(orchard.map(|nf| SpendId::Orchard(nf.to_bytes())))
                .chain(ironwood.map(|nf| SpendId::Ironwood(nf.to_bytes())))
                .chain(
                    // The list also has what the wallet paid to others.
                    tx.transparent_outputs()
                        .iter()
                        .filter(|out| out.recipient_account().is_some())
                        .map(|out| SpendId::Transparent(out.outpoint().clone())),
                )
        })
        .collect::<HashSet<_>>();
    if received.is_empty() {
        return vec![];
    }

    let spends_received = |block: &ScannedBlock<AccountUuid>| {
        let sapling = block.sapling().nullifier_map().iter();
        let orchard = block.orchard().nullifier_map().iter();
        let ironwood = block.ironwood().nullifier_map().iter();
        sapling
            .flat_map(|(_, _, nfs)| nfs)
            .map(|nf| SpendId::Sapling(nf.0))
            .chain(
                orchard
                    .flat_map(|(_, _, nfs)| nfs)
                    .map(|nf| SpendId::Orchard(nf.to_bytes())),
            )
            .chain(
                ironwood
                    .flat_map(|(_, _, nfs)| nfs)
                    .map(|nf| SpendId::Ironwood(nf.to_bytes())),
            )
            .chain(
                block
                    .transparent_spend_map()
                    .iter()
                    .flat_map(|(_, _, outpoints)| outpoints)
                    .map(|outpoint| SpendId::Transparent(outpoint.clone())),
            )
            .any(|id| received.contains(&id))
    };
    (0..blocks.len())
        .filter(|index| spends_received(&blocks[*index]))
        .collect()
}

/// Scans a block in the main chain.
pub(super) async fn scan_block<V: ChainView>(
    chain_view: &V,
    db_data: &mut DbConnection,
    params: &Network,
    block: Block,
    decryptor: &WalletDecryptorHandle,
    shutdown_height: Option<BlockHeight>,
) -> Result<ControlFlow<BlockHeight>, SyncError> {
    let height = block.claimed_height();

    // Refuse to scan at or beyond a known consensus-divergence height: from here on the
    // backing node follows rules this build cannot interpret, so scanning would corrupt the
    // wallet's view. Signal the boundary so the caller can shut down gracefully.
    if shutdown_height.is_some_and(|h| height >= h) {
        return Ok(ControlFlow::Break(height));
    }

    let from_state = chain_view
        .tree_state_as_of(height - 1)
        .await
        .map_err(SyncError::Chain)?
        .ok_or_else(|| {
            SyncError::Chain(ChainError::backend(
                "Programming error: tried to scan block ahead of the chain view's tip",
            ))
        })?;

    info!("Scanning block {} ({})", height, block.header().hash());
    let result = decryptor
        .queue_block(block)
        .await
        .ok_or(SyncError::BatchDecryptorUnavailable)?;

    let prior_block_metadata = Some(BlockMetadata::from_parts(
        from_state.block_height(),
        from_state.block_hash(),
        Some(from_state.final_sapling_tree().tree_size() as u32),
        Some(from_state.final_orchard_tree().tree_size() as u32),
        Some(from_state.final_ironwood_tree().tree_size() as u32),
    ));

    // Get the identifiers of the unspent outputs we are tracking, and the transparent
    // addresses we control.
    let spend_ids = SpendIdentifiers::unspent(db_data)?;
    let addresses = db_data.get_transparent_receiver_accounts()?;

    let (scanning_keys, header, vtx) = result
        .await
        .map_err(|_| SyncError::BatchDecryptorUnavailable)?;

    let scanned = full::scan_block(
        params,
        height,
        &header,
        vtx,
        &scanning_keys,
        &spend_ids,
        prior_block_metadata.as_ref(),
        |address| {
            Ok::<_, Infallible>(
                addresses
                    .get(&TransparentReceiver::Legacy(*address))
                    .copied(),
            )
        },
    )
    .map_err(scan_block_error)?;

    tokio::task::block_in_place(|| db_data.put_blocks(&from_state, vec![scanned]))?;

    Ok(ControlFlow::Continue(()))
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashSet,
        ops::{ControlFlow, Range},
        sync::{
            Arc,
            atomic::{AtomicU32, Ordering},
        },
    };

    use futures::stream::BoxStream;
    use secrecy::SecretVec;
    use transparent::address::TransparentAddress;
    use zcash_client_backend::data_api::{
        AccountBirthday, TransactionStatus, WalletRead as _, WalletWrite as _,
        chain::ChainState,
        scanning::{ScanPriority, ScanRange},
        wallet::decrypt_and_store_transaction,
    };
    use zcash_protocol::{
        TxId,
        consensus::{self, BlockHeight, BranchId},
    };

    use super::{
        Block, BlockHash, BlockHeader, ChainError, ChainView, DbConnection, ExternalState,
        OutPoint, ScanContext, ScannedRange, ScanningKeys, StoreOutcome, SyncError, Transaction,
        clamp_to_boundary, fetch_range, scan_fetched,
    };
    #[cfg(feature = "spend-index")]
    use crate::components::chain::SpendStatus;
    use crate::{
        components::{
            chain::{BlockLocator, ChainBlock, ChainTx, stream_blocks_ahead},
            database::{Database, DbHandle},
            sync::WalletSync,
        },
        config::ZalletConfig,
        task::AbortOnDrop,
    };

    fn h(height: u32) -> BlockHeight {
        BlockHeight::from_u32(height)
    }

    #[test]
    fn clamp_without_boundary_scans_whole_range() {
        // No known divergence height: never clamp, never signal a stop.
        assert_eq!(
            clamp_to_boundary(&(h(50)..h(80)), None),
            ControlFlow::Continue(None),
        );
    }

    #[test]
    fn clamp_range_entirely_below_boundary_scans_whole_range() {
        assert_eq!(
            clamp_to_boundary(&(h(50)..h(80)), Some(h(100))),
            ControlFlow::Continue(None),
        );
    }

    #[test]
    fn clamp_range_ending_at_boundary_is_not_trimmed() {
        // A half-open range ending exactly at the boundary scans up to `boundary - 1`, which
        // is still below the divergence height, so it is neither trimmed nor stopped early.
        assert_eq!(
            clamp_to_boundary(&(h(95)..h(100)), Some(h(100))),
            ControlFlow::Continue(None),
        );
    }

    #[test]
    fn clamp_range_straddling_boundary_trims_and_stops() {
        // Scan 90..100 (up to block 99); block 100, where the new rules take effect, is left
        // unscanned, and the boundary is reported so the caller shuts down.
        assert_eq!(
            clamp_to_boundary(&(h(90)..h(110)), Some(h(100))),
            ControlFlow::Continue(Some(h(100))),
        );
    }

    #[test]
    fn clamp_range_starting_at_boundary_scans_nothing() {
        assert_eq!(
            clamp_to_boundary(&(h(100)..h(110)), Some(h(100))),
            ControlFlow::Break(h(100)),
        );
    }

    #[test]
    fn clamp_range_entirely_above_boundary_scans_nothing() {
        assert_eq!(
            clamp_to_boundary(&(h(150)..h(200)), Some(h(100))),
            ControlFlow::Break(h(100)),
        );
    }

    /// A scan that ran while the wallet changed is outdated if it can have missed something.
    #[tokio::test(flavor = "multi_thread")]
    async fn external_state_is_outdated_after_the_wallet_gets_an_account() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config).await.expect("creates the wallet");
        let mut wallet = database.handle().await.expect("opens the wallet");
        let create_account = |wallet: &mut DbConnection, seed: u8| {
            wallet
                .create_account(
                    "test",
                    &SecretVec::new(vec![seed; 32]),
                    &AccountBirthday::from_parts(
                        ChainState::empty(h(2_000_000), BlockHash([0; 32])),
                        None,
                    ),
                    None,
                )
                .expect("creates an account");
        };
        create_account(&mut wallet, 1);

        let context = ScanContext::load(&wallet).expect("reads the wallet");
        let unchanged = ExternalState::of(&context);
        assert!(!unchanged.is_outdated(&*wallet).expect("reads the wallet"));

        // Each part alone must make the state outdated.
        create_account(&mut wallet, 2);
        let new = ExternalState::of(&ScanContext::load(&wallet).expect("reads the wallet"));
        let missing_account = ExternalState {
            accounts: context.accounts.clone(),
            addresses: new.addresses.clone(),
            outpoints: HashSet::new(),
        };
        let missing_address = ExternalState {
            accounts: new.accounts.clone(),
            addresses: context.addresses.clone(),
            outpoints: HashSet::new(),
        };
        assert!(
            missing_account
                .is_outdated(&*wallet)
                .expect("reads the wallet")
        );
        assert!(
            missing_address
                .is_outdated(&*wallet)
                .expect("reads the wallet")
        );
        assert!(!new.is_outdated(&*wallet).expect("reads the wallet"));
    }

    /// The first height of the blocks that [`TestView`] has.
    const FIRST: u32 = 2_000_000;

    /// A chain view that has only some blocks, and counts the reads of them.
    #[derive(Clone)]
    struct TestView {
        /// The serialized blocks. The first one is at [`FIRST`].
        blocks: Arc<Vec<Vec<u8>>>,
        reads: Arc<AtomicU32>,
    }

    impl TestView {
        /// Makes a chain with the given transactions in each block.
        fn new(blocks: &[&[&[u8]]]) -> Self {
            let mut prev = [0; 32];
            let blocks = blocks
                .iter()
                .enumerate()
                .map(|(i, txs)| {
                    let mut raw = vec![4, 0, 0, 0]; // version
                    raw.extend_from_slice(&prev);
                    raw.extend_from_slice(&[0; 32 * 2 + 4 + 4 + 32]); // the rest of the header
                    raw.push(0); // empty solution
                    raw.push(u8::try_from(txs.len() + 1).unwrap());
                    let [a, b, c, _] = (FIRST + i as u32).to_le_bytes();
                    let coinbase = [5, 3, a, b, c, 0]; // the height, then padding
                    raw.extend(v1_tx(&[OutPoint::NULL], &coinbase, &[0xee; 20]));
                    txs.iter().for_each(|tx| raw.extend_from_slice(tx));
                    prev = read_block(&raw).header().hash().0;
                    raw
                })
                .collect();
            Self {
                blocks: Arc::new(blocks),
                reads: Arc::default(),
            }
        }

        /// Scans all the blocks with the current state of `wallet`.
        async fn scan(&self, wallet: &DbConnection) -> (ScannedRange, ScanContext) {
            let (decryptor, engine) = WalletSync::build_decryptor();
            let params = *wallet.params();
            let _engine = AbortOnDrop::spawn(async move {
                engine
                    .run(params, || Ok::<_, SyncError>(ScanningKeys::empty()))
                    .await
            });
            let range = h(FIRST)..h(FIRST + self.blocks.len() as u32);
            let range = ScanRange::from_parts(range, ScanPriority::Historic);
            let context = ScanContext::load(wallet).expect("reads the wallet");
            let fetched = fetch_range(self.clone(), &range, &decryptor, None)
                .await
                .expect("fetches the blocks");
            scan_fetched(&params, fetched, context)
                .await
                .expect("scans the blocks")
        }
    }

    fn read_block(raw: &[u8]) -> Block {
        Block::read(raw, &consensus::Network::MainNetwork).expect("the block is valid")
    }

    /// The raw bytes of a v1 transaction that spends `prevouts` and has one P2PKH output.
    fn v1_tx(prevouts: &[OutPoint], script_sig: &[u8], recipient: &[u8; 20]) -> Vec<u8> {
        let mut raw = vec![1, 0, 0, 0];
        raw.push(u8::try_from(prevouts.len()).unwrap());
        for prevout in prevouts {
            raw.extend_from_slice(prevout.hash());
            raw.extend_from_slice(&prevout.n().to_le_bytes());
            raw.extend_from_slice(script_sig);
            raw.extend_from_slice(&u32::MAX.to_le_bytes());
        }
        raw.push(1);
        raw.extend_from_slice(&100_000u64.to_le_bytes());
        raw.extend_from_slice(&[25, 0x76, 0xa9, 20]); // DUP HASH160 <hash>
        raw.extend_from_slice(recipient);
        raw.extend_from_slice(&[0x88, 0xac]); // EQUALVERIFY CHECKSIG
        raw.extend_from_slice(&0u32.to_le_bytes()); // lock time
        raw
    }

    /// The output of a transaction from [`v1_tx`].
    fn output_of(raw: &[u8]) -> OutPoint {
        let tx = Transaction::read(raw, BranchId::Sprout).expect("the transaction is valid");
        OutPoint::new(tx.txid().into(), 0)
    }

    /// Creates a wallet that has a coin from before [`FIRST`]. Returns the hash in the address
    /// of the wallet, and the coin.
    async fn wallet_with_coin(datadir: &tempfile::TempDir) -> (DbHandle, [u8; 20], OutPoint) {
        crate::i18n::load_languages(&[]);
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config).await.expect("creates the wallet");
        let mut wallet = database.handle().await.expect("opens the wallet");
        let birthday = ChainState::empty(h(FIRST - 100), BlockHash([0; 32]));
        let (account, _) = wallet
            .create_account(
                "test",
                &SecretVec::new(vec![0; 32]),
                &AccountBirthday::from_parts(birthday, None),
                None,
            )
            .expect("creates an account");
        wallet
            .update_chain_tip(h(FIRST + 10))
            .expect("sets the tip");
        let address = wallet
            .get_transparent_receivers(account, false, false)
            .expect("reads the addresses")
            .into_keys()
            .find_map(|receiver| match receiver.legacy() {
                Some(TransparentAddress::PublicKeyHash(hash)) => Some(*hash),
                _ => None,
            })
            .expect("the account has a P2PKH address");
        let raw = v1_tx(&[OutPoint::new([9; 32], 0)], &[0], &address);
        let tx = Transaction::read(raw.as_slice(), BranchId::Sprout).expect("is valid");
        let params = *wallet.params();
        decrypt_and_store_transaction(&params, wallet.as_mut(), &tx, Some(h(FIRST - 10)))
            .expect("stores the transaction");
        (wallet, address, output_of(&raw))
    }

    /// A block can spend an output from before the range and an output from the range. The scan
    /// must find both spends, also if they are in different transactions.
    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the test stands in for the recovery task, which retains its pooled \
                  connection; nothing else uses this pool"
    )]
    async fn old_and_new_outputs_spent_in_one_block_are_found() {
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let (wallet, address, old) = wallet_with_coin(&datadir).await;
        let receive = v1_tx(&[OutPoint::new([8; 32], 0)], &[0], &address);
        let new = output_of(&receive);
        let spend_old = v1_tx(std::slice::from_ref(&old), &[0], &[0xee; 20]);
        let spend_new = v1_tx(std::slice::from_ref(&new), &[0], &[0xdd; 20]);
        let view = TestView::new(&[&[&receive], &[&spend_old, &spend_new]]);

        let (scanned, context) = view.scan(&wallet).await;

        let spent = scanned
            .scanned
            .expect("has blocks")
            .blocks
            .iter()
            .flat_map(|block| block.transactions())
            .flat_map(|tx| tx.transparent_spends())
            .map(|spend| spend.outpoint().clone())
            .collect::<HashSet<_>>();
        assert_eq!(spent, HashSet::from([old, new]));
        assert!(context.spend_ids.transparent().is_empty());
    }

    /// The wallet does not own what it pays to others. A spend of such an output must not cause
    /// a second scan.
    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the test stands in for the recovery task, which retains its pooled \
                  connection; nothing else uses this pool"
    )]
    async fn spend_of_an_external_output_is_not_scanned_again() {
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let (wallet, _, old) = wallet_with_coin(&datadir).await;
        let pay = v1_tx(&[old], &[0], &[0xee; 20]);
        let spend_by_other = v1_tx(&[output_of(&pay)], &[0], &[0xdd; 20]);
        let view = TestView::new(&[&[&pay], &[&spend_by_other]]);

        view.scan(&wallet).await;

        assert_eq!(view.reads.load(Ordering::SeqCst), 2);
    }

    /// The blocks must not be stored if the wallet got an account after the scan started. The
    /// scan did not use the keys of that account.
    #[tokio::test(flavor = "multi_thread")]
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "the test stands in for the recovery task, which retains its pooled \
                  connection; nothing else uses this pool"
    )]
    async fn outdated_scan_is_not_stored() {
        let datadir = tempfile::tempdir().expect("creates temporary data directory");
        let (mut wallet, address, _) = wallet_with_coin(&datadir).await;
        let receive = v1_tx(&[OutPoint::new([8; 32], 0)], &[0], &address);
        let view = TestView::new(&[&[&receive]]);
        let is_stored = |wallet: &DbConnection| {
            wallet
                .block_metadata(h(FIRST))
                .expect("reads the wallet")
                .is_some()
        };

        let (outdated, _) = view.scan(&wallet).await;
        let birthday = ChainState::empty(h(FIRST - 100), BlockHash([0; 32]));
        wallet
            .create_account(
                "new",
                &SecretVec::new(vec![1; 32]),
                &AccountBirthday::from_parts(birthday, None),
                None,
            )
            .expect("creates an account");
        let outcome = outdated.store(&mut wallet).expect("reads the wallet");
        assert_eq!(outcome, StoreOutcome::Outdated);
        assert!(!is_stored(&wallet));

        let (current, _) = view.scan(&wallet).await;
        let outcome = current.store(&mut wallet).expect("stores the block");
        assert_eq!(outcome, StoreOutcome::Stored(ControlFlow::Continue(())));
        assert!(is_stored(&wallet));
    }

    impl ChainView for TestView {
        async fn get_block(&self, height: BlockHeight) -> Result<Option<Block>, ChainError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let index = u32::from(height).checked_sub(FIRST).map(|i| i as usize);
            Ok(index
                .and_then(|i| self.blocks.get(i))
                .map(|raw| read_block(raw)))
        }

        async fn tree_state_as_of(
            &self,
            height: BlockHeight,
        ) -> Result<Option<ChainState>, ChainError> {
            Ok(Some(ChainState::empty(height, BlockHash([0; 32]))))
        }

        fn stream_blocks(
            &self,
            range: &Range<BlockHeight>,
        ) -> BoxStream<'_, Result<Block, ChainError>> {
            stream_blocks_ahead(self, range.clone())
        }

        async fn tip(&self) -> Result<ChainBlock, ChainError> {
            unimplemented!("not used by the scan")
        }

        async fn find_fork_point(
            &self,
            _: &BlockLocator,
        ) -> Result<Option<ChainBlock>, ChainError> {
            unimplemented!("not used by the scan")
        }

        async fn get_block_header(
            &self,
            _: BlockHeight,
        ) -> Result<Option<BlockHeader>, ChainError> {
            unimplemented!("not used by the scan")
        }

        fn stream_blocks_to_tip(&self, _: BlockHeight) -> BoxStream<'_, Result<Block, ChainError>> {
            unimplemented!("not used by the scan")
        }

        async fn get_mempool_stream(
            &self,
        ) -> Result<Option<BoxStream<'_, Result<Transaction, ChainError>>>, ChainError> {
            unimplemented!("not used by the scan")
        }

        async fn get_transaction(&self, _: TxId) -> Result<Option<ChainTx>, ChainError> {
            unimplemented!("not used by the scan")
        }

        async fn get_transaction_status(&self, _: TxId) -> Result<TransactionStatus, ChainError> {
            unimplemented!("not used by the scan")
        }

        #[cfg(feature = "spend-index")]
        async fn outpoint_spend_status(&self, _: &OutPoint) -> Result<SpendStatus, ChainError> {
            unimplemented!("not used by the scan")
        }

        #[cfg(not(feature = "spend-index"))]
        async fn get_address_unspent_outpoints(
            &self,
            _: &TransparentAddress,
        ) -> Result<Vec<(TxId, u32)>, ChainError> {
            unimplemented!("not used by the scan")
        }

        #[cfg(not(feature = "spend-index"))]
        async fn get_address_tx_ids(
            &self,
            _: &TransparentAddress,
            _: Range<BlockHeight>,
        ) -> Result<Vec<TxId>, ChainError> {
            unimplemented!("not used by the scan")
        }

        #[cfg(all(zallet_build = "wallet", feature = "zcashd-import"))]
        async fn block_height(&self, _: &BlockHash) -> Result<Option<BlockHeight>, ChainError> {
            unimplemented!("not used by the scan")
        }
    }
}
