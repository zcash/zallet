//! The Zallet keystore.
//!
//! # Design
//!
//! Zallet uses `zcash_client_sqlite` for its wallet, which handles viewing capabilities
//! itself, while leaving key material handling to the application which may have secure
//! storage capabilities (such as provided by mobile platforms). Given that Zallet is a
//! server wallet, we do not assume any secure storage capabilities are available, and
//! instead encrypt key material ourselves.
//!
//! Zallet stores key material (mnemonic seed phrases, standalone spending keys, etc) in
//! the same database as `zcash_client_sqlite`. This simplifies backups (as the wallet
//! operator only has a single database file for both transaction data and key material),
//! and helps to avoid inconsistent state.
//!
//! Zallet uses [`age`] to encrypt key material. age is built around the concept of
//! "encryption recipients" and "decryption identities", and provides several features:
//!
//! - Once the wallet has been initialized for an identity file, spending key material can
//!   be securely added to the wallet at any time without requiring the identity file.
//! - Key material can be encrypted to multiple recipients, which enables wallet operators
//!   to add redundancy to their backup strategies.
//!   - For example, an operator could configure Zallet with an online identity file used
//!     for regular wallet operations, and an offline identity file used to recover the
//!     key material from the wallet database if the online identity file is lost).
//! - Identity files can themselves be encrypted with a passphrase, allowing the wallet
//!   operator to limit the time for which the age identities are present in memory.
//! - age supports plugins for its encryption and decryption, which enable identities to
//!   be stored on hardware tokens like YubiKeys, or managed by a corporate KMS.
//!
//! ```text
//!  Disk
//! ┌───────────────────────┐       ┌──────────┐
//! │      ┌───────────┐    │       │Passphrase│
//! │      │  File or  │    │       └──────────┘
//! │      │zallet.toml│    │             │
//! │      └───────────┘    │             ▼
//! │            │          │       ┌──────────┐
//! │            ▼          │       │ Decrypt  │
//! │    ┌──────────────┐   │ ┌ ─ ─▶│identities│─ ─ ┐
//! │    │ age identity │   │       └──────────┘
//! │    │     file     │───┼─┘─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─│
//! │    └──────────────┘   │                       │   Memory
//! │                       │             ┌ ─ ─ ─ ─ ┼ ─ ─ ─ ─ ┐
//! │  Database ┌───────────┼─────┐                 ▼
//! │ ┌ ─ ─ ─ ─ ┼ ─ ─ ─ ─ ┐ │     │       │ ┌───────────────┐ │
//! │           ▼           │     └─────────│age identities │──┐
//! │ │ ┌───────────────┐ │ │             │ └───────────────┘ ││
//! │   │age recipients │───┼─────┐                            │
//! │ │ └───────────────┘ │ │     ▼       │    ┌─────────┐    ││  ┌───────────┐
//! │                       │ ┌───────┐        │   Key   │     │  │Transaction│
//! │ │                   │ │ │encrypt│◀┬─┼────│material │────┼┼─▶│  signing  │
//! │     ┌───────────┐     │ └───────┘        └─────────┘     │  └───────────┘
//! │ │   │    age    │   │ │     │     │ │         ▲         ││
//! │     │ciphertext │◀────┼─────┘        ─ ─ ─ ─ ─│─ ─ ─ ─ ─ │
//! │ │   └───────────┘   │ │           │           │          │
//! │  ─ ─ ─ ─ ─│─ ─ ─ ─ ─  │      ┌─────────┐      │          │
//! └───────────┼───────────┘      │Query KMS│      │          │
//!             │                  └─────────┘      │          │
//!             │                       │           │          │
//!             │                               ┌───────┐      │
//!             └───────────────────────┴──────▶│decrypt│◀─────┘
//!                                             └───────┘
//! ```
//!
//! TODO: Integrate or remote thes other notes:
//!
//! - Store recipients in the keystore as common bundles (a la Tink keysets).
//! - Whenever an identity file is directly visible, check it matches the recipients, to
//!   discover incorrect or outdated identity files ASAP.
//!
//! - Encrypt the seed phrase(s) with age, derive any needed keys on-the-fly after
//!   requesting decryption of the relevant seed phrase.
//!   - Could support any or all of the following encryption methods:
//!     - "native identity file" (only plaintext on disk is the age identity, and that
//!       could be on a different disk)
//!     - "passphrase" (like zcashd's experimental wallet encryption)
//!       - The closest analogue to zcashd's experimental wallet encryption would be a
//!         passphrase-encrypted native identity file: need passphrase once to decrypt the
//!         age identity into memory, and then can use the identity to decrypt and access
//!         seed phrases on-the-fly.
//!       - An advantage over the zcashd approach is that you don't need the wallet to be
//!         decrypted in order to import or generate new seed phrases / key material
//!         (zcashd used solely symmetric crypto; native age identities use asymmetric).
//!       - Current downside is that because of the above, encrypted key material would be
//!         quantum-vulnerable (but ML-KEM support is in progress for the age ecosystem).
//!     - "plugin" (enabling key material to be encrypted in a user-specified way e.g. to
//!       a YubiKey, or a corporate KMS)
//!       - Might also want a hybrid approach here to allow for on-first-use decryption
//!         requests rather than every-time decryption requests. Or maybe we want to
//!         support both.
//!   - Zallet would be configured with a corresponding age identity for encrypting /
//!     decrypting seed phrases.
//!   - If the age identity is native and unencrypted, that means Zallet can access seed
//!     phrases whenever it wants. This would be useful in e.g. a Docker deployment, where
//!     the identity could be decrypted during deployment and injected into the correct
//!     location (e.g. via a custom volume).
//!   - If the age identity is passphrase-encrypted, then we could potentially enable the
//!     Bitcoin Core-inherited JSON-RPC methods for decrypting the wallet as the
//!     passphrase UI. The decrypted age identity would be cached in memory until either
//!     an explicit eviction via JSON-RPC or node shutdown.
//!   - If the age identity uses a plugin, then as long as the plugin doesn't require user
//!     interaction the wallet could request decryption on-the-fly during spend actions,
//!     or explicitly via JSON-RPC (with no passphrase).
//!   - If the age identity uses a plugin, and user interaction is required, then we
//!     couldn't support this without Zallet gaining some kind of UI (TUI or GUI) for
//!     users to interact with. Maybe this could be via a dedicated (non-JSON) RPC
//!     protocol between a zallet foobar command and a running zallet start process?
//!     Probably out of scope for the initial impl.

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bip0039::{English, Mnemonic};
use rusqlite::{OptionalExtension, named_params};
use secrecy::{ExposeSecret, SecretString, SecretVec, Zeroize};
use subtle::ConstantTimeEq;
use tokio::{
    sync::{Mutex, RwLock},
    task::JoinHandle,
    time,
};
use zcash_client_sqlite::ExtensionTransaction;
use zip32::fingerprint::SeedFingerprint;

use crate::network::Network;
use crate::{
    config::ZalletConfig,
    error::{Error, ErrorKind},
};

use super::database::Database;

use crate::fl;

use sapling::zip32::{DiversifiableFullViewingKey, ExtendedSpendingKey};

pub(super) mod db;

mod error;
pub(crate) use error::KeystoreError;

#[cfg(feature = "zcashd-import")]
pub(crate) mod zewif;

type RelockTask = (SystemTime, JoinHandle<()>);

/// Whether the wallet operator is known to hold a copy of a mnemonic phrase outside the
/// wallet, at the moment Zallet stores that phrase.
///
/// This is not a claim about the quality of the operator's backup, which Zallet cannot
/// observe. It distinguishes a phrase that has provably passed through the operator's
/// hands from one that has only ever existed inside this wallet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackupStatus {
    /// The operator supplied this phrase, and so must already have had it to hand.
    Confirmed,

    /// Zallet is the only place this phrase is known to exist. Spend authority will not
    /// be derived from its seed until the operator confirms having recorded it, unless
    /// `keystore.require_backup` is disabled.
    Unconfirmed,
}

impl BackupStatus {
    fn is_confirmed(self) -> bool {
        matches!(self, BackupStatus::Confirmed)
    }
}

/// Why [`KeyStore::select_seed`] could not choose a mnemonic seed to act on.
pub(crate) enum SeedSelectionError {
    /// Reading the wallet's seeds failed.
    Database(Error),

    /// The wallet holds no mnemonic phrases at all.
    NoSeeds,

    /// The wallet holds several phrases and the caller named none of them.
    Ambiguous,

    /// The caller named a fingerprint the wallet does not hold.
    Unknown,
}

#[derive(Clone)]
pub(crate) struct KeyStore {
    db: Database,

    /// A ciphertext ostensibly containing encrypted age identities, or `None` if the
    /// keystore is not using runtime-encrypted identities.
    encrypted_identities: Option<Vec<u8>>,

    /// The in-memory cache of age identities for decrypting key material.
    identities: Arc<RwLock<Vec<Box<dyn age::Identity + Send + Sync>>>>,

    /// Task that will re-lock the keystore if it has been temporarily unlocked.
    relock_task: Arc<Mutex<Option<RelockTask>>>,

    /// Whether a mnemonic's backup must be confirmed before Zallet will derive new spend
    /// authority from its seed.
    require_backup: bool,
}

impl fmt::Debug for KeyStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyStore").finish_non_exhaustive()
    }
}

impl KeyStore {
    pub(crate) fn new(config: &ZalletConfig, db: Database) -> Result<Self, Error> {
        // TODO: Maybe support storing the identity in `zallet.toml` instead of as a
        //       separate file on disk?
        //       https://github.com/zcash/zallet/issues/253
        let path = config.encryption_identity();
        if !path.exists() {
            return Err(ErrorKind::Init
                .context(fl!(
                    "err-init-identity-not-found",
                    path = path.display().to_string(),
                ))
                .into());
        }

        let (encrypted_identities, identities) = {
            let mut identity_data = vec![];
            File::open(&path)
                .map_err(|e| ErrorKind::Init.context(e))?
                .read_to_end(&mut identity_data)
                .map_err(|e| ErrorKind::Init.context(e))?;

            // Try parsing as an encrypted age identity.
            match age::Decryptor::new_buffered(age::armor::ArmoredReader::new(
                identity_data.as_slice(),
            )) {
                Ok(decryptor) => {
                    // Only passphrase-encrypted age identities are supported.
                    if age::encrypted::EncryptedIdentity::new(decryptor, age::NoCallbacks, None)
                        .is_none()
                    {
                        return Err(ErrorKind::Init
                            .context(fl!(
                                "err-init-identity-not-passphrase-encrypted",
                                path = path.display().to_string(),
                            ))
                            .into());
                    }

                    (Some(identity_data), vec![])
                }
                _ => {
                    identity_data.zeroize();

                    // Try parsing as multiple single-line age identities.
                    let identity_file = age::IdentityFile::from_file(
                        path.to_str()
                            .ok_or_else(|| {
                                ErrorKind::Init.context(fl!(
                                    "err-init-path-not-utf8",
                                    path = path.display().to_string(),
                                ))
                            })?
                            .to_string(),
                    )
                    .map_err(|e| ErrorKind::Init.context(e))?
                    .with_callbacks(age::cli_common::UiCallbacks);
                    let identities = identity_file.into_identities().map_err(|e| {
                        ErrorKind::Init.context(fl!(
                            "err-init-identity-not-usable",
                            path = path.display().to_string(),
                            error = e.to_string(),
                        ))
                    })?;

                    (None, identities)
                }
            }
        };

        Ok(Self {
            db,
            encrypted_identities,
            identities: Arc::new(RwLock::new(identities)),
            relock_task: Arc::new(Mutex::new(None)),
            require_backup: config.require_backup(),
        })
    }

    /// Returns `true` if the keystore's age identities are runtime-encrypted.
    ///
    /// When this returns `true`, [`Self::is_locked`] must return `false` in order to have
    /// access to spending key material.
    pub(crate) fn uses_encrypted_identities(&self) -> bool {
        self.encrypted_identities.is_some()
    }

    /// Returns `true` if the keystore's age identities are not available for decrypting
    /// key material.
    ///
    /// - If [`Self::uses_encrypted_identities`] returns `false`, this always returns
    ///   `true`.
    /// - If [`Self::uses_encrypted_identities`] returns `true`, this returns `true` when
    ///   [`Self::unlocked_until`] returns `None`.
    pub(crate) async fn is_locked(&self) -> bool {
        self.identities.read().await.is_empty()
    }

    /// Returns the [`SystemTime`] at which the keystore will re-lock, if it is currently
    /// unlocked.
    ///
    /// - To unlock the keystore or extend this time, use [`Self::unlock`].
    /// - To re-lock the keystore before this time, use [`Self::lock`].
    pub(crate) async fn unlocked_until(&self) -> Option<SystemTime> {
        let relock_task = self.relock_task.lock().await;
        relock_task
            .as_ref()
            .and_then(|(deadline, task)| (!task.is_finished()).then_some(*deadline))
    }

    /// Decrypts the keystore's [`age::IdentityFile`] using the given passphrase.
    pub(crate) async fn decrypt_identity_file<C: age::Callbacks>(
        &self,
        callbacks: C,
    ) -> Result<Option<age::IdentityFile<age::NoCallbacks>>, Error> {
        let encrypted_identities = match &self.encrypted_identities {
            Some(data) => data,
            // If the keystore isn't encrypted, we don't need to do anything.
            None => return Ok(None),
        };

        let decryptor = age::Decryptor::new_buffered(age::armor::ArmoredReader::new(
            encrypted_identities.as_slice(),
        ))
        .expect("validated on start");

        let encrypted_identity = age::encrypted::EncryptedIdentity::new(decryptor, callbacks, None)
            .expect("validated on start");

        encrypted_identity
            .decrypt(None)
            .map(|identity_file| Some(identity_file.with_callbacks(age::NoCallbacks)))
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    /// Unlocks the keystore using the given passphrase.
    ///
    /// The keystore will be re-locked after `timeout` seconds. Calling this method again
    /// before the existing timeout expires will reset the timeout.
    pub(crate) async fn unlock(
        &self,
        passphrase: age::secrecy::SecretString,
        timeout: u64,
    ) -> Result<(), KeystoreError> {
        // Compute the absolute re-lock deadline up front, rejecting timeouts so large
        // that the addition would overflow `SystemTime` (which would otherwise panic).
        let duration = Duration::from_secs(timeout);
        let relock_at = SystemTime::now()
            .checked_add(duration)
            .ok_or(KeystoreError::TimeoutTooLarge)?;

        // Prepare a callback that only responds to passphrase requests.
        #[derive(Clone)]
        struct PassphraseCallbacks(age::secrecy::SecretString);
        impl age::Callbacks for PassphraseCallbacks {
            fn display_message(&self, _: &str) {}
            fn confirm(&self, _: &str, _: &str, _: Option<&str>) -> Option<bool> {
                unreachable!()
            }
            fn request_public_string(&self, _: &str) -> Option<String> {
                unreachable!()
            }
            fn request_passphrase(&self, _: &str) -> Option<age::secrecy::SecretString> {
                Some(self.0.clone())
            }
        }

        let identity_file = match self
            .decrypt_identity_file(PassphraseCallbacks(passphrase))
            .await
        {
            Ok(Some(identity_file)) => identity_file,
            _ => return Err(KeystoreError::IncorrectPassphrase),
        };

        let decrypted_identities = match identity_file.into_identities() {
            Ok(identities) => identities,
            Err(_) => return Err(KeystoreError::IncorrectPassphrase),
        };

        // If there is an existing relock task, abort it so we don't race while writing
        // the decrypted identities.
        let mut relock_task = self.relock_task.lock().await;
        if let Some((_, existing_timeout)) = relock_task.take() {
            existing_timeout.abort();
            // Wait for the task to either finish or abort, to ensure there's zero
            // possibility of the `decrypted_identities` write below being cleared.
            let _ = existing_timeout.await;
        }

        *self.identities.write().await = decrypted_identities;

        // Start a task to relock the keystore after the given timeout.
        let identities = self.identities.clone();
        *relock_task = Some((
            relock_at,
            crate::spawn!("Keystore relock", async move {
                time::sleep(duration).await;
                identities.write().await.clear();
            }),
        ));

        Ok(())
    }

    /// Unlocks the keystore for the remainder of the current process, prompting on the
    /// terminal for the identity file's passphrase if it has one.
    ///
    /// This is for one-shot CLI commands, whose process exits long before any re-lock
    /// timeout would matter; a long-running `zallet start` should use [`Self::unlock`]
    /// instead, so that the identities do not stay in memory indefinitely.
    ///
    /// Does nothing if the keystore's identity file is not passphrase-encrypted, since
    /// its identities are already loaded.
    pub(crate) async fn unlock_on_terminal(&self) -> Result<(), Error> {
        let identity_file = match self
            .decrypt_identity_file(age::cli_common::UiCallbacks)
            .await?
        {
            Some(identity_file) => identity_file,
            None => return Ok(()),
        };

        *self.identities.write().await = identity_file
            .into_identities()
            .map_err(|e| ErrorKind::Generic.context(e))?;

        Ok(())
    }

    /// Clears the in-memory cache of age identities, locking the keystore.
    pub(crate) async fn lock(&self) {
        // If the keystore isn't encrypted, we don't want to clear the cached identities.
        if !self.uses_encrypted_identities() {
            return;
        }

        // Any existing relock task is now unnecessary.
        let mut relock_task = self.relock_task.lock().await;
        if let Some((_, existing_timeout)) = relock_task.take() {
            existing_timeout.abort();
            // Wait for the task to either finish or abort, to ensure there's zero
            // possibility of a subsequent `unlock` having its identities cleared.
            let _ = existing_timeout.await;
        }

        self.identities.write().await.clear();
    }

    async fn with_db<T>(
        &self,
        f: impl FnOnce(&rusqlite::Connection, &Network) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.db.handle().await?.with_raw(f)
    }

    async fn with_db_mut<T>(
        &self,
        f: impl FnOnce(&mut rusqlite::Connection, &Network) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.db.handle().await?.with_raw_mut(f)
    }

    /// Sets the age recipients for this keystore.
    ///
    /// It is the caller's responsibility to ensure that the corresponding age identities
    /// are known.
    pub(crate) async fn initialize_recipients(
        &self,
        recipient_strings: Vec<String>,
    ) -> Result<(), Error> {
        // Validate up front so a malformed or empty recipient set fails initialization
        // with a clear error, instead of being stored and then breaking the wallet at
        // the first attempt to encrypt key material.
        if recipient_strings.is_empty() {
            return Err(ErrorKind::Generic
                .context(KeystoreError::EmptyRecipients)
                .into());
        }
        Encryptor::parse_recipient_strings(recipient_strings.clone())?;

        let now = ::time::OffsetDateTime::now_utc();

        self.with_db_mut(|conn, _| {
            // Use an explicit transaction so the emptiness check and the inserts are
            // atomic: either every recipient is committed or none are. This prevents a
            // partial write (e.g. from a disk-full or I/O error mid-loop) from committing
            // an incomplete recipient set that the one-shot guard below would then refuse
            // to ever repair.
            let tx = conn
                .transaction()
                .map_err(|e| ErrorKind::Generic.context(e))?;

            // If the wallet has any existing recipients, fail (we would instead need to
            // re-encrypt the wallet).
            let existing_recipients: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM ext_zallet_keystore_age_recipients",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| ErrorKind::Generic.context(e))?;
            if existing_recipients != 0 {
                return Err(ErrorKind::Generic
                    .context(fl!("err-keystore-already-initialized"))
                    .into());
            }

            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO ext_zallet_keystore_age_recipients
                        VALUES (:recipient, :added)",
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?;

                for recipient in recipient_strings {
                    stmt.execute(named_params! {
                        ":recipient": recipient,
                        ":added": now,
                    })
                    .map_err(|e| ErrorKind::Generic.context(e))?;
                }
            }

            tx.commit().map_err(|e| ErrorKind::Generic.context(e))?;

            Ok(())
        })
        .await?;

        Ok(())
    }

    /// Constructs the encryptor for this wallet using the recipients from the database.
    ///
    /// Returns an error if there are no age recipients.
    pub(crate) async fn encryptor(&self) -> Result<Encryptor, Error> {
        let encryptor = self.maybe_encryptor().await?;
        if encryptor.is_empty() {
            Err(ErrorKind::Generic
                .context(KeystoreError::MissingRecipients)
                .into())
        } else {
            Ok(encryptor)
        }
    }

    /// Constructs the encryptor for this wallet using the recipients from the database.
    ///
    /// Unlike [`Self::encryptor`], this might return an empty encryptor.
    async fn maybe_encryptor(&self) -> Result<Encryptor, Error> {
        self.with_db(|conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT recipient
                        FROM ext_zallet_keystore_age_recipients",
                )
                .map_err(|e| ErrorKind::Generic.context(e))?;

            let rows = stmt
                .query_map([], |row| row.get(0))
                .map_err(|e| ErrorKind::Generic.context(e))?;
            let recipient_strings = rows
                .collect::<Result<_, _>>()
                .map_err(|e| ErrorKind::Generic.context(e))?;

            Encryptor::from_recipient_strings(recipient_strings)
        })
        .await
    }

    /// Lists the fingerprint of every seed available in the keystore.
    pub(crate) async fn list_seed_fingerprints(&self) -> Result<HashSet<SeedFingerprint>, Error> {
        self.with_db(|conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT hd_seed_fingerprint
                    FROM ext_zallet_keystore_mnemonics",
                )
                .map_err(|e| ErrorKind::Generic.context(e))?;

            let rows = stmt
                .query_map([], |row| row.get(0).map(SeedFingerprint::from_bytes))
                .map_err(|e| ErrorKind::Generic.context(e))?;

            Ok(rows
                .collect::<Result<_, _>>()
                .map_err(|e| ErrorKind::Generic.context(e))?)
        })
        .await
    }

    /// Lists the fingerprint of every legacy non-mnemonic seed available in the keystore.
    pub(crate) async fn list_legacy_seed_fingerprints(
        &self,
    ) -> Result<HashSet<SeedFingerprint>, Error> {
        self.with_db(|conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT hd_seed_fingerprint
                    FROM ext_zallet_keystore_legacy_seeds",
                )
                .map_err(|e| ErrorKind::Generic.context(e))?;

            let rows = stmt
                .query_map([], |row| row.get(0).map(SeedFingerprint::from_bytes))
                .map_err(|e| ErrorKind::Generic.context(e))?;

            Ok(rows
                .collect::<Result<_, _>>()
                .map_err(|e| ErrorKind::Generic.context(e))?)
        })
        .await
    }

    /// Stores `mnemonic` in the keystore, encrypted to the wallet's age recipients.
    ///
    /// `backup` records whether the operator is already known to hold this phrase; see
    /// [`BackupStatus`]. Storing a phrase the keystore already holds leaves the existing
    /// ciphertext in place, but a [`BackupStatus::Confirmed`] store still confirms it:
    /// re-supplying a phrase Zallet generated demonstrates possession just as
    /// [`Self::confirm_backup`] does. Confirmation is never withdrawn by a later store.
    pub(crate) async fn encrypt_and_store_mnemonic(
        &self,
        mnemonic: Mnemonic,
        backup: BackupStatus,
    ) -> Result<SeedFingerprint, Error> {
        let encryptor = self.encryptor().await?;

        let seed_bytes = SecretVec::new(mnemonic.to_seed("").to_vec());
        let seed_fp = SeedFingerprint::from_seed(seed_bytes.expose_secret()).expect("valid length");

        // Take ownership of the memory of the mnemonic to ensure it will be correctly zeroized on drop
        let mnemonic = SecretString::new(mnemonic.into_phrase());
        let encrypted_mnemonic =
            encryptor.encrypt_string(mnemonic.expose_secret(), age::armor::Format::Binary)?;

        self.with_db_mut(|conn, _| {
            conn.execute(
                "INSERT INTO ext_zallet_keystore_mnemonics
                VALUES (:hd_seed_fingerprint, :encrypted_mnemonic, :backup_confirmed)
                ON CONFLICT (hd_seed_fingerprint) DO UPDATE
                SET backup_confirmed = backup_confirmed OR excluded.backup_confirmed ",
                named_params! {
                    ":hd_seed_fingerprint": seed_fp.to_bytes(),
                    ":encrypted_mnemonic": encrypted_mnemonic,
                    ":backup_confirmed": backup.is_confirmed(),
                },
            )
            .map_err(|e| ErrorKind::Generic.context(e))?;
            Ok(())
        })
        .await?;

        Ok(seed_fp)
    }

    /// Returns `true` if the operator is known to hold a copy of the mnemonic phrase for
    /// the given seed outside the wallet.
    ///
    /// A seed the keystore has no mnemonic for is reported as unconfirmed: there is no
    /// phrase for the operator to have backed up, so no basis on which to say they have.
    pub(crate) async fn backup_confirmed(&self, seed_fp: &SeedFingerprint) -> Result<bool, Error> {
        self.with_db(|conn, _| {
            Ok(conn
                .query_row(
                    "SELECT backup_confirmed
                    FROM ext_zallet_keystore_mnemonics
                    WHERE hd_seed_fingerprint = :hd_seed_fingerprint",
                    named_params! {":hd_seed_fingerprint": seed_fp.to_bytes()},
                    |row| row.get::<_, bool>(0),
                )
                .optional()
                .map_err(|e| ErrorKind::Generic.context(e))?
                .unwrap_or(false))
        })
        .await
    }

    /// Deletes the mnemonic stored under `seed_fp`, returning whether a stored
    /// mnemonic was deleted (`false` means no mnemonic was stored under `seed_fp`).
    ///
    /// A mnemonic that any account derives from must never be deleted; this exists
    /// solely to roll back a provisionally stored mnemonic after a failed wallet
    /// import, before any account references it.
    #[cfg(feature = "zcashd-import")]
    pub(crate) async fn delete_mnemonic(&self, seed_fp: &SeedFingerprint) -> Result<bool, Error> {
        self.with_db_mut(|conn, _| {
            let deleted = conn
                .execute(
                    "DELETE FROM ext_zallet_keystore_mnemonics
                    WHERE hd_seed_fingerprint = :hd_seed_fingerprint",
                    named_params! {
                        ":hd_seed_fingerprint": seed_fp.to_bytes(),
                    },
                )
                .map_err(|e| ErrorKind::Generic.context(e))?;
            Ok(deleted > 0)
        })
        .await
    }

    /// Chooses which of the wallet's mnemonic seeds an operation should act on.
    ///
    /// A wallet holding exactly one phrase needs no fingerprint; otherwise the caller must
    /// name one, because Zallet will not pick a root of spend authority on the operator's
    /// behalf.
    pub(crate) async fn select_seed(
        &self,
        seedfp: Option<SeedFingerprint>,
    ) -> Result<SeedFingerprint, SeedSelectionError> {
        let seed_fps = self
            .list_seed_fingerprints()
            .await
            .map_err(SeedSelectionError::Database)?;

        match (seed_fps.len(), seedfp) {
            (0, _) => Err(SeedSelectionError::NoSeeds),
            (_, Some(seed_fp)) => seed_fps
                .contains(&seed_fp)
                .then_some(seed_fp)
                .ok_or(SeedSelectionError::Unknown),
            (1, None) => Ok(seed_fps.into_iter().next().expect("present")),
            (_, None) => Err(SeedSelectionError::Ambiguous),
        }
    }

    /// Returns `true` if new spend authority must not be derived from the given seed,
    /// because the operator has not confirmed that they hold its mnemonic phrase.
    pub(crate) async fn backup_required(&self, seed_fp: &SeedFingerprint) -> Result<bool, Error> {
        Ok(self.require_backup && !self.backup_confirmed(seed_fp).await?)
    }

    /// Records that the operator holds a copy of the mnemonic phrase for the given seed.
    ///
    /// The caller is responsible for having established that: this writes the conclusion,
    /// it does not check it. See the `confirm-backup` command.
    ///
    /// Returns an error if the keystore holds no mnemonic with this fingerprint.
    pub(crate) async fn confirm_backup(&self, seed_fp: &SeedFingerprint) -> Result<(), Error> {
        let rows = self
            .with_db_mut(|conn, _| {
                let rows = conn
                    .execute(
                        "UPDATE ext_zallet_keystore_mnemonics
                        SET backup_confirmed = TRUE
                        WHERE hd_seed_fingerprint = :hd_seed_fingerprint",
                        named_params! {":hd_seed_fingerprint": seed_fp.to_bytes()},
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?;
                Ok(rows)
            })
            .await?;

        if rows == 0 {
            return Err(ErrorKind::Generic
                .context(fl!(
                    "err-keystore-no-such-mnemonic",
                    seedfp = seed_fp.to_string(),
                ))
                .into());
        }

        Ok(())
    }

    #[cfg(feature = "zcashd-import")]
    pub(crate) async fn encrypt_and_store_legacy_seed(
        &self,
        legacy_seed: &SecretVec<u8>,
    ) -> Result<SeedFingerprint, Error> {
        let encryptor = self.encryptor().await?;

        let legacy_seed_fp = SeedFingerprint::from_seed(legacy_seed.expose_secret())
            .ok_or_else(|| ErrorKind::Generic.context(fl!("err-failed-seed-fingerprinting")))?;

        let encrypted_legacy_seed = encryptor
            .encrypt_legacy_seed_bytes(legacy_seed)
            .map_err(|e| ErrorKind::Generic.context(e))?;

        self.with_db_mut(|conn, _| {
            conn.execute(
                "INSERT INTO ext_zallet_keystore_legacy_seeds
                VALUES (:hd_seed_fingerprint, :encrypted_legacy_seed)
                ON CONFLICT (hd_seed_fingerprint) DO NOTHING ",
                named_params! {
                    ":hd_seed_fingerprint": legacy_seed_fp.to_bytes(),
                    ":encrypted_legacy_seed": encrypted_legacy_seed,
                },
            )
            .map_err(|e| ErrorKind::Generic.context(e))?;
            Ok(())
        })
        .await?;

        Ok(legacy_seed_fp)
    }

    /// Encrypts a standalone Sapling spending key without touching the database.
    ///
    /// This is the fallible half of storing a standalone Sapling key: it needs the keystore
    /// encryptor (unavailable while the wallet is locked), and it is async. Persist the
    /// result with [`EncryptedStandaloneSaplingKey::insert`] to write it inside a wallet
    /// transaction, or with `Self::store_standalone_sapling_key`.
    pub(crate) async fn encrypt_standalone_sapling_key(
        &self,
        sapling_key: &ExtendedSpendingKey,
    ) -> Result<EncryptedStandaloneSaplingKey, Error> {
        let encryptor = self.encryptor().await?;

        let dfvk = sapling_key.to_diversifiable_full_viewing_key();
        let encrypted_sapling_extsk = encryptor
            .encrypt_standalone_sapling_key(sapling_key)
            .map_err(|e| ErrorKind::Generic.context(e))?;

        Ok(EncryptedStandaloneSaplingKey {
            dfvk,
            encrypted_sapling_extsk,
        })
    }

    /// Stores a pre-encrypted standalone Sapling key over a pooled connection.
    ///
    /// The upsert is idempotent; re-storing a key replaces any ciphertext already stored for it.
    #[cfg(feature = "zcashd-import")]
    pub(crate) async fn store_standalone_sapling_key(
        &self,
        encrypted: &EncryptedStandaloneSaplingKey,
    ) -> Result<(), Error> {
        self.with_db_mut(|conn, _| {
            encrypted
                .store_with(|sql, params| conn.execute(sql, params))
                .map_err(|e| ErrorKind::Generic.context(e))?;
            Ok(())
        })
        .await
    }

    #[cfg(feature = "zcashd-import")]
    pub(crate) async fn encrypt_and_store_standalone_sapling_key(
        &self,
        sapling_key: &ExtendedSpendingKey,
    ) -> Result<DiversifiableFullViewingKey, Error> {
        let encrypted = self.encrypt_standalone_sapling_key(sapling_key).await?;
        self.store_standalone_sapling_key(&encrypted).await?;
        Ok(encrypted.dfvk)
    }

    #[cfg(feature = "zcashd-import")]
    #[allow(dead_code)]
    pub(crate) async fn encrypt_and_store_standalone_transparent_key(
        &self,
        key: &zcash_keys::keys::transparent::Key,
    ) -> Result<(), Error> {
        self.store_encrypted_standalone_transparent_keys(&[self
            .encryptor()
            .await?
            .encrypt_standalone_transparent_key(key)?])
            .await
    }

    /// Stores a batch of encrypted standalone transparent keys produced by
    /// [`Encryptor::encrypt_standalone_transparent_key`].
    ///
    /// This creates a single database transaction for all inserts, significantly reducing
    /// overhead for large migrated wallets.
    #[cfg(feature = "zcashd-import")]
    pub(crate) async fn store_encrypted_standalone_transparent_keys(
        &self,
        keys: &[EncryptedStandaloneTransparentKey],
    ) -> Result<(), Error> {
        self.with_db_mut(|conn, _| {
            // Use an explicit transaction to avoid autocommit mode and reduce overhead.
            let tx = conn
                .transaction()
                .map_err(|e| ErrorKind::Generic.context(e))?;

            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO ext_zallet_keystore_standalone_transparent_keys
                        VALUES (:pubkey, :encrypted_key_bytes)
                        ON CONFLICT (pubkey) DO NOTHING ",
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?;

                for key in keys {
                    stmt.execute(named_params! {
                        ":pubkey": &key.pubkey.serialize(),
                        ":encrypted_key_bytes": key.encrypted_key_bytes,
                    })
                    .map_err(|e| ErrorKind::Generic.context(e))?;
                }
            }

            tx.commit().map_err(|e| ErrorKind::Generic.context(e))?;

            Ok(())
        })
        .await?;

        Ok(())
    }

    /// Decrypts the mnemonic phrase corresponding to the given seed fingerprint.
    pub(crate) async fn decrypt_mnemonic(
        &self,
        seed_fp: &SeedFingerprint,
    ) -> Result<SecretString, Error> {
        // Acquire a read lock on the identities for decryption.
        let identities = self.identities.read().await;
        if identities.is_empty() {
            return Err(ErrorKind::Generic.context(fl!("err-wallet-locked")).into());
        }

        let encrypted_mnemonic = self
            .with_db(|conn, _| {
                Ok(conn
                    .query_row(
                        "SELECT encrypted_mnemonic
                        FROM ext_zallet_keystore_mnemonics
                        WHERE hd_seed_fingerprint = :hd_seed_fingerprint",
                        named_params! {":hd_seed_fingerprint": seed_fp.to_bytes()},
                        |row| row.get::<_, Vec<u8>>(0),
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?)
            })
            .await?;

        let mnemonic = decrypt_string(&identities, &encrypted_mnemonic)
            .map_err(|e| ErrorKind::Generic.context(e))?;

        // The ciphertext is not bound to the fingerprint the row is keyed by, so verify
        // that the decrypted mnemonic reproduces the fingerprint used for the lookup.
        if !mnemonic_matches_fingerprint(&mnemonic, seed_fp)? {
            return Err(ErrorKind::Generic
                .context(fl!("err-keystore-key-material-mismatch"))
                .into());
        }

        Ok(mnemonic)
    }

    /// Decrypts the seed with the given fingerprint.
    pub(crate) async fn decrypt_seed(
        &self,
        seed_fp: &SeedFingerprint,
    ) -> Result<SecretVec<u8>, Error> {
        let mnemonic = self.decrypt_mnemonic(seed_fp).await?;

        let mut seed_bytes = Mnemonic::<English>::from_phrase(mnemonic.expose_secret())
            .map_err(|e| ErrorKind::Generic.context(e))?
            .to_seed("");
        let seed = SecretVec::new(seed_bytes.to_vec());
        seed_bytes.zeroize();

        Ok(seed)
    }

    /// Decrypts the legacy non-mnemonic HD seed with the given fingerprint.
    ///
    /// Unlike [`Self::decrypt_seed`], this returns the raw seed bytes exactly as
    /// they were imported from `zcashd`, which are what the very-legacy
    /// transparent shielding OVK derivation operates on.
    pub(crate) async fn decrypt_legacy_seed(
        &self,
        seed_fp: &SeedFingerprint,
    ) -> Result<SecretVec<u8>, Error> {
        // Acquire a read lock on the identities for decryption.
        let identities = self.identities.read().await;
        if identities.is_empty() {
            return Err(ErrorKind::Generic.context(fl!("err-wallet-locked")).into());
        }

        let encrypted_legacy_seed = self
            .with_db(|conn, _| {
                Ok(conn
                    .query_row(
                        "SELECT encrypted_legacy_seed
                        FROM ext_zallet_keystore_legacy_seeds
                        WHERE hd_seed_fingerprint = :hd_seed_fingerprint",
                        named_params! {":hd_seed_fingerprint": seed_fp.to_bytes()},
                        |row| row.get::<_, Vec<u8>>(0),
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?)
            })
            .await?;

        let legacy_seed = decrypt_secret_bytes(&identities, &encrypted_legacy_seed)
            .map_err(|e| ErrorKind::Generic.context(e))?;

        // The ciphertext is not bound to the fingerprint the row is keyed by, so verify
        // that the decrypted seed reproduces the fingerprint used for the lookup.
        if !seed_matches_fingerprint(legacy_seed.expose_secret(), seed_fp) {
            return Err(ErrorKind::Generic
                .context(fl!("err-keystore-key-material-mismatch"))
                .into());
        }

        Ok(legacy_seed)
    }

    /// Exports the mnemonic phrase corresponding to the given seed fingerprint.
    pub(crate) async fn export_mnemonic(
        &self,
        seed_fp: &SeedFingerprint,
        armor: bool,
    ) -> Result<Vec<u8>, Error> {
        let encryptor = self.encryptor().await?;

        let mnemonic = self.decrypt_mnemonic(seed_fp).await?;

        let encrypted_mnemonic = encryptor.encrypt_string(
            mnemonic.expose_secret(),
            if armor {
                age::armor::Format::AsciiArmor
            } else {
                age::armor::Format::Binary
            },
        )?;

        Ok(encrypted_mnemonic)
    }

    /// Decrypts the standalone Sapling spending key corresponding to the given payment
    /// address, if one exists in the keystore.
    ///
    /// Unlike transparent keys (which can be looked up by address via a SQL join), Sapling
    /// keys require loading all standalone DFVKs and using `decrypt_diversifier` to find
    /// the one that matches the given payment address. This is because the DB schema only
    /// stores the DFVK, not the derived payment addresses.
    pub(crate) async fn decrypt_standalone_sapling_key(
        &self,
        address: &sapling::PaymentAddress,
    ) -> Result<Option<ExtendedSpendingKey>, Error> {
        // Acquire a read lock on the identities for decryption.
        let identities = self.identities.read().await;
        if identities.is_empty() {
            return Err(ErrorKind::Generic.context(fl!("err-wallet-locked")).into());
        }

        // Query all standalone sapling keys and find the one matching the address.
        let rows = self
            .with_db(|conn, _| {
                let mut stmt = conn
                    .prepare(
                        "SELECT dfvk, encrypted_sapling_extsk
                         FROM ext_zallet_keystore_standalone_sapling_keys",
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?;

                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
                    })
                    .map_err(|e| ErrorKind::Generic.context(e))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| ErrorKind::Generic.context(e))?;

                Ok(rows)
            })
            .await?;

        for (dfvk_bytes, encrypted_extsk) in rows {
            let dfvk_array: [u8; 128] = match dfvk_bytes.try_into() {
                Ok(arr) => arr,
                Err(_) => continue,
            };
            let dfvk = DiversifiableFullViewingKey::from_bytes(&dfvk_array);
            if let Some(dfvk) = dfvk
                && dfvk.decrypt_diversifier(address).is_some()
            {
                let extsk = decrypt_standalone_sapling_extsk(&identities, &encrypted_extsk)?;

                // The ciphertext is not bound to the DFVK the row is keyed by, so verify
                // that the decrypted key reproduces it.
                if !bool::from(
                    extsk
                        .to_diversifiable_full_viewing_key()
                        .to_bytes()
                        .ct_eq(&dfvk_array),
                ) {
                    return Err(ErrorKind::Generic
                        .context(fl!("err-keystore-key-material-mismatch"))
                        .into());
                }

                return Ok(Some(extsk));
            }
        }

        Ok(None)
    }

    /// Decrypts the standalone Sapling spending key stored under exactly `dfvk`, if the
    /// keystore holds one.
    ///
    /// Spending needs the key of an account's own viewing key. An address lookup cannot
    /// give that: a key's change address is another stored key's default address.
    ///
    /// # Errors
    ///
    /// Returns an error if the wallet is locked, if the keystore database cannot be read,
    /// if the stored key cannot be decrypted, or if it does not reproduce `dfvk`.
    pub(crate) async fn decrypt_standalone_sapling_key_for_dfvk(
        &self,
        dfvk: &DiversifiableFullViewingKey,
    ) -> Result<Option<ExtendedSpendingKey>, Error> {
        // Acquire a read lock on the identities for decryption.
        let identities = self.identities.read().await;
        if identities.is_empty() {
            return Err(ErrorKind::Generic.context(fl!("err-wallet-locked")).into());
        }

        let dfvk_bytes = dfvk.to_bytes();
        let encrypted_extsk = self
            .with_db(|conn, _| {
                conn.query_row(
                    "SELECT encrypted_sapling_extsk
                     FROM ext_zallet_keystore_standalone_sapling_keys
                     WHERE dfvk = :dfvk",
                    named_params! { ":dfvk": dfvk_bytes.as_slice() },
                    |row| row.get::<_, Vec<u8>>(0),
                )
                .optional()
                .map_err(|e| ErrorKind::Generic.context(e).into())
            })
            .await?;

        let Some(encrypted_extsk) = encrypted_extsk else {
            return Ok(None);
        };
        let extsk = decrypt_standalone_sapling_extsk(&identities, &encrypted_extsk)?;

        // The ciphertext is not bound to the DFVK the row is keyed by, so verify that the
        // decrypted key reproduces it.
        if !bool::from(
            extsk
                .to_diversifiable_full_viewing_key()
                .to_bytes()
                .ct_eq(&dfvk_bytes),
        ) {
            return Err(ErrorKind::Generic
                .context(fl!("err-keystore-key-material-mismatch"))
                .into());
        }

        Ok(Some(extsk))
    }

    /// Decrypts the standalone (non-HD) transparent spending keys corresponding to the
    /// given public keys.
    ///
    /// A public key the keystore does not hold is omitted from the result rather than
    /// being reported as an error: for a multisig address another party may hold some of
    /// the members, and whether the keys we do hold are sufficient to reach the address's
    /// threshold is determined when its inputs are signed.
    ///
    /// The keystore is keyed by public key, so callers must supply the keys they expect to
    /// find: a P2PKH address's own public key, or the members of a P2SH address's multisig
    /// redeem script.
    ///
    /// The returned keys are in the order of their public keys in `pubkeys`.
    ///
    /// # Errors
    ///
    /// Returns an error if the wallet is locked, if the keystore database cannot be read,
    /// if a stored key cannot be decrypted, or if a decrypted key does not correspond to
    /// the public key it is stored under. No keys are returned when any error occurs.
    #[cfg(feature = "transparent-key-import")]
    pub(crate) async fn decrypt_standalone_transparent_keys(
        &self,
        pubkeys: &[secp256k1::PublicKey],
    ) -> Result<Vec<secp256k1::SecretKey>, Error> {
        // Acquire a read lock on the identities for decryption.
        let identities = self.identities.read().await;
        if identities.is_empty() {
            return Err(ErrorKind::Generic.context(fl!("err-wallet-locked")).into());
        }

        let encrypted_keys = self
            .with_db(|conn, _| {
                let mut stmt = conn
                    .prepare(
                        "SELECT encrypted_transparent_privkey
                         FROM ext_zallet_keystore_standalone_transparent_keys
                         WHERE pubkey = :pubkey",
                    )
                    .map_err(|e| ErrorKind::Generic.context(e))?;

                let mut encrypted_keys = Vec::with_capacity(pubkeys.len());
                for pubkey in pubkeys {
                    let encrypted_key = stmt
                        .query_row(named_params! { ":pubkey": pubkey.serialize() }, |row| {
                            row.get::<_, Vec<u8>>(0)
                        })
                        .optional()
                        .map_err(|e| ErrorKind::Generic.context(e))?;
                    encrypted_keys.push(encrypted_key);
                }

                Ok(encrypted_keys)
            })
            .await?;

        let mut secret_keys = Vec::with_capacity(pubkeys.len());
        for (pubkey, encrypted_key) in pubkeys.iter().zip(&encrypted_keys) {
            let Some(encrypted_key) = encrypted_key else {
                continue;
            };

            let secret_key = decrypt_standalone_transparent_privkey(&identities, encrypted_key)?;

            // The ciphertext is not bound to the pubkey the row is keyed by, so verify
            // that the decrypted key reproduces the pubkey used for the lookup.
            if secret_key.public_key() != *pubkey {
                return Err(ErrorKind::Generic
                    .context(fl!("err-keystore-key-material-mismatch"))
                    .into());
            }

            secret_keys.push(secret_key);
        }

        Ok(secret_keys)
    }
}

/// Canonicalizes the contents of an age recipients file into bare recipient strings.
///
/// The age recipients-file format permits blank lines and `#`-prefixed comments; neither
/// is a recipient, so both are dropped rather than stored. `@`-prefixed entries are
/// rejected: they denote indirection through an external source, which would make the
/// effective recipient set depend on state outside the stored set itself.
pub(crate) fn canonicalize_recipients_file(contents: &str) -> Result<Vec<String>, KeystoreError> {
    contents
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            if line.starts_with('@') {
                Err(KeystoreError::RecipientIndirection(line.into()))
            } else {
                Ok(line.into())
            }
        })
        .collect()
}

pub(crate) struct Encryptor {
    recipient_strings: Vec<String>,
    recipients: Vec<Box<dyn age::Recipient + Send>>,
}

impl Encryptor {
    fn from_recipient_strings(recipient_strings: Vec<String>) -> Result<Self, Error> {
        let recipients = Self::parse_recipient_strings(recipient_strings.clone())?;
        Ok(Self {
            recipient_strings,
            recipients,
        })
    }

    fn parse_recipient_strings(
        recipient_strings: Vec<String>,
    ) -> Result<Vec<Box<dyn age::Recipient + Send>>, Error> {
        // TODO: Replace with a helper with configurable callbacks.
        let mut stdin_guard = age::cli_common::StdinGuard::new(false);
        let recipients = age::cli_common::read_recipients(
            recipient_strings,
            vec![],
            vec![],
            None,
            &mut stdin_guard,
        )
        .map_err(|e| ErrorKind::Generic.context(e))?;
        Ok(recipients)
    }

    fn is_empty(&self) -> bool {
        self.recipient_strings.is_empty()
    }

    fn encrypt_string(
        &self,
        plaintext: &str,
        format: age::armor::Format,
    ) -> Result<Vec<u8>, Error> {
        encrypt_string(&self.recipients, plaintext, format)
            .map_err(|e| ErrorKind::Generic.context(e).into())
    }

    #[cfg(feature = "zcashd-import")]
    pub(crate) fn encrypt_standalone_transparent_key(
        &self,
        key: &zcash_keys::keys::transparent::Key,
    ) -> Result<EncryptedStandaloneTransparentKey, Error> {
        let encrypted_key_bytes = self
            .encrypt_standalone_transparent_privkey(key.secret())
            .map_err(|e| ErrorKind::Generic.context(e))?;

        Ok(EncryptedStandaloneTransparentKey {
            pubkey: key.pubkey(),
            encrypted_key_bytes,
        })
    }

    #[cfg(feature = "zcashd-import")]
    fn encrypt_legacy_seed_bytes(
        &self,
        seed: &SecretVec<u8>,
    ) -> Result<Vec<u8>, age::EncryptError> {
        encrypt_secret(&self.recipients, seed)
    }

    fn encrypt_standalone_sapling_key(
        &self,
        key: &ExtendedSpendingKey,
    ) -> Result<Vec<u8>, age::EncryptError> {
        let secret = SecretVec::new(key.to_bytes().to_vec());
        encrypt_secret(&self.recipients, &secret)
    }

    #[cfg(feature = "zcashd-import")]
    fn encrypt_standalone_transparent_privkey(
        &self,
        key: &secp256k1::SecretKey,
    ) -> Result<Vec<u8>, age::EncryptError> {
        let secret = SecretVec::new(key.to_secret_bytes().to_vec());
        encrypt_secret(&self.recipients, &secret)
    }
}

/// Idempotent upsert for an encrypted standalone Sapling key, shared by the pooled-connection
/// and in-transaction write paths so the SQL and table layout live in one place. The `dfvk`
/// key uniquely identifies the plaintext, so re-storing a key replaces the stored ciphertext,
/// refreshing it to the current encryption recipients.
const INSERT_STANDALONE_SAPLING_KEY_SQL: &str =
    "INSERT INTO ext_zallet_keystore_standalone_sapling_keys
    VALUES (:dfvk, :encrypted_sapling_extsk)
    ON CONFLICT (dfvk) DO UPDATE SET encrypted_sapling_extsk = :encrypted_sapling_extsk ";

/// An age-encrypted standalone Sapling spending key, ready to be persisted.
///
/// Produced by [`KeyStore::encrypt_standalone_sapling_key`]; holds only ciphertext and the
/// derived (public) full viewing key used as the table's key, so it carries no plaintext.
pub(crate) struct EncryptedStandaloneSaplingKey {
    dfvk: DiversifiableFullViewingKey,
    encrypted_sapling_extsk: Vec<u8>,
}

impl EncryptedStandaloneSaplingKey {
    /// Runs the upsert against the given executor (a pooled connection or an extension
    /// transaction), replacing any ciphertext already stored for this key.
    fn store_with(
        &self,
        execute: impl FnOnce(&str, &[(&str, &dyn rusqlite::ToSql)]) -> rusqlite::Result<usize>,
    ) -> rusqlite::Result<()> {
        execute(
            INSERT_STANDALONE_SAPLING_KEY_SQL,
            named_params! {
                ":dfvk": &self.dfvk.to_bytes(),
                ":encrypted_sapling_extsk": self.encrypted_sapling_extsk,
            },
        )?;
        Ok(())
    }

    /// Writes this key into the keystore table using the given wallet-database extension
    /// transaction, so the write commits atomically with the caller's other wallet writes.
    pub(crate) fn insert(&self, ext: &ExtensionTransaction<'_>) -> rusqlite::Result<()> {
        self.store_with(|sql, params| ext.execute(sql, params))
    }
}

#[cfg(feature = "zcashd-import")]
pub(crate) struct EncryptedStandaloneTransparentKey {
    pubkey: secp256k1::PublicKey,
    encrypted_key_bytes: Vec<u8>,
}

fn encrypt_string(
    recipients: &[Box<dyn age::Recipient + Send>],
    plaintext: &str,
    format: age::armor::Format,
) -> Result<Vec<u8>, age::EncryptError> {
    let encryptor = age::Encryptor::with_recipients(recipients.iter().map(|r| r.as_ref() as _))?;

    let mut ciphertext = Vec::with_capacity(plaintext.len());
    let mut writer = encryptor.wrap_output(age::armor::ArmoredWriter::wrap_output(
        &mut ciphertext,
        format,
    )?)?;
    writer.write_all(plaintext.as_bytes())?;
    writer.finish()?.finish()?;

    Ok(ciphertext)
}

/// Returns whether the given seed bytes have the given [ZIP 32] seed fingerprint.
///
/// Keystore rows are keyed by seed fingerprint, but their ciphertexts are not bound to
/// that key (age recipients are public), so decrypted seed material must be checked
/// against the fingerprint it was looked up by before use.
///
/// [ZIP 32]: https://zips.z.cash/zip-0032#seed-fingerprints
fn seed_matches_fingerprint(seed: &[u8], seed_fp: &SeedFingerprint) -> bool {
    SeedFingerprint::from_seed(seed)
        .is_some_and(|fp| bool::from(fp.to_bytes().ct_eq(&seed_fp.to_bytes())))
}

/// Returns whether the seed derived from the given mnemonic phrase has the given [ZIP 32]
/// seed fingerprint.
///
/// [ZIP 32]: https://zips.z.cash/zip-0032#seed-fingerprints
fn mnemonic_matches_fingerprint(
    mnemonic: &SecretString,
    seed_fp: &SeedFingerprint,
) -> Result<bool, Error> {
    let mut seed_bytes = Mnemonic::<English>::from_phrase(mnemonic.expose_secret())
        .map_err(|e| ErrorKind::Generic.context(e))?
        .to_seed("");
    let matches = seed_matches_fingerprint(&seed_bytes, seed_fp);
    seed_bytes.zeroize();
    Ok(matches)
}

fn decrypt_string(
    identities: &[Box<dyn age::Identity + Send + Sync>],
    ciphertext: &[u8],
) -> Result<SecretString, age::DecryptError> {
    let decryptor = age::Decryptor::new(ciphertext)?;

    // The plaintext is always shorter than the ciphertext. Over-allocating the initial
    // string ensures that no internal re-allocations occur that might leave plaintext
    // bytes strewn around the heap.
    let mut buf = String::with_capacity(ciphertext.len());
    let res = decryptor
        .decrypt(identities.iter().map(|i| i.as_ref() as _))?
        .read_to_string(&mut buf);

    // We intentionally do not use `?` on the decryption expression because doing so in
    // the case of a partial failure could result in part of the secret data being read
    // into `buf`, which would not then be properly zeroized. Instead, we take ownership
    // of the buffer in construction of a `SecretString` to ensure that the memory is
    // zeroed out when we raise the error on the following line.
    let mnemonic = SecretString::new(buf);
    res?;

    Ok(mnemonic)
}

/// Decrypts age-encrypted ciphertext into raw secret bytes.
fn decrypt_secret_bytes(
    identities: &[Box<dyn age::Identity + Send + Sync>],
    ciphertext: &[u8],
) -> Result<SecretVec<u8>, age::DecryptError> {
    let decryptor = age::Decryptor::new(ciphertext)?;

    // The plaintext is always shorter than the ciphertext. Over-allocating the initial
    // buffer ensures that no internal re-allocations occur that might leave plaintext
    // bytes strewn around the heap.
    let mut buf = Vec::with_capacity(ciphertext.len());
    let res = decryptor
        .decrypt(identities.iter().map(|i| i.as_ref() as _))?
        .read_to_end(&mut buf);

    // We intentionally do not use `?` on the decryption expression because doing so in
    // the case of a partial failure could result in part of the secret data being read
    // into `buf`, which would not then be properly zeroized. Instead, we take ownership
    // of the buffer in construction of a `SecretVec` to ensure that the memory is
    // zeroed out when we raise the error on the following line.
    let secret = SecretVec::new(buf);
    res?;

    Ok(secret)
}

fn encrypt_secret(
    recipients: &[Box<dyn age::Recipient + Send>],
    secret: &SecretVec<u8>,
) -> Result<Vec<u8>, age::EncryptError> {
    let encryptor = age::Encryptor::with_recipients(recipients.iter().map(|r| r.as_ref() as _))?;

    let mut ciphertext = Vec::with_capacity(secret.expose_secret().len());
    let mut writer = encryptor.wrap_output(&mut ciphertext)?;
    writer.write_all(secret.expose_secret())?;
    writer.finish()?;

    Ok(ciphertext)
}

fn decrypt_standalone_sapling_extsk(
    identities: &[Box<dyn age::Identity + Send + Sync>],
    ciphertext: &[u8],
) -> Result<ExtendedSpendingKey, Error> {
    let decryptor = age::Decryptor::new(ciphertext).map_err(|e| ErrorKind::Generic.context(e))?;

    // The plaintext is always shorter than the ciphertext. Over-allocating the initial
    // buffer ensures that no internal re-allocations occur that might leave plaintext
    // bytes strewn around the heap.
    let mut buf = Vec::with_capacity(ciphertext.len());
    let res = decryptor
        .decrypt(identities.iter().map(|i| i.as_ref() as _))
        .map_err(|e| ErrorKind::Generic.context(e))?
        .read_to_end(&mut buf);

    // We intentionally do not use `?` on the decryption expression because doing so in
    // the case of a partial failure could result in part of the secret data being read
    // into `buf`, which would not then be properly zeroized. Instead, we take ownership
    // of the buffer in construction of a `SecretVec` to ensure that the memory is
    // zeroed out when we raise the error on the following line.
    let buf_secret = SecretVec::new(buf);
    res.map_err(|e| ErrorKind::Generic.context(e))?;
    let extsk = ExtendedSpendingKey::from_bytes(buf_secret.expose_secret())
        .map_err(|_| ErrorKind::Generic.context("Invalid Sapling extended spending key"))?;

    Ok(extsk)
}

#[cfg(feature = "transparent-key-import")]
fn decrypt_standalone_transparent_privkey(
    identities: &[Box<dyn age::Identity + Send + Sync>],
    ciphertext: &[u8],
) -> Result<secp256k1::SecretKey, Error> {
    let secret =
        decrypt_secret_bytes(identities, ciphertext).map_err(|e| ErrorKind::Generic.context(e))?;
    let secret_bytes: [u8; 32] = secret
        .expose_secret()
        .as_slice()
        .try_into()
        .map_err(|e| ErrorKind::Generic.context(e))?;
    let secret_key = secp256k1::SecretKey::from_secret_bytes(secret_bytes)
        .map_err(|e| ErrorKind::Generic.context(e))?;

    Ok(secret_key)
}

/// Helpers for building a real keystore in unit tests.
///
/// Lives here rather than in each test module because a keystore needs a wallet database
/// and an age identity on disk, which is more setup than is worth repeating.
#[cfg(test)]
pub(crate) mod testing {
    use std::io::Write;

    use bip0039::{English, Mnemonic};
    use tempfile::TempDir;
    use zcash_protocol::consensus::NetworkType;

    use super::KeyStore;
    use crate::{components::database::Database, config::ZalletConfig};

    /// Builds a keystore backed by a fresh wallet database and a fresh age identity,
    /// returning the database as well.
    ///
    /// `configure` may adjust the config before the keystore reads it, for tests that
    /// depend on a config-derived policy such as `keystore.require_backup`.
    /// `max_connections`, when set, bounds the database's connection pool; the
    /// saturated-pool regression tests pass 1 so that holding a connection while
    /// acquiring another deadlocks immediately.
    pub(crate) async fn keystore_and_database_with_config(
        datadir: &TempDir,
        max_connections: Option<std::num::NonZeroUsize>,
        configure: impl FnOnce(&mut ZalletConfig),
    ) -> (KeyStore, Database) {
        keystore_and_database_with_identity_file(datadir, max_connections, configure, None).await
    }

    /// Builds a keystore whose age identity file is encrypted under `passphrase`, so it
    /// starts locked, as a wallet does after `zallet init-wallet-encryption`.
    pub(crate) async fn locked_keystore_and_database(
        datadir: &TempDir,
        passphrase: &str,
    ) -> (KeyStore, Database) {
        keystore_and_database_with_identity_file(datadir, None, |_| {}, Some(passphrase)).await
    }

    /// The scrypt work factor of a test identity file's passphrase encryption: as low as
    /// age allows, because these tests exercise the lock, not the key stretching.
    const TEST_IDENTITY_SCRYPT_LOG_N: u8 = 1;

    async fn keystore_and_database_with_identity_file(
        datadir: &TempDir,
        max_connections: Option<std::num::NonZeroUsize>,
        configure: impl FnOnce(&mut ZalletConfig),
        passphrase: Option<&str>,
    ) -> (KeyStore, Database) {
        let (keystore, db, recipient) =
            keystore_without_recipients(datadir, max_connections, configure, passphrase).await;
        keystore
            .initialize_recipients(vec![recipient])
            .await
            .unwrap();
        (keystore, db)
    }

    /// Builds a keystore that has an age identity file and no recipients yet. Also returns
    /// the database, and the recipient of the identity.
    pub(super) async fn keystore_without_recipients(
        datadir: &TempDir,
        max_connections: Option<std::num::NonZeroUsize>,
        configure: impl FnOnce(&mut ZalletConfig),
        passphrase: Option<&str>,
    ) -> (KeyStore, Database, String) {
        crate::i18n::load_languages(&[]);

        let identity = age::x25519::Identity::generate();
        let identity_path = datadir.path().join("encryption-identity.txt");
        let identity_file = std::fs::File::create(&identity_path).unwrap();
        let identity_line =
            age::secrecy::ExposeSecret::expose_secret(&identity.to_string()).to_owned();
        match passphrase {
            None => writeln!(&identity_file, "{identity_line}").unwrap(),
            Some(passphrase) => {
                let mut recipient = age::scrypt::Recipient::new(age::secrecy::SecretString::from(
                    passphrase.to_owned(),
                ));
                recipient.set_work_factor(TEST_IDENTITY_SCRYPT_LOG_N);
                let armored = age::armor::ArmoredWriter::wrap_output(
                    &identity_file,
                    age::armor::Format::AsciiArmor,
                )
                .unwrap();
                let mut writer = age::Encryptor::with_recipients(std::iter::once(
                    &recipient as &dyn age::Recipient,
                ))
                .unwrap()
                .wrap_output(armored)
                .unwrap();
                writeln!(writer, "{identity_line}").unwrap();
                writer
                    .finish()
                    .and_then(|armored| armored.finish())
                    .unwrap();
            }
        }
        drop(identity_file);

        let mut config = ZalletConfig {
            datadir: Some(datadir.path().to_path_buf()),
            consensus: crate::config::ConsensusSection {
                network: NetworkType::Test,
                ..Default::default()
            },
            database: crate::config::DatabaseSection {
                // Exercise the real `database.max_connections` config plumbing, so the
                // saturated-pool tests force the pool the same way an operator would.
                max_connections,
                ..Default::default()
            },
            keystore: crate::config::KeyStoreSection {
                encryption_identity: Some(identity_path),
                ..Default::default()
            },
            ..Default::default()
        };
        configure(&mut config);

        let db = Database::open(&config).await.unwrap();
        let keystore = KeyStore::new(&config, db.clone()).unwrap();

        (keystore, db, identity.to_public().to_string())
    }

    /// Builds a keystore backed by a fresh wallet database and a fresh age identity.
    ///
    /// `configure` may adjust the config before the keystore reads it, for tests that
    /// depend on a config-derived policy such as `keystore.require_backup`.
    pub(crate) async fn keystore_with_config(
        datadir: &TempDir,
        configure: impl FnOnce(&mut ZalletConfig),
    ) -> KeyStore {
        keystore_and_database_with_config(datadir, None, configure)
            .await
            .0
    }

    /// Builds a keystore with the default configuration.
    pub(crate) async fn keystore(datadir: &TempDir) -> KeyStore {
        keystore_with_config(datadir, |_| {}).await
    }

    /// Builds a deterministic mnemonic phrase from fixed entropy.
    pub(crate) fn phrase(entropy: [u8; 32]) -> Mnemonic {
        Mnemonic::<English>::from_entropy(entropy).expect("valid entropy")
    }

    /// Runs an async test body on a multi-threaded runtime.
    pub(crate) fn run_async<F: Future>(f: impl FnOnce() -> F) -> F::Output {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f())
    }
}

#[cfg(test)]
mod recipient_tests {
    use std::{collections::BTreeMap, io::Read, sync::Arc};

    use age::x25519::Identity;
    use sapling::zip32::ExtendedSpendingKey;
    use secrecy::ExposeSecret;
    use tempfile::{TempDir, tempdir};
    use tokio::sync::RwLock;

    use super::{
        BackupStatus, ErrorKind, KeyStore, KeystoreError,
        testing::{keystore_without_recipients, phrase, run_async},
    };

    const ENTROPY: [u8; 32] = [7; 32];
    #[cfg(feature = "zcashd-import")]
    const LEGACY_SEED: [u8; 32] = [8; 32];
    #[cfg(feature = "zcashd-import")]
    const TRANSPARENT_KEY: [u8; 32] = [9; 32];

    fn sapling_key() -> ExtendedSpendingKey {
        ExtendedSpendingKey::master(&[6; 32]).expect("the seed gives a valid key")
    }

    #[cfg(feature = "zcashd-import")]
    fn transparent_key() -> secp256k1::SecretKey {
        secp256k1::SecretKey::from_secret_bytes(TRANSPARENT_KEY).expect("the key is valid")
    }

    /// A keystore with three recipients: the one of its own identity file, and two backups.
    /// Also returns the identities of the backups.
    async fn keystore_with_backups(datadir: &TempDir) -> (KeyStore, [Identity; 2]) {
        let (keystore, _, own) = keystore_without_recipients(datadir, None, |_| {}, None).await;
        let backups = [Identity::generate(), Identity::generate()];
        let [first, last] = backups.each_ref().map(|i| i.to_public().to_string());
        // The position of the own recipient differs from the order of the backups, so that no
        // test depends on the first or the last recipient.
        keystore
            .initialize_recipients(vec![first, own, last])
            .await
            .expect("the recipients are valid");
        (keystore, backups)
    }

    /// The same keystore, opened with only `identity`.
    fn opened_with(keystore: &KeyStore, identity: &Identity) -> KeyStore {
        KeyStore {
            identities: Arc::new(RwLock::new(vec![Box::new(identity.clone())])),
            ..keystore.clone()
        }
    }

    /// Stores one secret of each kind that the keystore has a table for.
    async fn store_each_secret(keystore: &KeyStore) {
        keystore
            .encrypt_and_store_mnemonic(phrase(ENTROPY), BackupStatus::Confirmed)
            .await
            .unwrap();
        let sapling = keystore
            .encrypt_standalone_sapling_key(&sapling_key())
            .await
            .unwrap();
        keystore
            .with_db_mut(|conn, _| {
                sapling
                    .store_with(|sql, params| conn.execute(sql, params))
                    .map_err(|e| ErrorKind::Generic.context(e).into())
            })
            .await
            .unwrap();

        #[cfg(feature = "zcashd-import")]
        {
            keystore
                .encrypt_and_store_legacy_seed(&secrecy::SecretVec::new(LEGACY_SEED.to_vec()))
                .await
                .unwrap();
            let key = transparent_key();
            let encrypted_key_bytes = keystore
                .encryptor()
                .await
                .unwrap()
                .encrypt_standalone_transparent_privkey(&key)
                .unwrap();
            keystore
                .store_encrypted_standalone_transparent_keys(&[
                    super::EncryptedStandaloneTransparentKey {
                        pubkey: key.public_key(),
                        encrypted_key_bytes,
                    },
                ])
                .await
                .unwrap();
        }
    }

    /// The bytes of each secret that [`store_each_secret`] stores, by the way to read it.
    fn expected() -> BTreeMap<&'static str, Vec<u8>> {
        let mnemonic = phrase(ENTROPY);
        BTreeMap::from([
            ("mnemonic", mnemonic.phrase().as_bytes().to_vec()),
            ("seed", mnemonic.to_seed("").to_vec()),
            (
                "Sapling key by viewing key",
                sapling_key().to_bytes().to_vec(),
            ),
            ("Sapling key by address", sapling_key().to_bytes().to_vec()),
            #[cfg(feature = "zcashd-import")]
            ("legacy seed", LEGACY_SEED.to_vec()),
            #[cfg(feature = "zcashd-import")]
            ("transparent key", TRANSPARENT_KEY.to_vec()),
        ])
    }

    /// Reads each secret, in each way that the keystore has. A secret that the keystore cannot
    /// decrypt is not in the result.
    async fn read_each_secret(keystore: &KeyStore) -> BTreeMap<&'static str, Vec<u8>> {
        use zip32::fingerprint::SeedFingerprint;

        let seed_fp = SeedFingerprint::from_seed(&phrase(ENTROPY).to_seed("")).unwrap();
        let dfvk = sapling_key().to_diversifiable_full_viewing_key();
        let (_, address) = sapling_key().default_address();

        let mut secrets = BTreeMap::new();
        if let Ok(mnemonic) = keystore.decrypt_mnemonic(&seed_fp).await {
            secrets.insert("mnemonic", mnemonic.expose_secret().as_bytes().to_vec());
        }
        if let Ok(seed) = keystore.decrypt_seed(&seed_fp).await {
            secrets.insert("seed", seed.expose_secret().clone());
        }
        if let Ok(key) = keystore
            .decrypt_standalone_sapling_key_for_dfvk(&dfvk)
            .await
        {
            let key = key.expect("the key is stored");
            secrets.insert("Sapling key by viewing key", key.to_bytes().to_vec());
        }
        if let Ok(key) = keystore.decrypt_standalone_sapling_key(&address).await {
            let key = key.expect("the key is stored");
            secrets.insert("Sapling key by address", key.to_bytes().to_vec());
        }
        #[cfg(feature = "zcashd-import")]
        {
            let legacy_fp = SeedFingerprint::from_seed(&LEGACY_SEED).unwrap();
            if let Ok(seed) = keystore.decrypt_legacy_seed(&legacy_fp).await {
                secrets.insert("legacy seed", seed.expose_secret().clone());
            }
            let pubkey = transparent_key().public_key();
            if let Ok(keys) = keystore
                .decrypt_standalone_transparent_keys(&[pubkey])
                .await
            {
                let [key] = keys.try_into().expect("the key is stored");
                let key: secp256k1::SecretKey = key;
                secrets.insert("transparent key", key.to_secret_bytes().to_vec());
            }
        }
        secrets
    }

    /// Each recipient alone can decrypt each secret, so that a backup identity is sufficient
    /// to recover the keystore. An identity that is not a recipient can decrypt none.
    #[test]
    fn each_recipient_alone_decrypts_each_secret() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, backups) = keystore_with_backups(&datadir).await;
            store_each_secret(&keystore).await;

            assert_eq!(read_each_secret(&keystore).await, expected());
            for backup in &backups {
                let keystore = opened_with(&keystore, backup);
                assert_eq!(read_each_secret(&keystore).await, expected());
            }

            let stranger = opened_with(&keystore, &Identity::generate());
            assert_eq!(read_each_secret(&stranger).await, BTreeMap::new());
        });
    }

    /// Each recipient alone can decrypt an exported mnemonic, in both formats.
    #[test]
    fn each_recipient_alone_decrypts_an_exported_mnemonic() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, backups) = keystore_with_backups(&datadir).await;
            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase(ENTROPY), BackupStatus::Confirmed)
                .await
                .unwrap();

            for armor in [false, true] {
                let exported = keystore.export_mnemonic(&seed_fp, armor).await.unwrap();
                assert_eq!(
                    exported.starts_with(b"-----BEGIN AGE ENCRYPTED FILE-----"),
                    armor
                );

                let decrypt = |identity: &Identity| {
                    let reader = age::armor::ArmoredReader::new(exported.as_slice());
                    let decryptor = age::Decryptor::new_buffered(reader).expect("an age file");
                    let identity: &dyn age::Identity = identity;
                    let mut mnemonic = String::new();
                    decryptor
                        .decrypt(std::iter::once(identity))
                        .ok()?
                        .read_to_string(&mut mnemonic)
                        .ok()?;
                    Some(mnemonic)
                };
                for backup in &backups {
                    assert_eq!(decrypt(backup).as_deref(), Some(phrase(ENTROPY).phrase()));
                }
                assert_eq!(decrypt(&Identity::generate()), None);
            }
        });
    }

    /// A keystore without recipients refuses to store a secret, because no identity could
    /// decrypt it. The error names the cause.
    #[test]
    fn a_keystore_without_recipients_stores_nothing() {
        let datadir = tempdir().unwrap();
        run_async(|| async {
            let (keystore, _, _) = keystore_without_recipients(&datadir, None, |_| {}, None).await;

            let stored = keystore
                .encrypt_and_store_mnemonic(phrase(ENTROPY), BackupStatus::Confirmed)
                .await;
            let error = stored.expect_err("no recipient can decrypt the mnemonic");
            assert_eq!(
                std::error::Error::source(&error).and_then(|e| e.downcast_ref()),
                Some(&KeystoreError::MissingRecipients),
            );
            assert!(keystore.list_seed_fingerprints().await.unwrap().is_empty());
        });
    }
}

#[cfg(test)]
mod tests {
    use bip0039::{English, Mnemonic};
    use proptest::prelude::*;
    use secrecy::SecretString;
    use tempfile::tempdir;
    use zip32::fingerprint::SeedFingerprint;

    use super::{
        BackupStatus, EncryptedStandaloneSaplingKey, ErrorKind, ExtendedSpendingKey, KeyStore,
        KeystoreError, canonicalize_recipients_file, mnemonic_matches_fingerprint,
        seed_matches_fingerprint,
        testing::{keystore as test_keystore, phrase, run_async},
    };

    #[test]
    fn generated_mnemonics_start_unconfirmed_and_confirm_once() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([0; 32]), BackupStatus::Unconfirmed)
                .await
                .unwrap();
            assert!(
                !keystore.backup_confirmed(&seed_fp).await.unwrap(),
                "a phrase Zallet generated has not been backed up by anyone yet",
            );

            keystore.confirm_backup(&seed_fp).await.unwrap();
            assert!(keystore.backup_confirmed(&seed_fp).await.unwrap());
        });
    }

    #[test]
    fn imported_mnemonics_are_confirmed_on_arrival() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([1; 32]), BackupStatus::Confirmed)
                .await
                .unwrap();

            assert!(
                keystore.backup_confirmed(&seed_fp).await.unwrap(),
                "the operator typed this phrase in, so they already hold it",
            );
        });
    }

    #[test]
    fn re_importing_a_generated_mnemonic_confirms_it() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            // Zallet generates the phrase...
            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([2; 32]), BackupStatus::Unconfirmed)
                .await
                .unwrap();
            assert!(!keystore.backup_confirmed(&seed_fp).await.unwrap());

            // ... and the operator later types it back in, which demonstrates that they
            // hold it just as reading it back to `confirm-backup` would.
            let reimported = keystore
                .encrypt_and_store_mnemonic(phrase([2; 32]), BackupStatus::Confirmed)
                .await
                .unwrap();

            assert_eq!(reimported.to_bytes(), seed_fp.to_bytes());
            assert!(keystore.backup_confirmed(&seed_fp).await.unwrap());
        });
    }

    #[test]
    fn storing_a_confirmed_mnemonic_again_does_not_unconfirm_it() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([3; 32]), BackupStatus::Confirmed)
                .await
                .unwrap();

            keystore
                .encrypt_and_store_mnemonic(phrase([3; 32]), BackupStatus::Unconfirmed)
                .await
                .unwrap();

            assert!(
                keystore.backup_confirmed(&seed_fp).await.unwrap(),
                "confirmation must never be withdrawn by a later store",
            );
        });
    }

    #[test]
    fn backup_is_required_only_while_unconfirmed_and_the_policy_is_on() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([4; 32]), BackupStatus::Unconfirmed)
                .await
                .unwrap();

            assert!(
                keystore.backup_required(&seed_fp).await.unwrap(),
                "an unconfirmed phrase must block derivation while the policy is on",
            );

            keystore.confirm_backup(&seed_fp).await.unwrap();
            assert!(
                !keystore.backup_required(&seed_fp).await.unwrap(),
                "confirming must unblock derivation",
            );
        });
    }

    #[test]
    fn backup_is_never_required_when_the_policy_is_off() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = super::testing::keystore_with_config(&datadir, |config| {
                config.keystore.require_backup = Some(false);
            })
            .await;

            let seed_fp = keystore
                .encrypt_and_store_mnemonic(phrase([5; 32]), BackupStatus::Unconfirmed)
                .await
                .unwrap();

            assert!(
                !keystore.backup_confirmed(&seed_fp).await.unwrap(),
                "the phrase is still unconfirmed; only the policy has been turned off",
            );
            assert!(
                !keystore.backup_required(&seed_fp).await.unwrap(),
                "keystore.require_backup = false must not block derivation",
            );
        });
    }

    #[test]
    fn a_seed_with_no_mnemonic_is_never_reported_as_backed_up() {
        let datadir = tempdir().unwrap();

        run_async(|| async {
            let keystore = test_keystore(&datadir).await;

            let absent = SeedFingerprint::from_bytes([9; 32]);

            assert!(!keystore.backup_confirmed(&absent).await.unwrap());
            keystore
                .confirm_backup(&absent)
                .await
                .expect_err("there is no phrase here to have been backed up");
        });
    }

    proptest! {
        #[test]
        fn seed_matches_its_own_fingerprint(seed in proptest::collection::vec(any::<u8>(), 32..=252)) {
            let seed_fp = SeedFingerprint::from_seed(&seed).expect("valid length");
            prop_assert!(seed_matches_fingerprint(&seed, &seed_fp));
        }

        #[test]
        fn seed_does_not_match_other_fingerprint(
            seed in proptest::collection::vec(any::<u8>(), 32..=252),
            other_fp in any::<[u8; 32]>(),
        ) {
            let seed_fp = SeedFingerprint::from_seed(&seed).expect("valid length");
            let other_fp = SeedFingerprint::from_bytes(other_fp);
            prop_assert_eq!(
                seed_matches_fingerprint(&seed, &other_fp),
                other_fp.to_bytes() == seed_fp.to_bytes(),
            );
        }

        #[test]
        fn invalid_length_seed_matches_no_fingerprint(
            seed in proptest::collection::vec(any::<u8>(), 0..32),
            seed_fp in any::<[u8; 32]>(),
        ) {
            prop_assert!(!seed_matches_fingerprint(&seed, &SeedFingerprint::from_bytes(seed_fp)));
        }
    }

    proptest! {
        // Deriving a seed from a mnemonic uses PBKDF2, which is slow in unoptimized
        // builds, so run fewer cases than the default.
        #![proptest_config(ProptestConfig::with_cases(16))]

        #[test]
        fn mnemonic_matches_only_its_own_fingerprint(
            entropy in any::<[u8; 32]>(),
            other_fp in any::<[u8; 32]>(),
        ) {
            let mnemonic = Mnemonic::<English>::from_entropy(entropy).expect("valid entropy");
            let seed_fp = SeedFingerprint::from_seed(&mnemonic.to_seed("")).expect("valid length");
            let phrase = SecretString::new(mnemonic.into_phrase());

            prop_assert!(mnemonic_matches_fingerprint(&phrase, &seed_fp).expect("valid phrase"));

            let other_fp = SeedFingerprint::from_bytes(other_fp);
            prop_assert_eq!(
                mnemonic_matches_fingerprint(&phrase, &other_fp).expect("valid phrase"),
                other_fp.to_bytes() == seed_fp.to_bytes(),
            );
        }
    }

    #[test]
    fn invalid_phrase_is_an_error() {
        let phrase = SecretString::new("not a mnemonic".into());
        assert!(
            mnemonic_matches_fingerprint(&phrase, &SeedFingerprint::from_bytes([0; 32])).is_err()
        );
    }

    #[test]
    fn recipients_file_canonicalization_keeps_only_recipient_lines() {
        let contents =
            "# created: 2026-08-04\n\nage1first\n   \t\n  age1second  \n# trailing comment";
        assert_eq!(
            canonicalize_recipients_file(contents),
            Ok(vec!["age1first".into(), "age1second".into()]),
        );
    }

    #[test]
    fn recipients_file_canonicalization_handles_crlf() {
        let contents = "# comment\r\nage1first\r\n\r\nage1second\r\n";
        assert_eq!(
            canonicalize_recipients_file(contents),
            Ok(vec!["age1first".into(), "age1second".into()]),
        );
    }

    #[test]
    fn recipients_file_canonicalization_of_only_comments_is_empty() {
        assert_eq!(
            canonicalize_recipients_file("# nothing here\n\n"),
            Ok(vec![]),
        );
    }

    #[test]
    fn recipients_file_canonicalization_rejects_indirection() {
        assert_eq!(
            canonicalize_recipients_file("age1first\n  @/etc/age/recipients.txt\n"),
            Err(KeystoreError::RecipientIndirection(
                "@/etc/age/recipients.txt".into()
            )),
        );
    }

    /// How many ZIP 32 accounts the standalone Sapling key tests derive keys for. Each
    /// gives two keys: the account's key and its change key.
    const SAPLING_TEST_ACCOUNTS: usize = 2;

    /// How many keys [`sapling_test_keys`] derives.
    const SAPLING_TEST_KEYS: usize = 2 * SAPLING_TEST_ACCOUNTS;

    /// Where the outgoing viewing key lies in the ZIP 32 encoding of a Sapling extended
    /// spending key: after depth (1 byte), parent tag (4), child index (4), chain code (32),
    /// `ask` (32) and `nsk` (32), and before `dk` (32).
    const EXTSK_OVK_BYTES: std::ops::Range<usize> = 105..137;

    /// For each test account of `seed`, its Sapling key and its change key, whose default
    /// address is the first key's change address.
    fn sapling_test_keys(seed: &[u8; 32]) -> Vec<ExtendedSpendingKey> {
        (0..SAPLING_TEST_ACCOUNTS)
            .flat_map(|account| {
                let account = u32::try_from(account).expect("few accounts");
                let key = zcash_keys::keys::sapling::spending_key(
                    seed,
                    zcash_protocol::constants::testnet::COIN_TYPE,
                    zip32::AccountId::try_from(account).expect("a valid account"),
                )
                .expect("a valid key");
                let change_key = key.derive_internal().expect("a valid change key");
                [key, change_key]
            })
            .collect()
    }

    /// Writes `row` to the standalone Sapling key table as it is.
    async fn store_sapling_row(keystore: &KeyStore, row: EncryptedStandaloneSaplingKey) {
        keystore
            .with_db_mut(|conn, _| {
                row.store_with(|sql, params| conn.execute(sql, params))
                    .map_err(|e| ErrorKind::Generic.context(e).into())
            })
            .await
            .unwrap();
    }

    /// Looks up each of `keys` by its viewing key: the key found, or the error's message.
    async fn lookup_sapling_keys(
        keystore: &KeyStore,
        keys: &[ExtendedSpendingKey],
    ) -> Vec<Result<Option<[u8; 169]>, String>> {
        let mut found = vec![];
        for key in keys {
            found.push(
                keystore
                    .decrypt_standalone_sapling_key_for_dfvk(
                        &key.to_diversifiable_full_viewing_key(),
                    )
                    .await
                    .map(|key| key.map(|key| key.to_bytes()))
                    .map_err(|e| std::error::Error::source(&e).unwrap().to_string()),
            );
        }
        found
    }

    proptest! {
        // Each case opens a wallet database, so run fewer cases than the default.
        #![proptest_config(ProptestConfig::with_cases(16))]

        #[test]
        fn standalone_sapling_key_lookup_by_dfvk_finds_exactly_the_stored_key(
            seed in any::<[u8; 32]>(),
            stored in proptest::sample::subsequence(
                (0..SAPLING_TEST_KEYS).collect::<Vec<_>>(),
                0..=SAPLING_TEST_KEYS,
            )
            .prop_shuffle(),
            target in 0..SAPLING_TEST_KEYS,
            offset in 1..SAPLING_TEST_KEYS,
            twin_ovk in any::<[u8; 32]>(),
            damaged in any::<Vec<u8>>(),
        ) {
            let keys = sapling_test_keys(&seed);
            // The target key with its `ask` and `nsk` but another outgoing viewing key.
            let mut twin = keys[target].to_bytes();
            twin[EXTSK_OVK_BYTES].copy_from_slice(&twin_ovk);
            prop_assume!(twin != keys[target].to_bytes());
            let twin = ExtendedSpendingKey::from_bytes(&twin).expect("any ovk is valid");
            let datadir = tempdir().unwrap();
            run_async(|| async {
                let keystore = test_keystore(&datadir).await;

                for &i in &stored {
                    let row = keystore.encrypt_standalone_sapling_key(&keys[i]).await.unwrap();
                    store_sapling_row(&keystore, row).await;
                }
                let mut expected = (0..SAPLING_TEST_KEYS)
                    .map(|i| Ok(stored.contains(&i).then(|| keys[i].to_bytes())))
                    .collect::<Vec<_>>();
                assert_eq!(lookup_sapling_keys(&keystore, &keys).await, expected);

                // A row holding another key's ciphertext, or no ciphertext at all, is
                // refused rather than returned for the viewing key it is stored under.
                let other = (target + offset) % SAPLING_TEST_KEYS;
                let mut swapped =
                    keystore.encrypt_standalone_sapling_key(&keys[other]).await.unwrap();
                swapped.dfvk = keys[target].to_diversifiable_full_viewing_key();
                store_sapling_row(&keystore, swapped).await;
                expected[target] = Err(crate::fl!("err-keystore-key-material-mismatch"));
                assert_eq!(lookup_sapling_keys(&keystore, &keys).await, expected);

                let mut twinned = keystore.encrypt_standalone_sapling_key(&twin).await.unwrap();
                twinned.dfvk = keys[target].to_diversifiable_full_viewing_key();
                store_sapling_row(&keystore, twinned).await;
                assert_eq!(lookup_sapling_keys(&keystore, &keys).await, expected);

                let mut broken =
                    keystore.encrypt_standalone_sapling_key(&keys[target]).await.unwrap();
                broken.encrypted_sapling_extsk = damaged;
                store_sapling_row(&keystore, broken).await;
                let found = lookup_sapling_keys(&keystore, &keys).await;
                assert!(found[target].is_err(), "a damaged row yields no key: {found:?}");
                expected[target] = found[target].clone();
                assert_eq!(found, expected);

                // Simulate the relock task clearing the cached identities.
                keystore.identities.write().await.clear();
                assert_eq!(
                    lookup_sapling_keys(&keystore, &keys).await,
                    vec![Err(crate::fl!("err-wallet-locked")); SAPLING_TEST_KEYS],
                );
            });
        }
    }

    #[cfg(feature = "zcashd-import")]
    #[test]
    fn standalone_key_batch_lookup_checks_each_ciphertext_and_requires_unlock() {
        use super::EncryptedStandaloneTransparentKey;

        let datadir = tempdir().unwrap();
        run_async(|| async {
            let keystore = test_keystore(&datadir).await;
            let secrets = [1, 2, 3, 4].map(|byte| {
                secp256k1::SecretKey::from_secret_bytes([byte; 32]).expect("valid secret key")
            });
            let [first, second, absent, mismatched] = secrets.map(|sk| sk.public_key());
            let encryptor = keystore.encryptor().await.unwrap();
            let encrypt = |sk: &secp256k1::SecretKey| {
                encryptor
                    .encrypt_standalone_transparent_privkey(sk)
                    .unwrap()
            };
            keystore
                .store_encrypted_standalone_transparent_keys(&[
                    EncryptedStandaloneTransparentKey {
                        pubkey: first,
                        encrypted_key_bytes: encrypt(&secrets[0]),
                    },
                    EncryptedStandaloneTransparentKey {
                        pubkey: second,
                        encrypted_key_bytes: encrypt(&secrets[1]),
                    },
                    EncryptedStandaloneTransparentKey {
                        pubkey: mismatched,
                        encrypted_key_bytes: encrypt(&secrets[0]),
                    },
                ])
                .await
                .unwrap();

            for pubkeys in [&[][..], &[absent][..]] {
                assert!(
                    keystore
                        .decrypt_standalone_transparent_keys(pubkeys)
                        .await
                        .unwrap()
                        .is_empty()
                );
            }
            assert_eq!(
                keystore
                    .decrypt_standalone_transparent_keys(&[absent, second, absent, first, absent])
                    .await
                    .unwrap(),
                vec![secrets[1], secrets[0]],
            );
            let error = keystore
                .decrypt_standalone_transparent_keys(&[first, mismatched])
                .await
                .expect_err("a valid earlier key must not hide mismatched key material");
            assert_eq!(
                std::error::Error::source(&error).unwrap().to_string(),
                crate::fl!("err-keystore-key-material-mismatch")
            );

            // Simulate the relock task clearing the cached identities.
            keystore.identities.write().await.clear();
            let error = keystore
                .decrypt_standalone_transparent_keys(&[first])
                .await
                .expect_err("stored ciphertext must not bypass the wallet lock");
            assert_eq!(
                std::error::Error::source(&error).unwrap().to_string(),
                crate::fl!("err-wallet-locked")
            );
        });
    }
}
