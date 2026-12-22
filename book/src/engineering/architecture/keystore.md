# The keystore

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes how Zallet holds secret key material: what is stored, in
which table, encrypted to whom, and when it can be decrypted. It covers the
lock state, the paths that store and load each kind of key, the
[backup confirmation](../glossary.md#backup-confirmation) gate, and the account creation and key import flows. After
reading it, an engineer can say which operations need an unlocked
[keystore](../glossary.md#keystore) and what remains in the database after a
failure at each step.

## Terminology

This page relies on these glossary entries:
[keystore](../glossary.md#keystore),
[age encryption](../glossary.md#age-encryption),
[age recipient](../glossary.md#age-recipient),
[age identity](../glossary.md#age-identity),
[encryption identity file](../glossary.md#encryption-identity-file),
[keystore lock](../glossary.md#keystore-lock),
[relock](../glossary.md#relock),
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[wallet seed](../glossary.md#wallet-seed),
[seed fingerprint](../glossary.md#seed-fingerprint),
[legacy seed](../glossary.md#legacy-seed),
[standalone key](../glossary.md#standalone-key),
[backup confirmation](../glossary.md#backup-confirmation),
[unified spending key](../glossary.md#unified-spending-key),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[wallet account](../glossary.md#wallet-account),
[wallet birthday](../glossary.md#wallet-birthday),
[wallet database](../glossary.md#wallet-database),
[extension tables](../glossary.md#extension-tables) and
[wallet build](../glossary.md#wallet-build).

[Keys and addresses](../protocol/keys-and-addresses.md) explains the keys
themselves.

## Design

The upstream wallet crates store viewing keys and leave secret key material to
the application. Zallet encrypts that material itself and stores the
ciphertexts in the [wallet database](../glossary.md#wallet-database), beside
the wallet data. The module documentation gives the reasons: Zallet is a
server wallet and does not assume that platform secure storage is available,
and one file for both transaction data and key material simplifies backups
and helps to avoid inconsistent state.
([`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191), module documentation at the top of the file)

Encryption uses [age](../glossary.md#age-encryption), which separates the two
halves of a key pair:

| Half | Role | Where it lives |
|---|---|---|
| [Age recipient](../glossary.md#age-recipient) | Public. Needed to encrypt. | Table `ext_zallet_keystore_age_recipients` in the wallet database. |
| [Age identity](../glossary.md#age-identity) | Secret. Needed to decrypt. | The [encryption identity file](../glossary.md#encryption-identity-file), outside the database. Option `keystore.encryption_identity`, default `encryption-identity.txt` in the [data directory](../glossary.md#data-directory). |

Consequences of this split:

- Key material can be added while the identities are not in memory, because
  encryption reads only the recipients.
- A ciphertext is encrypted to the recipients that were stored when the
  `Encryptor` that produced it was constructed. Any one matching identity
  decrypts it.
- The database file alone does not yield secret keys. The identity file
  contains no wallet key material, but it carries the authority to decrypt:
  together with a ciphertext from the database or from `export-mnemonic`, and
  with its passphrase if it is encrypted, it yields the secret. The
  [`backup`](../../cli/backup.md) command therefore does not copy the identity
  file and reminds the operator to keep it separately.
  ([`zallet-core/src/commands/backup.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/backup.rs#L101))
- The identity file can itself be encrypted with a passphrase. The keystore
  then starts locked.

The keystore exists only in the [wallet build](../glossary.md#wallet-build)
(`zallet_build = "wallet"`). The [merchant terminal build](../glossary.md#merchant-terminal-build) compiles neither the
module nor its tables.
([`zallet-core/src/components.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L17))

The operator view of the same design is in
[Wallet encryption](../../concepts/encryption.md).

## Types

`KeyStore` is `Clone`. Every clone shares the same identities and the same
relock task through `Arc`.

| Field of `KeyStore` | Type | Content |
|---|---|---|
| `db` | `Database` | Handle to the [connection pool](../glossary.md#connection-pool). Each keystore method that reads or writes a table takes its own connection. |
| `encrypted_identities` | `Option<Vec<u8>>` | The bytes of a passphrase-encrypted identity file, or `None` for a plain identity file. Fixed at construction. |
| `identities` | `Arc<RwLock<Vec<Box<dyn age::Identity + Send + Sync>>>>` | The decrypted identities. Empty means locked. |
| `relock_task` | `Arc<Mutex<Option<(SystemTime, JoinHandle<()>)>>>` | Deadline and task of a timed unlock. |
| `require_backup` | `bool` | The [backup confirmation](../glossary.md#backup-confirmation) policy. |

([`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191))

| Type | Purpose | Source |
|---|---|---|
| `BackupStatus { Confirmed, Unconfirmed }` | Whether the operator is known to hold a phrase at the moment it is stored. | [`keystore.rs` § `BackupStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L159) |
| `SeedSelectionError { Database, NoSeeds, Ambiguous, Unknown }` | Why `select_seed` could not choose a mnemonic. | [`keystore.rs` § `SeedSelectionError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L176) |
| `KeystoreError { MissingRecipients, EmptyRecipients, RecipientIndirection, IncorrectPassphrase, TimeoutTooLarge }` | Typed errors of recipient set-up and `unlock`. | [`keystore/error.rs` § `KeystoreError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/error.rs#L29) |
| `Encryptor` | The recipients parsed at construction. Performs the encryption of keystore key material. (The passphrase encryption of the identity file uses `age` directly.) | [`keystore.rs` § `Encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1209) |
| `EncryptedStandaloneSaplingKey` | A [Sapling](../glossary.md#sapling-pool) key ciphertext and its viewing key, ready to be written inside a caller's transaction. | [`keystore.rs` § `EncryptedStandaloneSaplingKey`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1306) |
| `EncryptedStandaloneTransparentKey` | A transparent key ciphertext and its public key. Feature `zcashd-import`. | [`keystore.rs` § `EncryptedStandaloneTransparentKey`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1336) |
| `KeyStoreSecretSink` | Receives secrets from the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration). Stores seeds, transparent keys and Sapling keys, each with its own write; counts and discards [Sprout](../glossary.md#sprout-pool) keys and extracted unified spending keys. Holds one `Encryptor`, built when the sink is constructed, for transparent keys. Feature `zcashd-import`. | [`keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L67) |

Paths in this table are under `zallet-core/src/components/`.

![Class diagram: KeyStore with its five fields; it uses Database through with_db and with_db_mut, builds an Encryptor, and reads and writes five tables: age recipients, mnemonics, legacy seeds, standalone Sapling keys and standalone transparent keys; EncryptedStandaloneSaplingKey inserts into the Sapling table through an ExtensionTransaction; KeyStoreSecretSink, under the feature zcashd-import, calls the store methods and uses its own Encryptor for transparent keys; feature-gated types and methods are marked; the enums BackupStatus, SeedSelectionError and KeystoreError are shown with their variants.](../diagrams/a8-key-material.svg)

*Figure A8-1. `KeyStore`, its supporting types, and the tables it reads and
writes, with the method behind each edge and the feature that gates it.
Field types and variant payloads are abbreviated. Omits: the identity file,
the free functions that call `age`, and the [JSON-RPC](../glossary.md#json-rpc) and command-line callers of
`KeyStore`.*

### Construction

`KeyStore::new(config, db)` reads the identity file. It does not read the
database.

1. The path is `config.encryption_identity()`. A missing file is an
   initialization error.
2. The file is read into memory. If it parses as an age-encrypted file, it
   must be encrypted with a passphrase; any other encrypted file is an
   initialization error. The bytes are kept in `encrypted_identities` and
   `identities` starts empty.
3. Otherwise the buffer is zeroized and the file is opened again and parsed
   as an age identity file (`IdentityFile::from_file`); its identities are
   loaded into `identities`. A file that is empty or holds only comments
   parses successfully with no identities.

([`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216);
[`age 0.12.1` `src/identity.rs` § `parse_identities`](https://docs.rs/crate/age/0.12.1/source/src/identity.rs#L81))

`zallet start` constructs the keystore immediately after `Database::open`.
([`zallet-core/src/commands/start.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L178))
A change to the identity file takes effect at the next start. Construction
does not check that the identities correspond to the stored recipients; a
comment in the module lists that check as not yet done.

## What is stored where

The five keystore tables are [extension tables](../glossary.md#extension-tables)
in the wallet database. [Data model](data-model.md) gives their definitions and
migrations.

| Table | Row key (plaintext) | Secret column (age ciphertext) | Plaintext of the secret | Other plaintext columns |
|---|---|---|---|---|
| `ext_zallet_keystore_age_recipients` | n/a | None | n/a | `recipient`, `added` |
| `ext_zallet_keystore_mnemonics` | `hd_seed_fingerprint` | `encrypted_mnemonic` | The [mnemonic phrase](../glossary.md#mnemonic-phrase) as text. | `backup_confirmed` |
| `ext_zallet_keystore_legacy_seeds` | `hd_seed_fingerprint` | `encrypted_legacy_seed` | The raw bytes of a [zcashd](../glossary.md#zcashd) [legacy seed](../glossary.md#legacy-seed). | None |
| `ext_zallet_keystore_standalone_sapling_keys` | `dfvk` (the diversifiable [full viewing key](../glossary.md#full-viewing-key), 128 bytes) | `encrypted_sapling_extsk` | `ExtendedSpendingKey::to_bytes`. | None |
| `ext_zallet_keystore_standalone_transparent_keys` | `pubkey` | `encrypted_transparent_privkey` | The 32-byte secret key. | None |

([`zallet-core/src/components/keystore/db.rs` § `TABLE_MNEMONICS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L60);
[`zallet-core/src/components/keystore.rs` § `encrypt_secret`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1438))

- Every ciphertext is one age file in binary form, encrypted to the
  recipient rows that its `Encryptor` read when it was constructed. An upsert
  that keeps the existing ciphertext on conflict leaves the older ciphertext,
  and its recipients, in place.
- No table references a [block height](../glossary.md#block-height). A
  [wallet rewind](../glossary.md#wallet-rewind) or
  [reorganization](../glossary.md#reorganization) does not touch them.
- The row key is not bound to the ciphertext. Recipients are public, so anyone
  who can write to the database can encrypt a value of their choice under any
  row key. Every decryption path therefore recomputes the row key from the
  plaintext and compares; see [Key material paths](#key-material-paths).

Zallet applies no encryption to the rest of the database. A copy of it
exposes what the upstream crate stores: the
[unified full viewing key](../glossary.md#unified-full-viewing-key) of every
account that has one, the [unified incoming viewing key](../glossary.md#unified-incoming-viewing-key)
of every account, addresses, and the transactions, notes and balances the
wallet has found up to the snapshot. What that covers depends on the keys, the
birthdays and the scan progress at the time of the copy.

## Encryption data flow

![Activity diagram in three parts. Set-up: generate-encryption-identity writes a plain or passphrase-encrypted identity file to the default path, another path or standard output; init-wallet-encryption decrypts an encrypted identity file with the operator's passphrase or reads a plain one again, derives the recipients, and initialize_recipients inserts them in one transaction. Store: an Encryptor is constructed from the recipient rows or reused, failing with MissingRecipients if there are none; the secret is encrypted and written with an upsert whose conflict outcome depends on the material. Use: if the identities are empty the result is err-wallet-locked; otherwise the lookup depends on the material: by fingerprint, by scanning the Sapling viewing keys for the address, or by public key in a batch; no match is a valid outcome for the last two; the ciphertext is decrypted and checked against the row key, with a mismatch error on failure, and the typed result is returned.](../diagrams/a8-encryption-flow.svg)

*Figure A8-2. The three phases of key material encryption: set-up by the
operator, storing a secret, and using a secret. Omits: the lock transitions
(Figure A8-3), the callers, and the export path of `export_mnemonic`.*

### Set-up

| Command | Effect | Source |
|---|---|---|
| [`generate-encryption-identity`](../../cli/generate-encryption-identity.md) | Generates an `age::x25519::Identity`. With a passphrase option, the identity file is encrypted with the passphrase and armored. Writes it to the configured identity path, to the path given with `--output`, or to standard output with `--output -`. A file is staged owner-only and published without overwriting an existing file. An error after publication leaves the complete identity at the destination, and possibly the temporary file; the error message names both. | [`zallet-core/src/commands/generate_encryption_identity.rs` § `write_identity_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L113) |
| [`init-wallet-encryption`](../../cli/init-wallet-encryption.md) | Takes the [datadir lock](../glossary.md#datadir-lock), opens the database, and constructs the keystore. An encrypted identity file is decrypted with a passphrase prompted on the terminal; a plain one is read again from disk. Derives the recipients and calls `initialize_recipients`. | [`zallet-core/src/commands/init_wallet_encryption.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/init_wallet_encryption.rs#L16) |

`initialize_recipients` rejects an empty set, validates each string, and then
runs one transaction: it counts the existing rows, fails with
`err-keystore-already-initialized` if there are any, and inserts every
recipient with the same timestamp. A failure commits no recipient row, so the
command can be run again. `Database::open`, which the command runs first, can
already have committed [schema migrations](../glossary.md#schema-migration).
After a success the command cannot be run again: the recipient set of an
existing wallet cannot be changed at the baseline.
([`zallet-core/src/components/keystore.rs` § `KeyStore::initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482))

The command derives recipients with `write_recipients_file`, which does not
support plugin identities; a comment in the command refers to issue
`zcash/zallet#252`. A recipient line that begins with `@` is rejected
(`KeystoreError::RecipientIndirection`).
([`zallet-core/src/components/keystore.rs` § `canonicalize_recipients_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1194))

### Storing

A store path encrypts with an `Encryptor` obtained from `encryptor()`, which
reads all recipient rows at that moment and returns
`KeystoreError::MissingRecipients` when there are none. It needs no identity.
Storing therefore works while the keystore is locked.
([`zallet-core/src/components/keystore.rs` § `KeyStore::encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L552))
Two callers separate the read of the recipients from the write: the migration
sink builds one `Encryptor` when it is constructed and reuses it for every
transparent key, and `z_importkey` encrypts before it opens its write
transaction. A recipient added in between is not included in those
ciphertexts.
([`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L79))
The documentation comment on `encrypt_standalone_sapling_key` says that the
encryptor is unavailable while the wallet is locked. The code does not consult
the identities.

### Using

Every decrypt path takes a read guard on `identities` and returns the error
`err-wallet-locked` ("Wallet is locked") when the vector is empty. It then
reads the ciphertext on its own pooled connection, decrypts it, and verifies
the plaintext against the row key.

A caller in the running wallet MUST NOT call a keystore method that touches
the database while it holds a database connection of its own: the method
waits for a second connection from the same pool. This is a rule for
contributors, stated on `Database::handle`, which exempts one-shot commands; the key words are to be interpreted as described in
[BCP 14](../references.md#bcp-14). [Data model](data-model.md) describes the
pool.

## Lock state

The [keystore lock](../glossary.md#keystore-lock) is the content of
`identities`. `is_locked()` returns `identities.is_empty()`. The documentation
comment on `is_locked` says that it always returns `true` when the identities
are not encrypted; the code returns `false` in that case when the plain
identity file holds at least one identity, because that file is loaded at
construction.
([`zallet-core/src/components/keystore.rs` § `KeyStore::is_locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L309))

File encryption, the presence of identities and the presence of a relock task
are separate properties. A valid identity file can hold no identity (empty,
or comments only). Derived from the source at the baseline:

- A plain such file gives a keystore that reports `is_locked() = true` and
  `uses_encrypted_identities() = false`. `lock()` returns without effect and
  `walletpassphrase` returns `WalletWrongEncState`, so nothing makes it
  usable; the file must be corrected and Zallet restarted.
- For an encrypted such file, `unlock` returns `Ok`, installs a relock task,
  and leaves the keystore locked; `unlocked_until()` reports a deadline
  meanwhile.

Figure A8-3 and the table below assume a file with at least one identity.

![State machine of the normal lifecycle. Start: KeyStore::new enters "Plain identities" for a plain identity file or "Locked" for a passphrase-encrypted file. Locked to "Unlocked until deadline" on unlock with a representable deadline and a correct passphrase; overflow or a wrong passphrase leaves Locked. Unlocked until deadline returns to Locked when the relock task's sleep completes and it acquires the identities write lock, or on lock, and stays on a further unlock, which replaces the deadline. A fresh one-shot keystore goes from Locked to "Unlocked for the process" on unlock_on_terminal, back to Locked on lock, and ends when the process exits. Plain identities is unaffected by lock; walletpassphrase is refused before unlock is called.](../diagrams/a8-lock-state.svg)

*Figure A8-3. Lock states of one `KeyStore` in the normal lifecycle of the
RPC server and of a one-shot command, for an identity file that holds at
least one identity. Omits: the mapping of errors to [JSON-RPC](../glossary.md#json-rpc) codes, given in the
table below, and the method calls that the RPC layer never makes (listed in
the table).*

| From | Event | Guard | To | Effect |
|---|---|---|---|---|
| Start | `KeyStore::new` | Plain identity file | Plain identities | Identities loaded for the life of the process. |
| Start | `KeyStore::new` | Passphrase-encrypted file | Locked | None in memory. |
| Any encrypted state | `unlock(passphrase, timeout)` | `now + timeout` is representable; the passphrase decrypts the file; the decrypted identities convert | Unlocked until deadline | Any existing relock task is aborted and awaited, then the identities are written and the task "Keystore relock" is spawned. A deadline is replaced, not extended. |
| Any state | `unlock` | Timeout overflow, then wrong passphrase or unusable content | Unchanged | `TimeoutTooLarge`, checked first, or `IncorrectPassphrase`. Both are detected before any state changes. A decrypted file that does not parse as identities, and an identity that fails to convert, also give `IncorrectPassphrase`. On a plain identity file, the result is `IncorrectPassphrase` unless the timeout overflows. |
| Unlocked until deadline | Relock task | `sleep(timeout)` completed and the task acquired the `identities` write lock | Locked | `identities` cleared. The finished task stays in `relock_task`. |
| Any encrypted state | `lock()` | `uses_encrypted_identities()` | Locked | Relock task aborted and awaited; `identities` cleared. |
| Locked, fresh one-shot keystore | `unlock_on_terminal()` | Passphrase from the terminal decrypts the file | Unlocked for the process | Identities written. A relock task, if one existed, is not touched. |
| Plain identities | `lock()`, `unlock_on_terminal()` | n/a | Plain identities | Return without effect. |

([`zallet-core/src/components/keystore.rs` § `KeyStore::unlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L354);
[§ `KeyStore::unlock_on_terminal`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L429);
[§ `KeyStore::lock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L446))

`unlock` computes the deadline before it decrypts the identity file, and the
relock task starts its relative sleep later, then waits for the write lock.
The identities are therefore cleared at or after the recorded deadline, not
exactly at it.

The passphrase callback that `unlock` passes answers only passphrase
requests; it is used for the identity file's own passphrase. The identities
inside the file receive `age::NoCallbacks`, so a plugin identity there gets no
interactive callback.
([`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_identity_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L326);
[`age 0.12.1` `src/encrypted.rs` § `decrypt`](https://docs.rs/crate/age/0.12.1/source/src/encrypted.rs#L47))

The lock state is volatile. After a restart a keystore with an encrypted
identity file is locked.

| Caller | Uses | Result on a plain identity file |
|---|---|---|
| [JSON-RPC](../glossary.md#json-rpc) method `walletpassphrase` | `unlock(passphrase, timeout)`. `IncorrectPassphrase` maps to `WalletPassphraseIncorrect`, `TimeoutTooLarge` to `InvalidParameter`. | `WalletWrongEncState`, before `unlock` is called. |
| Method `walletlock` | `lock()` | `WalletWrongEncState` |
| Method `getwalletinfo` | `unlocked_until()`: field `unlocked_until` is the recorded deadline in seconds while the relock task has not finished, or 0 otherwise. | Field omitted. |
| Commands `export-mnemonic`, `confirm-backup`, [regtest](../glossary.md#zcash-network) `generate-account-and-miner-address` | `unlock_on_terminal()` | No prompt. |

([`zallet-core/src/components/json_rpc/methods/unlock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/unlock_wallet.rs#L24);
[`zallet-core/src/components/json_rpc/methods/lock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/lock_wallet.rs#L16);
[`zallet-core/src/components/keystore.rs` § `KeyStore::unlocked_until`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L318))

A command-line command runs in its own process with its own `KeyStore`. It
does not change the lock state of a running `zallet start`.

Relocking gates only lookups that start afterwards. An operation that has
already decrypted its key material keeps it until it drops it:
`z_sendmany` and `z_shieldcoinbase` move the derived [spending keys](../glossary.md#spending-key) into the
transaction-building future, which continues after a relock.

### Behaviour while locked

The error codes in this table are derived from the source at the baseline;
no test asserts them at the RPC boundary.

| Operation | While locked | Mechanism |
|---|---|---|
| Commands `generate-mnemonic`, `import-mnemonic`, `migrate-zcashd-wallet` (storing); method `z_importkey` | Succeeds. | Needs initialized recipients only. The commands also need the datadir lock, which a running `zallet start` holds. |
| `z_getnewaccount`, `z_recoveraccounts`, `z_exportkey`, `z_exportviewingkey` | `WalletUnlockNeeded` (-13), before any other work. | `ensure_wallet_is_unlocked` checks `is_locked()`. |
| `z_sendmany`, `z_sendfromaccount`, `z_shieldcoinbase`, `signmessage` | `Database` (-20), after the [transaction proposal](../glossary.md#transaction-proposal) has been built (for `signmessage`, after the address lookup). | The decrypt call fails with the locked error. The handler compares `to_string()` of the error with "Wallet is locked" to map it to `WalletUnlockNeeded`. `Display` of `Error` prefixes the error kind and appends a footer, so the comparison does not match at the baseline, in any locale, and every keystore error maps to `Database`. |
| `pczt_sign` | With [signing hints](../glossary.md#signing-hints): the inputs that need the wallet's key stay unsigned and the [partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction) is returned; with `strict = true`, `Verify` (-25). Without hints: no decryption. | The same comparison fails, so the locked error takes the path meant for a seed that the wallet does not hold. That path is taken for every decryption failure, so it does not show whether the wallet holds the seed. |
| `z_viewtransaction` (legacy [outgoing viewing key](../glossary.md#outgoing-viewing-key)) | Mnemonic seeds and legacy seeds are skipped without an error. | `if let Ok(seed) = ...` on each decryption. Failure to list the fingerprints returns `Database`. |
| `z_getaddressforaccount`, balances, listing, [sync engine](../glossary.md#sync-engine) | Unaffected. | These use viewing keys from the wallet tables. `z_getaddressforaccount` also reads the plaintext `backup_confirmed` flag. |

([`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64);
[`zallet-core/src/error.rs` § `Error::fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L85);
[`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L205);
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `map_wallet_locked_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L169);
[`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `hints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L234);
[`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `decrypt_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L431))

The keystore test
`standalone_key_batch_lookup_checks_each_ciphertext_and_requires_unlock`
compares the text of the *source* error with "Wallet is locked", which
matches; it does not exercise the RPC mapping.

`ensure_wallet_is_unlocked` returns no guard. The relock task can fire between
the check and the later decryption. The decryption then fails with the locked
error, and the RPC code depends on the handler: `Database` for
`z_getnewaccount`, `z_recoveraccounts` and `z_exportviewingkey`, `Wallet` (-4)
for `z_exportkey`.
([`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27))

## Key material paths

| Material | Stored by | Statement | Loaded by | Check after decryption | Read by |
|---|---|---|---|---|---|
| Mnemonic phrase | `encrypt_and_store_mnemonic(mnemonic, backup)` | Insert; on conflict keep the ciphertext and set `backup_confirmed = backup_confirmed OR new` | `decrypt_mnemonic(fp)`, `decrypt_seed(fp)` | The phrase reproduces the fingerprint. | `z_sendmany`, `z_sendfromaccount`, `z_shieldcoinbase`, `pczt_sign`, `signmessage` (derived addresses), `z_getnewaccount`, `z_recoveraccounts`, `z_exportviewingkey` (only the full viewing key of a bare [Sapling address](../glossary.md#shielded-payment-address) whose account has an account-level derivation), `z_viewtransaction`; commands `export-mnemonic`, `confirm-backup`, regtest `generate-account-and-miner-address`. |
| Legacy seed | `encrypt_and_store_legacy_seed(seed)` (feature `zcashd-import`) | Insert; on conflict do nothing | `decrypt_legacy_seed(fp)` | The bytes reproduce the fingerprint. | `z_viewtransaction` only. |
| Standalone Sapling key | `encrypt_standalone_sapling_key(extsk)`, then `EncryptedStandaloneSaplingKey::insert(ext)` inside a wallet transaction, or `store_standalone_sapling_key` (feature `zcashd-import`) | Insert; on conflict replace the ciphertext | `decrypt_standalone_sapling_key(address)` | The key's viewing key equals the row key (constant-time comparison). | `z_exportkey` only. |
| Standalone transparent key | `store_encrypted_standalone_transparent_keys(keys)` (feature `zcashd-import`), one transaction for the batch | Insert; on conflict do nothing | `decrypt_standalone_transparent_keys(pubkeys)` (feature `transparent-key-import`) | The secret key's public key equals the row key. | `z_sendmany`, `z_shieldcoinbase`, `signmessage`. |

([`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638);
[§ `KeyStore::decrypt_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L921);
[§ `KeyStore::encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L783);
[§ `KeyStore::decrypt_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L980);
[§ `INSERT_STANDALONE_SAPLING_KEY_SQL`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1297);
[§ `KeyStore::decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047);
[§ `KeyStore::store_encrypted_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L883);
[§ `KeyStore::decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1130))

A failed check returns `err-keystore-key-material-mismatch` and no key. The
test `standalone_key_batch_lookup_checks_each_ciphertext_and_requires_unlock`
asserts this for transparent keys, and that a locked keystore returns an
error.
([`zallet-core/src/components/keystore.rs` § `standalone_key_batch_lookup_checks_each_ciphertext_and_requires_unlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1874))
The check establishes that validly decoded material corresponds to the row
key. It does not authenticate the row or its history: a fresh encryption of
the same material to the stored recipients passes it. A ciphertext that does
not decrypt or decode fails earlier, with another error.

Details per kind:

- **Mnemonic phrases.** The fingerprint is computed from the seed with an
  empty passphrase. `decrypt_seed` decrypts the phrase and converts it to the
  64-byte seed; the seed is never stored. `select_seed` chooses a
  fingerprint among the plaintext row keys of the mnemonics table, without
  decrypting: with one phrase and no fingerprint given it returns that
  phrase's fingerprint, with several it requires a fingerprint. Legacy seeds
  are not candidates.
  ([`zallet-core/src/components/keystore.rs` § `KeyStore::select_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L723))
- **Legacy seeds.** `decrypt_seed` reads only the mnemonics table. A legacy
  seed can therefore not be turned into a
  [unified spending key](../glossary.md#unified-spending-key) by any signing
  path at the baseline. This is derived from the source; no test asserts it.
  The migration of a wallet that holds a raw legacy seed stores that seed
  and, separately, a phrase: the one recorded in the wallet, or else the one
  that the exporter reconstructs from the raw seed. The exporter withholds the
  reconstructed phrase when the wallet's mnemonic chain record
  (`mnemonichdchain`) names another seed. A wallet from before zcashd
  had seeds has neither. The migration
  can also create accounts whose key derivation names the legacy seed; see
  [Accounts of migrated Sapling keys](#accounts-of-migrated-sapling-keys).
  ([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39))
- **Standalone Sapling keys.** The table stores the viewing key, not the
  addresses. `decrypt_standalone_sapling_key` loads every row, skips a row
  whose viewing key is not 128 bytes or does not decode, and decrypts the
  first row for which `decrypt_diversifier(address)` succeeds. No signing
  path reads this table: `SpendingKeys` is built from a unified spending key
  and standalone transparent keys only. This is derived from the source; no
  test asserts it.
- **Standalone transparent keys.** At the baseline the only writer is the
  zcashd wallet migration. The lookup is by public key. A public key with no
  row is omitted from the result, not reported, because another party may hold
  some keys of a [multisignature](../glossary.md#redeem-script) script.

The migration writes secrets to the keystore before it imports the wallet,
each with its own write, and checks a seed's recorded fingerprint after the
seed is stored. A failure therefore leaves the secrets stored before it in
place. `delete_mnemonic` (feature `zcashd-import`) removes a phrase. Its only
caller, `remove_provisional_mnemonic`, runs when a migration that generated a
phrase fails: it deletes that phrase unless an account references it, and
leaves it in place with a warning if the check or the deletion fails. It does
not remove other secrets. See [zcashd migration](zcashd-migration.md), which
also lists what the importer stores and what it drops.
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `remove_provisional_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1058);
[`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L130))

`export_mnemonic(fp, armor)` decrypts the phrase and encrypts it again to the
stored recipients. The phrase does not leave the process in plaintext; the
[`export-mnemonic`](../../cli/export-mnemonic.md) command writes the
ciphertext to standard output.
([`zallet-core/src/components/keystore.rs` § `KeyStore::export_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1019))

## Obtaining a spending key at signing time

Zallet stores no unified spending key. A method that needs one derives it,
uses it, and drops it. `z_sendmany` and `z_shieldcoinbase` follow these steps:

1. The method resolves the account. `z_shieldcoinbase` also resolves the
   transparent source addresses: it ends here with `InvalidAddressOrKey` (-5)
   for a Sapling or [unified address](../glossary.md#unified-address), and with `InvalidParameter` (-8) for the
   UUID of an account that has no
   [transparent address](../glossary.md#transparent-address)
   ([`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `parse_fromaddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L425);
   [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `resolve_fromaddress_input`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L459)).
   If the account's key derivation then names a
   [legacy Sapling child account](../glossary.md#legacy-sapling-child-account),
   the method ends with `Wallet` (-4)
   ([`zallet-core/src/components/json_rpc/utils.rs` § `ensure_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L292)).
2. The method builds the proposal while it holds a database connection. With
   the feature `transparent-key-import`, it also reads which transparent
   [receivers](../glossary.md#receiver) of the account are standalone
   imports, and their public keys.
3. It releases the connection.
4. It reads the account's key derivation: `account.source().key_derivation()`.
   An account without one (an imported key or viewing key) ends here with
   `InvalidAddressOrKey`: `err-from-address-no-payment-source` in
   `z_sendmany`, "No payment source found for account" in `z_shieldcoinbase`.
5. `keystore.decrypt_seed(derivation.seed_fingerprint())` decrypts the
   mnemonic and derives the seed. A locked keystore ends here (see
   [Behaviour while locked](#behaviour-while-locked)).
6. `UnifiedSpendingKey::from_seed(params, seed, derivation.account_index())`.
7. With `transparent-key-import`: `decrypt_standalone_transparent_keys` for
   each standalone address that appears among the proposal's transparent
   inputs.
8. The keys are passed to the transaction builder as
   `SpendingKeys::new(usk, standalone_keys)`, or
   `SpendingKeys::from_unified_spending_key(usk)` without the feature.

([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L205);
[`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L366);
[`zallet-core/src/components/json_rpc/utils.rs` § `decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L139))

The other methods take different routes:

| Method | Seed named by | Key material used | Source |
|---|---|---|---|
| `z_sendfromaccount` | The account's key derivation (`err-account-no-payment-source` without one). | Builds a PCZT on a connection (`build_pczt` first refuses a legacy Sapling child account with -4), decrypts the seed and derives the unified spending key only to take its full viewing key for verification, proves the PCZT, and calls `pczt_sign` with `strict = true`, which decrypts the seed again. | [`z_send_from_account.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L117) |
| `pczt_sign` | The [signing hints](../glossary.md#signing-hints) in a PCZT it receives. | Unified spending key; signs each input it can and leaves the rest unsigned. No standalone keys. | [`pczt_sign.rs` § `hints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L234) |
| `signmessage` | The address metadata. | A derived address: seed, unified spending key, then the transparent secret key for its scope and index ("Private key not available" without a key derivation; -4 for a legacy Sapling child account). A standalone public key, with `transparent-key-import`: that key's secret from `decrypt_standalone_transparent_keys`, with no seed. | [`sign_message.rs` § `get_transparent_secret_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L70) |

Paths in this table are under `zallet-core/src/components/json_rpc/methods/`.

In `z_sendmany` and `z_shieldcoinbase` the
[spending key](../glossary.md#spending-key) is decrypted last, after the
proposal exists, so that a request that fails earlier causes no decryption.
In these methods and in `z_sendfromaccount`, the viewing key used to check
the built transaction is taken from the derived spending key, not from the
database. [Transaction construction](transaction-construction.md) describes
the rest of the path and its trust decisions.

## Backup confirmation gate

A phrase that Zallet generated exists only in the wallet until the operator
records it. At the entry points listed below, the gate refuses to create
accounts or derive addresses from a seed that is not recorded as backed up.
That includes a migrated phrase that has not been confirmed, and every legacy
seed.

| Element | Behaviour | Source |
|---|---|---|
| Policy | `require_backup` is the option `keystore.require_backup` if set; otherwise `true` on every network except regtest. | [`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192) |
| Flag | Column `backup_confirmed` of the mnemonics table. A fingerprint with no mnemonic row, which includes every legacy seed, reads as not confirmed. | [`keystore.rs` § `KeyStore::backup_confirmed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L678) |
| Test | `backup_required(fp) = require_backup && !backup_confirmed(fp)`. | [`keystore.rs` § `KeyStore::backup_required`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L745) |
| Enforcement (RPC) | `ensure_seed_is_backed_up` returns `WalletBackupRequired`. Called by `z_getnewaccount`, by `z_recoveraccounts` once per distinct seed, and by `z_getaddressforaccount` for an account that has a key derivation, an imported one included. | [`json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82) |
| Enforcement (command) | Regtest `generate-account-and-miner-address` calls `backup_required` directly and fails with `err-backup-not-confirmed`. | [`zallet-core/src/commands/regtest/generate_account_and_miner_address.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/regtest/generate_account_and_miner_address.rs#L25) |

How a phrase arrives:

| Origin | Status on arrival |
|---|---|
| [`generate-mnemonic`](../../cli/generate-mnemonic.md) | `Unconfirmed` |
| zcashd wallet migration (the wallet's own phrase, one reconstructed from its legacy seed, or a generated one) | `Unconfirmed` for a new row (the interchange format carries no backup flag); a row already confirmed stays confirmed, because the insert sets `backup_confirmed = backup_confirmed OR excluded.backup_confirmed` on conflict ([`keystore.rs` § `excluded.backup_confirmed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L658)) |
| [`import-mnemonic`](../../cli/import-mnemonic.md) | `Confirmed` (the operator supplied it) |
| Row that existed before the `backup_confirmed` column was added | Not confirmed (column default) |

A phrase becomes confirmed in two ways. Storing the same phrase again with
`Confirmed` sets the flag and keeps the existing ciphertext. The
[`confirm-backup`](../../cli/confirm-backup.md) command returns success
without unlocking if the phrase is already confirmed. Otherwise it decrypts
the phrase, asks for the words at `QUIZ_WORDS = 3` random positions, and calls
`confirm_backup` if every answer matches. It never prints the phrase. A wrong
answer writes nothing.
([`zallet-core/src/commands/confirm_backup.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/confirm_backup.rs#L23))
No code path sets the flag back to false. Deleting the row
(`delete_mnemonic`) or reverting the schema migration that added the column
discards it.
([`zallet-core/src/components/keystore/db/migrations/mnemonic_backup_confirmation.rs` § `down`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db/migrations/mnemonic_backup_confirmation.rs#L41))

The unit tests `generated_mnemonics_start_unconfirmed_and_confirm_once`,
`re_importing_a_generated_mnemonic_confirms_it` and
`backup_is_required_only_while_unconfirmed_and_the_policy_is_on` assert these
transitions.
([`zallet-core/src/components/keystore.rs` § `generated_mnemonics_start_unconfirmed_and_confirm_once`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1617))

The signing methods and the zcashd wallet migration do not consult the gate.
An account that already exists can spend while its phrase is unconfirmed, and
the migration imports accounts derived from a phrase that it stores as
`Unconfirmed`.

## Accounts of migrated Sapling keys

The zcashd wallet migration gives a Sapling key an account of its own unless
another migrated account already scans with the key's
[incoming viewing key](../glossary.md#incoming-viewing-key); a parent key, for
example, covers its change key. The exporter records a key derivation
only if an exported seed has the fingerprint recorded for the key and
reproduces the key's extended full viewing key at the recorded path;
otherwise the account has none. The spending keys, covered ones included, are
also stored as standalone Sapling keys, which only `z_exportkey` reads.
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `sapling_key_source`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L488);
[`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `account_purpose`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L1663))

An [uncovered Sapling key](../glossary.md#uncovered-sapling-key) has one of the
derivations below. The first column names the zcashd keys that normally have
each derivation; the recorded derivation, not the age of the key, decides the
outcome.

| Migrated key | Key derivation | `z_sendmany`, `z_sendfromaccount` | `z_exportviewingkey` of the bare address, extended full viewing key | Backup gate of `z_getaddressforaccount` |
|---|---|---|---|---|
| `z_getnewaddress` key of zcashd 4.7.0 or later | mnemonic fingerprint, index `0x7FFFFFFF`, a legacy address index: a legacy Sapling child account | -4, before the proposal | -4 | Applies to the mnemonic; `confirm-backup` clears it. |
| Seed-derived key from before zcashd 4.7.0 | legacy seed fingerprint and an account index, no legacy address index | -20 once a proposal has succeeded: `decrypt_seed` finds no mnemonic | -20, for the same reason | With `require_backup` on, always refused with `WalletBackupRequired`: a legacy seed has no mnemonic row and `confirm-backup` accepts only mnemonics. |
| Spending key at an account-level path of the mnemonic, a [narrow case](../zcashd-gap/storage-and-keys.md#sapling) | mnemonic fingerprint and an account index, no legacy address index | `z_sendmany` can spend. `z_sendfromaccount` fails with -25 when it spends a Sapling note, as for every account. | Succeeds: the key derived from the mnemonic equals the stored one. | Applies to the mnemonic; `confirm-backup` clears it. |
| Spending key with no reproducible derivation | none | -5 once a proposal has succeeded | -4 | Does not apply. |
| Viewing key only | none | -5 once a proposal has succeeded | -4 | Does not apply. |

The late errors, -20 and -5, need a proposal that succeeds; in
`z_sendfromaccount` they come after the PCZT is built and before it is proved.
`pczt_create` refuses only the child account; for the other rows it can build
a PCZT. `pczt_sign` signs its Sapling inputs only for the account-level path of
the mnemonic.

`z_shieldcoinbase` treats all five rows alike directly after a migration: the
account has no transparent address, so its UUID gives -8 "No source
transparent addresses resolved from `fromaddress`.", and its Sapling or
unified address gives -5. Only if a transparent address is later attached to
the account does the call reach the refusal of a child account (-4), or, after
the proposal, the errors of the rows that have one.

`z_exportviewingkey` with `ivk = true`, or with a unified address of the
account, reads no seed and succeeds for every row while the keystore is
unlocked.

`z_recoveraccounts` recreates none of these accounts from a phrase, except that
for an account-level path of the mnemonic it derives the unified account that
contains the key. It takes a seed fingerprint and an account index, not a
legacy address index, so the fingerprint and index of a child account give the
[legacy account](../glossary.md#legacy-account). A legacy seed has no phrase under its fingerprint: the call fails with
`WalletBackupRequired`, or with `Database` when `require_backup` is off.
([`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `import_account_hd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L126))

These statements are derived from the source. For a legacy Sapling child account, unit
tests assert the refusals of `z_sendmany`, `pczt_create` and
`z_exportviewingkey`
([`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `legacy_sapling_child_spending_and_pczt_creation_are_rejected`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L353);
[`zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs` § `legacy_sapling_child_export_rejects_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs#L232)).
No test of the other rows, or of the `z_shieldcoinbase` outcomes, was found.

## Account creation and key import

In `z_getnewaccount` and `z_recoveraccounts` the keystore work and the wallet
work use separate connections. `z_importkey` encrypts on a separate
connection, then writes the account and the ciphertext on one connection in
one transaction. The table gives the transaction boundaries; the ordered
steps follow.

| Flow | Database writes | Transactions | After a failure | Repeat of the same call |
|---|---|---|---|---|
| `z_getnewaccount` | What `create_account` writes: the account, its default address and pre-generated [transparent addresses](../glossary.md#transparent-address), and the rewound tree and [scan queue](../glossary.md#scan-queue) state. | One per birthday attempt (at most `MAX_BIRTHDAY_ATTEMPTS`); at most one creates an account. | Nothing written. | Creates another account at the next index. |
| `z_recoveraccounts` | The same, per entry | One per entry, after every entry has been prepared | A failure while preparing (parameters, birthdays, backup checks, decryption) writes nothing. A failure in the import loop leaves the earlier entries committed; the error does not list them, and no key reload is requested. | Fails with an account collision at the first entry already imported. |
| `z_importkey` | New key: account rows and the keystore row. Known key: the keystore row only. | One: `transactionally_with_extension` | Nothing written. | Finds the account, replaces the ciphertext, requests a key reload. The account keeps its purpose, view-only included. |
| `z_importviewingkey` | Account rows | One | Nothing written. | Returns before any write for a [view-only account](../glossary.md#view-only-account). |
| `z_importaddress` | Address row: inserted, upgraded from an address-only row, or unchanged. Then, with `rescan` (default `true`), a wallet rewind. | Two | The address can be committed without the rewind. | Inserts nothing; runs the rewind again only with `rescan` enabled. |

Tests cover part of these consequences. In Zallet,
`z_getnewaccount_refuses_to_rewind_when_the_chain_view_stays_behind_the_wallet`
asserts that exhausted birthday attempts create no account and leave the
scanned height in place, and
`z_getnewaccount_rechooses_the_birthday_when_the_wallet_scans_past_it`
asserts a successful retry.
([`zallet-core/src/components/json_rpc/methods/tests.rs` § `z_getnewaccount_refuses_to_rewind_when_the_chain_view_stays_behind_the_wallet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L288))
The storage primitives are tested upstream: the collision of a repeated
[hierarchical derivation](../glossary.md#hierarchical-derivation) import
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `import_account_hd_1_then_conflicts`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L5405)),
the rollback of both stores in an [extension transaction](../glossary.md#extension-transaction)
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transactionally_with_extension_rolls_back_on_error`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L5073)),
and no new row on a repeated public key import
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `import_standalone_transparent_pubkey_returns_rows_inserted`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L7112)).
The remaining consequences are derived from the source.

The methods that request a key reload send a request to the decryptor and do
not wait for it: the engine processes it after the blocks already queued.
Success of the RPC does not acknowledge that the [scanning keys](../glossary.md#scanning-keys) have changed.
([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `reload_keys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L271))

### `z_getnewaccount`

1. `ensure_wallet_is_unlocked`.
2. Parse `seedfp` and call `select_seed`.
3. `ensure_seed_is_backed_up`.
4. `decrypt_seed`. The seed is in memory before a birthday is chosen; a
   failure here returns `Database`.
5. Up to `MAX_BIRTHDAY_ATTEMPTS = 3` times:
   1. Take a [chain view](../glossary.md#chain-view).
   2. Read the wallet's chain height on a scoped connection. If there is none,
      return `InWarmup` ("Wallet sync required").
   3. Read the chain view's tip.
   4. The [wallet birthday](../glossary.md#wallet-birthday) height is
      `min(wallet height, chain tip) + 1`, a saturating addition. Fetch the
      tree state of the block before it with `fetch_account_birthday`.
   5. In one transaction, read `block_max_scanned()`. If it is at or above the
      birthday, return `ScannedPastBirthday` and write nothing. Otherwise (no
      scanned block, or one below the birthday) call
      `create_account(name, seed, birthday, None)`, which derives the unified
      spending key from the seed inside the transaction.
   6. On `ScannedPastBirthday`, try again. After the third time return
      `InWarmup`.
6. `decryptor.reload_keys()`, a request to the sync engine to scan for the
   new account. If the engine has shut down, a warning is logged and the call
   still succeeds.

([`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L108);
[§ `create_account_below_scanned_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L82);
[§ `MAX_BIRTHDAY_ATTEMPTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L65);
[§ `new_account_birthday_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L53))

The birthday is above every block the wallet has scanned because
`create_account` rewinds the wallet to the state before the birthday. The
comment on `new_account_birthday_height` records the defect that motivated the
check (issue `zcash/zallet#941`). The check and the creation share one
transaction, which also holds the write lock shared by the connections of the
wallet pool, so the sync engine cannot store a block between them
[`zallet-core/src/components/database/connection.rs` § `lock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L130).

![Sequence diagram of z_getnewaccount: the call checks is_locked, parses the seed fingerprint, calls select_seed and backup_required on KeyStore, each with a terminating error return, then decrypt_seed, whose failure returns Database; in a loop of at most three attempts it takes a chain snapshot, reads the wallet chain height, reads the chain tip, fetches the tree state before the birthday, and in one database transaction reads block_max_scanned and either creates the account, when there is no scanned block or it is below the birthday, or reports ScannedPastBirthday; a failure of create_account, such as an exhausted account index, returns Database; the third ScannedPastBirthday returns InWarmup; after the loop it calls reload_keys and returns the account UUID.](../diagrams/a8-new-account.svg)

*Figure A8-4. `z_getnewaccount`, with the lock, seed, backup and birthday
checks and the database transaction of each attempt. Omits: connection
acquisition, error mapping of chain and database failures, and the work of
the decryptor after `reload_keys`.*

The response contains the account UUID. Its `account` field (the [ZIP](../glossary.md#zcash-improvement-proposal) 32
index) is always absent. [End-to-end traces](end-to-end-traces.md) follows the
new account through the first scan.

`create_account` takes the highest ZIP 32 index in use for the seed plus one,
and fails with `Zip32AccountIndexOutOfRange` when the highest index is `0x7fffffff`
(2^31 - 1), which `z_getnewaccount` reports as `Database`. The zcashd wallet
migration imports the [legacy account](../glossary.md#legacy-account) at
`ZCASHD_LEGACY_ACCOUNT_INDEX = 0x7FFFFFFF` and points its derivation at the
mnemonic fingerprint: the wallet's own mnemonic, the one the exporter derives
from the legacy seed, or a generated one when the document carries neither.
A legacy Sapling child account has the same index, and the maximum covers
every account row of the seed, so one child account is enough. It follows from the source that, after a migration, once
the earlier checks pass, `z_getnewaccount` for that mnemonic fails in this
way. The legacy account remains reachable by UUID; numeric account parameters
reject that index and skip legacy Sapling child accounts.
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `create_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2522);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `ZCASHD_LEGACY_ACCOUNT_INDEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L51);
[`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307))

### `z_recoveraccounts`

1. `ensure_wallet_is_unlocked`.
2. Take a chain view. Read the wallet's chain height as `recover_until`.
3. For each entry: parse the seed fingerprint and the ZIP 32 index, and fetch
   the birthday at the given height with `recover_until`.
4. For each distinct fingerprint: `ensure_seed_is_backed_up`, then
   `decrypt_seed`.
5. On one connection, call `import_account_hd` for each entry. Each call is
   its own transaction. The first error returns, before step 6.
6. `reload_keys()`.

([`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L57))

### `z_importkey`

1. Validate `rescan` and `start_height`. `start_height` defaults to 0.
2. Decode the Sapling extended spending key.
3. `encrypt_standalone_sapling_key`. This needs recipients only, so the method
   works while locked.
4. Derive the full viewing key and wrap it as a unified full viewing key.
5. Check whether an account for the key exists.
6. For a new key only, choose the requested height: `start_height` for
   `rescan` `yes` or `whenkeyisnew`; for `no`, the wallet's chain height, or 0
   if the wallet has none. Fetch the birthday. For a known key, no rescan is
   forced, even with `yes`.
7. In one `transactionally_with_extension`: for a new key, check again for
   the account and, if absent,
   `import_account_ufvk(.., AccountPurpose::Spending { derivation: None })`;
   then, in every case, `encrypted_key.insert(ext)`.
8. After the commit, `reload_keys()`, always.

([`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88))

`fetch_account_birthday` takes the tree state of the block before the
requested height, so the stored birthday equals the requested height. A
requested height of 0 is the exception: it builds an empty prior state at
height 0 without querying the chain, and the stored birthday is 1.
([`zallet-core/src/components/json_rpc/utils.rs` § `fetch_account_birthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L215);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4057))

The [extension transaction](../glossary.md#extension-transaction) lets Zallet write its own table in the transaction
that the upstream crate uses for the account. It permits writes only to tables
whose names begin with `ext_`.
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transactionally_with_extension`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L825))

### `z_importviewingkey` and `z_importaddress`

Neither stores a secret, so neither uses the keystore.

- `z_importviewingkey` decodes a Sapling extended full viewing key and imports
  it as `AccountPurpose::ViewOnly`. If an account with spending purpose
  already has the key, it returns an error; for an existing view-only
  account it returns without writing. For a new key, an explicit
  `start_height` is used under every `rescan` value; without one, the height
  is 0, or the wallet's chain height for `rescan` `no`. It does not call
  `reload_keys`, so a new view-only account waits for a later reload or a
  restart before it is scanned.
  ([`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80))
- `z_importaddress` (feature `transparent-key-import`; without it the method
  returns `Misc`) attaches a public key or a multisignature redeem script to
  an existing account. The upstream crate inserts the address, upgrades an
  address-only row, or does nothing, and rejects conflicting ownership and
  unsupported scripts. Unless `rescan` is false, the method then rewinds the
  wallet to the chain state before that account's birthday, which schedules a
  rescan of the whole wallet from there.
  ([`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42))

What each kind of account can then do is in
[Keys and addresses](../protocol/keys-and-addresses.md#viewing-only-and-imported-keys).

## Exposure

The [threat model](../../security/threat-model.md) states what Zallet defends
against, and its last section tabulates what an attacker with a copy of the
database can do. This section adds only the code-level facts behind it.

### With the database file only

| Obtained | Not obtained |
|---|---|
| The stored viewing keys (unified full and incoming), addresses, and the transactions and balances the wallet had found at the time of the copy. | Mnemonic phrases, legacy seeds, standalone Sapling and transparent secret keys. They are age ciphertexts, and the identities are not in the file. |
| The age recipients, the seed fingerprints, the Sapling viewing keys and transparent public keys that key the keystore rows, and the `backup_confirmed` flags. | The identity file's passphrase. It protects the identity file, not the ciphertexts in the database. |

With write access to the database, a party can add a recipient row. Every
`Encryptor` constructed afterwards also encrypts to that recipient, because
`maybe_encryptor` reads all rows. Existing ciphertexts are unchanged. A party
can also replace a ciphertext. After decryption, Zallet rejects material that
does not reproduce the row key, but a ciphertext of the same material passes,
and a ciphertext that does not decrypt fails with another error; the check
authenticates neither the row nor its history.
([`zallet-core/src/components/keystore.rs` § `KeyStore::maybe_encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L566))

### In memory and in output

| When | In memory or emitted |
|---|---|
| Always, with a passphrase-encrypted identity file | The encrypted bytes of the identity file. |
| While unlocked, or always with a plain identity file | The decrypted age identities. |
| During one decrypting operation | The plaintext phrase or seed, in `SecretString` or `SecretVec`, which clear their buffer when dropped. The Sapling and transparent lookups return typed keys (`ExtendedSpendingKey`, `secp256k1::SecretKey`). |
| During `z_sendmany` and `z_shieldcoinbase` | The seed until the unified spending key is derived; the unified spending key until the transaction is built, including after a relock. |
| During `z_getnewaccount` and `z_recoveraccounts` | The seed, across the chain queries of the birthday loop, or across the database writes of all entries. |
| Reply of `z_exportkey` | The standalone Sapling spending key, Bech32-encoded, in plaintext to the RPC caller. |
| Output of `export-mnemonic` | The phrase as an age ciphertext to the stored recipients. |

([`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27))

`lock()` and the relock task clear the vector of identities. A plain identity
file keeps its identities in memory for the life of the process.
[Crosscutting concerns](crosscutting.md) covers secret handling across the
code base.

## Open questions

- Whether a test covers the sequence from a zcashd wallet migration to the
  failure of `z_getnewaccount` for the legacy account's mnemonic, described
  under [`z_getnewaccount`](#z_getnewaccount), was not established. Tests of
  the parts exist.
- The threat model page describes a signature over a unified full viewing key
  made at import time. No such signature was found in `zallet-core/src`.

## References

- [BCP 14](../references.md#bcp-14)
- [`age`](../references.md#age-crate)
- [BIP 39](../references.md#bip-39), [ZIP 32](../references.md#zip-32)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite), [`zcash_client_backend`](../references.md#zcash_client_backend), [`zcash_keys`](../references.md#zcash_keys)
- Operator pages: [Wallet encryption](../../concepts/encryption.md), [Accounts and keys](../../concepts/accounts.md), [Threat model](../../security/threat-model.md), [`backup`](../../cli/backup.md)
