# ADR 0003. Key material in the wallet database under age encryption

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The keystore](../architecture/keystore.md),
[Data model](../architecture/data-model.md#zallet-extension-tables),
[Context and deployment](../architecture/context.md#goals).

## Context

The wallet crates (`zcash_client_sqlite`) store viewing keys and leave secret
key material to the application. The module documentation of the
[keystore](../glossary.md#keystore) states the situation that Zallet faces:
"Given that Zallet is a server wallet, we do not assume any secure storage
capabilities are available, and instead encrypt key material ourselves."

## Decision

1. Secret key material ([mnemonic phrases](../glossary.md#mnemonic-phrase),
   [legacy seeds](../glossary.md#legacy-seed) and
   [standalone keys](../glossary.md#standalone-key)) is stored in the
   [wallet database](../glossary.md#wallet-database), in Zallet's
   [extension tables](../glossary.md#extension-tables), beside the data of the
   wallet crates.
2. Each item is encrypted with [age encryption](../glossary.md#age-encryption)
   to every [age recipient](../glossary.md#age-recipient) stored in
   `ext_zallet_keystore_age_recipients`. The recipient set is written once, by
   `zallet init-wallet-encryption`: empty or malformed input is rejected before
   any write, the emptiness check and the inserts share one transaction, and a
   run against a wallet that already has recipients is refused. The command
   neither appends recipients nor re-encrypts existing items
   ([`zallet-core/src/components/keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482)).
3. The [age identities](../glossary.md#age-identity) that decrypt it live
   outside the database, in the
   [encryption identity file](../glossary.md#encryption-identity-file)
   (option `keystore.encryption_identity`). The file can itself be
   passphrase-encrypted, in which case the keystore starts locked.

The module documentation gives two reasons for the shared file: it "simplifies
backups (as the wallet operator only has a single database file for both
transaction data and key material), and helps to avoid inconsistent state."
It gives four reasons for age: key material can be added without the identity
file; it can be encrypted to several recipients, for example an online and an
offline identity; identity files can be passphrase-encrypted, "allowing the
wallet operator to limit the time for which the age identities are present in
memory"; and age plugins can hold identities on hardware tokens or in a
corporate key management service. At the baseline the last reason is not
usable through Zallet's commands: `zallet generate-encryption-identity`
generates a native `X25519` identity, and `zallet init-wallet-encryption` states
that it cannot derive plugin recipients
([`zallet-core/src/commands/generate_encryption_identity.rs` § `X25519`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L26);
[`zallet-core/src/commands/init_wallet_encryption.rs` § `plugin recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/init_wallet_encryption.rs#L23)).

## Consequences

Positive:

- Encryption needs only the public recipients, so a running keystore can
  encrypt and store new secrets, for example a fresh mnemonic, while it is
  locked. Deriving new authority from a stored seed still needs the seed in
  clear: `z_getnewaccount` requires an unlocked wallet. Starting the keystore
  also requires the configured identity file to exist and be readable
  ([`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216);
  [`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L114)).
- The database file alone does not yield secret keys, and the identity file
  alone yields nothing ([The keystore](../architecture/keystore.md#design)).
- One file, written by `zallet backup`, holds both the wallet data and the
  encrypted keys. A restore also needs the encryption identity file, which the
  backup does not copy, and its passphrase if it has one
  ([Operations and diagnosis](../architecture/operations-and-diagnosis.md#backup)).

Negative:

- A backup of the database is not sufficient to restore spending. Recovering
  every encrypted key in `wallet.db` needs a matching identity file and, if it
  is passphrase-encrypted, its passphrase. Through Zallet's restore path, a
  mnemonic recreates only the accounts at a [ZIP 32 account](../glossary.md#wallet-account) index of its seed.
  That path recreates neither imported standalone keys, nor migrated
  [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account),
  nor a raw legacy seed and the accounts of its keys, although a
  [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) encodes that
  seed as its entropy. Each mnemonic needs its own backup
  ([Backup and recovery](../../guide/backup.md);
  [The keystore](../architecture/keystore.md#accounts-of-migrated-sapling-keys)).
- Recipients are public, so anyone who can write the database can encrypt a
  substitute secret to them. Until `0.1.0-beta.2` the ciphertexts were not
  bound to their rows. That release added a check of decrypted mnemonics and
  legacy seeds against the [seed fingerprint](../glossary.md#seed-fingerprint) of their row, and of standalone
  transparent keys against the stored public key. The corresponding check of a
  standalone [Sapling](../glossary.md#sapling-pool) [spending key](../glossary.md#spending-key) against its row's
  [diversifiable full viewing key](../glossary.md#diversifiable-full-viewing-key) first shipped in `0.1.0-beta.3`
  ([commit `b31d251`](https://github.com/zcash/zallet/commit/b31d25166f876e2237a3cfe02b284893ff6c4c80);
  [`zallet-core/src/components/keystore.rs` § `decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047)).
- Multi-row writes need explicit transactions. Before `0.1.0-beta.2` a partial
  write of the recipient set could make every retry of initialization refuse,
  because of the one-shot emptiness guard; that release made the write
  atomic. A separate operation, `z_importkey`, writes the imported
  [wallet account](../glossary.md#wallet-account) and its encrypted spending key in one wallet transaction since the
  same release ([`CHANGELOG.md` § `age recipient set`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L837)).
- The module documentation notes that, with native asymmetric identities,
  "encrypted key material would be quantum-vulnerable", and that "`ML-KEM`
  support is in progress for the age ecosystem".
- The keystore exists only in the [wallet build](../glossary.md#wallet-build).

Neutral:

- The rest of the database (transaction history, addresses, viewing keys) is
  not encrypted ([Context and deployment](../architecture/context.md#non-goals)).
- `zallet generate-encryption-identity` creates the identity with the embedded
  `age` library; before `0.1.0-alpha.4` the external `rage` tool was required.

## Alternatives visible in the record

- **Platform secure storage.** The module documentation contrasts the server
  case with mobile platforms, whose secure storage the wallet crates leave
  room for, and rejects the assumption that such storage exists.
- **Symmetric wallet encryption as in [zcashd](../glossary.md#zcashd).** The
  module documentation compares the design with "zcashd's experimental wallet
  encryption": a passphrase-encrypted identity file is "the closest analogue",
  with the advantage that "you don't need the wallet to be decrypted in order
  to import or generate new seed phrases / key material (zcashd used solely
  symmetric crypto; native age identities use asymmetric)".
- **The identity inside `zallet.toml`.** Open as
  [zcash/zallet#253 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/253).
- **Plugin identities.** Named in the module documentation as a goal; open as
  [zcash/zallet#252 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/252).
  No Zallet command writes such an identity or derives its recipient at the
  baseline.

## Evidence

- [`zallet-core/src/components/keystore.rs` § `zcash_client_sqlite`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L5):
  the design section of the module documentation, including the reasons
  quoted above and the comparison with zcashd.
- [`zallet-core/src/components/keystore.rs` § `quantum-vulnerable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L85):
  the untriaged design notes.
- [`zallet-core/src/components/keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482):
  the recipients table.
- [`zallet-core/src/config.rs` § `encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L686):
  the identity file option.
- [`CHANGELOG.md` § `bound to their row`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L825)
  and [`CHANGELOG.md` § `age recipient set`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L837):
  `0.1.0-beta.2`.
- [`CHANGELOG.md` § `rage-keygen`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L975):
  `0.1.0-alpha.4`.
- [zcash/zallet#252](https://github.com/zcash/zallet/issues/252) and
  [zcash/zallet#253](https://github.com/zcash/zallet/issues/253).
- Operator view: [Wallet encryption](../../concepts/encryption.md).

## Open questions for maintainers

1. The module documentation ends with untriaged notes ("TODO: Integrate or
   remote thes other notes"). Which of them, for example storing recipients
   as bundles or checking a visible identity file against the stored
   recipients, remain planned?
2. Is the quantum vulnerability of native identities accepted for 1.0, or
   is a quantum-resistant recipient type a release condition?
