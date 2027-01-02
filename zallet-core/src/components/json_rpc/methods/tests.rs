//! Saturated-pool regression tests for zcash/zallet#708.
//!
//! Wallet sync retains pooled database connections for the life of the process, so a
//! wallet RPC must never hold one pooled connection while acquiring another (directly,
//! or via a keystore method that takes its own; see `Database::handle`). These tests run
//! the affected methods against a pool of exactly one connection, where any
//! hold-while-acquire regression deadlocks immediately rather than only under production
//! load, and is reported as a test failure after a bounded wait rather than hanging CI.
//!
//! These cover the methods whose keystore-and-database interleaving is reachable without
//! a chain or funds. The remaining affected paths (`z_sendmany`, `z_shieldcoinbase`,
//! the `pczt_*` flow, and `z_viewtransaction`'s legacy-OVK collection) follow the same
//! staged-acquisition pattern but need a funded chain to reach, so they are not covered
//! by a Rust unit test here. Their stack-level regression coverage belongs in
//! `zcash/integration-tests`, wired to this change via a `ZIT-Revision` line (see
//! CONTRIBUTING.md); because the production pool sizing is CPU-derived and floored above
//! the connections sync retains, such a test must force a small pool to reproduce a
//! regression on a many-core CI host.

use std::convert::Infallible;
use std::future::Future;
use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use std::time::Duration;

use jsonrpsee::core::{JsonValue, RpcResult};
use tempfile::TempDir;
use transparent::bundle::pq::PqKeyIndex;
use zcash_client_backend::{
    data_api::{
        Account as _, AccountBirthday, BlockMetadata, WalletRead, WalletWrite, chain::ChainState,
    },
    proto::compact_formats::CompactBlock,
    scanning::{ScanningKeys, SpendIdentifiers, scan_block},
};
use zcash_client_sqlite::AccountUuid;
use zcash_keys::{
    address::{Address, UnifiedAddress},
    encoding::{AddressCodec, encode_extended_spending_key, encode_payment_address},
    keys::{ReceiverRequirement::Require, UnifiedAddressRequest},
};
use zcash_primitives::block::BlockHash;
use zcash_protocol::consensus::{BlockHeight, NetworkUpgrade, Parameters};
use zip32::AccountId;

use super::{
    get_account, get_address_for_account, get_balances, get_new_account, import_key, list_accounts,
    list_addresses, list_transactions, list_unspent, recover_accounts, sign_message,
    z_export_viewing_key, z_get_balance_for_account, z_get_total_balance,
};
use crate::components::{
    chain::{MockChain, TreeStateHook},
    database::Database,
    json_rpc::{payments::get_account_for_address, server::LegacyCode},
    keystore::{
        BackupStatus, KeyStore,
        pq::testing::{assert_has_first_pq_key, remove_pq_keys, stored_pq_receivers},
        testing::{keystore_and_database_with_config, phrase, run_async},
    },
    sync::WalletSync,
};

/// A connection pool of exactly one connection: the smallest pool on which a correctly
/// staged method can make progress at all, and the one on which holding a connection
/// while acquiring another deadlocks immediately.
const SINGLE_CONNECTION: NonZeroUsize = NonZeroUsize::MIN;

/// The chain height to record in the test wallet, standing in for the sync engine's
/// `update_chain_tip`: the network's Sapling activation height, below which
/// `update_chain_tip` records nothing at all for `chain_height` to report.
fn recorded_tip(params: &crate::network::Network) -> BlockHeight {
    params
        .activation_height(NetworkUpgrade::Sapling)
        .expect("Sapling activates on the test network")
}

/// Upper bound for a call against the single-connection pool to complete.
///
/// A staged-acquisition regression deadlocks forever (the pool's `get` has no wait
/// timeout), so any finite bound separates a deadlock from a slow test machine; this is
/// far above the cost of the handful of local SQLite statements each call performs.
const SATURATED_CALL_DEADLINE: Duration = Duration::from_secs(60);

/// Runs `fut` against the saturated pool, failing the test (rather than hanging it) if
/// the method deadlocks on a nested connection acquisition.
async fn completes<T>(fut: impl Future<Output = T>) -> T {
    tokio::time::timeout(SATURATED_CALL_DEADLINE, fut)
        .await
        .expect("deadlocked: a pooled connection was held across another acquisition")
}

/// An [`AccountBirthday`] at genesis: the note commitment trees are empty before block
/// 0, and the conventional hash of genesis's nonexistent parent is all-zeros (see
/// `fetch_account_birthday`).
fn genesis_birthday() -> AccountBirthday {
    AccountBirthday::from_parts(
        ChainState::empty(BlockHeight::from_u32(0), BlockHash([0; 32])),
        None,
    )
}

/// Builds a wallet on a single-connection pool, holding one account derived from a
/// backed-up mnemonic.
async fn wallet_with_account(datadir: &TempDir) -> (KeyStore, Database, AccountUuid) {
    let (keystore, db) =
        keystore_and_database_with_config(datadir, Some(SINGLE_CONNECTION), |_| {}).await;

    let seed_fp = keystore
        .encrypt_and_store_mnemonic(phrase([7; 32]), BackupStatus::Confirmed)
        .await
        .expect("stores the mnemonic");
    let seed = keystore
        .decrypt_seed(&seed_fp)
        .await
        .expect("the identity file is unencrypted, so the keystore is never locked");

    let (account_id, _usk) = db
        .handle()
        .await
        .expect("acquires the pool's only connection")
        .as_mut()
        .create_account("test", &seed, &genesis_birthday(), None)
        .expect("creates the account");

    // Record a chain height, as the sync engine would: address derivation refuses to
    // run while the chain height is unknown.
    db.handle()
        .await
        .expect("acquires the pool's only connection")
        .as_mut()
        .update_chain_tip(recorded_tip(db.params()))
        .expect("records the chain tip");

    (keystore, db, account_id)
}

/// The bootstrapping case from zcash/zallet#708: on a fresh wallet, `z_getnewaccount` is
/// the very call that would let sync progress, so it must complete even when no pooled
/// connection is ever free while one is held. It reads the chain height, selects and
/// decrypts the seed via the keystore, and creates the account: three acquisitions that
/// all come from a pool of size one here.
#[test]
fn z_getnewaccount_completes_on_a_fresh_wallet_with_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db) =
            keystore_and_database_with_config(&datadir, Some(SINGLE_CONNECTION), |_| {}).await;
        keystore
            .encrypt_and_store_mnemonic(phrase([1; 32]), BackupStatus::Confirmed)
            .await
            .expect("stores the mnemonic");

        // Record a chain height, as the sync engine would have; `z_getnewaccount`
        // refuses to pick a birthday without one.
        db.handle()
            .await
            .expect("acquires the pool's only connection")
            .as_mut()
            .update_chain_tip(recorded_tip(db.params()))
            .expect("records the chain tip");

        // A chain view with its tip at genesis: the birthday is the block after it, and
        // the tip's chain state is the only one `MockChainView` serves.
        let chain = MockChain::reporting(Vec::new(), 0);
        let (decryptor, _engine) = WalletSync::build_decryptor();

        completes(get_new_account::call(
            &db, &keystore, chain, &decryptor, "default", None,
        ))
        .await
        .expect("creates the account");

        // The account exists in the wallet: exactly one, the one just created.
        let account_ids = db
            .handle()
            .await
            .expect("acquires the pool's only connection")
            .as_ref()
            .get_account_ids()
            .expect("lists accounts");
        assert_eq!(account_ids.len(), 1);
    });
}

/// The hash `MockChainView` gives its tip, and so the parent hash of the block scanned
/// on top of it.
const MOCK_TIP_HASH: BlockHash = BlockHash([0u8; 32]);

/// Scans an empty block at `height` into the wallet, on top of the chain state at
/// `height - 1` that `MockChainView` serves for its tip, as the sync engine's
/// `scan_blocks` step does.
async fn scan_empty_block(db: &Database, height: BlockHeight) {
    let prior = BlockMetadata::from_parts(height - 1, MOCK_TIP_HASH, Some(0), Some(0), Some(0));
    let block = CompactBlock {
        height: u64::from(u32::from(height)),
        hash: vec![1u8; 32],
        prev_hash: MOCK_TIP_HASH.0.to_vec(),
        ..Default::default()
    };
    let scanned = scan_block::<_, AccountUuid, (), Infallible>(
        db.params(),
        block,
        &ScanningKeys::empty(),
        &SpendIdentifiers::empty(),
        Some(&prior),
        |_| Ok(None),
    )
    .expect("scans an empty block");
    db.handle()
        .await
        .expect("acquires a connection")
        .as_mut()
        .put_blocks(&ChainState::empty(height - 1, MOCK_TIP_HASH), vec![scanned])
        .expect("stores the scanned block");
}

/// The heights `z_getnewaccount` chooses a birthday from are read before the account is
/// created, and the sync engine can scan the chosen birthday block in between. Creating the
/// account then would rewind the wallet to before that block (#941), so the call must
/// notice and choose again from fresh heights.
#[test]
fn z_getnewaccount_rechooses_the_birthday_when_the_wallet_scans_past_it() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db) = keystore_and_database_with_config(&datadir, None, |_| {}).await;
        keystore
            .encrypt_and_store_mnemonic(phrase([1; 32]), BackupStatus::Confirmed)
            .await
            .expect("stores the mnemonic");
        let tip = recorded_tip(db.params());
        db.handle()
            .await
            .expect("acquires a connection")
            .as_mut()
            .update_chain_tip(tip)
            .expect("records the chain tip");

        // Wallet and chain view both at `tip`, so the first birthday chosen is `tip + 1`.
        // Between that choice and the account's creation, the sync engine scans `tip + 1`
        // and the chain moves to it. The retry then sees both at `tip + 1`.
        let chain = MockChain::reporting(Vec::new(), tip.into());
        let attempts = Arc::new(AtomicU32::new(0));
        let hook: TreeStateHook = {
            let (db, chain, attempts) = (db.clone(), chain.clone(), attempts.clone());
            Arc::new(move || {
                let (db, chain, attempts) = (db.clone(), chain.clone(), attempts.clone());
                Box::pin(async move {
                    if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                        scan_empty_block(&db, tip + 1).await;
                        db.handle()
                            .await
                            .expect("acquires a connection")
                            .as_mut()
                            .update_chain_tip(tip + 1)
                            .expect("records the chain tip");
                        chain.set_tip(u32::from(tip) + 1);
                    }
                })
            })
        };
        let chain = chain.before_tree_state(hook);
        let (decryptor, _engine) = WalletSync::build_decryptor();

        get_new_account::call(&db, &keystore, chain, &decryptor, "default", None)
            .await
            .expect("creates the account");

        // One retry: the first birthday was abandoned, the second taken.
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        let handle = db.handle().await.expect("acquires a connection");
        assert_eq!(handle.as_ref().get_account_ids().unwrap().len(), 1);
        // The account was born after the block the wallet scanned in the meantime, and
        // that block is still scanned: the wallet was not rewound.
        assert_eq!(
            handle.as_ref().get_wallet_birthday().unwrap(),
            Some(tip + 2)
        );
        assert_eq!(
            handle
                .as_ref()
                .block_max_scanned()
                .unwrap()
                .map(|block| block.block_height()),
            Some(tip + 1),
        );
    });
}

/// With the chain view stuck behind the wallet, every birthday `z_getnewaccount` chooses is
/// a block the wallet has already scanned. Rather than rewind the wallet to the view's tip,
/// the call gives up after its retries and leaves the wallet untouched.
#[test]
fn z_getnewaccount_refuses_to_rewind_when_the_chain_view_stays_behind_the_wallet() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db) = keystore_and_database_with_config(&datadir, None, |_| {}).await;
        keystore
            .encrypt_and_store_mnemonic(phrase([1; 32]), BackupStatus::Confirmed)
            .await
            .expect("stores the mnemonic");
        let tip = recorded_tip(db.params());
        db.handle()
            .await
            .expect("acquires a connection")
            .as_mut()
            .update_chain_tip(tip)
            .expect("records the chain tip");

        // The wallet scans `tip + 1` after the first heights are read; the chain view
        // never moves off `tip`, so every birthday chosen afterwards is `tip + 1`.
        let chain = MockChain::reporting(Vec::new(), tip.into());
        let attempts = Arc::new(AtomicU32::new(0));
        let hook: TreeStateHook = {
            let (db, attempts) = (db.clone(), attempts.clone());
            Arc::new(move || {
                let (db, attempts) = (db.clone(), attempts.clone());
                Box::pin(async move {
                    if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                        scan_empty_block(&db, tip + 1).await;
                    }
                })
            })
        };
        let chain = chain.before_tree_state(hook);
        let (decryptor, _engine) = WalletSync::build_decryptor();

        let err = get_new_account::call(&db, &keystore, chain, &decryptor, "default", None)
            .await
            .expect_err("refuses to rewind the wallet");

        assert_equal_warmup_code(&err);
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            get_new_account::MAX_BIRTHDAY_ATTEMPTS
        );
        let handle = db.handle().await.expect("acquires a connection");
        assert!(handle.as_ref().get_account_ids().unwrap().is_empty());
        assert_eq!(
            handle
                .as_ref()
                .block_max_scanned()
                .unwrap()
                .map(|block| block.block_height()),
            Some(tip + 1),
        );
    });
}

/// `z_getaddressforaccount` with a ZIP 32 account index resolves the account through
/// both the keystore (legacy-seed fingerprints) and the wallet database, checks the
/// backup gate through the keystore again, and then derives through the database: the
/// full interleaving that previously held one connection across the keystore accesses.
#[test]
fn z_getaddressforaccount_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, _account_id) = wallet_with_account(&datadir).await;

        completes(get_address_for_account::call(
            &db,
            keystore,
            JsonValue::Number(0u32.into()),
            None,
            None,
        ))
        .await
        .expect("derives an address for the account");
    });
}

/// `signmessage` looks the address's account up in the wallet database and then
/// decrypts the seed via the keystore; with one pooled connection those must not
/// overlap.
#[test]
fn signmessage_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, account_id) = wallet_with_account(&datadir).await;

        let address = db
            .handle()
            .await
            .expect("acquires the pool's only connection")
            .as_ref()
            .get_transparent_receivers(account_id, true, true)
            .expect("lists the account's transparent receivers")
            .into_keys()
            .find_map(|receiver| receiver.legacy().copied())
            .expect("the account's default unified address has a transparent receiver")
            .encode(db.params());

        completes(sign_message::call(&db, &keystore, &address, "zallet#708"))
            .await
            .expect("signs with the address's key");
    });
}

/// Standalone metadata must not imply that the keystore holds a private key.
#[cfg(feature = "zcashd-import")]
#[test]
fn signmessage_handles_standalone_sources_on_a_saturated_pool() {
    use transparent::address::TransparentAddress;
    use zcash_keys::keys::transparent::Key;

    let datadir = tempfile::tempdir().unwrap();
    run_async(|| async {
        let (keystore, db, account) = wallet_with_account(&datadir).await;
        let secret = secp256k1::SecretKey::from_secret_bytes([1; 32]).unwrap();
        let pubkey = secret.public_key();
        let address = TransparentAddress::from_pubkey(&pubkey);
        db.handle()
            .await
            .unwrap()
            .import_standalone_transparent_address(account, address)
            .unwrap();

        for with_pubkey in [false, true] {
            if with_pubkey {
                db.handle()
                    .await
                    .unwrap()
                    .import_standalone_transparent_pubkey(account, pubkey)
                    .unwrap();
            }
            let error = completes(sign_message::call(
                &db,
                &keystore,
                &address.encode(db.params()),
                "standalone",
            ))
            .await
            .expect_err("an address or public key alone cannot sign");
            assert_eq!(
                (error.code(), error.message()),
                (LegacyCode::Wallet as i32, "Private key not available")
            );
        }

        keystore
            .encrypt_and_store_standalone_transparent_key(&Key::new(secret, true))
            .await
            .unwrap();
        let signature = completes(sign_message::call(
            &db,
            &keystore,
            &address.encode(db.params()),
            "standalone",
        ))
        .await
        .expect("signs with the stored standalone key");
        let signature: String =
            serde_json::from_value(serde_json::to_value(signature).unwrap()).unwrap();
        let verified = super::verify_message::call(
            db.params(),
            &address.encode(db.params()),
            &signature,
            "standalone",
        )
        .unwrap();
        assert!(serde_json::to_value(verified).unwrap().as_bool().unwrap());

        let script_address = TransparentAddress::ScriptHash([0; 20]).encode(db.params());
        let error = completes(sign_message::call(
            &db,
            &keystore,
            &script_address,
            "standalone",
        ))
        .await
        .expect_err("P2SH addresses cannot sign messages");
        assert_eq!(
            (error.code(), error.message()),
            (LegacyCode::Type as i32, "Address does not refer to key")
        );
    });
}

/// `z_exportviewingkey` for a bare Sapling address reads the account through the wallet
/// database, decrypts the seed via the keystore, and re-derives the key; with one
/// pooled connection those must not overlap.
#[test]
fn z_exportviewingkey_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, account_id) = wallet_with_account(&datadir).await;

        let sapling_addr = db
            .handle()
            .await
            .expect("acquires the pool's only connection")
            .as_ref()
            .get_unified_full_viewing_keys()
            .expect("lists the wallet's UFVKs")
            .remove(&account_id)
            .expect("the account has a UFVK")
            .sapling()
            .expect("the account's UFVK has a Sapling component")
            .default_address()
            .1;
        let zaddr = encode_payment_address(
            zcash_address::constants::hrp_sapling_payment_address(db.params().network_type()),
            &sapling_addr,
        );

        completes(z_export_viewing_key::call(
            &db,
            &keystore,
            &zaddr,
            Some(false),
        ))
        .await
        .expect("exports the viewing key");
    });
}

/// `z_getbalanceforaccount` with a ZIP 32 account index resolves the account through
/// the keystore and the wallet database before reading the summary; completing (here
/// with the in-warmup refusal, since nothing has been synced) is the regression
/// property.
#[test]
fn z_getbalanceforaccount_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, _account_id) = wallet_with_account(&datadir).await;

        let result = completes(z_get_balance_for_account::call(
            &db,
            &keystore,
            JsonValue::Number(0u32.into()),
            None,
        ))
        .await;

        // Whether the unsynced wallet yields a summary is `zcash_client_sqlite`'s
        // decision, not this method's; the account must at least have resolved, so
        // anything but success or the in-warmup refusal (asserted by code, so a
        // reworded or localised message cannot widen this into accepting any error)
        // would be a regression in the staging.
        if let Err(e) = result {
            assert_equal_warmup_code(&e);
        }
    });
}

/// Asserts that an error is the in-warmup refusal, `zcashd`'s `RPC_IN_WARMUP`.
fn assert_equal_warmup_code(e: &jsonrpsee::types::ErrorObjectOwned) {
    assert_eq!(
        e.code(),
        LegacyCode::InWarmup as i32,
        "expected the in-warmup refusal, got: {e}",
    );
}

/// `z_recoveraccounts` reads the wallet's chain height, decrypts the named seed via the
/// keystore, and imports the accounts; with one pooled connection those must not
/// overlap.
#[test]
fn z_recoveraccounts_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db) =
            keystore_and_database_with_config(&datadir, Some(SINGLE_CONNECTION), |_| {}).await;
        let seed_fp = keystore
            .encrypt_and_store_mnemonic(phrase([3; 32]), BackupStatus::Confirmed)
            .await
            .expect("stores the mnemonic");

        // Record a chain height, as the sync engine would; `z_recoveraccounts` refuses
        // to pick a recovery window without one.
        db.handle()
            .await
            .expect("acquires the pool's only connection")
            .as_mut()
            .update_chain_tip(recorded_tip(db.params()))
            .expect("records the chain tip");

        // A birthday at genesis needs no treestate (which `MockChainView` does not
        // serve). The parameters go through serde because `AccountParameter`'s fields
        // are private to its module, exactly as they arrive over the RPC interface.
        let params_json = format!(
            r#"[{{"name": "recovered", "seedfp": "{seed_fp}", "zip32_account_index": 0, "birthday_height": 0}}]"#,
        );
        let accounts: Vec<recover_accounts::AccountParameter<'_>> =
            serde_json::from_str(&params_json).expect("well-formed account parameters");

        let chain = MockChain::reporting(Vec::new(), 0);
        let (decryptor, _engine) = WalletSync::build_decryptor();

        completes(recover_accounts::call(
            &db, &keystore, chain, &decryptor, accounts,
        ))
        .await
        .expect("recovers the account");

        // The account exists in the wallet: exactly one, the one just recovered.
        let account_ids = db
            .handle()
            .await
            .expect("acquires the pool's only connection")
            .as_ref()
            .get_account_ids()
            .expect("lists accounts");
        assert_eq!(account_ids.len(), 1);
    });
}

/// `z_importkey` interleaves wallet reads with keystore encryption of the imported key;
/// with one pooled connection those must not overlap.
#[test]
fn z_importkey_completes_on_a_saturated_pool() {
    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db) =
            keystore_and_database_with_config(&datadir, Some(SINGLE_CONNECTION), |_| {}).await;

        // Record a chain height, as the sync engine would; `z_importkey` validates the
        // rescan start height against it.
        db.handle()
            .await
            .expect("acquires the pool's only connection")
            .as_mut()
            .update_chain_tip(recorded_tip(db.params()))
            .expect("records the chain tip");

        // A standalone Sapling spending key for the wallet's network, derived rather
        // than hardcoded so it tracks the canonical encoding. Rescanning from the
        // default start height (genesis) keeps the birthday off the treestate path
        // (which `MockChainView` does not serve).
        let extsk = sapling::zip32::ExtendedSpendingKey::master(&[9; 32])
            .expect("a fixed-seed master key is invalid only with negligible probability");
        let encoded = encode_extended_spending_key(
            zcash_keys::constants::hrp_sapling_extended_spending_key(db.params().network_type()),
            &extsk,
        );

        let chain = MockChain::reporting(Vec::new(), 0);
        let (decryptor, _engine) = WalletSync::build_decryptor();

        completes(import_key::call(
            &db,
            &keystore,
            chain,
            &decryptor,
            &encoded,
            Some("yes"),
            None,
        ))
        .await
        .expect("imports the key");

        // The imported key's account exists in the wallet: exactly one.
        let account_ids = db
            .handle()
            .await
            .expect("acquires the pool's only connection")
            .as_ref()
            .get_account_ids()
            .expect("lists accounts");
        assert_eq!(account_ids.len(), 1);
    });
}

/// An account from `z_getnewaccount` and an account from `z_recoveraccounts` have the ZIP 333
/// key at key index 0. An account from before these keys gets it from the keystore.
#[test]
fn new_recovered_and_old_accounts_have_a_post_quantum_key() {
    /// The ZIP 32 account index of the recovered account.
    const RECOVERED_INDEX: u32 = 5;

    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, old) = wallet_with_account(&datadir).await;
        remove_pq_keys(&db).await;
        let seed_fp = *keystore
            .list_seed_fingerprints()
            .await
            .unwrap()
            .iter()
            .next()
            .expect("the wallet has one seed");
        let seed = keystore.decrypt_seed(&seed_fp).await.unwrap();

        completes(keystore.make_missing_pq_keys()).await;
        assert_eq!(stored_pq_receivers(&db).await, 1);
        assert_has_first_pq_key(&db, old, &seed, AccountId::ZERO).await;

        let chain = MockChain::reporting(Vec::new(), 0);
        let (decryptor, _engine) = WalletSync::build_decryptor();
        completes(get_new_account::call(
            &db,
            &keystore,
            chain.clone(),
            &decryptor,
            "new",
            None,
        ))
        .await
        .expect("creates the account");
        let recovered = format!(
            r#"[{{"name": "recovered", "seedfp": "{seed_fp}", "zip32_account_index": {RECOVERED_INDEX}, "birthday_height": 0}}]"#,
        );
        completes(recover_accounts::call(
            &db,
            &keystore,
            chain,
            &decryptor,
            serde_json::from_str(&recovered).unwrap(),
        ))
        .await
        .expect("recovers the account");

        let accounts = {
            let wallet = db.handle().await.unwrap();
            let ids = wallet.get_account_ids().unwrap();
            ids.into_iter()
                .map(|id| {
                    let account = wallet.get_account(id).unwrap().unwrap();
                    let derivation = account.source().key_derivation().unwrap();
                    (id, derivation.account_index())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(accounts.len(), 3);
        assert_eq!(stored_pq_receivers(&db).await, accounts.len());
        for (account, zip32_index) in accounts {
            assert_has_first_pq_key(&db, account, &seed, zip32_index).await;
        }
    });
}

/// Zallet stores the post-quantum receiver of an account, but does not issue its address.
/// Each RPC that reads the receivers, addresses or funds of an account must give the same
/// response with the receiver as without it. None may accept the address as the wallet's own.
#[test]
fn a_stored_post_quantum_receiver_changes_no_rpc() {
    fn response<T: serde::Serialize>(result: RpcResult<T>) -> Result<JsonValue, (i32, String)> {
        result
            .map(|response| serde_json::to_value(response).unwrap())
            .map_err(|e| (e.code(), e.message().to_owned()))
    }

    let datadir = tempfile::tempdir().unwrap();

    run_async(|| async {
        let (keystore, db, account) = wallet_with_account(&datadir).await;
        // The balance methods need a scanned block.
        scan_empty_block(&db, recorded_tip(db.params())).await;
        let pq_address = {
            let receiver = db
                .handle()
                .await
                .unwrap()
                .get_pq_receiver_for_index(account, PqKeyIndex::ZERO)
                .unwrap()
                .expect("a new account has the receiver");
            UnifiedAddress::from_pq_p2sh_receiver(None, receiver, None, None).encode(db.params())
        };
        let uuid = account.expose_uuid().to_string();
        // The RPC requires each receiver, and a Sapling key has no receiver at some indices.
        let (_, diversifier_index) = {
            let wallet = db.handle().await.unwrap();
            let account = wallet.get_account(account).unwrap().unwrap();
            let ufvk = account.ufvk().expect("a derived account has a viewing key");
            ufvk.default_address(UnifiedAddressRequest::unsafe_custom(
                Require, Require, Require,
            ))
            .unwrap()
        };

        #[expect(
            clippy::await_holding_invalid_type,
            reason = "`list_transactions` takes a connection and acquires no other one"
        )]
        let responses = async || {
            let mut responses = vec![];
            // This exposes the address at the index, so it is first.
            responses.push(response(
                get_address_for_account::call(
                    &db,
                    keystore.clone(),
                    JsonValue::String(uuid.clone()),
                    None,
                    Some(diversifier_index.into()),
                )
                .await,
            ));
            {
                let handle = db.handle().await.unwrap();
                let wallet = handle.as_ref();
                responses.extend([
                    response(list_addresses::call(wallet)),
                    response(list_accounts::call(wallet, Some(true))),
                    response(get_account::call(wallet, uuid.clone())),
                    response(list_unspent::call(wallet, Some(0), None, None, None, None)),
                    response(get_balances::call(wallet, None)),
                    response(z_get_total_balance::call(wallet, None, Some(true))),
                ]);
            }
            responses.push(response(
                z_get_balance_for_account::call(
                    &db,
                    &keystore,
                    JsonValue::String(uuid.clone()),
                    None,
                )
                .await,
            ));
            responses.push({
                let handle = db.handle().await.unwrap();
                let wallet = handle.as_ref();
                response(list_transactions::call(wallet, None, None, None, None, None).await)
            });
            for response in &responses {
                assert!(response.is_ok(), "{response:?}");
            }
            responses.push(response(
                z_export_viewing_key::call(&db, &keystore, &pq_address, None).await,
            ));
            responses.push(response({
                let address = Address::decode(db.params(), &pq_address).unwrap();
                get_account_for_address(db.handle().await.unwrap().as_ref(), &address)
                    .map(|account| account.id().expose_uuid().to_string())
            }));
            responses
        };

        assert_eq!(stored_pq_receivers(&db).await, 1);
        let with_receiver = responses().await;
        remove_pq_keys(&db).await;
        let without_receiver = responses().await;

        assert_eq!(with_receiver, without_receiver);
    });
}
