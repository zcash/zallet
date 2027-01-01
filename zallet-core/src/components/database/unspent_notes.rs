//! A fast list of the unspent notes in the wallet.
//!
//! `InputSource::select_unspent_notes` rebuilds each note, because a caller can then spend it.
//! That takes most of the time of `z_listunspent`. This module reads only the values that the
//! list shows. It repeats the rules by which `zcash_client_sqlite` 0.24.0 decides that a note is
//! unspent. The tests compare the two results.
//!
//! Remove this module when `zcash_client_sqlite` has a function that replaces it. See
//! <https://github.com/zcash/librustzcash/issues/3932>.

use std::collections::{HashMap, HashSet, hash_map::Entry};

use rusqlite::{Row, named_params};
use zcash_client_backend::data_api::wallet::TargetHeight;
use zcash_client_sqlite::{AccountUuid, error::SqliteClientError};
use zcash_keys::keys::UnifiedFullViewingKey;
use zcash_primitives::transaction::fees::zip317;
use zcash_protocol::{
    ShieldedPool, TxId,
    consensus::{self, BlockHeight, BranchId},
    memo::{Memo, MemoBytes},
    value::Zatoshis,
};
use zip32::Scope;

use super::DbConnection;
use crate::network::Network;

/// The address that received a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteRecipient {
    Sapling(sapling::PaymentAddress),
    /// The address of an Orchard or an Ironwood note.
    Orchard(orchard::Address),
}

/// The values of an unspent note that the wallet database stores.
#[derive(Clone, Debug)]
pub(crate) struct UnspentNote {
    pub(crate) txid: TxId,
    /// The index of the note among the outputs or actions of its bundle.
    pub(crate) output_index: u16,
    pub(crate) value: Zatoshis,
    pub(crate) recipient: NoteRecipient,
    pub(crate) key_scope: Scope,
    /// The height that `WalletRead::get_tx_height` returns, which is never above the chain tip.
    pub(crate) mined_height: Option<BlockHeight>,
    memo: Option<Vec<u8>>,
}

impl UnspentNote {
    /// Decodes the memo, with the same result as `WalletRead::get_memo`.
    pub(crate) fn memo(&self) -> Result<Option<Memo>, SqliteClientError> {
        self.memo
            .as_ref()
            .map(|bytes| MemoBytes::from_bytes(bytes).and_then(Memo::try_from))
            .transpose()
            .map_err(SqliteClientError::from)
    }
}

/// What decides if a transaction can still have an effect.
struct Lifetime {
    mined_height: Option<u32>,
    expiry_height: Option<u32>,
    /// Read only if the other heights do not decide, because SQLite must read past the raw
    /// transaction to get it.
    min_observed_height: Option<u32>,
}

/// Selects the columns of a [`Lifetime`] from the `transactions` row `$t`.
macro_rules! lifetime_columns {
    ($t:literal) => {
        concat!(
            $t,
            ".mined_height, ",
            $t,
            ".expiry_height, CASE WHEN ",
            $t,
            ".expiry_height IS NULL AND IFNULL(",
            $t,
            ".mined_height >= :target_height, 1) THEN ",
            $t,
            ".min_observed_height END"
        )
    };
}

impl Lifetime {
    /// Reads the columns of [`lifetime_columns`], which start at `first`.
    fn read(row: &Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            mined_height: row.get(first)?,
            expiry_height: row.get(first + 1)?,
            min_observed_height: row.get(first + 2)?,
        })
    }

    /// Returns whether the transaction is mined below `target_height`, or can still be mined at
    /// it.
    fn is_unexpired(&self, params: &Network, target_height: u32) -> bool {
        self.mined_height
            .is_some_and(|height| height < target_height)
            || match self.expiry_height {
                Some(0) => true, // does not expire
                Some(expiry_height) => expiry_height >= target_height,
                None => self.min_observed_height.is_some_and(|height| {
                    let branch = BranchId::for_height(params, BlockHeight::from_u32(height));
                    height + consensus::default_tx_expiry_delta(branch) >= target_height
                }),
            }
    }
}

/// The code of a pool in the `sent_notes` table, the prefix of the names of its tables, and the
/// name of the column with the output index.
fn pool_schema(pool: ShieldedPool) -> (i64, &'static str, &'static str) {
    match pool {
        ShieldedPool::Sapling => (2, "sapling", "output_index"),
        ShieldedPool::Orchard => (3, "orchard", "action_index"),
        ShieldedPool::Ironwood => (4, "ironwood", "action_index"),
    }
}

impl DbConnection {
    /// Lists the notes of `account` in `pool` that `InputSource::select_unspent_notes` returns
    /// for no exclusions and `LockFilter::Unfiltered`, in the same order.
    pub(crate) fn unspent_notes(
        &self,
        account: AccountUuid,
        ufvk: &UnifiedFullViewingKey,
        pool: ShieldedPool,
        target_height: TargetHeight,
    ) -> Result<Vec<UnspentNote>, SqliteClientError> {
        let (pool_code, prefix, index_column) = pool_schema(pool);
        let marginal_fee = zip317::marginal_fee(self.params(), target_height.into());
        let target_height = u32::from(target_height);

        self.with_raw(|conn, params| {
            // All the queries must see the same state of the wallet.
            let tx = conn.unchecked_transaction()?;

            // The end of a scan range is exclusive.
            let chain_tip = tx
                .query_row("SELECT MAX(block_range_end) FROM scan_queue", [], |row| {
                    row.get::<_, Option<u32>>(0)
                })?
                .ok_or(SqliteClientError::ChainHeightUnknown)?
                .saturating_sub(1);

            let mut spends = tx.prepare_cached(&format!(
                "SELECT s.{prefix}_received_note_id, {}
                 FROM accounts a
                 JOIN {prefix}_received_notes rn ON rn.account_id = a.id
                 JOIN {prefix}_received_note_spends s ON s.{prefix}_received_note_id = rn.id
                 JOIN transactions t ON t.id_tx = s.transaction_id
                 WHERE a.uuid = :account",
                lifetime_columns!("t"),
            ))?;
            let mut rows = spends.query(named_params![
                ":target_height": target_height,
                ":account": account.expose_uuid(),
            ])?;
            let mut spent = HashSet::<i64>::new();
            while let Some(row) = rows.next()? {
                if Lifetime::read(row, 1)?.is_unexpired(params, target_height) {
                    spent.insert(row.get(0)?);
                }
            }

            let mut received = tx.prepare_cached(&format!(
                "SELECT rn.id, {}, t.txid, rn.{index_column}, rn.value, rn.diversifier,
                        rn.recipient_key_scope, IFNULL(sn.memo, rn.memo)
                 FROM {prefix}_received_notes rn
                 JOIN accounts a ON a.id = rn.account_id
                 JOIN transactions t ON t.id_tx = rn.transaction_id
                 LEFT JOIN sent_notes sn
                    ON sn.transaction_id = rn.transaction_id
                    AND sn.output_pool = :pool_code
                    AND sn.output_index = rn.{index_column}
                 WHERE a.uuid = :account
                 AND rn.value > :marginal_fee
                 AND rn.recipient_key_scope IS NOT NULL
                 AND rn.nf IS NOT NULL
                 ORDER BY rn.id",
                lifetime_columns!("t"),
            ))?;
            let mut rows = received.query(named_params![
                ":target_height": target_height,
                ":pool_code": pool_code,
                ":account": account.expose_uuid(),
                ":marginal_fee": u64::from(marginal_fee),
            ])?;

            // Most wallets receive many notes at few addresses.
            let mut recipients = HashMap::<(Scope, [u8; 11]), NoteRecipient>::new();
            let mut notes = vec![];
            while let Some(row) = rows.next()? {
                let lifetime = Lifetime::read(row, 1)?;
                if spent.contains(&row.get(0)?) || !lifetime.is_unexpired(params, target_height) {
                    continue;
                }
                let key_scope = match row.get::<_, i64>(8)? {
                    0 => Scope::External,
                    1 => Scope::Internal,
                    code => {
                        return Err(SqliteClientError::CorruptedData(format!(
                            "Invalid key scope code {code}"
                        )));
                    }
                };
                let diversifier = row.get(7)?;
                let recipient = match recipients.entry((key_scope, diversifier)) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        *entry.insert(note_recipient(ufvk, pool, key_scope, diversifier)?)
                    }
                };
                notes.push(UnspentNote {
                    txid: TxId::from_bytes(row.get(4)?),
                    output_index: row.get(5)?,
                    value: Zatoshis::from_nonnegative_i64(row.get(6)?)?,
                    recipient,
                    key_scope,
                    mined_height: lifetime
                        .mined_height
                        .filter(|height| *height <= chain_tip)
                        .map(BlockHeight::from_u32),
                    memo: row.get(9)?,
                });
            }
            Ok(notes)
        })
    }
}

/// Derives the address in `pool` at which the account of `ufvk` received a note.
fn note_recipient(
    ufvk: &UnifiedFullViewingKey,
    pool: ShieldedPool,
    key_scope: Scope,
    diversifier: [u8; 11],
) -> Result<NoteRecipient, SqliteClientError> {
    match pool {
        ShieldedPool::Sapling => ufvk
            .sapling()
            .and_then(|dfvk| {
                dfvk.to_ivk(key_scope)
                    .to_payment_address(sapling::Diversifier(diversifier))
            })
            .map(NoteRecipient::Sapling),
        ShieldedPool::Orchard | ShieldedPool::Ironwood => ufvk
            .orchard()
            .map(|fvk| {
                fvk.to_ivk(key_scope)
                    .address(orchard::keys::Diversifier::from_bytes(diversifier))
            })
            .map(NoteRecipient::Orchard),
    }
    .ok_or_else(|| SqliteClientError::CorruptedData("Diversifier invalid.".to_owned()))
}

#[cfg(test)]
mod tests {
    use secrecy::SecretVec;
    use zcash_client_backend::{
        data_api::{
            Account as _, AccountBirthday, InputSource as _, WalletRead as _, WalletWrite as _,
            chain::ChainState, wallet::input_selection::LockFilter,
        },
        wallet::{NoteId, ReceivedNote},
    };
    use zcash_primitives::block::BlockHash;

    use super::*;
    use crate::{components::database::Database, config::ZalletConfig};

    /// The chain tip. Ironwood is active at this height on Mainnet.
    const TIP: u32 = 3_600_000;

    /// The mined height, the expiry height, and the first observed height of a transaction.
    type Heights = (Option<u32>, Option<u32>, u32);

    /// Each way in which a transaction can be mined, pending, or expired.
    const LIFETIMES: [Heights; 9] = [
        (Some(TIP - 10), Some(TIP), TIP - 10),
        // Mined above the chain tip, for example after the tip went down.
        (Some(TIP + 1), None, TIP),
        (Some(TIP), None, TIP),
        (None, Some(TIP + 20), TIP),
        (None, Some(TIP + 1), TIP),
        (None, Some(TIP), TIP - 40),
        (None, Some(0), TIP - 1000),
        (None, None, TIP),
        (None, None, TIP - 1000),
    ];

    struct Rows<'a> {
        conn: &'a rusqlite::Connection,
        next: u32,
    }

    impl Rows<'_> {
        /// Makes 32 bytes that differ for each call, and that are a valid field element.
        fn unique(&mut self) -> [u8; 32] {
            self.next += 1;
            let mut bytes = [0; 32];
            bytes[..4].copy_from_slice(&self.next.to_le_bytes());
            bytes
        }

        fn transaction(&mut self, (mined, expiry, observed): Heights) -> i64 {
            let txid = self.unique();
            self.conn
                .execute(
                    "INSERT INTO transactions
                        (txid, mined_height, expiry_height, min_observed_height)
                     VALUES (?, ?, ?, ?)",
                    (txid, mined, expiry, observed),
                )
                .unwrap();
            self.conn.last_insert_rowid()
        }

        fn note(
            &mut self,
            pool: ShieldedPool,
            created: Heights,
            value: u64,
            scope: Option<i64>,
            diversifier: [u8; 11],
            has_nullifier: bool,
        ) -> i64 {
            let (_, prefix, index_column) = pool_schema(pool);
            let transaction = self.transaction(created);
            let nullifier = self.unique();
            let randomness = self.unique();
            // A valid memo for some notes, and an invalid one never.
            let memo = self.next.is_multiple_of(2).then(|| b"memo".to_vec());
            let (columns, values) = match pool {
                ShieldedPool::Sapling => ("rcm", "?8"),
                ShieldedPool::Orchard => ("rho, rseed, note_version", "?8, ?8, 2"),
                ShieldedPool::Ironwood => ("rho, rseed, note_version", "?8, ?8, 3"),
            };
            self.conn
                .execute(
                    &format!(
                        "INSERT INTO {prefix}_received_notes
                            (transaction_id, {index_column}, account_id, diversifier, value,
                             recipient_key_scope, nf, is_change, memo,
                             commitment_tree_position, {columns})
                         VALUES (?1, ?2, (SELECT MIN(id) FROM accounts), ?3, ?4, ?5, ?6, 0, ?7,
                             ?1, {values})"
                    ),
                    (
                        transaction,
                        self.next % 5,
                        diversifier,
                        value,
                        scope,
                        has_nullifier.then_some(nullifier),
                        memo,
                        randomness,
                    ),
                )
                .unwrap();
            self.conn.last_insert_rowid()
        }

        fn spend(&mut self, pool: ShieldedPool, note: i64, spent: Heights) {
            let (_, prefix, _) = pool_schema(pool);
            let transaction = self.transaction(spent);
            self.conn
                .execute(
                    &format!(
                        "INSERT INTO {prefix}_received_note_spends
                            ({prefix}_received_note_id, transaction_id) VALUES (?, ?)"
                    ),
                    (note, transaction),
                )
                .unwrap();
        }
    }

    /// The list must have the notes that `zcash_client_sqlite` selects, with equal values, for
    /// each combination of what can make a note spent, expired, or ineligible.
    #[tokio::test(flavor = "multi_thread")]
    async fn list_matches_select_unspent_notes() {
        crate::i18n::load_languages(&[]);
        let datadir = tempfile::tempdir().unwrap();
        let config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            ..Default::default()
        };
        let database = Database::open(&config).await.unwrap();
        let mut wallet = database.handle().await.unwrap();
        let birthday = ChainState::empty(BlockHeight::from_u32(TIP - 100), BlockHash([0; 32]));
        let (account, _) = wallet
            .create_account(
                "test",
                &SecretVec::new(vec![0; 32]),
                &AccountBirthday::from_parts(birthday, None),
                None,
            )
            .unwrap();
        wallet.update_chain_tip(BlockHeight::from_u32(TIP)).unwrap();
        let ufvk = wallet
            .get_account(account)
            .unwrap()
            .and_then(|account| account.ufvk().cloned())
            .unwrap();
        // Find diversifiers that are valid for Sapling. Orchard accepts all of them.
        let diversifiers = (0u8..)
            .map(|i| [i; 11])
            .filter(|d| note_recipient(&ufvk, ShieldedPool::Sapling, Scope::External, *d).is_ok())
            .filter(|d| note_recipient(&ufvk, ShieldedPool::Sapling, Scope::Internal, *d).is_ok())
            .take(2)
            .collect::<Vec<_>>();

        let pools = [
            ShieldedPool::Sapling,
            ShieldedPool::Orchard,
            ShieldedPool::Ironwood,
        ];
        wallet.with_raw_mut(|conn, _| {
            let mut rows = Rows { conn, next: 0 };
            for pool in pools {
                for created in LIFETIMES {
                    rows.note(pool, created, 50_000, Some(0), diversifiers[0], true);
                    for spent in LIFETIMES {
                        let note = rows.note(pool, created, 60_000, Some(1), diversifiers[1], true);
                        rows.spend(pool, note, spent);
                    }
                }
                let mined = LIFETIMES[0];
                // An expired spend and a mined one.
                let note = rows.note(pool, mined, 70_000, Some(0), diversifiers[1], true);
                rows.spend(pool, note, LIFETIMES[8]);
                rows.spend(pool, note, mined);
                for value in [0, 1, 999, 1_000, 1_001, 4_999, 5_000, 5_001] {
                    rows.note(pool, mined, value, Some(0), diversifiers[0], true);
                }
                rows.note(pool, mined, 80_000, None, diversifiers[0], true);
                rows.note(pool, mined, 90_000, Some(0), diversifiers[0], false);
            }
        });

        for target in [TIP - 9, TIP, TIP + 1, TIP + 2, TIP + 30] {
            let target_height = TargetHeight::from(BlockHeight::from_u32(target));
            let selected = wallet
                .select_unspent_notes(account, &pools, target_height, &[], LockFilter::Unfiltered)
                .unwrap();
            for pool in pools {
                let values = |id: NoteId, value, recipient, scope| {
                    (
                        id,
                        value,
                        recipient,
                        scope,
                        wallet.get_tx_height(*id.txid()).unwrap(),
                        wallet.get_memo(id).unwrap(),
                    )
                };
                fn id<R, N>(pool: ShieldedPool, note: &ReceivedNote<R, N>) -> NoteId {
                    NoteId::new(*note.txid(), pool, note.output_index())
                }
                let orchard = |note: &ReceivedNote<_, orchard::note::Note>| {
                    values(
                        id(pool, note),
                        note.note().value().inner(),
                        NoteRecipient::Orchard(note.note().recipient()),
                        note.spending_key_scope(),
                    )
                };
                let expected = match pool {
                    ShieldedPool::Sapling => selected
                        .sapling()
                        .iter()
                        .map(|note| {
                            values(
                                id(pool, note),
                                note.note().value().inner(),
                                NoteRecipient::Sapling(note.note().recipient()),
                                note.spending_key_scope(),
                            )
                        })
                        .collect::<Vec<_>>(),
                    ShieldedPool::Orchard => selected.orchard().iter().map(orchard).collect(),
                    ShieldedPool::Ironwood => selected.ironwood().iter().map(orchard).collect(),
                };
                let listed = wallet
                    .unspent_notes(account, &ufvk, pool, target_height)
                    .unwrap()
                    .into_iter()
                    .map(|note| {
                        (
                            NoteId::new(note.txid, pool, note.output_index),
                            u64::from(note.value),
                            note.recipient,
                            note.key_scope,
                            note.mined_height,
                            note.memo().unwrap(),
                        )
                    })
                    .collect::<Vec<_>>();
                assert!(!expected.is_empty());
                assert_eq!(listed, expected, "{pool:?} at target height {target}");
            }
        }
    }
}
