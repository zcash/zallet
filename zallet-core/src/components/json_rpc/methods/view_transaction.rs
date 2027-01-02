use std::collections::BTreeMap;

use documented::Documented;
use jsonrpsee::core::RpcResult;
use orchard::note_encryption::{
    DomainVersion, IronwoodVersion, NoteEncryptionDomain, OrchardVersion,
};
use rusqlite::{OptionalExtension, named_params};
use schemars::JsonSchema;
use serde::Serialize;
use transparent::bundle::TxOut;
use zcash_address::{
    ToAddress, ZcashAddress,
    unified::{self, Encoding},
};
use zcash_client_backend::data_api::{Account as _, WalletRead};
use zcash_client_sqlite::{AccountUuid, error::SqliteClientError};
use zcash_keys::address::{Address, TransparentReceiver};
use zcash_keys::encoding::AddressCodec;
use zcash_keys::keys::transparent::{TransparentKeyScope, pq::output_receiver};
use zcash_note_encryption::{try_note_decryption, try_output_recovery_with_ovk};
use zcash_primitives::{block::Block, transaction::coinbase::is_coinbase};
use zcash_protocol::{
    ShieldedPool, TxId,
    consensus::{BlockHeight, Parameters},
    memo::Memo,
    value::{BalanceError, ZatBalance, Zatoshis},
};

use crate::components::{
    chain::{Chain, ChainError, ChainView},
    database::{Database, DbConnection},
    json_rpc::{
        server::LegacyCode,
        utils::{JsonZec, parse_txid, value_from_zatoshis, wallet_handle},
    },
};

#[cfg(zallet_build = "wallet")]
use {
    crate::components::{
        json_rpc::utils::{JsonZecBalance, value_from_zat_balance},
        keystore::KeyStore,
    },
    secrecy::ExposeSecret,
    zcash_spec::PrfExpand,
};

const POOL_TRANSPARENT: &str = "transparent";
const POOL_SAPLING: &str = "sapling";
const POOL_ORCHARD: &str = "orchard";
const POOL_IRONWOOD: &str = "ironwood";

/// The number of blocks within expiry height when a tx is considered to be expiring soon.
const TX_EXPIRING_SOON_THRESHOLD: u32 = 3;

/// Response to a `z_viewtransaction` RPC request.
pub(crate) type Response = RpcResult<ResultType>;
pub(crate) type ResultType = Transaction;

/// Detailed information about an in-wallet transaction.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
pub(crate) struct Transaction {
    /// The transaction ID.
    txid: String,

    /// The transaction status.
    ///
    /// One of 'mined', 'waiting', 'expiringsoon' or 'expired'.
    status: &'static str,

    /// The number of confirmations.
    ///
    /// - A positive value is the number of blocks that have been mined including the
    ///   transaction in the chain. For example, 1 confirmation means the transaction is
    ///   in the block currently at the chain tip.
    /// - 0 means the transaction is in the mempool. If `asOfHeight` was set, this case
    ///   will not occur.
    /// - -1 means the transaction cannot be mined.
    confirmations: i64,

    /// The hash of the main chain block that this transaction is mined in.
    ///
    /// Omitted if this transaction is not mined within a block in the current best chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    blockhash: Option<String>,

    /// The index of the transaction within its block's `vtx` field.
    ///
    /// Omitted if this transaction is not mined within a block in the current best chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    blockindex: Option<u32>,

    /// The time in seconds since epoch (1 Jan 1970 GMT) that the main chain block
    /// containing this transaction was mined.
    ///
    /// Omitted if this transaction is not mined within a block in the current best chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    blocktime: Option<u64>,

    /// The transaction version.
    version: u32,

    /// The greatest height at which this transaction can be mined, or 0 if this
    /// transaction does not expire.
    expiryheight: u64,

    /// The fee paid by the transaction.
    ///
    /// Omitted if this is a coinbase transaction, or if the fee cannot be determined
    /// because one or more transparent inputs of the transaction cannot be found.
    #[serde(skip_serializing_if = "Option::is_none")]
    fee: Option<JsonZec>,

    /// Set to `true` if this is a coinbase transaction, omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    generated: Option<bool>,

    /// The inputs to the transaction that the wallet is capable of viewing.
    spends: Vec<Spend>,

    /// The outputs of the transaction that the wallet is capable of viewing.
    outputs: Vec<Output>,

    /// A map from an involved account's UUID to the effects of this transaction on it.
    #[cfg(zallet_build = "wallet")]
    accounts: BTreeMap<String, AccountEffect>,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
struct Spend {
    /// The value pool.
    ///
    /// One of `["transparent", "sapling", "orchard", "ironwood"]`.
    pool: &'static str,

    /// (transparent) the index of the spend within `vin`.
    #[serde(rename = "tIn")]
    #[serde(skip_serializing_if = "Option::is_none")]
    t_in: Option<u16>,

    /// (sapling) the index of the spend within `vShieldedSpend`.
    #[serde(skip_serializing_if = "Option::is_none")]
    spend: Option<u16>,

    /// (orchard) the index of the action within orchard bundle.
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<u16>,

    /// The id for the transaction this note was created in.
    #[serde(rename = "txidPrev")]
    txid_prev: String,

    /// (transparent) the index of the corresponding output within the previous
    /// transaction's `vout`.
    #[serde(rename = "tOutPrev")]
    #[serde(skip_serializing_if = "Option::is_none")]
    t_out_prev: Option<u32>,

    /// (sapling) the index of the corresponding output within the previous transaction's
    /// `vShieldedOutput`.
    #[serde(rename = "outputPrev")]
    #[serde(skip_serializing_if = "Option::is_none")]
    output_prev: Option<u16>,

    /// (orchard) the index of the corresponding action within the previous transaction's
    /// Orchard bundle.
    #[serde(rename = "actionPrev")]
    #[serde(skip_serializing_if = "Option::is_none")]
    action_prev: Option<u16>,

    /// The UUID of the Zallet account that received the corresponding output.
    ///
    /// Omitted if the output is not for an account in the wallet (which always means that
    /// `pool` is `"transparent"`; external shielded spends are never included because
    /// they are unviewable).
    #[serde(skip_serializing_if = "Option::is_none")]
    account_uuid: Option<String>,

    /// The Zcash address involved in the transaction.
    ///
    /// Omitted if this note was received on an account-internal address (e.g. change
    /// notes).
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,

    /// The amount in ZEC.
    value: JsonZec,

    /// The amount in zatoshis.
    #[serde(rename = "valueZat")]
    value_zat: u64,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
struct Output {
    /// The value pool.
    ///
    /// One of `["transparent", "sapling", "orchard", "ironwood"]`.
    pool: &'static str,

    /// (transparent) the index of the output among the transparent outputs.
    ///
    /// P2PKH and P2SH outputs are numbered first, then post-quantum outputs, which is the
    /// index an outpoint uses to refer to the output.
    #[serde(rename = "tOut")]
    #[serde(skip_serializing_if = "Option::is_none")]
    t_out: Option<u16>,

    /// (sapling) the index of the output within the `vShieldedOutput`.
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<u16>,

    /// (orchard) the index of the action within the orchard bundle.
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<u16>,

    /// The UUID of the Zallet account that received the output.
    ///
    /// Omitted if the output is not for an account in the wallet (`outgoing != false`).
    #[serde(skip_serializing_if = "Option::is_none")]
    account_uuid: Option<String>,

    /// The Zcash address that received the output.
    ///
    /// Omitted if this output was received on an account-internal address (e.g. change outputs),
    /// or is a transparent output to a script that is not either P2PKH or P2SH (and thus doesn't
    /// have an address encoding). A post-quantum transparent output is reported as the unified
    /// address that holds only its post-quantum P2SH receiver.
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,

    /// Whether or not the output is outgoing from this wallet.
    ///
    /// - `true` if the output is not for an account in the wallet, and the transaction
    ///   was funded by the wallet.
    /// - `false` if the output is for an account in the wallet.
    ///
    /// Omitted if the output is not for an account in the wallet, and the transaction was
    /// not funded by the wallet.
    outgoing: Option<bool>,

    /// `true` if the output was received by the account's internal viewing key.
    ///
    /// The `address` field is guaranteed be absent when this field is set to `true`, in which case
    /// it indicates that this may be a change output, an output of a wallet-internal shielding
    /// transaction, an output of a wallet-internal cross-account transfer, or otherwise is the
    /// result of some wallet-internal operation.
    #[serde(rename = "walletInternal")]
    wallet_internal: bool,

    /// The value of the output in ZEC.
    value: JsonZec,

    /// The value of the output in zatoshis.
    #[serde(rename = "valueZat")]
    value_zat: u64,

    /// Hexadecimal string representation of the memo field.
    ///
    /// Omitted if this is a transparent output.
    #[serde(skip_serializing_if = "Option::is_none")]
    memo: Option<String>,

    /// UTF-8 string representation of memo field (if it contains valid UTF-8).
    ///
    /// Omitted if this is a transparent output.
    #[serde(rename = "memoStr")]
    #[serde(skip_serializing_if = "Option::is_none")]
    memo_str: Option<String>,
}

/// The effect of a transaction on an account's balance.
#[cfg(zallet_build = "wallet")]
#[derive(Clone, Debug, Serialize, JsonSchema)]
struct AccountEffect {
    /// The net change of the account's balance, in ZEC.
    ///
    /// This includes any contribution by this account to the transaction fee.
    delta: JsonZecBalance,

    /// The net change of the account's balance, in zatoshis.
    ///
    /// This includes any contribution by this account to the transaction fee.
    #[serde(rename = "deltaZat")]
    delta_zat: i64,
}

pub(super) const PARAM_TXID_DESC: &str = "The ID of the transaction to view.";

/// The BLAKE2b personalization used by `zcashd`'s very-legacy transparent shielding OVK
/// derivation.
#[cfg(zallet_build = "wallet")]
const ZCASH_TADDR_OVK_PERSONALIZATION: &[u8; 16] = b"ZcTaddrToSapling";

/// Derives the Sapling outgoing viewing key that `zcashd` used when shielding funds from a
/// transparent address, so that transparent→shielded spends made by such wallets can be
/// detected.
///
/// Ported from `ovkForShieldingFromTaddr` in zcashd's `src/zcash/address/zip32.cpp`.
#[cfg(zallet_build = "wallet")]
fn ovk_for_shielding_from_taddr(raw_seed: &[u8]) -> [u8; 32] {
    // I = BLAKE2b-512("ZcTaddrToSapling", raw_seed)
    let intermediate = blake2b_simd::Params::new()
        .hash_length(64)
        .personal(ZCASH_TADDR_OVK_PERSONALIZATION)
        .hash(raw_seed);

    // I_L = I[0..32]
    let mut i_l = [0u8; 32];
    i_l.copy_from_slice(&intermediate.as_bytes()[..32]);

    // ovk = truncate_32(PRF^expand(I_L, [0x02])); `PrfExpand::SAPLING_OVK` is the [0x02]
    // domain (see `sapling::keys::ExpandedSpendingKey::from_spending_key`).
    let mut ovk = [0u8; 32];
    ovk.copy_from_slice(&PrfExpand::SAPLING_OVK.with(&i_l)[..32]);
    ovk
}

pub(crate) async fn call<C: Chain>(
    wallet: &Database,
    #[cfg(zallet_build = "wallet")] keystore: &KeyStore,
    chain: C,
    txid_str: &str,
) -> Response {
    let txid = parse_txid(txid_str)?;

    let chain_view = chain
        .snapshot()
        .await
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    // Stage the wallet reads needed before key material and the chain get involved, on
    // a connection scoped to this block so it is provably released before the keystore
    // queries below (which acquire their own connection; see `Database::handle`). The
    // block contains no await point, which is what lets
    // `clippy::await_holding_invalid_type` check the staging.
    // `account_deltas` is only reported by wallet builds.
    #[cfg_attr(zallet_build = "merchant_terminal", allow(unused_variables))]
    let (tx, account_ids, ufvks, mined_height, account_deltas) = {
        let staged = wallet_handle(wallet).await?;
        let wallet = staged.as_ref();

        let tx = wallet
            .get_transaction(txid)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
            .ok_or(
                LegacyCode::InvalidAddressOrKey.with_static("Invalid or non-wallet transaction id"),
            )?;

        // Only the accounts the wallet has recorded for this transaction are relevant.
        // Deriving keys for every account would make the cost of this call grow with
        // the size of the wallet.
        let account_deltas = wallet
            .with_raw(|conn, _| {
                conn.prepare(
                    "SELECT account_uuid, account_balance_delta
                FROM v_transactions
                WHERE txid = :txid",
                )?
                .query_map(named_params! { ":txid": txid.as_ref() }, |row| {
                    Ok((
                        AccountUuid::from_uuid(row.get("account_uuid")?),
                        row.get::<_, i64>("account_balance_delta")?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

        let account_ids = account_deltas
            .iter()
            .map(|(account_id, _)| *account_id)
            .collect::<Vec<_>>();

        let mut ufvks = Vec::with_capacity(account_ids.len());
        for account_id in &account_ids {
            let account = wallet
                .get_account(*account_id)
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
            if let Some(ufvk) = account.as_ref().and_then(|a| a.ufvk()) {
                ufvks.push((*account_id, ufvk.clone()));
            }
        }

        let mined_height = wallet
            .get_tx_height(txid)
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

        (tx, account_ids, ufvks, mined_height, account_deltas)
    };

    // TODO: Should we enforce ZIP 212 when viewing outputs of a transaction that is
    //       already in the wallet?
    //       https://github.com/zcash/zallet/issues/254
    let zip212_enforcement = sapling::note_encryption::Zip212Enforcement::GracePeriod;

    let mut spends = vec![];
    let mut outputs = vec![];

    let mut transparent_input_values = BTreeMap::new();

    // Collect viewing keys for recovering output information.
    // - OVKs are used cross-protocol and thus are collected as byte arrays.
    let mut sapling_ivks = vec![];
    let mut orchard_ivks = vec![];
    let mut ovks = vec![];
    for (account_id, ufvk) in ufvks {
        if let Some(t) = ufvk.p2pkh() {
            let shielding_ovks = t.ovks_for_shielding();
            ovks.push((shielding_ovks.internal().as_bytes(), zip32::Scope::Internal));
            ovks.push((shielding_ovks.external().as_bytes(), zip32::Scope::External));
        }
        for scope in [zip32::Scope::External, zip32::Scope::Internal] {
            if let Some(dfvk) = ufvk.sapling() {
                sapling_ivks.push((
                    account_id,
                    sapling::keys::PreparedIncomingViewingKey::new(&dfvk.to_ivk(scope)),
                    scope,
                ));
                ovks.push((dfvk.to_ovk(scope).0, scope));
            }
            if let Some(fvk) = ufvk.orchard() {
                orchard_ivks.push((
                    account_id,
                    orchard::keys::PreparedIncomingViewingKey::new(&fvk.to_ivk(scope)),
                    scope,
                ));
                ovks.push((*fvk.to_ovk(scope).as_ref(), scope));
            }
        }
    }

    // Very old `zcashd` wallets shielded funds directly from a transparent address to a
    // Sapling address using an OVK derived from the wallet's HD seed, predating the
    // ZIP 316 transparent OVK derivation collected above. Re-derive that legacy OVK for
    // every seed we hold so we can still detect these historical "spend from transparent
    // to external shielded" outputs. This requires the seed, so it is best-effort: if the
    // wallet is locked we simply skip it (the modern OVKs above still apply).
    #[cfg(zallet_build = "wallet")]
    {
        // Mnemonic seeds use the BIP 39 seed bytes; legacy non-mnemonic seeds use their
        // raw imported bytes. Either could have been the active `zcashd` HD seed, so try
        // both. Decryption fails when the wallet is locked, so skip on error rather than
        // failing the whole request.
        for seed_fp in keystore
            .list_seed_fingerprints()
            .await
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        {
            if let Ok(seed) = keystore.decrypt_seed(&seed_fp).await {
                ovks.push((
                    ovk_for_shielding_from_taddr(seed.expose_secret()),
                    zip32::Scope::External,
                ));
            }
        }
        for seed_fp in keystore
            .list_legacy_seed_fingerprints()
            .await
            .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?
        {
            if let Ok(seed) = keystore.decrypt_legacy_seed(&seed_fp).await {
                ovks.push((
                    ovk_for_shielding_from_taddr(seed.expose_secret()),
                    zip32::Scope::External,
                ));
            }
        }
    }

    // Prefetch the spent output for each transparent input from the chain, so the
    // connection reacquired below is never held across a network round-trip. Only the
    // single output each input actually spends is kept, not the whole previous
    // transaction's output vector: the input count (one lookup each) is chosen by
    // whoever crafted the transaction, and a previous transaction may have many more
    // outputs than this one spends, so retaining full vectors would let a crafted
    // transaction amplify peak memory without bound.
    let mut spent_outputs = Vec::new();
    if let Some(bundle) = tx.transparent_bundle()
        && !is_coinbase(&tx)
    {
        for input in bundle.vin() {
            let index = input.prevout().n();
            spent_outputs.push(
                chain_view
                    .get_transaction(TxId::from_bytes(*input.prevout().hash()))
                    .await
                    .map(|prev_tx| {
                        prev_tx.and_then(|prev_tx| {
                            prev_tx
                                .inner()
                                .transparent_bundle()
                                .and_then(|b| output_at(b.vout(), index))
                        })
                    }),
            );
        }
    }

    let chain_tip = chain_view
        .tip()
        .await
        .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;

    // The block a mined transaction was found in, for the status fields.
    let mined = match mined_height {
        Some(height) => {
            let block = chain_view
                .get_block(height)
                .await
                .map_err(|_| SqliteClientError::ChainHeightUnknown)
                .and_then(|block| block.ok_or(SqliteClientError::ChainHeightUnknown))
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
            Some((height, block))
        }
        None => None,
    };

    // All chain data and key material are in hand; the remaining reads are local, so
    // the connection reacquired here is never held across an await point (checked by
    // `clippy::await_holding_invalid_type`).
    let handle = wallet_handle(wallet).await?;
    let wallet = handle.as_ref();

    // TODO: Add `WalletRead::get_note_with_nullifier`
    type OutputInfo = (TxId, u16, AccountUuid, Option<String>, Zatoshis);
    fn output_with_nullifier(
        wallet: &DbConnection,
        pool: ShieldedPool,
        nf: [u8; 32],
    ) -> RpcResult<Option<OutputInfo>> {
        let (pool_prefix, output_prefix) = match pool {
            ShieldedPool::Sapling => ("sapling", "output"),
            ShieldedPool::Orchard => ("orchard", "action"),
            // Ironwood notes are Orchard-shaped: they live in `ironwood_received_notes` and are
            // indexed by action index, exactly like Orchard.
            ShieldedPool::Ironwood => ("ironwood", "action"),
        };

        wallet
            .with_raw(|conn, _| {
                conn.query_row(
                    &format!(
                        "SELECT txid, {output_prefix}_index, accounts.uuid, address, value
                        FROM {pool_prefix}_received_notes rn
                        JOIN transactions ON transaction_id = id_tx
                        JOIN accounts ON accounts.id = rn.account_id
                        LEFT OUTER JOIN addresses ON address_id = addresses.id
                        WHERE nf = :nf"
                    ),
                    named_params! {
                        ":nf": nf,
                    },
                    |row| {
                        Ok((
                            TxId::from_bytes(row.get("txid")?),
                            row.get(format!("{output_prefix}_index").as_str())?,
                            AccountUuid::from_uuid(row.get("uuid")?),
                            row.get("address")?,
                            Zatoshis::const_from_u64(row.get("value")?),
                        ))
                    },
                )
            })
            .optional()
            .map_err(|e| {
                LegacyCode::Database.with_message(format!("Failed to fetch spent note: {e:?}"))
            })
    }

    /// Fetches the address that was cached at transaction construction as the recipient.
    // TODO: Move this into `WalletRead`.
    fn sent_to_address(
        wallet: &DbConnection,
        txid: &TxId,
        pool: ShieldedPool,
        idx: u16,
        fallback_addr: impl FnOnce() -> Option<String>,
    ) -> RpcResult<Option<String>> {
        let output_pool = match pool {
            ShieldedPool::Sapling => 2,
            ShieldedPool::Orchard => 3,
            // Ironwood sent notes are recorded in `sent_notes` under pool code 4.
            ShieldedPool::Ironwood => 4,
        };
        Ok(wallet
            .with_raw(|conn, _| {
                conn.query_row(
                    "SELECT to_address
                            FROM sent_notes
                            JOIN transactions ON transaction_id = id_tx
                            WHERE txid = :txid
                            AND   output_pool = :output_pool
                            AND   output_index = :output_index",
                    named_params! {
                        ":txid": txid.as_ref(),
                        ":output_pool": output_pool,
                        ":output_index": idx,
                    },
                    |row| row.get("to_address"),
                )
            })
            // Allow the `sent_notes` table to not be populated.
            .optional()
            .map_err(|e| {
                LegacyCode::Database.with_message(format!("Failed to fetch sent-to address: {e}"))
            })?
            // If we don't have a cached recipient, fall back on an address that
            // corresponds to the actual receiver.
            .unwrap_or_else(fallback_addr))
    }

    // Collects the wallet-viewable spends from an Orchard-family bundle (Orchard or Ironwood).
    // Ironwood actions are Orchard-shaped and carry Orchard nullifiers, so Orchard and Ironwood
    // spends are processed identically; only the pool (and thus the received-notes table that
    // `output_with_nullifier` consults) and the reported pool name differ.
    fn orchard_family_spends(
        wallet: &DbConnection,
        bundle: &orchard::Bundle<orchard::bundle::Authorized, ZatBalance>,
        pool: ShieldedPool,
        pool_name: &'static str,
    ) -> RpcResult<Vec<Spend>> {
        let mut spends = vec![];
        for (action, idx) in bundle.actions().iter().zip(0..) {
            if let Some((txid_prev, action_prev, account_id, address, value)) =
                output_with_nullifier(wallet, pool, action.nullifier().to_bytes())?
            {
                spends.push(Spend {
                    pool: pool_name,
                    t_in: None,
                    spend: None,
                    action: Some(idx),
                    txid_prev: txid_prev.to_string(),
                    t_out_prev: None,
                    output_prev: None,
                    action_prev: Some(action_prev),
                    account_uuid: Some(account_id.expose_uuid().to_string()),
                    address,
                    value: value_from_zatoshis(value),
                    value_zat: value.into_u64(),
                });
            }
        }
        Ok(spends)
    }

    // Collects the wallet-viewable outputs from an Orchard-family bundle (Orchard or Ironwood),
    // trial-decrypting each action with the account's Orchard viewing keys (incoming via IVKs,
    // outgoing via OVKs) under the note-encryption domain selected by `Ver`. Ironwood carries
    // version 3 note plaintexts (`IronwoodVersion`); Orchard uses `OrchardVersion`. Everything
    // else, including the Orchard-receiver address encoding, is identical.
    fn orchard_family_outputs<Ver: DomainVersion>(
        wallet: &DbConnection,
        txid: &TxId,
        bundle: &orchard::Bundle<orchard::bundle::Authorized, ZatBalance>,
        orchard_ivks: &[(
            AccountUuid,
            orchard::keys::PreparedIncomingViewingKey,
            zip32::Scope,
        )],
        ovks: &[([u8; 32], zip32::Scope)],
        pool: ShieldedPool,
        pool_name: &'static str,
    ) -> RpcResult<Vec<Output>> {
        let incoming: BTreeMap<
            u16,
            (
                orchard::Note,
                AccountUuid,
                Option<orchard::Address>,
                [u8; 512],
            ),
        > = bundle
            .actions()
            .iter()
            .zip(0..)
            .filter_map(|(action, idx)| {
                let domain = NoteEncryptionDomain::<Ver>::for_action(action);
                orchard_ivks.iter().find_map(|(account_id, ivk, scope)| {
                    try_note_decryption(&domain, ivk, action).map(|(n, a, m)| {
                        (
                            idx,
                            (
                                n,
                                *account_id,
                                matches!(scope, zip32::Scope::External).then_some(a),
                                m,
                            ),
                        )
                    })
                })
            })
            .collect();

        let outgoing: BTreeMap<u16, (orchard::Note, Option<orchard::Address>, [u8; 512])> = bundle
            .actions()
            .iter()
            .zip(0..)
            .filter_map(|(action, idx)| {
                let domain = NoteEncryptionDomain::<Ver>::for_action(action);
                ovks.iter().find_map(move |(ovk, scope)| {
                    try_output_recovery_with_ovk(
                        &domain,
                        &orchard::keys::OutgoingViewingKey::from(*ovk),
                        action,
                        action.cv_net(),
                        &action.encrypted_note().out_ciphertext,
                    )
                    .map(|(n, a, m)| {
                        (
                            idx,
                            (n, matches!(scope, zip32::Scope::External).then_some(a), m),
                        )
                    })
                })
            })
            .collect();

        let mut outputs = vec![];
        for (_, idx) in bundle.actions().iter().zip(0..) {
            if let Some((note, account_uuid, addr, memo)) = incoming
                .get(&idx)
                .map(|(n, account_id, addr, memo)| {
                    (n, Some(account_id.expose_uuid().to_string()), addr, memo)
                })
                .or_else(|| {
                    outgoing
                        .get(&idx)
                        .map(|(n, addr, memo)| (n, None, addr, memo))
                })
            {
                let address = sent_to_address(wallet, txid, pool, idx, || {
                    addr.map(|address| {
                        ZcashAddress::from_unified(
                            wallet.params().network_type(),
                            unified::Address::try_from_items(
                                unified::Revision::R0,
                                vec![unified::Uitem::Data(unified::Receiver::Orchard(
                                    address.to_raw_address_bytes(),
                                ))],
                            )
                            .expect("valid"),
                        )
                        .encode()
                    })
                })?;
                // Don't need to check `funded_by_this_wallet` because we only reach this
                // line if the output was decryptable by an IVK (so it doesn't matter) or
                // an OVK (so it is by definition outgoing, even if we can't currently
                // detect a spent nullifier due to non-linear scanning).
                let outgoing = Some(account_uuid.is_none());
                let wallet_internal = address.is_none();

                let value = Zatoshis::const_from_u64(note.value().inner());

                let memo_str = match Memo::from_bytes(memo) {
                    Ok(Memo::Text(text_memo)) => Some(text_memo.into()),
                    _ => None,
                };
                let memo = Some(hex::encode(memo));

                outputs.push(Output {
                    pool: pool_name,
                    t_out: None,
                    output: None,
                    action: Some(idx),
                    account_uuid,
                    address,
                    outgoing,
                    wallet_internal,
                    value: value_from_zatoshis(value),
                    value_zat: value.into_u64(),
                    memo,
                    memo_str,
                });
            }
        }
        Ok(outputs)
    }

    // Process spends first, so we can use them to determine whether this transaction was
    // funded by the wallet.

    if let Some(bundle) = tx.transparent_bundle() {
        // Skip transparent inputs for coinbase transactions (as they are not spends).
        if !is_coinbase(&tx) {
            // Transparent inputs, paired with their prefetched spent outputs.
            for ((input, idx), spent_output) in bundle.vin().iter().zip(0u16..).zip(spent_outputs) {
                let txid_prev = TxId::from_bytes(*input.prevout().hash()).to_string();

                // An input whose spent output cannot be found has no known value or
                // address, so it is left out of `spends`. Its value is then missing
                // from `transparent_input_values`, so the fee is omitted, as the `fee`
                // field documents.
                let Some(output) = spent_transparent_output(spent_output)? else {
                    continue;
                };
                let address = output.recipient_address();

                let account_id = address
                    .map(TransparentReceiver::Legacy)
                    .and_then(|receiver| {
                        account_ids.iter().find(|account| {
                            wallet
                                .get_transparent_address_metadata(**account, &receiver)
                                .transpose()
                                .is_some()
                        })
                    });

                let (account_uuid, address, value) = (
                    account_id.map(|account| account.expose_uuid().to_string()),
                    address.map(|addr| addr.encode(wallet.params())),
                    output.value(),
                );

                transparent_input_values.insert(input.prevout(), value);

                spends.push(Spend {
                    pool: POOL_TRANSPARENT,
                    t_in: Some(idx),
                    spend: None,
                    action: None,
                    txid_prev,
                    t_out_prev: Some(input.prevout().n()),
                    output_prev: None,
                    action_prev: None,
                    account_uuid,
                    address,
                    value: value_from_zatoshis(value),
                    value_zat: value.into_u64(),
                });
            }
        }
    }

    if let Some(bundle) = tx.sapling_bundle() {
        // Sapling spends
        for (spend, idx) in bundle.shielded_spends().iter().zip(0..) {
            let spent_note =
                output_with_nullifier(wallet, ShieldedPool::Sapling, spend.nullifier().0)?;

            if let Some((txid_prev, output_prev, account_id, address, value)) = spent_note {
                spends.push(Spend {
                    pool: POOL_SAPLING,
                    t_in: None,
                    spend: Some(idx),
                    action: None,
                    txid_prev: txid_prev.to_string(),
                    t_out_prev: None,
                    output_prev: Some(output_prev),
                    action_prev: None,
                    account_uuid: Some(account_id.expose_uuid().to_string()),
                    address,
                    value: value_from_zatoshis(value),
                    value_zat: value.into_u64(),
                });
            }
        }
    }

    if let Some(bundle) = tx.orchard_bundle() {
        spends.extend(orchard_family_spends(
            wallet,
            bundle,
            ShieldedPool::Orchard,
            POOL_ORCHARD,
        )?);
    }

    if let Some(bundle) = tx.ironwood_bundle() {
        spends.extend(orchard_family_spends(
            wallet,
            bundle,
            ShieldedPool::Ironwood,
            POOL_IRONWOOD,
        )?);
    }

    let funded_by_this_wallet = spends.iter().any(|spend| spend.account_uuid.is_some());

    if let Some(bundle) = tx.transparent_bundle() {
        // Transparent outputs
        for (output, idx) in bundle.vout().iter().zip(0..) {
            let (account_uuid, address, outgoing, wallet_internal) =
                match output.recipient_address() {
                    None => (None, None, None, false),
                    Some(address) => {
                        let (account_uuid, wallet_scope) = account_ids
                            .iter()
                            .find_map(|account| {
                                match wallet.get_transparent_address_metadata(
                                    *account,
                                    &TransparentReceiver::Legacy(address),
                                ) {
                                    Ok(Some(metadata)) => {
                                        Some((account.expose_uuid().to_string(), metadata.scope()))
                                    }
                                    _ => None,
                                }
                            })
                            .unzip();

                        let outgoing = match (&account_uuid, funded_by_this_wallet) {
                            (None, true) => Some(true),
                            (Some(_), _) => Some(false),
                            (None, false) => None,
                        };

                        (
                            account_uuid,
                            Some(address.encode(wallet.params())),
                            outgoing,
                            // The outer `Some` indicates that we have address metadata; the inner
                            // `Option` is `None` for addresses associated with imported transparent
                            // spending keys.
                            wallet_scope == Some(Some(TransparentKeyScope::INTERNAL)),
                        )
                    }
                };

            outputs.push(Output {
                pool: POOL_TRANSPARENT,
                t_out: Some(idx),
                output: None,
                action: None,
                account_uuid,
                address,
                outgoing,
                wallet_internal,
                value: value_from_zatoshis(output.value()),
                value_zat: output.value().into_u64(),
                memo: None,
                memo_str: None,
            });
        }

        // Post-quantum outputs, which are numbered after the P2PKH and P2SH outputs.
        for (index, output) in bundle.pq_outputs().iter().enumerate() {
            let idx = bundle
                .pq_output_index(index)
                .and_then(|n| u16::try_from(n).ok())
                .ok_or_else(|| {
                    LegacyCode::Misc
                        .with_static("Transaction has too many transparent outputs to report.")
                })?;
            let receiver = TransparentReceiver::PqP2sh(output_receiver(output));
            let (account_uuid, wallet_scope) = account_ids
                .iter()
                .find_map(|account| {
                    match wallet.get_transparent_address_metadata(*account, &receiver) {
                        Ok(Some(metadata)) => {
                            Some((account.expose_uuid().to_string(), metadata.scope()))
                        }
                        _ => None,
                    }
                })
                .unzip();

            let outgoing = match (&account_uuid, funded_by_this_wallet) {
                (None, true) => Some(true),
                (Some(_), _) => Some(false),
                (None, false) => None,
            };

            outputs.push(Output {
                pool: POOL_TRANSPARENT,
                t_out: Some(idx),
                output: None,
                action: None,
                account_uuid,
                address: Some(Address::from(receiver).encode(wallet.params())),
                outgoing,
                wallet_internal: wallet_scope == Some(Some(TransparentKeyScope::INTERNAL)),
                value: value_from_zatoshis(output.value()),
                value_zat: output.value().into_u64(),
                memo: None,
                memo_str: None,
            });
        }
    }

    if let Some(bundle) = tx.sapling_bundle() {
        let incoming: BTreeMap<
            u16,
            (
                sapling::Note,
                AccountUuid,
                Option<sapling::PaymentAddress>,
                [u8; 512],
            ),
        > = bundle
            .shielded_outputs()
            .iter()
            .zip(0..)
            .filter_map(|(output, idx)| {
                sapling_ivks.iter().find_map(|(account_id, ivk, scope)| {
                    sapling::note_encryption::try_sapling_note_decryption(
                        ivk,
                        output,
                        zip212_enforcement,
                    )
                    .map(|(n, a, m)| {
                        (
                            idx,
                            (
                                n,
                                *account_id,
                                matches!(scope, zip32::Scope::External).then_some(a),
                                m,
                            ),
                        )
                    })
                })
            })
            .collect();

        let outgoing: BTreeMap<u16, (sapling::Note, Option<sapling::PaymentAddress>, [u8; 512])> =
            bundle
                .shielded_outputs()
                .iter()
                .zip(0..)
                .filter_map(|(output, idx)| {
                    ovks.iter().find_map(|(ovk, scope)| {
                        sapling::note_encryption::try_sapling_output_recovery(
                            &sapling::keys::OutgoingViewingKey(*ovk),
                            output,
                            zip212_enforcement,
                        )
                        .map(|(n, a, m)| {
                            (
                                idx,
                                (n, matches!(scope, zip32::Scope::External).then_some(a), m),
                            )
                        })
                    })
                })
                .collect();

        // Sapling outputs
        for (_, idx) in bundle.shielded_outputs().iter().zip(0..) {
            if let Some((note, account_uuid, addr, memo)) = incoming
                .get(&idx)
                .map(|(n, account_id, addr, memo)| {
                    (n, Some(account_id.expose_uuid().to_string()), addr, memo)
                })
                .or_else(|| {
                    outgoing
                        .get(&idx)
                        .map(|(n, addr, memo)| (n, None, addr, memo))
                })
            {
                let address = sent_to_address(wallet, &txid, ShieldedPool::Sapling, idx, || {
                    addr.map(|address| {
                        ZcashAddress::from_sapling(
                            wallet.params().network_type(),
                            address.to_bytes(),
                        )
                        .encode()
                    })
                })?;
                // Don't need to check `funded_by_this_wallet` because we only reach this
                // line if the output was decryptable by an IVK (so it doesn't matter) or
                // an OVK (so it is by definition outgoing, even if we can't currently
                // detect a spent nullifier due to non-linear scanning).
                let outgoing = Some(account_uuid.is_none());
                let wallet_internal = address.is_none();

                let value = Zatoshis::const_from_u64(note.value().inner());

                let memo_str = match Memo::from_bytes(memo) {
                    Ok(Memo::Text(text_memo)) => Some(text_memo.into()),
                    _ => None,
                };
                let memo = Some(hex::encode(memo));

                outputs.push(Output {
                    pool: POOL_SAPLING,
                    t_out: None,
                    output: Some(idx),
                    action: None,
                    account_uuid,
                    address,
                    outgoing,
                    wallet_internal,
                    value: value_from_zatoshis(value),
                    value_zat: value.into_u64(),
                    memo,
                    memo_str,
                });
            }
        }
    }

    if let Some(bundle) = tx.orchard_bundle() {
        outputs.extend(orchard_family_outputs::<OrchardVersion>(
            wallet,
            &txid,
            bundle,
            &orchard_ivks,
            &ovks,
            ShieldedPool::Orchard,
            POOL_ORCHARD,
        )?);
    }

    if let Some(bundle) = tx.ironwood_bundle() {
        outputs.extend(orchard_family_outputs::<IronwoodVersion>(
            wallet,
            &txid,
            bundle,
            &orchard_ivks,
            &ovks,
            ShieldedPool::Ironwood,
            POOL_IRONWOOD,
        )?);
    }

    let wallet_tx_info = WalletTxInfo::derive(&tx, chain_tip.height(), mined.as_ref());

    let fee = tx
        .fee_paid(|prevout| Ok::<_, BalanceError>(transparent_input_values.get(prevout).copied()))
        // This should never occur, as a transaction that violated balance would be
        // rejected by the backing full node.
        .map_err(|e| LegacyCode::Database.with_message(format!("Failed to compute fee: {e}")))?;

    #[cfg(zallet_build = "wallet")]
    let accounts = account_deltas
        .into_iter()
        .map(|(account_id, delta_zat)| {
            let delta = ZatBalance::from_i64(delta_zat)
                .map_err(|e| LegacyCode::Database.with_message(e.to_string()))?;
            Ok((
                account_id.expose_uuid().to_string(),
                AccountEffect {
                    delta: value_from_zat_balance(delta),
                    delta_zat,
                },
            ))
        })
        .collect::<RpcResult<_>>()?;

    Ok(Transaction {
        txid: txid_str.to_ascii_lowercase(),
        status: wallet_tx_info.status,
        confirmations: wallet_tx_info.confirmations,
        blockhash: wallet_tx_info.blockhash,
        blockindex: wallet_tx_info.blockindex,
        blocktime: wallet_tx_info.blocktime,
        version: tx.version().header() & 0x7FFFFFFF,
        expiryheight: wallet_tx_info.expiryheight,
        fee: fee.map(value_from_zatoshis),
        generated: wallet_tx_info.generated,
        spends,
        outputs,
        #[cfg(zallet_build = "wallet")]
        accounts,
    })
}

struct WalletTxInfo {
    status: &'static str,
    confirmations: i64,
    generated: Option<bool>,
    blockhash: Option<String>,
    blockindex: Option<u32>,
    blocktime: Option<u64>,
    expiryheight: u64,
}

impl WalletTxInfo {
    /// Logic adapted from `WalletTxToJSON` in `zcashd`, to match the semantics of the `gettransaction` fields.
    ///
    /// `mined` carries the height and block a mined transaction was found in, both
    /// prefetched by the caller: deriving the fields is then pure, so it can run while
    /// a wallet database connection is held without pinning it across chain access.
    fn derive(
        tx: &zcash_primitives::transaction::Transaction,
        chain_height: BlockHeight,
        mined: Option<&(BlockHeight, Block)>,
    ) -> Self {
        let confirmations = {
            match mined {
                Some((mined_height, _)) => i64::from(chain_height + 1 - *mined_height),
                None => {
                    // TODO: Also check if the transaction is in the mempool.
                    //       https://github.com/zcash/zallet/issues/237
                    -1
                }
            }
        };

        let generated = if is_coinbase(tx) { Some(true) } else { None };

        let mut status = "waiting";

        let (blockhash, blockindex, blocktime) = if let Some((_, block)) = mined {
            status = "mined";

            let tx_index = block
                .vtx()
                .iter()
                .zip(0..)
                .find_map(|(ctx, index)| (ctx.txid() == tx.txid()).then_some(index));

            (
                Some(block.header().hash().to_string()),
                tx_index,
                Some(block.header().time.into()),
            )
        } else {
            match (
                is_expired_tx(tx, chain_height),
                is_expiring_soon_tx(tx, chain_height + 1),
            ) {
                (false, true) => status = "expiringsoon",
                (true, _) => status = "expired",
                _ => (),
            }
            (None, None, None)
        };

        Self {
            status,
            confirmations,
            generated,
            blockhash,
            blockindex,
            blocktime,
            expiryheight: tx.expiry_height().into(),
        }
    }
}

fn is_expired_tx(tx: &zcash_primitives::transaction::Transaction, height: BlockHeight) -> bool {
    if tx.expiry_height() == 0.into() || is_coinbase(tx) {
        false
    } else {
        height > tx.expiry_height()
    }
}

/// Returns the output at `index` in a previous transaction's output vector, cloning only
/// that one output.
///
/// Used by the prefetch so a transaction that spends one output of a previous
/// transaction with many outputs retains only the spent output, not the whole vector.
fn output_at(outputs: &[TxOut<Zatoshis>], index: u32) -> Option<TxOut<Zatoshis>> {
    usize::try_from(index)
        .ok()
        .and_then(|index| outputs.get(index).cloned())
}

/// Maps a prefetched spent-output lookup to the RPC result shape.
///
/// `spent_output` is the chain's answer for the output this input spends: `Some` if the
/// previous transaction was found and had an output at the spent index, `None` if either
/// was missing (so the output cannot be found). Returns an RPC error if the chain lookup
/// itself failed.
fn spent_transparent_output(
    spent_output: Result<Option<TxOut<Zatoshis>>, ChainError>,
) -> RpcResult<Option<TxOut<Zatoshis>>> {
    spent_output.map_err(|e| {
        LegacyCode::Database.with_message(format!("Failed to fetch a spent output: {e}"))
    })
}

fn is_expiring_soon_tx(
    tx: &zcash_primitives::transaction::Transaction,
    next_height: BlockHeight,
) -> bool {
    is_expired_tx(tx, next_height + TX_EXPIRING_SOON_THRESHOLD)
}

#[cfg(all(test, zallet_build = "wallet"))]
mod tests {
    use super::*;

    #[test]
    fn ovk_for_shielding_from_taddr_matches_zcashd() {
        // Known-answer test. The seed is `[0x00, 0x01, ..., 0x1f]` and the expected OVK
        // was produced by an independent reference implementation of zcashd's
        // `ovkForShieldingFromTaddr` (BLAKE2b-512 personalized with "ZcTaddrToSapling"
        // over the seed, then PRF^expand with tag `0x02`):
        //
        //   I   = BLAKE2b-512("ZcTaddrToSapling", seed)
        //   ovk = BLAKE2b-512("Zcash_ExpandSeed", I[0..32] || 0x02)[0..32]
        let seed: [u8; 32] = core::array::from_fn(|i| i as u8);
        let expected: [u8; 32] = [
            0x92, 0x08, 0x16, 0x7e, 0x68, 0xc9, 0xd7, 0x6d, 0xed, 0x9b, 0x6a, 0x97, 0xb6, 0x9b,
            0x31, 0x26, 0x4b, 0x90, 0xc4, 0x50, 0x2a, 0x81, 0x73, 0x03, 0xd4, 0x38, 0xad, 0xb1,
            0x4b, 0x8e, 0x97, 0xc1,
        ];
        assert_eq!(ovk_for_shielding_from_taddr(&seed), expected);
    }

    /// A transparent output with `value` zatoshis and an empty script.
    fn txout(value: u64) -> TxOut<Zatoshis> {
        // The encoding is the little-endian value, then a zero-length script.
        let mut bytes = value.to_le_bytes().to_vec();
        bytes.push(0);
        zcash_primitives::transaction::components::transparent::read_txout(&mut &bytes[..])
            .expect("a well-formed output encoding")
    }

    #[test]
    fn output_at_selects_by_index() {
        let outputs = vec![txout(1), txout(2)];
        assert_eq!(output_at(&outputs, 1), Some(txout(2)));
    }

    #[test]
    fn output_at_missing_index_is_none() {
        // The previous transaction has no output at this index.
        assert_eq!(output_at(&[txout(1)], 1), None);
        // An index beyond the range of `usize` cannot exist either.
        assert_eq!(output_at(&[txout(1)], u32::MAX), None);
    }

    #[test]
    fn spent_output_passes_through_the_lookup_result() {
        // A found output and a not-found output both pass through unchanged; only a
        // failed chain lookup becomes an error.
        assert_eq!(
            spent_transparent_output(Ok(Some(txout(2)))).unwrap(),
            Some(txout(2)),
        );
        assert_eq!(spent_transparent_output(Ok(None)).unwrap(), None);
    }

    #[test]
    fn spent_output_lookup_failure_is_an_rpc_error() {
        let err = spent_transparent_output(Err(ChainError::unavailable("node down")))
            .expect_err("a failed chain lookup must not read as a missing output");
        assert_eq!(err.code(), i32::from(LegacyCode::Database));
    }

    #[test]
    fn prf_ovk_step_matches_sapling() {
        // Anchor the second (PRF^expand) step against `sapling-crypto`'s own OVK
        // derivation, so that only the "ZcTaddrToSapling" personalization rests on a
        // literal rather than a maintained, tested implementation.
        let i_l = [7u8; 32];
        let expsk = sapling::keys::ExpandedSpendingKey::from_spending_key(&i_l)
            .expect("the test spending key expands to a valid key");
        assert_eq!(&PrfExpand::SAPLING_OVK.with(&i_l)[..32], &expsk.ovk().0[..]);
    }
}
