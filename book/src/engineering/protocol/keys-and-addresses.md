# Keys and addresses

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page follows key material from a [mnemonic phrase](../glossary.md#mnemonic-phrase)
to the addresses a wallet hands out. It states which key derives which, what
each key allows its holder to do, and how keys and addresses are encoded.
After reading it, an engineer can tell what a given key or
[wallet account](../glossary.md#wallet-account) in Zallet can and cannot do.

## Terminology

This page relies on these glossary entries:
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[wallet seed](../glossary.md#wallet-seed),
[seed fingerprint](../glossary.md#seed-fingerprint),
[hierarchical derivation](../glossary.md#hierarchical-derivation),
[coin type](../glossary.md#coin-type),
[key scope](../glossary.md#key-scope),
[spending key](../glossary.md#spending-key),
[full viewing key](../glossary.md#full-viewing-key),
[incoming viewing key](../glossary.md#incoming-viewing-key),
[outgoing viewing key](../glossary.md#outgoing-viewing-key),
[unified spending key](../glossary.md#unified-spending-key),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[unified incoming viewing key](../glossary.md#unified-incoming-viewing-key),
[unified address](../glossary.md#unified-address),
[receiver](../glossary.md#receiver),
[typecode](../glossary.md#typecode),
[unified encoding revision](../glossary.md#unified-encoding-revision),
[diversifier](../glossary.md#diversifier),
[diversifier index](../glossary.md#diversifier-index),
[shielded payment address](../glossary.md#shielded-payment-address),
[transparent address](../glossary.md#transparent-address),
[TEX address](../glossary.md#tex-address),
[ephemeral address](../glossary.md#ephemeral-address),
[post-quantum receiver](../glossary.md#post-quantum-receiver),
[wallet account](../glossary.md#wallet-account),
[legacy account](../glossary.md#legacy-account),
[view-only account](../glossary.md#view-only-account) and
[standalone key](../glossary.md#standalone-key).

The protocol statements on this page come from the
[ZIPs](../glossary.md#zcash-improvement-proposal) and the
[protocol specification](../glossary.md#zcash-protocol-specification). The statements about Zallet are derived from the source at the
baseline; nothing was executed.

## From mnemonic phrase to seed

A mnemonic phrase is a list of words that encodes entropy, as specified in
[BIP 39](../references.md#bip-39), a
[Bitcoin Improvement Proposal](../glossary.md#bitcoin-improvement-proposal). The
[wallet seed](../glossary.md#wallet-seed) is derived from the phrase and an
optional passphrase with `PBKDF2` (`PBKDF2_ROUNDS = 2048`, 64 bytes of output).

| Step | In Zallet | Source |
|---|---|---|
| Generate a phrase | `generate-mnemonic` draws 32 bytes from the operating system random number generator and encodes them as 24 English words. | [`zallet-core/src/commands/generate_mnemonic.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_mnemonic.rs#L18) |
| Phrase to seed | `Mnemonic::to_seed("")`. The passphrase is always the empty string. | [`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960); [`bip0039 0.14.2` `src/mnemonic/seed.rs` § `to_seed`](https://docs.rs/crate/bip0039/0.14.2/source/src/mnemonic/seed.rs#L24) |
| Seed to fingerprint | `SeedFingerprint::from_seed(seed)`. | [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638) |

For a seed backed by a mnemonic phrase, Zallet stores the encrypted phrase,
not the seed, and derives the seed with `KeyStore::decrypt_seed` each time it
is needed. A [legacy seed](../glossary.md#legacy-seed) brought in by the
[zcashd wallet migration](../glossary.md#zcashd-wallet-migration) has no
phrase of its own; it is stored as encrypted raw bytes and read with the separate
`KeyStore::decrypt_legacy_seed`. `decrypt_seed` reads only phrases.
The migration also stores a phrase: the one recorded in the wallet, if there
is one, or else the
[reconstructed mnemonic](../glossary.md#reconstructed-mnemonic), the English
phrase whose entropy is the 32 bytes of the raw legacy seed. The exporter
withholds the reconstructed phrase when the seed fingerprint in the wallet's
mnemonic chain record (`mnemonichdchain`) is not the fingerprint of that
phrase. The exporter also compares the fingerprint of an encrypted mnemonic
that it skipped, but Zallet never selects the policy that skips encrypted
records ([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `EncryptedKeyPolicy::Decrypt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L204)). The reconstructed phrase equals the phrase that
[zcashd](../glossary.md#zcashd) derives on upgrade when zcashd uses English
and accepts its first candidate; zcashd uses its configured language and
increments the first byte until account keys derive. Either phrase has its own
seed and fingerprint, different from those of the raw legacy seed.
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39);
[`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15);
[`zcashd` `src/zcash/address/mnemonic.cpp` § `MnemonicSeed::FromLegacySeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/mnemonic.cpp#L50);
[`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L980);
[`zallet-core/src/components/keystore/zewif.rs` § `LegacySeed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L159))
[The keystore](../architecture/keystore.md) describes storage.

### Seed fingerprint

The [seed fingerprint](../glossary.md#seed-fingerprint) identifies a seed
without revealing it. It is `BLAKE2b-256` of the seed length byte followed by
the seed, with the personalization `Zcash_HD_Seed_FP`. Its string encoding is
Bech32m with the prefix `zip32seedfp`. A seed shorter than 32 bytes or longer
than 252 bytes has no fingerprint.
([ZIP 32](https://zips.z.cash/zip-0032#seed-fingerprints), Seed Fingerprints, Final;
[`zip32 0.3.0` `src/fingerprint.rs` § `SeedFingerprint::from_seed`](https://docs.rs/crate/zip32/0.3.0/source/src/fingerprint.rs#L46))

Uses of the fingerprint in Zallet include:

- the unique key of a stored phrase in `ext_zallet_keystore_mnemonics`;
- part of the key derivation recorded for a derived account (with the account
  index, and for [zcashd](../glossary.md#zcashd) legacy keys an address index);
- the `seedfp` parameter and result field of [JSON-RPC](../glossary.md#json-rpc)
  methods;
- a proprietary field of a
  [partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction)
  built for a derived account;
- the configuration option `features.legacy_pool_seed_fingerprint`.

([`zallet-core/src/components/keystore/db.rs` § `TABLE_MNEMONICS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L60);
[`zcash_client_sqlite 0.24.0` `src/wallet/db.rs` § `INDEX_HD_ACCOUNT`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L125);
[`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `PROP_SEED_FINGERPRINT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L292))

The `seedfp` parser accepts the Bech32m form. It also accepts the
64-character hexadecimal form that [zcashd](../glossary.md#zcashd) printed,
which has the bytes in reverse order.
([`zallet-core/src/components/json_rpc/utils.rs` § `parse_seedfp`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L273))

## Hierarchical derivation

[Hierarchical derivation](../glossary.md#hierarchical-derivation) turns one
seed into a tree of keys. A node is named by a path from the root `m`.
An apostrophe marks a hardened step, which cannot be computed from the parent
public key.

Each protocol has its own tree under the same seed. All three trees share the
[coin type](../glossary.md#coin-type) and the account number.

| Keys for | Path | Specification | Derived by |
|---|---|---|---|
| [Transparent pool](../glossary.md#transparent-pool) | `m/44'/coin_type'/account'/scope/address_index` | [BIP 44](../references.md#bip-44) | [`zcash_keys 0.18.1` `src/keys/transparent.rs` § `AccountPrivKey::from_seed`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L701) |
| [Sapling pool](../glossary.md#sapling-pool) | `m_Sapling/32'/coin_type'/account'` | [ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path), Sapling key path, Final | [`zcash_keys 0.18.1` `src/keys.rs` § `sapling::spending_key`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L90) |
| [Orchard pool](../glossary.md#orchard-pool) and [Ironwood pool](../glossary.md#ironwood-pool) | `m_Orchard/32'/coin_type'/account'` | [ZIP 32](https://zips.z.cash/zip-0032#orchard-key-path), Orchard key path, Final | [`orchard 0.17.0` `src/keys.rs` § `SpendingKey::from_zip32_seed`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L131) |

- `COIN_TYPE` is 133 on [Mainnet](../glossary.md#zcash-network) and 1 on
  Testnet and regtest. The derived keys therefore depend on the network as
  well as the seed and account.
  ([`zcash_protocol 0.12.1` `src/constants/mainnet.rs` § `COIN_TYPE`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/constants/mainnet.rs#L6);
  [`zcash_protocol 0.12.1` `src/constants/testnet.rs` § `COIN_TYPE`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/constants/testnet.rs#L6))
- An account number is a hardened index below 2^31. `AccountId::try_from`
  rejects larger values.
  ([`zip32 0.3.0` `src/lib.rs` § `AccountId`](https://docs.rs/crate/zip32/0.3.0/source/src/lib.rs#L31))
- The shielded paths of a unified account stop at the account. They have no
  change level and no address index: one shielded key yields many addresses
  through the [diversifier index](#diversifier-index). ZIP 32 also permits an
  additional non-hardened `address_index` level, for a wallet that needs
  independent spend authorities within one account; zcashd's legacy Sapling
  keys use a hardened variant of it (see [The legacy account](#the-legacy-account)).
  ([ZIP 32](https://zips.z.cash/zip-0032#key-path-levels), Key path levels, Final;
  [ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path), Sapling key path, Final)

`UnifiedSpendingKey::from_seed(params, seed, account)` performs the three
derivations for one account from the seed and assembles the results into one
value. It panics if the seed is shorter than 32 bytes.
([`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedSpendingKey::from_seed`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L293))

![Object diagram: a 24-word mnemonic yields a 64-byte seed through to_seed with the empty passphrase; the seed yields a seed fingerprint; three constructors, each given the seed, Mainnet coin type 133 and account 0, derive a transparent account key at m/44'/133'/0', a Sapling key at m_Sapling/32'/133'/0' and an Orchard key at m_Orchard/32'/133'/0'; UnifiedSpendingKey::from_seed assembles the three into a unified spending key; the transparent account key yields external, internal and ephemeral secret keys.](../diagrams/p2-derivation.svg)

*Figure P2-1. Objects derived from one mnemonic phrase for account 0 on
Mainnet, with the call that derives each. Derivation inputs are on the arrows;
the unified spending key holds the three component keys. Omits: viewing keys
and addresses (Figure P2-2), other accounts, and the legacy account.*

## Key scopes

A [key scope](../glossary.md#key-scope) separates keys by purpose within one
account.

| Protocol | Scope | Value | Use | Source |
|---|---|---|---|---|
| Sapling, Orchard | `Scope::External` | n/a | Addresses given to other parties. | [`zip32 0.3.0` `src/lib.rs` § `Scope`](https://docs.rs/crate/zip32/0.3.0/source/src/lib.rs#L346) |
| Sapling, Orchard | `Scope::Internal` | n/a | [Change outputs](../glossary.md#change-output) and other transfers within the wallet. | Same. |
| Transparent | `TransparentKeyScope::EXTERNAL` | 0 | Addresses given to other parties. | [`zcash_keys 0.18.1` `src/keys/transparent.rs` § `TransparentKeyScope`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L380) |
| Transparent | `TransparentKeyScope::INTERNAL` | 1 | Change. | Same. |
| Transparent | `TransparentKeyScope::EPHEMERAL` | 2 | [Ephemeral addresses](../glossary.md#ephemeral-address): a fresh one is chosen as the intermediate address of a payment to a [TEX address](../glossary.md#tex-address). | Same. |

For the [shielded protocols](../glossary.md#shielded-protocol) the internal scope is a second set of viewing keys
derived from the same spending key, not a separate path level. A holder of
the external incoming viewing key cannot derive the internal incoming viewing
key, and so does not detect change sent to internal addresses. A shielded
output can still be sent back to an external address of the account; the
external key detects that output.
([ZIP 32](https://zips.z.cash/zip-0032#sapling-internal-key-derivation), Sapling internal key derivation, Final;
[ZIP 32](https://zips.z.cash/zip-0032#orchard-internal-key-derivation), Orchard internal key derivation, Final;
[ZIP 316](https://zips.z.cash/zip-0316#deriving-internal-keys), Deriving Internal Keys, [Revision 0] Active)

For transparent keys the scope is the fourth path level. The scope value 2 is
defined by the `zcash_keys` crate. [ZIP 320](https://zips.z.cash/zip-0320#design-considerations-for-senders)
(Design considerations for Senders, Active) asks that ephemeral addresses be
recoverable from the seed and names no value. It also requires a wallet to
recognize and be able to spend funds that a recipient returns to an
ephemeral address. Address discovery within a scope is bounded by the
[gap limit](../glossary.md#gap-limit); see [Transparent](transparent.md).

## Shielded key hierarchies

Each [shielded protocol](../glossary.md#shielded-protocol) derives its keys
from the [spending key](../glossary.md#spending-key). The authorities branch:
spend authorization (a signing key), proof creation, and viewing. Within the
viewing branch each derived key carries less authority than its parent and
can be given to a party that is to have less.

### Capabilities

| Capability | Meaning | Needs |
|---|---|---|
| Spend | Authorize a transaction that spends the account's [shielded notes](../glossary.md#shielded-note). | Spend authorizing key, plus the proof key material and the note's [Merkle path](../glossary.md#witness). |
| Detect incoming | Find notes sent to addresses of one scope by [trial decryption](../glossary.md#trial-decryption). | [Incoming viewing key](../glossary.md#incoming-viewing-key) of that scope. |
| Detect spends | Compute the [nullifier](../glossary.md#nullifier) of a received note, and so learn when it is spent and what the balance is. | The nullifier deriving key, part of the [full viewing key](../glossary.md#full-viewing-key). |
| Recover outgoing | Decrypt the outgoing ciphertext of an output, which the sender encrypted to an [outgoing viewing key](../glossary.md#outgoing-viewing-key) of its choice. | That outgoing viewing key. A sender may choose none, and recovery of an output another wallet built is not guaranteed. |
| Derive addresses | Produce new addresses of the account. | Incoming viewing key of a scope (addresses of that scope) or full viewing key (both scopes). |

Sources: [protocol specification](../glossary.md#zcash-protocol-specification), sections
[Sapling Key Components](https://zips.z.cash/protocol/protocol.pdf#saplingkeycomponents),
[Orchard Key Components](https://zips.z.cash/protocol/protocol.pdf#orchardkeycomponents),
[In-band secret distribution](https://zips.z.cash/protocol/protocol.pdf#saplingandorchardinband),
[Decryption using an Incoming Viewing Key](https://zips.z.cash/protocol/protocol.pdf#decryptivk),
[Decryption using an Outgoing Viewing Key](https://zips.z.cash/protocol/protocol.pdf#decryptovk) and
[Block Chain Scanning](https://zips.z.cash/protocol/protocol.pdf#scan).

Zallet's proposal-based sends (`z_sendmany`, `z_shieldcoinbase`, and the
creation of a partially created Zcash transaction) build outputs with
`OvkPolicy::Sender`, which encrypts external outputs to the sending account's
own outgoing viewing key.
([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `OvkPolicy::Sender`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L298);
[`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `OvkPolicy::Sender`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L236);
[`zcash_client_backend 0.26.0` `src/wallet.rs` § `OvkPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/wallet.rs#L1605))

### Sapling

| Key | Type in `sapling-crypto 0.10.0` | Derived from | Grants |
|---|---|---|---|
| Extended spending key | [`src/zip32.rs` § `ExtendedSpendingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L282) | Seed and path | Everything, including spend. |
| Expanded spending key `(ask, nsk, ovk)` | [`src/keys.rs` § `ExpandedSpendingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/keys.rs#L283) | Spending key | Spend authorization (`ask`) and proof creation (`nsk`). |
| [Proof generation key](../glossary.md#proof-generation-key) `(ak, nsk)` | [`src/keys.rs` § `ProofGenerationKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/keys.rs#L439) | Expanded spending key | Creating the spend proof. It cannot sign. |
| [Diversifiable full viewing key](../glossary.md#diversifiable-full-viewing-key) | [`src/zip32.rs` § `DiversifiableFullViewingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L798) | Extended spending key | Detect incoming, detect spends, derive addresses, for both scopes; its outgoing viewing keys. |
| Incoming viewing key, diversifiable | [`src/zip32.rs` § `IncomingViewingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L980) | Full viewing key (`to_external_ivk`) | Detect incoming for the external scope; derive its addresses and recover an address's diversifier index. It carries the diversifier key. |
| Incoming viewing key, bare | [`src/keys.rs` § `SaplingIvk`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/keys.rs#L641) | Full viewing key, per scope (`to_ivk`) | Detect incoming for that scope. Without the diversifier key it cannot recover a diversifier index. |
| Outgoing viewing key | [`src/keys.rs` § `OutgoingViewingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/keys.rs#L266) | Full viewing key, per scope | Recover outputs encrypted to it. |
| Payment address `(d, pk_d)` | `PaymentAddress` | Incoming viewing key and [diversifier](../glossary.md#diversifier) | Receive. |

### Orchard and Ironwood

| Key | Type in `orchard 0.17.0` | Derived from | Grants |
|---|---|---|---|
| Spending key | [`src/keys.rs` § `SpendingKey`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L48) | Seed and path | Everything, including spend. |
| Spend authorizing key `ask` | [`src/keys.rs` § `SpendAuthorizingKey`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L159) | Spending key | Signing a spend. |
| Full viewing key `(ak, nk, rivk)` | [`src/keys.rs` § `FullViewingKey`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L387) | Spending key | Detect incoming, detect spends, derive addresses, for both scopes; its outgoing viewing keys. It also supplies the key material for the spend proof: `Builder::add_spend` takes the full viewing key together with the note and its Merkle path. Authorization still needs `ask`. |
| Incoming viewing key | [`src/keys.rs` § `IncomingViewingKey`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L699) | Full viewing key, per scope (`to_ivk`) | Detect incoming for that scope; derive its addresses; recover an address's diversifier index (`diversifier_index`). |
| Outgoing viewing key | [`src/keys.rs` § `OutgoingViewingKey`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L806) | Full viewing key, per scope (`to_ovk`) | Recover outputs encrypted to it. |
| Address `(d, pk_d)` | `Address` | Incoming viewing key and diversifier | Receive. |

([`orchard 0.17.0` `src/builder.rs` § `add_spend`](https://docs.rs/crate/orchard/0.17.0/source/src/builder.rs#L971);
[`orchard 0.17.0` `src/keys.rs` § `IncomingViewingKey::diversifier_index`](https://docs.rs/crate/orchard/0.17.0/source/src/keys.rs#L738))

The Ironwood pool has no keys of its own. It uses the
[Orchard protocol](../glossary.md#orchard-protocol), and the Orchard keys of an
account give the same authority over both pools.
([ZIP 229](https://zips.z.cash/zip-0229#abstract), Abstract, Final)
The consequences in code:

- `UnifiedSpendingKey` and `UnifiedFullViewingKey` have an `orchard` field and
  no Ironwood field.
  ([`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedSpendingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L259))
- The same incoming viewing key trial-decrypts the outputs of both pools.
  ([ZIP 326](https://zips.z.cash/zip-0326#scanning-for-ironwood-pool-and-orchard-pool-notes), Scanning for Ironwood-pool and Orchard-pool notes, Draft)
- The same Orchard receiver identifies notes in both pools; no Ironwood
  receiver type exists. From [NU6.3](../glossary.md#network-upgrade), a sender that knows only the address can
  pay it only in the Ironwood pool, because an Orchard-pool output to a
  receiver whose note the sender does not spend is invalid by consensus, and
  a wallet must send to an external Orchard receiver in the Ironwood pool
  ([`zcash_keys 0.18.1` `src/address.rs` § `Address::can_receive_as`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/address.rs#L1025);
  [ZIP 2006](https://zips.z.cash/zip-2006#abstract), Abstract, Final;
  [ZIP 326](https://zips.z.cash/zip-0326#restrictions-on-sending), Restrictions on sending, Draft).

The two pools keep separate [note commitment trees](../glossary.md#note-commitment-tree),
nullifier sets and balances; see [Notes and trees](notes-and-trees.md) and
[Overview](overview.md).

The protocol specification and ZIP 326 define a second Orchard key derivation,
selected by a flag named `use_qsk`. The `orchard 0.17.0` and
`zcash_keys 0.18.1` sources contain no implementation of it: a search for
`qsk` matches only test vector files. Every key Zallet derives at the baseline
uses the original derivation.

![Class diagram: UnifiedSpendingKey derives UnifiedFullViewingKey, which derives UnifiedIncomingViewingKey, from which address(j, request) derives a UnifiedAddress when the requested receivers can be derived at index j; each unified type holds optional components, shown with the components of an ordinary seed-derived account; the unified spending key holds a Sapling extended spending key and an Orchard spending key, which derive the Sapling diversifiable full viewing key and the Orchard full viewing key held by the unified full viewing key, which derive the outgoing viewing keys. Each unified type lists the capabilities it grants for the components present.](../diagrams/p2-capabilities.svg)

*Figure P2-2. Key types, the call that derives each from its parent, and the
capabilities each grants for the components present. Omits: the transparent
derivation subtree, the Sapling expanded spending key and proof generation
key, and per-scope incoming viewing keys.*

## Unified keys

A unified key groups the keys of one account for the transparent, Sapling and
Orchard protocols. Every component is optional in the `zcash_keys` types: a
key holds a nonempty subset. The table shows the ordinary seed-derived key,
which has all three components. A key imported through
`z_importkey` or `z_importviewingkey` has only a Sapling component. Each grant
applies to the components present.
([`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedFullViewingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L1135);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `from_sapling_extended_full_viewing_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L118))

| Key | Contains (seed-derived) | Grants | Type |
|---|---|---|---|
| [Unified spending key](../glossary.md#unified-spending-key) | Transparent account private key, Sapling extended spending key, Orchard spending key. | Spend in every pool, and everything below. | [`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedSpendingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L259) |
| [Unified full viewing key](../glossary.md#unified-full-viewing-key) | Transparent account public key, Sapling diversifiable full viewing key, Orchard full viewing key; in Revision 2, optional expiry metadata. The transparent item can instead be a pay-to-script-hash viewing key. | Detect incoming and spends and derive addresses in both scopes; the outgoing viewing keys of every component. No spend. | [`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedFullViewingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L1135) |
| [Unified incoming viewing key](../glossary.md#unified-incoming-viewing-key) | External-scope incoming viewing keys: transparent `ExternalIvk`, Sapling, Orchard. It can also carry a list of post-quantum receivers ([ZIP 273](../references.md#zip-273), Draft). | Detect incoming payments to external shielded addresses; derive external addresses. It cannot derive an internal incoming viewing key or any outgoing viewing key, so it does not detect change to internal addresses or recover outgoing outputs. Its transparent component identifies the external transparent addresses, whose receipts and spends are public. | [`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedIncomingViewingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L1833); [`zcash_keys 0.18.1` `src/keys.rs` § `to_unified_incoming_viewing_key`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L1559) |

([ZIP 316](https://zips.z.cash/zip-0316#deriving-internal-keys), Deriving Internal Keys, [Revision 0] Active, [Revision 2] Draft)

A unified spending key has no string encoding in
[ZIP 316](../references.md#zip-316) and never leaves the Zallet process. Zallet
does not store it. For a seed-backed account it is derived from the seed on
demand, for example to sign a send or a message
(see [The keystore](../architecture/keystore.md#obtaining-a-spending-key-at-signing-time)).
A message signed with a [standalone key](../glossary.md#standalone-key) uses
the decrypted stored secret directly and derives no unified spending key.
([`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43))

Accounts created by Zallet's account and import methods have a unified full
viewing key. The [wallet database](../glossary.md#wallet-database) schema also
admits an account without one (an incoming-only import), which the loader
skips. The [sync engine](../glossary.md#sync-engine) builds its
[scanning keys](../glossary.md#scanning-keys) from the unified full viewing
keys the database returns, in every build.
([`zallet-core/src/components/sync.rs` § `ScanningKeys::from_account_ufvks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1476))

The transparent component of a unified full viewing key derives the account's
transparent addresses, so its holder recognises the account's
[unspent transaction outputs](../glossary.md#unspent-transaction-output) and
their spends, which are public on chain. A pay-to-public-key-hash component
also derives an external and an internal outgoing viewing key used when
[shielding](../glossary.md#shielding) transparent funds; these recover the shielded outputs of a
transaction whose sender used them. Zallet collects both when it describes a
transaction.
([ZIP 316](https://zips.z.cash/zip-0316#deriving-internal-keys), Deriving Internal Keys, [Revision 0] Active;
[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `ovks_for_shielding`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L897);
[`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L316))

## Unified addresses and receivers

A [unified address](../glossary.md#unified-address) is a container. Each item
is a [receiver](../glossary.md#receiver), identified by a
[typecode](../glossary.md#typecode), or a metadata item. A valid container
holds at least one receiver.

| Typecode | Receiver | Pool that receives | In `zcash_address 0.15.1` | Zallet emits |
|---|---|---|---|---|
| `0x00` | [Pay-to-public-key-hash address](../glossary.md#pay-to-public-key-hash-address) | Transparent | `DataTypecode::P2pkh` | Yes, by default. |
| `0x01` | [Pay-to-script-hash address](../glossary.md#pay-to-script-hash-address) | Transparent | `DataTypecode::P2sh` | No. `z_getaddressforaccount` rejects `p2sh`. |
| `0x02` | Sapling payment address | Sapling | `DataTypecode::Sapling` | Yes, by default. |
| `0x03` | Orchard address | Ironwood once [NU6.3](../glossary.md#network-upgrade) is active at the [target height](../glossary.md#target-height); Orchard before | `DataTypecode::Orchard` | Yes, by default. |
| `0x04` | [Post-quantum receiver](../glossary.md#post-quantum-receiver) | Transparent | `DataTypecode::PqP2sh` | No. See [below](#post-quantum-receivers). |
| `0xE0`, `0xE1` | Address expiry by height, by time (metadata, Revision 2) | n/a | `MetadataTypecode` | No. |

Source: [`zcash_address 0.15.1` `src/kind/unified.rs` § `DataTypecode`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified.rs#L42);
[`zcash_address 0.15.1` `src/kind/unified.rs` § `MetadataTypecode`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified.rs#L165);
[ZIP 316](https://zips.z.cash/zip-0316#encoding-of-unified-addresses), Encoding of Unified Addresses, [Revision 0] Active, [Revision 1] Withdrawn, [Revision 2] Draft.

Rules of ZIP 316 Revision 0 (Active), which Revision 2 (Draft) keeps:

- An address holds at most one receiver of each type, and at most one
  transparent receiver.
- A sender uses the most preferred receiver it supports. The order is Orchard,
  then Sapling, then transparent.
- A sender that does not recognise a receiver typecode ignores that receiver.

Rules of ZIP 316 Revision 2 (Draft) on metadata
([Metadata Items](https://zips.z.cash/zip-0316#metadata-items),
[Address Expiration Metadata](https://zips.z.cash/zip-0316#address-expiration-metadata)):

- Typecodes `0xE0` to `0xFC` are MUST-understand: a consumer that does not
  recognise such an item rejects the whole address or viewing key. A
  Revision 0 value must not contain one. Other metadata, outside that range,
  can occur in Revision 0 and is ignored by a consumer that does not
  recognise it.
- An address with [expiry height](../glossary.md#expiry-height) `0xE0` is expired once the chain height
  exceeds it; one with expiry time `0xE1` once the current time is after it.
  At the limit itself it is still valid. If both are present, both apply.
- A sender does not send to an address it knows to be expired. A transaction
  to an address with an expiry height carries a nonzero transaction
  expiry height no greater than the address's;
  if the sender's normal expiry would exceed it, the transaction is not sent.
  A transaction can therefore be refused before the address expires.
- Expiry metadata of a viewing key is carried into the incoming viewing key
  and the addresses derived from it.

In `zcash_client_backend 0.26.0` the recipient expiry check is
`check_recipient_expiry`.
([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `check_recipient_expiry`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2425))
The key words in the rules above paraphrase ZIP 316, which uses
[BCP 14](../references.md#bcp-14) terms.

The choice of pool for an Orchard receiver is made when a
[transaction proposal](../glossary.md#transaction-proposal) is built; see
[Transaction construction](../architecture/transaction-construction.md).

### Encoding

1. The items are concatenated in ascending typecode order, each as typecode,
   length and data.
2. The prefix, padded with zero bytes to `PADDING_LEN = 16` bytes, is appended.
3. The result is passed through [F4Jumble](../glossary.md#f4jumble), an
   unkeyed permutation of the whole byte string that spreads a change in any
   part of the input across the whole output.
4. The output is encoded with Bech32m under the prefix.

On decoding, the Bech32m checksum, the length, the padding and the item
structure are checked. Together these make accidental corruption likely to be
rejected; ZIP 316 does not guarantee rejection of every altered string.
([ZIP 316](https://zips.z.cash/zip-0316#jumbling), Jumbling, [Revision 0] Active;
[`zcash_address 0.15.1` `src/kind/unified.rs` § `to_jumbled_bytes`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified.rs#L807))

### Encoding revisions

The prefix names the [unified encoding revision](../glossary.md#unified-encoding-revision)
and the kind of value. Testnet appends `test` and regtest appends `regtest`.

| Value | Revision 0 prefix | Revision 2 prefix |
|---|---|---|
| Unified address with only known shielded receivers | `u` | `zu` |
| Unified address with a transparent receiver, or a receiver of a type the encoder does not recognise | `u` | `tu` |
| Unified full viewing key | `uview` | `uvf` |
| Unified incoming viewing key | `uivk` | `uvi` |

([`zcash_address 0.15.1` `src/constants.rs` § `HRP_UNIFIED_ADDRESS`](https://docs.rs/crate/zcash_address/0.15.1/source/src/constants.rs#L52);
[`zcash_address 0.15.1` `src/kind/unified/address.rs` § `r2_hrp_for_items`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified/address.rs#L202);
[ZIP 316](https://zips.z.cash/zip-0316#revisions), Revisions)

Revision 0 requires a shielded item and forbids MUST-understand metadata.
Revision 2 adds the MUST-understand metadata items, permits an address or
viewing key with no shielded item, and adds a pay-to-script-hash viewing key
item. An unknown item that a decoder accepts (an unrecognised receiver, or
unrecognised metadata outside the MUST-understand range) is kept and can
survive a round trip; an unknown MUST-understand item makes the decoder reject
the whole value.
([`zcash_address 0.15.1` `src/kind/unified.rs` § `parse_metadata_item`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified.rs#L1292))

Zallet does not choose a revision. `UnifiedAddress::encode`,
`UnifiedFullViewingKey::encode` and `UnifiedIncomingViewingKey::encode` test
the value's present contents: they produce Revision 0 when it can represent
them and Revision 2 otherwise. An address or key that Zallet derives from a
seed has shielded items and no metadata, so it is emitted in Revision 0. A
Revision 2 string results when the contents require it, whatever form the
value arrived in: for example an address derived from a viewing key with
expiry metadata, or a decoded Revision 0 address holding an Orchard and a
post-quantum receiver. Viewing key encoding can fail at both revisions; the
RPC then returns an error.
([`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_unified_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L26);
[`zcash_keys 0.18.1` `src/address.rs` § `to_zcash_address`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/address.rs#L532);
[`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedFullViewingKey::encode`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L1497))

![Class diagram: a UnifiedAddress holds at least one receiver: at most one Orchard receiver (typecode 0x03), one Sapling receiver (0x02), and one transparent receiver that is P2PKH (0x00), P2SH (0x01) or PQ P2SH (0x04); with a PQ receiver, Orchard is the only permitted known companion; up to two expiry metadata items (0xE0, 0xE1) are Revision 2 only; to_zcash_address yields a ZcashAddress, whose string form is built in four steps: items in ascending typecode order, padded prefix, F4Jumble, Bech32m.](../diagrams/p2-unified-address.svg)

*Figure P2-3. What a unified address may contain and how it is encoded.
Omits: unknown items, and the viewing key containers, which follow the same
scheme.*

### Addresses Zallet derives

`z_getaddressforaccount` derives a unified address for an account.

1. The `account` parameter is parsed. In the
   [wallet build](../glossary.md#wallet-build), if the account has a
   recorded key derivation and backup enforcement is on, the seed's
   [backup confirmation](../glossary.md#backup-confirmation) is checked next;
   an unconfirmed seed is refused before the other parameters are validated.
   A legacy seed always counts as unconfirmed. An
   imported account with no derivation skips this check.
   `keystore.require_backup` defaults to on for Mainnet and Testnet and off
   for regtest.
2. With `receiver_types` omitted or empty, it requires an Orchard, a Sapling
   and a pay-to-public-key-hash receiver. An account without all three
   components, such as an imported Sapling-only account, cannot satisfy this
   default; it must request Sapling alone (`["sapling"]`).
3. With a nonempty `receiver_types`, it accepts `orchard`, `sapling` and
   `p2pkh`, rejects `p2sh`, and returns an error if no shielded receiver is
   requested.
4. With a `diversifier_index`, it derives at that index. It returns an error if
   the index is invalid for a requested receiver, and does not search for
   another. Requesting the same index again returns the same address; a
   request that would replace an address already handed out at that index
   with a different one fails. The address at an explicit index is derived
   and stored with no check against the gap limit window
   ([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `get_address_for_index`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2766)).
5. With no `diversifier_index`, the index is allocated by
   `zcash_client_sqlite`, and the wallet's [chain tip](../glossary.md#chain-tip)
   must be known:
   - when a transparent receiver is requested, the first available index
     (neither exposed nor reserved) of the external issue window at which
     every requested receiver can be generated, failing with
     `ReachedGapLimit` when none is found; the call can fail this way while
     unused indices remain, if none of them yields all requested receivers;
   - otherwise, a starting index computed from the current Unix time plus
     `MIN_SHIELDED_DIVERSIFIER_OFFSET`, advanced past indices that are invalid
     or already handed out.

   Each call without an index can therefore issue another address.

([`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L59);
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82);
[`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_next_available_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1347);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `upsert_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1841))

[ZIP 219](../references.md#zip-219) (Draft) states that after
[NU8](../glossary.md#network-upgrade) a wallet SHOULD NOT create unified
addresses with a Sapling receiver. The default above includes one at the
baseline. The key words in this paragraph are quoted from ZIP 219 and are to
be interpreted as described in [BCP 14](../references.md#bcp-14).

## Diversifier index

A shielded key yields many addresses. Each is selected by a
[diversifier index](../glossary.md#diversifier-index), an integer of 88 bits
(`DiversifierIndex([u8; 11])`). An observer without the viewing key or other
correlating information cannot link such addresses to each other. Addresses
that share a receiver, or that carry expiry metadata, can be linked.
([`zip32 0.3.0` `src/lib.rs` § `DiversifierIndex`](https://docs.rs/crate/zip32/0.3.0/source/src/lib.rs#L215);
[ZIP 316](https://zips.z.cash/zip-0316#address-expiration-metadata), Address Expiration Metadata, [Revision 2] Draft)

When a unified address is derived from an incoming viewing key, as Zallet
does, all its receivers use one index, which must be valid for every
requested receiver. (An arbitrary unified address does not prove that its
receivers were derived together.)

| Receiver | Valid indices |
|---|---|
| Orchard | Every index. |
| Sapling | About half. An index is invalid when its [diversifier](../glossary.md#diversifier) does not map to a curve point. |
| Transparent | Indices below 2^31. The index is used as the `address_index` of the external scope. |
| Post-quantum | Additionally, the index must lie within the key's list of post-quantum receivers ([ZIP 273](../references.md#zip-273), Draft). |

([ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path), Sapling key path, Final;
[ZIP 316](https://zips.z.cash/zip-0316#deriving-a-unified-address-from-a-uivk), Deriving a Unified Address from a UIVK, [Revision 0] Active)

Index zero may be invalid for Sapling. ZIP 316 requires every wallet to
assume that transparent funds may exist at pay-to-public-key-hash index zero
of each account even when it would not issue a unified address at that index,
so recovery checks that address. `zcash_client_sqlite` derives the default
transparent address separately when it was not part of a derived unified
address.
([`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `uivk_legacy_transparent_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L508))

When `z_getaddressforaccount` is given an index that is invalid for a
requested receiver, it returns an error and does not search for another index
(see [Addresses Zallet derives](#addresses-zallet-derives)).
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `get_address_for_index`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2766))

The index of an address can be recovered by a holder of a key that carries
the diversifier key: the Sapling diversifiable full viewing key (both scopes,
`decrypt_diversifier`), the Sapling diversifiable incoming viewing key, or the
Orchard incoming viewing key (`diversifier_index`). The bare `SaplingIvk`
cannot. Zallet uses the Sapling full viewing key to find the account that owns
a bare Sapling address.
([`sapling-crypto 0.10.0` `src/zip32.rs` § `DiversifiableFullViewingKey::decrypt_diversifier`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L953);
[`sapling-crypto 0.10.0` `src/zip32.rs` § `IncomingViewingKey::decrypt_diversifier`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L1054))

## Transparent addresses

A [transparent address](../glossary.md#transparent-address) encodes a 20-byte
hash with Base58Check and a two-byte prefix.

| Kind | Hash of | Mainnet prefix bytes | Type |
|---|---|---|---|
| Pay-to-public-key-hash | A public key | `[0x1c, 0xb8]` (`t1`) | `TransparentAddress::PublicKeyHash` |
| Pay-to-script-hash | A [redeem script](../glossary.md#redeem-script) | `[0x1c, 0xbd]` (`t3`) | `TransparentAddress::ScriptHash` |

(Protocol specification, [Transparent Addresses](https://zips.z.cash/protocol/protocol.pdf#transparentaddrencoding);
[`zcash_address 0.15.1` `src/constants.rs` § `B58_PUBKEY_ADDRESS_PREFIX`](https://docs.rs/crate/zcash_address/0.15.1/source/src/constants.rs#L33))

Addresses derived from the seed are pay-to-public-key-hash addresses at
`m/44'/coin_type'/account'/scope/address_index`. A pay-to-script-hash address
enters a Zallet wallet only by import; see [Transparent](transparent.md).

### TEX addresses

A [TEX address](../glossary.md#tex-address) is the Bech32m encoding of the same
20-byte public key hash, with the prefix `tex` on Mainnet and `textest` on
Testnet. It tells the sender that only transparent inputs may fund the
payment.
([ZIP 320](https://zips.z.cash/zip-0320#specification), Specification, Active)

- `z_converttex` converts a pay-to-public-key-hash address to its TEX form and
  rejects a pay-to-script-hash address.
  ([`zallet-core/src/components/json_rpc/methods/convert_tex.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L26))
- A payment to a TEX address from shielded funds takes two transactions. The
  first moves the value to an ephemeral address of the account. The second pays
  the recipient from it. See
  [Transaction construction](../architecture/transaction-construction.md).

## Post-quantum receivers

[ZIP 273](https://zips.z.cash/zip-0273#unified-address-receiver) (Unified Address receiver,
Draft) assigns the provisional typecode `0x04` to a
[post-quantum receiver](../glossary.md#post-quantum-receiver). Its data is 33
bytes: a scheme byte and a 32-byte commitment. The rules differ by role:

- A producer that includes it uses a Revision 2 `tu` address. The address
  holds exactly one such receiver, and may also hold one Orchard receiver.
- A consumer rejects an address that combines it with a pay-to-public-key-hash,
  pay-to-script-hash or Sapling receiver, ignores receivers it does not
  recognise, and does not reject an otherwise valid Revision 0 address that
  holds an Orchard and a post-quantum receiver.

[ZIP 333](../references.md#zip-333) (Draft) specifies the derivation of the
keys behind it.

What the pinned code implements:

| Layer | Behaviour at the baseline | Source |
|---|---|---|
| `zcash_address 0.15.1` | Parses and encodes typecode `0x04` independently of any signing feature; decodes a Revision 0 Orchard and post-quantum address. | [`src/kind/unified/pq.rs` § `PqP2shReceiver`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified/pq.rs#L70) |
| `zcash_keys 0.18.1` | `Receiver::PqP2sh` and `UnifiedAddressRequest::PQ_P2SH_ONLY` exist. Signing support is behind the feature `pq-transparent`. | [`src/address.rs` § `Receiver`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/address.rs#L698) |
| Zallet build | No Zallet manifest enables `pq-transparent`. | Search for `pq-transparent` in `Cargo.toml`, `zallet-core/Cargo.toml` and `backends/zebra/Cargo.toml`: no match. |
| Zallet address generation | `z_getaddressforaccount` cannot request a post-quantum receiver: it accepts only `orchard`, `sapling` and `p2pkh`. | [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L59) |
| Zallet database | `DbConnection` forwards `store_pq_p2sh_receivers` to the `zcash_client_sqlite` writer, so the database interface can store provisioned receivers. No Zallet code was found that calls it directly. | [`zallet-core/src/components/database/connection.rs` § `store_pq_p2sh_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L966) |
| Zallet payments (wallet build) | A payment to a unified address whose only usable receiver is post-quantum is refused with `err-pq-receiver-unsupported`. A built transaction with a post-quantum output is rejected before broadcast. | [`zallet-core/src/components/json_rpc/payments.rs` § `only_pq_receiver_payable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L736) |
| Zallet [input selection](../glossary.md#input-selection) | `DbConnection` does not forward `select_spendable_pq_outputs`, so the trait default returns no outputs. | [`zcash_client_backend 0.26.0` `src/data_api.rs` § `select_spendable_pq_outputs`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2424) |

([ZIP 273](https://zips.z.cash/zip-0273#unified-address-receiver), Unified Address receiver, Draft;
[`zcash_address 0.15.1` `src/kind/unified/address.rs` § `r0_address_with_orchard_and_pq_p2sh_receivers_is_decoded`](https://docs.rs/crate/zcash_address/0.15.1/source/src/kind/unified/address.rs#L1513))

A unified address with an Orchard receiver and a post-quantum receiver is paid
at its Orchard receiver.

## Wallet accounts

Several identifiers refer to a [wallet account](../glossary.md#wallet-account).
They are not interchangeable.

| Identifier | Form | Assigned by | Scope | Accepted by |
|---|---|---|---|---|
| Account UUID | Random version 4 UUID (`AccountUuid`) | `zcash_client_sqlite`, when the account row is created | One stored account row. A restored database keeps the row and its UUID; rebuilding the account in a fresh database creates a new row with a new UUID. | Every `account` parameter, as a JSON string. Some methods, such as `z_importaddress`, accept only this form. |
| ZIP 32 derivation | Network (coin type), seed fingerprint and account index below 2^31; for zcashd legacy keys also an address index | The derivation path | Portable: the same network, seed and indices give the same keys in any wallet that uses the same derivation scheme. | `account` parameters, as a JSON number, in the [wallet build](../glossary.md#wallet-build) only, for methods that call `parse_account_parameter`, and only when the accounts with an account-level derivation name at most one seed, legacy seeds left out. The legacy account counts toward that condition, although its index is not accepted; [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account) neither count nor are selectable by number. |
| Legacy account | The reserved ZIP 32 index `0x7fffffff` | zcashd | The zcashd [legacy pool account](../glossary.md#legacy-pool-account). | Not accepted as a number: `parse_account_parameter` requires a value below `ZCASH_LEGACY_ACCOUNT`. |

([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `add_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L481);
[`zcash_client_sqlite 0.24.0` `src/wallet/db.rs` § `INDEX_HD_ACCOUNT`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L125);
[`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307);
[`zallet-core/src/components/json_rpc/utils.rs` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L49);
[`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42))

An account also records where its keys came from. The table gives the outcome
for a key the wallet does not yet hold.

| `AccountSource` | Created by | Key derivation known |
|---|---|---|
| `Derived { derivation }` | `z_getnewaccount`, `z_recoveraccounts`, [zcashd wallet migration](../glossary.md#zcashd-wallet-migration) | Yes: seed fingerprint and account index. |
| `Imported { purpose: Spending { derivation: Some(..) } }` | zcashd wallet migration, for a Sapling key that an exported seed reproduces at the path recorded for the key | Yes: seed fingerprint (of the mnemonic seed or the legacy seed) and account index; for a legacy Sapling child account also the legacy address index. |
| `Imported { purpose: Spending { derivation: None } }` | `z_importkey`; zcashd wallet migration, for any other Sapling spending key | No. |
| `Imported { purpose: ViewOnly }` | `z_importviewingkey`; zcashd wallet migration, for a viewing key without its spending key | No. |

([`zcash_client_backend 0.26.0` `src/data_api.rs` § `AccountSource`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L692))

For a key the wallet already holds:

- `z_importkey` of a known Sapling key reuses the existing account and stores
  the encrypted spending key; the account row, including a view-only purpose,
  is not changed. For a new key, the account and its encrypted key commit in
  one transaction.
- `z_importviewingkey` of a key held by a view-only account does nothing and
  returns success; for an account that holds the spending key it returns an
  error.
- Neither method rescans for a known key when `rescan` is `yes`.

([`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80))

Account creation and recovery:

- `z_getnewaccount` and `z_recoveraccounts` require an
  [unlocked keystore](../glossary.md#keystore-lock) and, when backup enforcement is on, a
  confirmed backup of the seed (see
  [The keystore](../architecture/keystore.md#backup-confirmation-gate)). Both
  require a known wallet height, and return a warmup error otherwise.
- `z_getnewaccount` does not take an index. The first account of a seed gets
  index 0; a later one gets the successor of the highest index recorded for
  the seed. That maximum includes the reserved legacy index, held by the
  legacy account or by any legacy Sapling child account. The index has no
  successor, so creation then fails with `Zip32AccountIndexOutOfRange`. If the
  sync engine scans past the chosen birthday, the call chooses again, up to
  `MAX_BIRTHDAY_ATTEMPTS = 3` times, and then returns a retryable warmup
  error.
- `z_recoveraccounts` takes, for each account, a name, the seed fingerprint,
  the ZIP 32 account index and a [birthday height](../glossary.md#wallet-birthday). It validates every entry and
  decrypts the seeds before importing anything, then imports the accounts one
  at a time, each in its own transaction. An error partway leaves the earlier
  accounts committed; re-submitting an account already committed fails with
  an account collision. The [batch decryptor](../glossary.md#batch-decryptor)
  is asked to reload keys only after the whole batch succeeds.
- When a numeric `account` is resolved, legacy Sapling child accounts,
  accounts whose seed is a legacy seed and accounts with no key derivation are
  ignored. The remaining accounts, the legacy account included, must name at
  most one seed.

([`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L106);
[`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `MAX_BIRTHDAY_ATTEMPTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L64);
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `create_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2522);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `max_zip32_account_index`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L465);
[`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L57);
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `import_account_hd`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2159);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `upgrade_account_ufvk`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2265))

### The legacy account

Starting with version 4.7.0, zcashd derived the addresses returned by its
`getnewaddress` method and by `z_getnewaddress` for Sapling from the mnemonic
seed at account index `0x7fffffff`, outside the numbered accounts. The legacy
Sapling path is `m_Sapling/32'/coin_type'/0x7fffffff'/address_index'`, with a
hardened `address_index`. `z_getnewaddress` for [Sprout](../glossary.md#sprout-pool), allowed only before
Canopy, generated a random key instead.
([`zcashd` `src/zcash/address/zip32.cpp` § `SaplingExtendedSpendingKey::Legacy`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/zip32.cpp#L186);
[`zcashd` `src/wallet/rpcwallet.cpp` § `z_getnewaddress`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L3195);
[`zcashd` `src/wallet/wallet.cpp` § `GenerateNewSproutZKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L98);
[`zcashd` `doc/release-notes/release-notes-4.7.0.md` § `getnewaddress`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/doc/release-notes/release-notes-4.7.0.md#L176))
ZIP 32 (Sapling key path, Final) attributes this path to zcashd 4.6.0 and
later; the zcashd release notes record the change in 4.7.0, as do the
`zcash_keys 0.18.1` type `ZcashdHdDerivation::Post470LegacySapling` and the
comment on `is_legacy_pool_account`.
([ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path), Sapling key path, Final)

In Zallet the legacy pool account is the account whose derivation has the seed
fingerprint named by the option `features.legacy_pool_seed_fingerprint` and the
index `ZCASH_LEGACY_ACCOUNT`, and has no legacy address index. It is not
inferred.
([`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332))
The operator page [The legacy transparent pool](../../concepts/legacy-pool.md)
describes its use, and [zcashd migration](../architecture/zcashd-migration.md)
describes how the importer creates it.

A key at the legacy Sapling path is not part of that account in Zallet. The
migration imports such a key as a legacy Sapling child account of its own,
whose derivation carries the hardened `address_index`, when two conditions
hold: no other migrated account already scans with the key's
[incoming viewing key](../glossary.md#incoming-viewing-key), as a parent key
does for its change key; and an exported seed reproduces the key at its
recorded path. If only the second fails, the key still gets an account, with
no key derivation. `z_listaccounts` and
`z_getaccount` report the index of a child account as `legacy_address_index`
and omit the account index
([`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `sapling_key_source`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L488);
[`zallet-core/src/components/json_rpc/methods/list_accounts.rs` § `account_details`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_accounts.rs#L120)).

## Viewing-only and imported keys

The table states what each kind of account can do in Zallet at the baseline.
"Spend" means that `z_sendmany`, `z_sendfromaccount` or `z_shieldcoinbase`
can sign for the account. Each of these methods refuses a legacy Sapling child
account with -4 when it reaches that check, then builds a proposal, which
can fail on its own. `z_shieldcoinbase` first resolves transparent source
addresses: the UUID of an account that has none, such as a freshly migrated
Sapling-only account, gives -8, and a Sapling or unified address gives -5.
After the proposal, each method requires the account's key derivation and
decrypts that seed with `decrypt_seed`; an account with no key derivation has
no signing path. The missing-derivation error differs by method:
`err-from-address-no-payment-source` in `z_sendmany`,
`err-account-no-payment-source` in `z_sendfromaccount`, and
"No payment source found for account" in `z_shieldcoinbase`.
`z_shieldcoinbase` spends only transparent
[coinbase](../glossary.md#coinbase-transaction) outputs.

| Account | Detect incoming | Detect spends, balance | Derive addresses | Spend | Export |
|---|---|---|---|---|---|
| Derived from a stored mnemonic | Yes | Yes | Yes | Yes, when the keystore is unlocked | Viewing keys with `z_exportviewingkey`; the phrase, encrypted to the wallet's [age identity](../glossary.md#age-identity), with `export-mnemonic`. |
| Imported with `z_importkey` (Sapling extended spending key) | Yes (Sapling only) | Yes | Yes (Sapling; request `["sapling"]`) | No local signing path through these methods. The stored key is read only by `z_exportkey`. | `z_exportkey` returns the spending key. `z_exportviewingkey` as for the next row. |
| Imported with `z_importviewingkey` (Sapling extended full viewing key) | Yes (Sapling only) | Yes | Yes (Sapling; request `["sapling"]`) | No | `z_exportviewingkey`: for a unified address of the account, the stored unified full or incoming viewing key; for a bare Sapling address, the unified incoming viewing key with `ivk = true`. The Sapling extended full viewing key export from a bare address is refused, because it needs a key derivation. |
| Migrated from zcashd: a Sapling spending key in an account of its own | Yes (Sapling only) | Yes | Yes (Sapling; request `["sapling"]`), subject to the backup gate when a derivation is known; the gate cannot be cleared for a legacy seed | No, for a legacy Sapling child account, a key of a legacy seed, or a key with no derivation. Yes, in `z_sendmany`, for a key that a stored mnemonic derives at an account-level path, a [narrow case](../zcashd-gap/storage-and-keys.md#sapling) | `z_exportkey` returns the spending key. `z_exportviewingkey` as for the row above, also when a derivation is known: the seed's account-level key is not this key (legacy Sapling child account, -4), or the seed is a legacy seed, which `decrypt_seed` does not read (-20). Only for an account-level path of a stored mnemonic does the export from a bare address succeed. |
| Standalone transparent key or script attached to an account (feature `transparent-key-import`) | Yes | Yes | No: the address is fixed | In `z_sendmany` and `z_shieldcoinbase` only, when the proposal has an eligible input, the keystore is unlocked, the host account is seed-derived (its seed is decrypted first), and the keystore holds enough secret keys for the script (its threshold, for a supported multisignature script, with no uncompressed member key reached before it; see [`cscript`](../zcashd-gap/storage-and-keys.md#record-cscript)). No for an address imported without a key. | No. |

`z_exportviewingkey` requires an unlocked keystore before any branch. Detect
incoming in this table is a capability of the key; scanning with it starts as
described below.

([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L92);
[`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L53);
[`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159);
[`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80);
[`zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs#L34);
[`zallet-core/src/components/json_rpc/utils.rs` § `standalone_transparent_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L115))

The standalone transparent row is covered by a unit test that signs a
multisignature spend at its threshold through `create_proposed_transactions`,
the operation `z_sendmany` uses; it is not an end-to-end RPC test. A unit test
asserts that `z_sendmany` and `pczt_create` refuse a legacy Sapling child
account, and another that `z_exportviewingkey` does. No test that asserts the
refusal for other imported Sapling accounts was identified; that statement is
derived from the source.
([`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `legacy_sapling_child_spending_and_pczt_creation_are_rejected`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L353);
[`zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs` § `legacy_sapling_child_export_rejects_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs#L232))
([`zallet-core/src/components/json_rpc/utils.rs` § `collected_standalone_keys_sign_a_multisig_spend_at_its_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L1161))

Notes on the table:

- Disclosure of a viewing key cannot be revoked. It is permanent for the
  activity the key covers, which depends on the protocol, the scope and the
  direction: an external shielded incoming viewing key detects receipts to the
  external addresses of the components present (a Sapling-only key sees no
  Orchard receipts); an outgoing viewing key recovers only outputs encrypted
  to it; a full viewing key adds internal-scope receipts and spends; a
  transparent component exposes addresses whose activity is already public.
- A newly imported key is in the database as soon as the import returns. The
  running batch decryptor loads keys at startup and on a reload request.
  `z_importkey` queues a reload request after its transaction commits and does
  not wait for it to be processed; it still returns success if the sync
  engine has stopped. `z_importviewingkey` requests no reload, so the running
  decryptor does not use the imported key until a later reload (for example
  from another import or account creation) or a restart. A successful import
  does not mean that historical scanning has completed.
  ([`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `run`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L354);
  [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467))
- `export-mnemonic` writes the phrase encrypted to the wallet's age identity;
  recovering it requires that identity and, if the identity file is
  passphrase-encrypted, its passphrase. Zallet's mnemonic backup does not
  cover keys imported with `z_importkey` or `z_importviewingkey`, which carry
  no recorded seed derivation (whether such a key originally came from some
  other mnemonic cannot be established from the wallet). Zallet's restore from
  a phrase also recreates no account for a migrated legacy Sapling key.
  `z_recoveraccounts` takes a seed fingerprint and an account index but no
  legacy address index: for a child account's fingerprint and index it derives
  the legacy account, not the child. For a key of a legacy seed it finds no
  phrase under the seed's fingerprint. The reconstructed mnemonic does encode the raw
  legacy seed as its entropy, but no Zallet command or method extracts it:
  `decrypt_seed` returns the 64-byte seed derived from the phrase. A phrase
  that the migration generated has no relation to a legacy seed. The original
  recovery material of these keys, or the wallet database together with its
  age identity, must be kept separately.
  ([`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `AccountParameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L29);
  [`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15);
  [`zallet-core/src/commands/export_mnemonic.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/export_mnemonic.rs#L22))
- An account that holds only an incoming viewing key cannot be created through
  Zallet's methods: both import methods store a full viewing key.

The steps of each import are in
[The keystore](../architecture/keystore.md#account-creation-and-key-import).

## Where Zallet implements this

| Concept | Location | Build condition |
|---|---|---|
| Mnemonic generation | [`zallet-core/src/commands/generate_mnemonic.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_mnemonic.rs#L18) | `zallet_build = "wallet"` |
| Phrase to seed, seed fingerprint | [`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960), [§ `seed_matches_fingerprint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1366) | `zallet_build = "wallet"` |
| `seedfp` parsing | [`zallet-core/src/components/json_rpc/utils.rs` § `parse_seedfp`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L273) | `zallet_build = "wallet"` |
| Seed to unified spending key | `UnifiedSpendingKey::from_seed`, called on demand for seed-backed accounts; for example [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L92) and [`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43) | `zallet_build = "wallet"` |
| Backup gate for accounts and addresses | [`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82) | `zallet_build = "wallet"` |
| Account identifiers | [`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307) | Numeric form: `zallet_build = "wallet"` |
| Account creation and recovery | [`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L106); [`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L57) | `zallet_build = "wallet"` |
| Legacy account | [`zallet-core/src/components/json_rpc/utils.rs` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L49); [`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332) | `zallet_build = "wallet"` |
| Address derivation | [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L59) | All builds; the backup check: `zallet_build = "wallet"` |
| Diversifier index parsing | [`zallet-core/src/components/json_rpc/utils.rs` § `parse_diversifier_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L393) | All builds |
| Unified encodings | [`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_unified_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L26), [§ `encode_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L34), [§ `encode_uivk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L45) | Address: all builds. Viewing keys: `zallet_build = "wallet"` |
| TEX conversion | [`zallet-core/src/components/json_rpc/methods/convert_tex.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L26) | All builds |
| Spend source pools for a `fromaddress` | [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230) | `zallet_build = "wallet"` (the `payments` module) |
| Orchard receiver to receiving pool | [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `propose_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L1068): Ironwood once active at the target height, Orchard before | Dependency |
| Post-quantum receiver refusal | [`zallet-core/src/components/json_rpc/payments.rs` § `only_pq_receiver_payable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L736), [§ `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L749) | `zallet_build = "wallet"` (the `payments` module, [`zallet-core/src/components/json_rpc.rs` § `payments`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L33)) |
| Viewing key export and import | [`zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs#L34); [`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80) | `zallet_build = "wallet"` |
| Spending key import and export | [`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88); [`zallet-core/src/components/json_rpc/methods/export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27) | `zallet_build = "wallet"` |
| Scanning keys from viewing keys | [`zallet-core/src/components/sync.rs` § `ScanningKeys::from_account_ufvks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1476) | All builds |
| Encrypted storage of phrases and standalone keys | [The keystore](../architecture/keystore.md) | `zallet_build = "wallet"`; writing migrated standalone transparent keys also needs feature `zcashd-import` ([§ `store_encrypted_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L882)); reading standalone transparent secrets needs feature `transparent-key-import` ([§ `decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1130)) |

## Open questions

- The transparent scope value 2 for ephemeral addresses is defined only in
  code. No ZIP assigns it.
- Whether the default receiver set of `z_getaddressforaccount` changes before
  NU8, given ZIP 219, is not recorded in the code; the default is hard-coded
  at the baseline.
- `z_importviewingkey` does not request a decryptor key reload, while
  `z_importkey`, `z_getnewaccount` and `z_recoveraccounts` do. No comment in
  the source states whether the difference is intended.

## References

- [BCP 14](../references.md#bcp-14)
- [BIP 32](../references.md#bip-32), [BIP 39](../references.md#bip-39), [BIP 44](../references.md#bip-44), [SLIP 44](../references.md#slip-44)
- [Protocol specification](../references.md#protocol-specification)
- [ZIP 32](../references.md#zip-32), [ZIP 219](../references.md#zip-219), [ZIP 229](../references.md#zip-229), [ZIP 273](../references.md#zip-273), [ZIP 316](../references.md#zip-316), [ZIP 320](../references.md#zip-320), [ZIP 326](../references.md#zip-326), [ZIP 333](../references.md#zip-333)
- [`zcash_keys`](../references.md#zcash_keys), [`zcash_address`](../references.md#zcash_address), [`zip32`](../references.md#zip32), [`orchard`](../references.md#orchard), [`sapling-crypto`](../references.md#sapling-crypto), [`zcash_client_backend`](../references.md#zcash_client_backend), [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- Operator pages: [Accounts and keys](../../concepts/accounts.md), [The legacy transparent pool](../../concepts/legacy-pool.md)
