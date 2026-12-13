use std::fmt;

use shardtree::error::ShardTreeError;
use zcash_client_backend::{data_api::PutBlocksError, scanning::ScanError};
use zcash_client_sqlite::error::SqliteClientError;
use zcash_protocol::consensus::BlockHeight;

use crate::components::chain::ChainError;

#[derive(Debug)]
pub(crate) enum SyncError {
    BatchDecryptorUnavailable,
    Chain(ChainError),
    Scan(ScanError),
    Tree(Box<ShardTreeError<zcash_client_sqlite::wallet::commitment_tree::Error>>),
    Other(Box<SqliteClientError>),
    /// The wallet's recorded chain history diverges from the backend's best chain below the
    /// wallet's birthday, so no common block can be found to rewind to. Syncing cannot
    /// safely continue.
    WalletDivergedBelowBirthday {
        birthday: BlockHeight,
    },
    /// The wallet's note commitment tree disagrees with the chain's, and rolling the wallet
    /// back to progressively older checkpoints did not resolve it.
    ///
    /// Automatic recovery is bounded so that a misdiagnosis cannot walk the wallet back to
    /// its birthday one attempt at a time; past that bound it is a judgement call for the
    /// operator, who may know something we do not (a bad validator, a restored backup).
    WalletTreeDiverged {
        /// The wallet tip at which the divergence was first observed.
        observed_at: BlockHeight,
        /// The height the wallet had been rolled back to when recovery gave up.
        rolled_back_to: BlockHeight,
        /// The wallet's birthday, the floor for any manual rewind.
        birthday: BlockHeight,
    },
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::BatchDecryptorUnavailable => write!(f, "The batch decryptor has shut down"),
            SyncError::Chain(e) => write!(f, "{e:?}"),
            SyncError::Scan(e) => write!(f, "{e}"),
            SyncError::Tree(e) => write!(f, "{e}"),
            SyncError::Other(e) => write!(f, "{e}"),
            SyncError::WalletDivergedBelowBirthday { birthday } => write!(
                f,
                "the wallet's chain history diverges from the best chain below its birthday \
                 (height {birthday}); cannot continue syncing",
            ),
            SyncError::WalletTreeDiverged {
                observed_at,
                rolled_back_to,
                birthday,
            } => write!(
                f,
                "the wallet's note commitment tree diverges from the chain's (first seen at \
                 height {observed_at}); rolling back as far as {rolled_back_to} did not \
                 resolve it. Rewind the wallet further and let it rescan, with \
                 `zallet repair truncate-wallet <height>` for a height between {birthday} \
                 and {rolled_back_to}",
            ),
        }
    }
}

impl std::error::Error for SyncError {}

impl From<ShardTreeError<zcash_client_sqlite::wallet::commitment_tree::Error>> for SyncError {
    fn from(e: ShardTreeError<zcash_client_sqlite::wallet::commitment_tree::Error>) -> Self {
        Self::Tree(Box::new(e))
    }
}

impl From<SqliteClientError> for SyncError {
    fn from(e: SqliteClientError) -> Self {
        Self::Other(Box::new(e))
    }
}

/// `put_blocks` reports a batch that conflicts with stored chain state as a continuity
/// error, where it used to report a [`SqliteClientError`]. A block hash mismatch is mapped
/// back to [`SqliteClientError::BlockConflict`], so that it reaches the same fork-point
/// search as before; a note commitment tree conflict is kept as a scan error, which
/// `is_tree_divergence` routes to tree recovery.
impl From<PutBlocksError<SqliteClientError>> for SyncError {
    fn from(e: PutBlocksError<SqliteClientError>) -> Self {
        match e {
            PutBlocksError::Continuity(ScanError::BlockHashMismatch { at_height, .. }) => {
                SqliteClientError::BlockConflict(at_height).into()
            }
            PutBlocksError::Continuity(e) => Self::Scan(e),
            PutBlocksError::Wallet(e) => e.into(),
            // `PutBlocksError` is non-exhaustive.
            e => Self::Other(Box::new(SqliteClientError::Io(std::io::Error::other(
                e.to_string(),
            )))),
        }
    }
}
