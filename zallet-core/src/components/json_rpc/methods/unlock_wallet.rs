use age::secrecy::SecretString;
use documented::Documented;
use jsonrpsee::core::RpcResult;
use schemars::JsonSchema;
use serde::Serialize;

use crate::components::{
    json_rpc::server::LegacyCode,
    keystore::{KeyStore, KeystoreError},
};

/// Response to a `walletpassphrase` RPC request.
pub(crate) type Response = RpcResult<ResultType>;

/// Empty result indicating success.
#[derive(Clone, Debug, Serialize, Documented, JsonSchema)]
#[serde(transparent)]
pub(crate) struct ResultType(());

pub(super) const PARAM_PASSPHRASE_DESC: &str =
    "The passphrase for decrypting the wallet's age identity.";
pub(super) const PARAM_TIMEOUT_DESC: &str = "Time in seconds after which the wallet will relock.";

pub(crate) async fn call(keystore: &KeyStore, passphrase: SecretString, timeout: u64) -> Response {
    if !keystore.uses_encrypted_identities() {
        return Err(LegacyCode::WalletWrongEncState.with_static(
            "Error: running with an unencrypted wallet, but walletpassphrase was called.",
        ));
    }

    match keystore.unlock(passphrase, timeout).await {
        Ok(()) => {
            keystore.make_missing_pq_keys().await;
            Ok(ResultType(()))
        }
        Err(KeystoreError::IncorrectPassphrase) => Err(LegacyCode::WalletPassphraseIncorrect
            .with_static("Error: The wallet passphrase entered was incorrect.")),
        Err(KeystoreError::TimeoutTooLarge) => Err(LegacyCode::InvalidParameter
            .with_static("Error: timeout is too large; please choose a smaller value.")),
        Err(KeystoreError::MissingRecipients) => Err(LegacyCode::WalletWrongEncState.with_static(
            "Error: running with an unencrypted wallet, but walletpassphrase was called.",
        )),
        // Recipient-initialization errors cannot occur while unlocking, but map them
        // faithfully in case that ever changes.
        Err(e @ (KeystoreError::EmptyRecipients | KeystoreError::RecipientIndirection(_))) => {
            Err(LegacyCode::Wallet.with_message(format!("Error: {e}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use age::secrecy::SecretString;
    use secrecy::SecretVec;
    use tempfile::tempdir;
    use zcash_client_backend::data_api::{AccountBirthday, WalletWrite, chain::ChainState};
    use zcash_primitives::block::BlockHash;
    use zcash_protocol::consensus::H0;
    use zip32::AccountId;

    use super::call;
    use crate::components::{
        json_rpc::server::LegacyCode,
        keystore::{
            BackupStatus,
            pq::testing::{assert_has_first_pq_key, remove_pq_keys, stored_pq_receivers},
            testing::{locked_keystore_and_database, phrase, run_async},
        },
    };

    /// The passphrase of the test wallet.
    const PASSPHRASE: &str = "correct";

    /// The time in seconds for which the tests unlock the wallet. It is longer than a test.
    const UNLOCK_SECONDS: u64 = 3600;

    /// An unlock makes the post-quantum key of an account that has none. A locked wallet
    /// writes nothing. A failure to make the key does not change the result of the unlock, and
    /// the next unlock tries again.
    #[test]
    fn an_unlock_makes_the_missing_post_quantum_keys() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, db) = locked_keystore_and_database(&datadir, PASSPHRASE).await;
            let mnemonic = phrase([1; 32]);
            let seed = SecretVec::new(mnemonic.to_seed("").to_vec());
            keystore
                .encrypt_and_store_mnemonic(mnemonic, BackupStatus::Confirmed)
                .await
                .unwrap();
            let birthday =
                AccountBirthday::from_parts(ChainState::empty(H0, BlockHash([0; 32])), None);
            let (account, _) = db
                .handle()
                .await
                .unwrap()
                .create_account("", &seed, &birthday, None)
                .unwrap();
            remove_pq_keys(&db).await;
            let unlock = |passphrase: &str| {
                let passphrase = SecretString::from(passphrase.to_owned());
                call(&keystore, passphrase, UNLOCK_SECONDS)
            };
            let execute = async |sql: &str| {
                let wallet = db.handle().await.unwrap();
                wallet.with_raw_mut(|conn, _| conn.execute_batch(sql).unwrap());
            };

            keystore.make_missing_pq_keys().await;
            assert_eq!(stored_pq_receivers(&db).await, 0);

            let error = unlock("wrong").await.unwrap_err();
            assert_eq!(error.code(), LegacyCode::WalletPassphraseIncorrect as i32);
            assert_eq!(stored_pq_receivers(&db).await, 0);

            execute(
                "CREATE TRIGGER fault BEFORE INSERT ON addresses
                 BEGIN SELECT RAISE(ABORT, 'planted fault'); END",
            )
            .await;
            unlock(PASSPHRASE).await.unwrap();
            assert!(!keystore.is_locked().await);
            assert_eq!(stored_pq_receivers(&db).await, 0);

            execute("DROP TRIGGER fault").await;
            unlock(PASSPHRASE).await.unwrap();
            assert_eq!(stored_pq_receivers(&db).await, 1);
            assert_has_first_pq_key(&db, account, &seed, AccountId::ZERO).await;
        });
    }
}
