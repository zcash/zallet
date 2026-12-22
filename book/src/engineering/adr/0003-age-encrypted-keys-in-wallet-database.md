# ADR 0003. Key material in the wallet database under age encryption

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The keystore](../architecture/keystore.md),
[Data model](../architecture/data-model.md#zallet-extension-tables),
[Context and deployment](../architecture/context.md#goals).

## Context

Zallet's server wallet stores its own encrypted spending material, in its
[keystore](../glossary.md#keystore), because its design assumes no platform
secret store
([`zallet-core/src/components/keystore.rs` § `zcash_client_sqlite`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L5)).

## Decision

1. Secret key material (mnemonic phrases,
   [legacy seeds](../glossary.md#legacy-seed) and
   [standalone keys](../glossary.md#standalone-key)) is stored in the
   wallet database, in Zallet's
   [extension tables](../glossary.md#extension-tables), beside the data of the
   wallet crates.
2. Each item is encrypted with age encryption to every age recipient stored in
   `ext_zallet_keystore_age_recipients`. The recipient set is written once, by
   `zallet init-wallet-encryption`
   ([The keystore](../architecture/keystore.md#set-up);
   [`zallet-core/src/components/keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482)).
3. The age identities that decrypt it live outside the database, in the
   [encryption identity file](../glossary.md#encryption-identity-file) (option
   `keystore.encryption_identity`). The file can itself be
   passphrase-encrypted, in which case the keystore starts locked.

The module documentation gives the reasons: a single database file for
consistent backups, and, for [age](https://age-encryption.org/v1), adding key
material without the identity file, several recipients, passphrase-encrypted
identity files, and plugin identities. The last is not usable through Zallet's
commands at the baseline: they generate native `X25519` identities and cannot
derive plugin recipients
([`zallet-core/src/commands/generate_encryption_identity.rs` § `X25519`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L26);
[`zallet-core/src/commands/init_wallet_encryption.rs` § `plugin recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/init_wallet_encryption.rs#L23)).

## Consequences

Positive:

- A locked Zallet keystore can store a new secret, while `z_getnewaccount`
  requires an unlock and startup requires a readable identity file
  ([The keystore](../architecture/keystore.md#behaviour-while-locked);
  [`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216);
  [`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L114)).
- One file, written by `zallet backup`, holds both the wallet data and the
  encrypted keys.

Negative:

- Restoring spending authority from a database backup also requires a matching
  identity file, which `zallet backup` does not copy, and its passphrase if
  it is protected. Recovery from a mnemonic alone is partial
  ([Operations and diagnosis](../architecture/operations-and-diagnosis.md#backup)).
- Before `0.1.0-beta.2` ciphertexts were not bound to their rows. Zallet added
  row-identity checks for mnemonics, legacy seeds and standalone transparent
  keys in `0.1.0-beta.2` and for standalone Sapling keys in `0.1.0-beta.3`
  ([The keystore](../architecture/keystore.md#key-material-paths);
  [commit `b31d251`](https://github.com/zcash/zallet/commit/b31d25166f876e2237a3cfe02b284893ff6c4c80);
  [`zallet-core/src/components/keystore.rs` § `decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047)).
- Recipient initialization became an atomic, one-shot operation in
  `0.1.0-beta.2` ([The keystore](../architecture/keystore.md#set-up);
  [`CHANGELOG.md` § `age recipient set`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L837)).
- The module documentation notes that, with native asymmetric identities,
  "encrypted key material would be quantum-vulnerable".
- The keystore exists only in the [wallet build](../glossary.md#wallet-build).

Neutral:

- The rest of the database (transaction history, addresses, viewing keys) is
  not encrypted ([Context and deployment](../architecture/context.md#non-goals)).
- `zallet generate-encryption-identity` creates the identity with the embedded
  `age` library; before `0.1.0-alpha.4` the external `rage` tool was required.

## Alternatives visible in the record

- **Platform secure storage.** Zallet assumes no platform secret store.
- **Symmetric wallet encryption as in zcashd.** The module documentation
  compares the design with "zcashd's experimental wallet encryption", which had
  to be decrypted to import or generate key material; Zallet permits adding
  secrets while locked.
- **The identity inside `zallet.toml`.** Open as
  [zcash/zallet#253 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/253).
- **Plugin identities.** Open as
  [zcash/zallet#252 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/252).

## Evidence

- [`zallet-core/src/components/keystore.rs` § `zcash_client_sqlite`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L5):
  the design section of the module documentation, including the reasons
  above and the comparison with zcashd.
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
