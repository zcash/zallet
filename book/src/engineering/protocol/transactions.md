# Transactions

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes a Zcash transaction as a wallet sees it: the versions and
their bundles, the header fields, the [consensus branch ID](../glossary.md#consensus-branch-id), the
[transaction ID](../glossary.md#transaction-id) and the [signature hash](../glossary.md#signature-hash), expiry,
[coinbase](../glossary.md#coinbase-transaction) rules, [memos](../glossary.md#memo), [payment requests](../glossary.md#payment-request) and
the [partially created](../glossary.md#partially-created-zcash-transaction) [transaction format](../glossary.md#transaction-version). For each subject it gives the rule,
its authority, and what Zallet decodes and creates at the baseline. The reader
can then predict which version Zallet builds at a given height, what a
signature commits to, and which party performs each step of a partially
created transaction.

## Terminology

This page relies on these glossary entries:
[transaction version](../glossary.md#transaction-version),
[transaction bundle](../glossary.md#transaction-bundle),
[network upgrade](../glossary.md#network-upgrade),
[consensus branch ID](../glossary.md#consensus-branch-id),
[transaction ID](../glossary.md#transaction-id),
[signature hash](../glossary.md#signature-hash),
[effecting data](../glossary.md#effecting-data),
[authorizing data](../glossary.md#authorizing-data),
[expiry height](../glossary.md#expiry-height),
[target height](../glossary.md#target-height),
[coinbase transaction](../glossary.md#coinbase-transaction),
[coinbase maturity](../glossary.md#coinbase-maturity),
[shielding](../glossary.md#shielding),
[memo](../glossary.md#memo),
[payment request](../glossary.md#payment-request),
[partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction),
[PCZT role](../glossary.md#pczt-role),
[signing hints](../glossary.md#signing-hints),
[privacy policy](../glossary.md#privacy-policy),
[transaction proposal](../glossary.md#transaction-proposal) and
[wallet build](../glossary.md#wallet-build).

The rules that decide the fee, the inputs and the change of a transaction are
on [Fees and wallet policy](fees-and-policy.md). The code path that builds a
transaction is on
[Transaction construction](../architecture/transaction-construction.md).

## Versions and bundles

A transaction is a header followed by a set of bundles. Up to version 6, a
bundle holds the inputs and outputs of one protocol: the
[transparent pool](../glossary.md#transparent-pool), the [Sprout pool](../glossary.md#sprout-pool), the
[Sapling pool](../glossary.md#sapling-pool), the [Orchard pool](../glossary.md#orchard-pool) or the
[Ironwood pool](../glossary.md#ironwood-pool). A version 7 transaction also encodes
[value pool](../glossary.md#value-pool) deltas and bundles that are not pools, such as
its coinbase bundle. The transaction version fixes which bundles the encoding
can carry. The consensus branch in effect fixes which versions are valid.

![UML class diagram: TransactionData holds a TxVersion, a BranchId, value pool deltas, and optional transparent, Sprout, Sapling, Orchard, Ironwood and coinbase bundles, plus a map of uninterpreted bundles.](../diagrams/p4-transaction-structure.svg)

*Figure P4-1. The typed form of a transaction in the pinned
`zcash_primitives`. It shows the fields of `TransactionData` and the bundle
type behind each field. It omits the contents of each bundle, the
authorization type parameter, and the byte-level encoding.*

`TransactionData` has one optional field for each bundle type that the typed
layer interprets, a value pool delta structure, and a map of uninterpreted
bundles. The Orchard bundle and the Ironwood bundle have the same type,
`orchard::Bundle`.
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TransactionData`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L700)

### Version-by-bundle matrix

The bundle columns state what the encoding can carry, as decided by
`TxVersion::has_sprout`, `has_sapling`, `has_orchard` and `has_ironwood`. The
column "Valid in" restates `TxVersion::valid_in_branch`. Both are
consensus rules.

| Version | Version group ID | Transparent | Sprout | Sapling | Orchard | Ironwood | Valid in | Format authority | Zallet decodes | Zallet creates |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | none | yes | no | no | no | no | Before [Overwinter](../glossary.md#network-upgrade) | [Protocol specification](../glossary.md#zcash-protocol-specification), [Transaction Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#txnencoding) | Yes | No |
| 2 | none | yes | yes | no | no | no | Before Overwinter | As version 1 | Yes. JoinSplit fields are omitted | No |
| 3 | `0x03C48270` | yes | yes | no | no | no | Overwinter only | [ZIP 202](https://zips.z.cash/zip-0202) (Final) | Yes. JoinSplit fields are omitted | No |
| 4 | `0x892F2085` | yes | yes | yes | no | no | Sapling to NU6.3 | Protocol specification, as version 1. [ZIP 2003](https://zips.z.cash/zip-2003) (Final) ends it at NU7 | Yes. JoinSplit fields are omitted | Only by the direct builder, for a target height from Sapling to Canopy. Never as a PCZT |
| 5 | `0x26A7270A` | yes | no | yes | yes | no | NU5 onward | [ZIP 225](https://zips.z.cash/zip-0225) (Final) | Yes | For a target height from NU5 to NU6.2 |
| 6 | `0xD884B698` | yes | no | yes | yes | yes | NU6.3 onward | [ZIP 229](https://zips.z.cash/zip-0229#transaction-format) (Final) | Yes, with an `ironwood` object | For a target height in NU6.3, NU7 or NU8 |
| 7 | `0x8787A320` | yes | no | yes | yes | yes | NU8 only | [ZIP 248](https://zips.z.cash/zip-0248#transaction-format) (Draft), deployed by [ZIP 280](https://zips.z.cash/zip-0280#nu8-consensus-changes) (Draft) | In part: the common fields, the four bundles above and the `coinbase` object. Some encodings fail to decode; see [What Zallet decodes](#what-zallet-decodes) | Not as a wallet-originated transaction. An external version 7 PCZT can be extracted |

Sources:
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `has_sprout`, `has_sapling`, `has_orchard`, `has_ironwood`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L225),
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TxVersion::valid_in_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L320),
[`zcash_protocol 0.12.1` `src/consensus.rs` § `BranchId::supports_v7_transactions`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L950),
[`zcash_protocol 0.12.1` `src/constants.rs` § `V3_VERSION_GROUP_ID`, `V4_VERSION_GROUP_ID`, `V5_VERSION_GROUP_ID`, `V6_VERSION_GROUP_ID`, `V7_VERSION_GROUP_ID`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/constants.rs#L20).

Notes on the matrix:

- A version 7 transaction also carries value pool deltas, and can carry a
  coinbase bundle and bundles that the typed layer does not interpret. Its
  field order is given by
  [ZIP 248, Transaction format](https://zips.z.cash/zip-0248#transaction-format)
  (Draft). The registry of version 7 bundle types is in
  [ZIP 248, v7 Transaction Bundle Type Registry](https://zips.z.cash/zip-0248#v7-transaction-bundle-type-registry)
  (Draft). ZIP 248 and ZIP 280 are Draft, and the protocol specification at
  the pinned revision has no rule for version 7. The pinned crates implement
  them and schedule NU8 on both public networks; the heights are on
  [Network upgrades](network-upgrades.md).
- "Valid in" names consensus branches, which
  [Network upgrades](network-upgrades.md) maps to heights for each
  [Zcash network](../glossary.md#zcash-network).
- The validity of a version says nothing about whether value may enter a
  pool. The restrictions on deposits into the Sprout, Orchard and Sapling
  pools are on [the protocol overview](overview.md) and on
  [Fees and wallet policy](fees-and-policy.md#pool-deposit-restrictions).
- The version 5 encoding can carry [Orchard actions](../glossary.md#orchard-action) throughout, but from
  [block height](../glossary.md#block-height) 3,363,426 on Mainnet or 4,048,500 on Testnet until the
  activation of NU6.2 on that network, a transaction with any Orchard action
  is invalid by consensus. This covers spends, outputs and coinbase actions.
  (Protocol specification,
  [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus).)

### What Zallet creates

Zallet never requests a version. `propose_and_check` passes `None` as the
proposed version. The client backend keeps a version that [input selection](../glossary.md#input-selection)
chose when none was requested, and calls `Builder::propose_version` only when
the proposal carries one. Input selection chooses version 7 only for
[post-quantum](../glossary.md#post-quantum-receiver) transparent sources or recipients; Zallet's spend policies
select no post-quantum source and `propose_and_check` refuses a
post-quantum receiver recipient, so its proposals carry no
version. The builder then uses `TxVersion::suggested_for_branch` for the
branch at the target height. The table describes wallet-originated
transactions.

| Branch at the target height | Version built |
|---|---|
| Sapling, Blossom, Heartwood, Canopy | 4 |
| NU5, NU6, NU6.1, NU6.2 | 5 |
| NU6.3, NU7, NU8 | 6 |

Zallet therefore builds no version 7 transaction, including in NU8, where
version 7 is valid. This is derived from the source; no test in the Zallet
repository asserts the version of a transaction it builds. The pinned
`zcash_primitives` separately tests the default builder version and the
version of built PCZT parts. ZIP 248 recommends the oldest
valid format that can express the transaction
([Choice of transaction format when sending](https://zips.z.cash/zip-0248#choice-of-transaction-format-when-sending),
Draft).
[`zallet-core/src/components/json_rpc/payments.rs` § `propose_transfer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L406)
[`zallet-core/src/components/json_rpc/payments.rs` § `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L440)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `with_proposed_version`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1055)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_version`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2931)
[`zcash_primitives 0.32.1` `src/transaction/builder.rs` § `Builder::new`, `suggested_for_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/builder.rs#L1446)
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TxVersion::suggested_for_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L283)

### What Zallet decodes

`decoderawtransaction` and verbose `getrawtransaction` share one conversion,
`tx_to_json`. The default `getrawtransaction` result is the raw hexadecimal.
The JSON is an [RPC](../glossary.md#json-rpc) representation, not a rule.

| Transaction content | In the JSON |
|---|---|
| `fOverwintered`, version, version group ID, lock time, expiry height | `overwintered`, `version`, `versiongroupid`, `locktime`, `expiryheight`. The group ID and the expiry height are present only when `overwintered` is true |
| Transparent bundle | `vin`, `vout` |
| Sprout JoinSplits | Absent. The fields exist only under `cfg(zallet_unimplemented)`, which no build sets |
| Sapling bundle | `valueBalance`, `valueBalanceZat`, `vShieldedSpend`, `vShieldedOutput`, `bindingSig`. Absent below version 4. From version 4, with no Sapling bundle, the two balances are zero, the two arrays are empty, and `bindingSig` is omitted |
| Orchard bundle | `orchard`, for versions 5 to 7 |
| Ironwood bundle | `ironwood`, for versions 6 and 7, in the shape of `orchard` |
| Version 7 coinbase bundle | `coinbase` |
| Version 7 value pool deltas, [post-quantum](../glossary.md#post-quantum-receiver) inputs and outputs, fee and ZIP 233 amount | Absent: `TransactionDetails` has no field for them |
| Orchard and Ironwood flags | `enableSpends` and `enableOutputs` only. The `enableCrossAddress` bit of ZIP 229 is not reported |

Omitting a field is not the only outcome. The pinned parser rejects a
version 7 encoding with an effecting bundle identifier it does not support,
and `tx_to_json` fails when it cannot compute the authorizing data
commitment. In both cases the whole RPC fails with -22 and returns no JSON.
ZIP 248 distinguishes parsing such a bundle opaquely from accepting it by
consensus
([Transaction format](https://zips.z.cash/zip-0248#transaction-format), Draft).

[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `tx_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L643)
[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `auth_commitment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L729)
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `Transaction::read`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2492)
[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `OrchardFlags`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L540)

`decoderawtransaction` reads every transaction with `BranchId::Nu6` as the
caller-supplied branch. The pinned parser uses a supplied branch only for
versions below 5; a later version states its branch in the encoding.
[`zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs#L18)
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `from_bytes`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2632)

## Header fields

| Field | Present in | Content |
|---|---|---|
| `header` | Every version | Bit 31 is `fOverwintered`. The low 31 bits are the version number |
| `nVersionGroupId` | Version 3 onward | A constant for each version; see the matrix |
| `nConsensusBranchId` | Version 5 onward | The consensus branch ID that the transaction was built for |
| `lock_time` | Versions 1 to 6 unconditionally. Version 7: in the transparent bundle's effecting data, when the transaction has a legacy or post-quantum transparent input; otherwise its value is 0 | A [block height](../glossary.md#block-height) or a time, as in Bitcoin. When the restriction applies, the transaction can be mined only in a block whose height or time is greater than this value. A value of 0, or inputs whose sequence numbers are all final, lift the restriction |
| `nExpiryHeight` | Version 3 onward | The expiry height; see [Expiry height](#expiry-height) |

`TxVersion::read` reads the header. With `fOverwintered` set, the pair of
version and group ID has to be one of the five known pairs; otherwise the
parser returns "Unknown transaction format". With `fOverwintered` clear, any
version of 1 or more is accepted as a pre-Overwinter transaction; the
protocol specification defines its effective version as the smaller of 2 and
the version field, so a version above 2 uses the version 2 format. The order
of the fields in the encoding differs between versions. The protocol
specification,
[Transaction Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#txnencoding),
gives it for versions 1 to 6, and
[ZIP 248, Transaction format](https://zips.z.cash/zip-0248#transaction-format)
(Draft) for version 7, including the lock time rule.
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TxVersion::read`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L160)
[`zcashd` `src/main.cpp` § `IsFinalTx`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L770)

## Consensus branch ID

Each network upgrade has a consensus branch ID. `BranchId::for_height` returns
the branch of the latest upgrade that is active at a height. The builder calls
it with the target height, so a transaction is built for the branch in which
it is expected to be mined.
[`zcash_protocol 0.12.1` `src/consensus.rs` § `BranchId::for_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L869)

The branch ID has two roles. Both are consensus rules.

| Role | Rule | Authority |
|---|---|---|
| Field | From version 5, `nConsensusBranchId` is part of the encoding and has to equal the branch ID of the block that includes the transaction | Protocol specification, [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus) |
| Signature input | From Overwinter (version 3), every signature hash commits to the branch ID, directly or through the transaction ID digest. A signature made for one branch does not verify in another. The pre-Overwinter signature algorithm of `zcashd` has no branch input | Protocol specification, [SIGHASH Transaction Hashing](https://zips.z.cash/protocol/protocol.pdf#sighash); [ZIP 200, Two-way replay protection](https://zips.z.cash/zip-0200#two-way-replay-protection) (Final) |

For versions 5 and later the pinned code places the branch ID in the BLAKE2b
personalization of the top-level transaction ID digest: the 12 bytes
`ZcashTxHash_` followed by the branch ID in little-endian order. In versions
5 and 6 the signature hash uses the same top-level personalization. In
version 7 the variant 0 signature digest has its own personalization,
`ZcashSigHash_v7_`, and includes the transaction ID digest, through which it
commits to the branch
([ZIP 248, signature_digest](https://zips.z.cash/zip-0248#variant-0-signature-digest), Draft).
[`zcash_primitives 0.32.1` `src/transaction/txid.rs` § `tx_hash_personalization`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/txid.rs#L165)
[`zcash_primitives 0.32.1` `src/transaction/sighash_v7.rs` § `ZCASH_V7_SIGHASH_PERSONALIZATION`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/sighash_v7.rs#L32)

Consequence for a wallet: a transaction that is built for the branch before
an [activation height](../glossary.md#activation-height) and is not mined before that
height cannot be mined after it, because its signatures and, from version 5,
its `nConsensusBranchId` name the old branch. Its row stays in the
[wallet database](../glossary.md#wallet-database). Once it is expired at the target
height of a later selection, it no longer excludes its inputs as pending
spends; other selection constraints still apply, as described under
[Expiry height](#expiry-height). This follows from the rules; no test in the
Zallet repository exercises it.

## Transaction ID and signature hash

| Version | Transaction ID | Signature hash | Pinned implementation |
|---|---|---|---|
| 1, 2 | SHA-256d of the encoding | Not specified: [ZIP 76](https://zips.z.cash/zip-0076) is Reserved | `signature_hash` returns `UnsupportedVersion` |
| 3 | SHA-256d of the encoding | [ZIP 143](https://zips.z.cash/zip-0143) (Final) | `v4_signature_hash` |
| 4 | SHA-256d of the encoding | [ZIP 243](https://zips.z.cash/zip-0243) (Final) | `v4_signature_hash` |
| 5 | [ZIP 244, TxId Digest](https://zips.z.cash/zip-0244#txid-digest) (Final) | [ZIP 244, Signature Digest](https://zips.z.cash/zip-0244#signature-digest) | `v5_signature_hash` |
| 6 | [ZIP 229](https://zips.z.cash/zip-0229#transaction-identifiers-auth-digests-and-signature-digests) (Final) | ZIP 229, same section | `v6_signature_hash` |
| 7 | [ZIP 248, TxId Digest](https://zips.z.cash/zip-0248#txid-digest) (Draft) | [ZIP 248, Variant 0 Signature Digest](https://zips.z.cash/zip-0248#variant-0-signature-digest); one digest for each signature | `V7SignatureContext` |

Sources: protocol specification,
[Transaction Identifiers](https://zips.z.cash/protocol/protocol.pdf#txnidentifiers)
and [SIGHASH Transaction Hashing](https://zips.z.cash/protocol/protocol.pdf#sighash);
[`zcash_primitives 0.32.1` `src/transaction/sighash.rs` § `signature_hash`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/sighash.rs#L395).

From version 5 the transaction ID commits to the effecting data only. The
proofs and signatures are authorizing data and are covered by a second
digest, the authorizing data commitment. A transaction ID therefore cannot be
changed by altering a signature. Zallet reports both: `txid`, and `authdigest`
in byte-reversed hexadecimal. `tx_to_json` computes `authdigest` for every
version. For a transaction before version 5 the value is the pinned
digester's output, personalized with the branch that the parser was given
(`BranchId::Nu6` for `decoderawtransaction`). It is not the all-`0xFF`
placeholder that ZIP 244 uses for such a transaction in the block's
authorizing data tree
([ZIP 244, Authorizing Data Commitment](https://zips.z.cash/zip-0244#authorizing-data-commitment), Final).
The transaction ID of such a transaction is still the hash of its encoding.
[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `authdigest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L737)

Version 6 moves the [anchors](../glossary.md#tree-anchor) of the Sapling, Orchard and
Ironwood bundles from the effecting data to the authorizing data. A version 6
signature does not commit to an anchor, and a transaction keeps its ID and
its signatures when an anchor is replaced. The proofs of the affected bundle
bind to the anchor and have to be made again.
([ZIP 229, Anchor commitment (version 6)](https://zips.z.cash/zip-0229#anchor-commitment-version-6),
Final.)

### What the wallet signs

Zallet creates version 4 (direct builder only, for a target height from
Sapling to Canopy, signed under ZIP 243), version 5 and version 6. The table
describes versions 5 and 6.

| Signature | Digest | Commits to |
|---|---|---|
| Spend authorization signature of a Sapling spend, an Orchard [action](../glossary.md#orchard-action) or an Ironwood action | `SignableInput::Shielded` | The effecting data of the transaction and, when it has transparent inputs, the amounts and scripts of the outputs being spent. Version 5 includes the anchors; version 6 does not. No proof or signature is included. One digest is shared by every shielded signature |
| Binding signature of a shielded bundle | `SignableInput::Shielded` | The same digest |
| Signature of a transparent input | `SignableInput::Transparent` with hash type `SIGHASH_ALL` (`0x01`) | Every input and output, the input being signed, and the value and script of every output being spent |

The transparent builder signs every input with `SighashType::ALL`; Zallet
does not select another hash type. In a transaction with no transparent
input, the signature digest of ZIP 244 equals the transaction ID digest.
For versions 5 and 6, a hash type outside `0x01`, `0x02`, `0x03`, `0x81`,
`0x82` and `0x83` is invalid by consensus, and the pinned code refuses to
compute a digest for one. For a legacy transparent input of a version 7
transaction signed under variant 0, every nonempty signature has to carry
hash type `SIGHASH_ALL` (`0x01`)
([ZIP 248, Bundle-local rules](https://zips.z.cash/zip-0248#bundle-local-rules), Draft).
[`zcash_primitives 0.32.1` `src/transaction/sighash.rs` § `SignableInput`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/sighash.rs#L25)
[`zcash_transparent 0.13.1` `src/builder.rs` § `SighashType::ALL`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/builder.rs#L702)
[`zcash_primitives 0.32.1` `src/transaction/sighash.rs` § `check_transparent_input`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/sighash.rs#L426)
([ZIP 244, S.2: transparent_sig_digest](https://zips.z.cash/zip-0244#s-2-transparent-sig-digest),
Final.)

## Expiry height

| Rule | Kind | Authority |
|---|---|---|
| A transaction that is not a coinbase transaction and has a nonzero `nExpiryHeight` cannot be mined above that height | Consensus | Protocol specification, [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus); [ZIP 203](https://zips.z.cash/zip-0203#specification) (Final) |
| `nExpiryHeight` is at most 499,999,999 (`MAX_TX_EXPIRY_HEIGHT`) outside coinbase transactions. Zero means no expiry | Consensus | The same |
| From NU5, the `nExpiryHeight` of a coinbase transaction equals its block height | Consensus | [ZIP 203, Changes for NU5](https://zips.z.cash/zip-0203#changes-for-nu5) |
| A wallet sets the expiry a default number of blocks after the target height | Wallet policy | ZIP 203; [ZIP 218, Default expiry delta](https://zips.z.cash/zip-0218#default-expiry-delta) (Final) |

The default delta is a function of the branch at the target height.

| Branch at the target height | Constant | Delta in blocks |
|---|---|---|
| Before Blossom | `OVERWINTER_DEFAULT_TX_EXPIRY_DELTA` | 20 |
| Blossom to NU6.3 | `BLOSSOM_DEFAULT_TX_EXPIRY_DELTA` | 40 |
| NU7, NU8 | `NU7_DEFAULT_TX_EXPIRY_DELTA` | 120 |

Each value is about 50 minutes at the block spacing of its period.
[`zcash_protocol 0.12.1` `src/consensus.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83)
[`zcash_protocol 0.12.1` `src/consensus.rs` § `MAX_TX_EXPIRY_HEIGHT`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L37)

How Zallet applies it:

- The builder sets the expiry to the target height plus the default delta.
  Zallet passes no override: the expiry argument of
  `create_proposed_transactions` and of `create_pczt_from_proposal` is `None`.
  [`zcash_primitives 0.32.1` `src/transaction/builder.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/builder.rs#L1496)
  [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `create_proposed_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L290)
- The configuration option `builder.tx_expiry_delta` is parsed and has no
  effect. Its getter documents a default of 40, which is not the delta in
  effect from NU7. `zallet start` logs a warning when the option is set.
  [`zallet-core/src/config.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L281)
  [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141)
- The client backend replaces the default with the rolling expiry of
  [ZIP 318](https://zips.z.cash/zip-0318) (Draft) when a proposal step is a
  canonical [pool crossing](../glossary.md#pool-crossing) from Orchard to Ironwood. This
  requires the `orchard` feature of the backend.
  [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `expiry_height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2909)
- The storage layer treats the inputs of a stored transaction as spent only
  while the transaction is unexpired at the target height of the selection.
  `tx_unexpired_condition` holds when the transaction is mined below the
  target height, has an expiry of zero, or has an expiry at or above the
  target height. When the expiry is unknown, it holds while the height at
  which the wallet first observed the transaction plus the default delta is
  at or above the target height. Once the condition fails, this transaction
  no longer excludes its inputs; another spend, a lock, insufficient
  [confirmations](../glossary.md#confirmation) or another selection constraint can still exclude them. No
  row is deleted.
  [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)
- `z_viewtransaction` reports a status for an unmined transaction. This is an
  RPC representation. `TX_EXPIRING_SOON_THRESHOLD` is 3 blocks, as in
  `zcashd`.

| Status | Condition |
|---|---|
| `mined` | The wallet has recorded a mined height for the transaction and the [chain view](../glossary.md#chain-view) returned a block at that height. `blockindex` is present only if that block also contains the transaction ID. A failed or missing block lookup fails the RPC with -20 |
| `expired` | Not mined, the expiry `E` is nonzero, the transaction is not a coinbase transaction, and the [chain tip](../glossary.md#chain-tip) height is above `E` |
| `expiringsoon` | Not mined, not a coinbase transaction, `E` nonzero, the tip height at most `E`, and the tip height plus 1 plus 3 above `E` |
| `waiting` | Otherwise, including every unmined coinbase transaction and every transaction with an expiry of zero |

[`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `mined`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L475)
[`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `is_expired_tx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1182)
[`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `is_expiring_soon_tx`, `TX_EXPIRING_SOON_THRESHOLD`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1215)
[`zcashd` `src/main.h` § `TX_EXPIRING_SOON_THRESHOLD`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.h#L97)

## Coinbase transactions and shielding

A coinbase transaction is the first transaction of a block. It creates the
block subsidy and collects the fees. Before NU7 the miner can claim all the
transaction fees of the block. From NU7 the miner's share is
`MinerFees = TransactionFees - floor(6 × TransactionFees / 10)`, the rest
being the fee contribution of the
[Network Sustainability Mechanism](../glossary.md#network-sustainability-mechanism),
specified by [ZIP 235](https://zips.z.cash/zip-0235) (Final) (protocol specification,
[Coinbase Transactions](https://zips.z.cash/protocol/protocol.pdf#coinbasetransactions)).
In a version 7 coinbase, the value pool delta of the fee bundle records the
total fees collected
([ZIP 248, Cross-bundle and chain-context rules](https://zips.z.cash/zip-0248#cross-bundle-and-chain-context-rules),
Draft). A wallet meets a coinbase
transaction in two ways: as a recipient of its outputs, and when it spends
them.

| Rule | Kind | Authority |
|---|---|---|
| A [transparent output](../glossary.md#unspent-transaction-output) of a coinbase transaction cannot be spent until 100 blocks later (`COINBASE_MATURITY_BLOCKS`) | Consensus | Protocol specification, [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus) |
| A transaction that spends a transparent coinbase output has no transparent output | Consensus | The same |
| Shielded coinbase outputs are subject to neither rule. They decrypt with the all-zero [outgoing viewing key](../glossary.md#outgoing-viewing-key) | Consensus | [ZIP 213](https://zips.z.cash/zip-0213#specification) (Final) |
| A coinbase transaction can have Sapling outputs from Heartwood, and Orchard outputs from NU5. From NU6.3 it can have Sapling and Ironwood outputs and no Orchard component | Consensus | ZIP 213 |
| From Mainnet height 3,363,426 or Testnet height 4,048,500 until NU6.2 activates on that network, no transaction, coinbase included, has an Orchard action | Consensus | Protocol specification, [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus) |
| From NU8 a coinbase transaction has no Sapling output | Consensus | [ZIP 219, Changes to ZIP 213](https://zips.z.cash/zip-0219#changes-to-zip-213) (Draft) |

The second rule means that a transaction spending transparent coinbase value
sends it to a [shielded pool](../glossary.md#shielded-pool) or to the fee; it has no
transparent output. Zallet separates the two cases:

- An ordinary send excludes every transparent coinbase output that the
  wallet identifies as one. Every `TransparentSpendPolicy` that Zallet
  constructs uses `CoinbasePolicy::NonCoinbase`. An output whose position in
  its block is unknown is treated as non-coinbase (see the maturity item
  below). Shielded coinbase receipts are ordinary notes and are spent
  normally.
  [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230)
  [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `CoinbasePolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L742)
- `z_shieldcoinbase` (wallet build) calls `propose_shielding_coinbase`, which
  selects only coinbase outputs and pays one shielded recipient with no
  [change output](../glossary.md#change-output). A transparent or
  [TEX](../glossary.md#tex-address) destination is refused. A destination with an
  Orchard [receiver](../glossary.md#receiver) is paid in the Ironwood pool once NU6.3 is
  active at the target height. From NU8, a destination that resolves to the
  Sapling pool is refused by `check_sapling_pool_deposit` before the
  transaction is built.
  [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L265)
  [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `propose_shielding_coinbase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L241)
  [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `resolve_shielded_destination`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L3971)
- Maturity is enforced in the query that selects spendable transparent
  outputs: an output whose transaction has index 0 in its block and fewer
  than 100 [confirmations](../glossary.md#confirmation) is excluded. A comment in the
  source records a gap: an output learned without its position in the block
  is not recognised as coinbase until its transaction is stored in full.
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `excluding_immature_coinbase_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2369)
- `z_listunspent` reports `generated` and `blockstomaturity` for a
  transparent coinbase output. `blockstomaturity` is 100 less the
  confirmations, and not below zero. The method lists only spendable
  outputs, and the query excludes known immature coinbase outputs, so a
  returned output with `generated` true has `blockstomaturity` 0. An output
  whose block position is unknown is listed as non-coinbase (derived from
  the source).
  [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `get_spendable_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L252)
  [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `COINBASE_MATURITY_BLOCKS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L605)

Zallet does not create coinbase transactions; that is the work of the
[full node](../glossary.md#full-node). It decodes them, including the coinbase bundle of a
version 7 transaction.
[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `Coinbase::encode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L764)

## Memos

A memo is a 512-byte field of a shielded output, encrypted with the
[note](../glossary.md#shielded-note). Its interpretation is defined by
[ZIP 302](https://zips.z.cash/zip-0302#specification) (Draft). ZIP 302 states
that it sets no consensus requirement. The "Meaning" column is ZIP 302's;
the last column is the result of the pinned decoder:

| First byte | Meaning | `Memo` variant |
|---|---|---|
| `0x00` to `0xF4` | Text in UTF-8, padded with zero bytes. Invalid UTF-8 is a decoding error | `Text`, or the error `InvalidUtf8` |
| `0xF5` | Used ambiguously in the past by private agreement; a reader makes no assumption about it | `Future` |
| `0xF6`, followed by zero bytes | No memo | `Empty` |
| `0xF6` followed by a nonzero byte, or `0xF7` to `0xFE` | Reserved for future updates of ZIP 302 | `Future` |
| `0xFF` | Arbitrary data | `Arbitrary` |

[`zcash_protocol 0.12.1` `src/memo.rs` § `Memo`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/memo.rs#L210)

In Zallet the memo is an RPC representation:

| Direction | Behaviour | Source |
|---|---|---|
| Input (`memo` of a recipient) | A hexadecimal string of at most 512 bytes (`MAX_MEMO_BYTES`). Shorter input is padded with zero bytes. An empty string therefore gives an empty text memo, not the "no memo" encoding | [`zallet-core/src/components/json_rpc/payments.rs` § `parse_memo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1108) [`zcash_protocol 0.12.1` `src/memo.rs` § `from_bytes`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/memo.rs#L103) |
| Input to a transparent recipient | Refused: "Cannot send memo to transparent recipient" | [`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123) |
| Change | No memo is attached to change | [`zallet-core/src/components/json_rpc/payments.rs` § `change_memo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L393) |
| Output | The memo in hexadecimal, and `memoStr` only when the memo decodes as text. A memo that fails to decode is still shown in hexadecimal | [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `memoStr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L264) |

[ZIP 231](https://zips.z.cash/zip-0231) (Draft) proposes memo bundles. ZIP 280
does not deploy it, and Zallet has no code for it.

## Payment requests

[ZIP 321](https://zips.z.cash/zip-0321) (Active) defines a payment request as
a URI that names one or more payments. No Zallet RPC accepts or returns such
a URI. `build_request` turns the recipient array of `z_sendmany`,
`z_sendfromaccount` or `pczt_create` into a `TransactionRequest`, which the
proposal functions take as input. To validate a nonempty request, the pinned
`TransactionRequest::new` serializes it to a URI and parses that URI again.
[`zip321 0.11.0` `src/lib.rs` § `TransactionRequest::new`](https://docs.rs/crate/zip321/0.11.0/source/src/lib.rs#L337)

`build_request` refuses the following, each with
[legacy error code](../glossary.md#legacy-error-code) -8 unless stated:

| Condition | Kind |
|---|---|
| An empty array | RPC representation |
| An address that does not parse | RPC representation |
| The same address twice | RPC representation, inherited from `zcashd` |
| A memo that is not hexadecimal or is longer than 512 bytes | RPC representation |
| An amount that is malformed or out of range (-3), or negative (-8) | RPC representation |
| A payment to a transparent-only address below the transparent [dust](../glossary.md#dust) threshold, a zero payment included | [Relay policy](../glossary.md#relay-policy), checked by the wallet before the `Payment` is built; see [Fees and wallet policy](fees-and-policy.md#dust) |
| A memo to a transparent recipient, or a Sprout address | Rules of the `Payment` type |
| A total that overflows | RPC representation |
| More than 9,999 payments, where the method has no lower limit of its own | Rule of the `TransactionRequest` type |

[`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123)
[`zallet-core/src/components/json_rpc/utils.rs` § `zatoshis_from_value`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L433)

## Partially created Zcash transactions

### Purpose

A transaction needs three kinds of work that different parties can hold:
knowledge of the wallet's notes and addresses, the ability to create
[zero-knowledge proofs](../glossary.md#zero-knowledge-proof), and the
[spending keys](../glossary.md#spending-key). A partially created Zcash transaction, or
PCZT, is a container that carries an unfinished transaction between those
parties. It lets a signer that holds keys, such as an offline machine, stay
separate from the machine that holds the wallet state and from the machine
that proves.

Each party learns every field of the PCZT it receives. A delegated prover
learns the private data of the notes being spent
([ZIP 374, Privacy Implications](https://zips.z.cash/zip-0374#privacy-implications), Draft).
`pczt_create` returns the PCZT unredacted, and Zallet has no Redactor method.
The client backend recommends sending an external signer a redacted copy and
keeping the original for combination.
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `create_pczt_from_proposal`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L3946)

### Format status

| Item | Value |
|---|---|
| Specification | [ZIP 374](https://zips.z.cash/zip-0374) ([Revision 0](https://zips.z.cash/zip-0374) Draft) |
| Encoding | Magic bytes `PCZT`, a 4-byte version, then a version-specific body |
| Version 1 | Carries a version 5 transaction |
| Version 2 | Carries a version 5 or version 6 transaction. Adds the Ironwood bundle and makes the anchors optional |
| Version 3 | Carries a version 7 transaction only |
| Not supported | Sprout, and transactions of version 4 or earlier |
| Pinned crate | `pczt` 0.11.0. `Pczt::parse` accepts versions 1 to 3. `Pczt::serialize` writes version 1 when the content fits it, otherwise version 2; version 3 for a version 7 transaction |
| Zallet transport | Base64 text. Each incoming PCZT argument is limited to 10 MiB of encoded text (`MAX_PCZT_BASE64_LEN`); the encoder of a result applies no such limit |

[`pczt 0.11.0` `src/lib.rs` § `parse`](https://docs.rs/crate/pczt/0.11.0/source/src/lib.rs#L743)
[`pczt 0.11.0` `src/lib.rs` § `serialize`](https://docs.rs/crate/pczt/0.11.0/source/src/lib.rs#L769)
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `MAX_PCZT_BASE64_LEN`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L31)
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `decode_pczt_base64`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L299)
([ZIP 374, Versioning](https://zips.z.cash/zip-0374#versioning).)

The PCZT Creator of the pinned crate rejects a transaction of version 4 or
earlier, so a target height from Sapling to Canopy makes `pczt_create` fail.
Zallet's proposals request no version 7, so a PCZT that Zallet creates
carries a version 5 or version 6 transaction and has format version 1 or 2.
This is derived from the source.
[`pczt 0.11.0` `src/roles/creator/mod.rs` § `build_from_parts`](https://docs.rs/crate/pczt/0.11.0/source/src/roles/creator/mod.rs#L439)

### Roles

ZIP 374 divides the work into roles. The table states what each role needs
to see and what it does, following
[ZIP 374, Roles](https://zips.z.cash/zip-0374#roles), and names the Zallet
method that performs it.

| Role | Who can perform it | Sees or needs | Does | In Zallet |
|---|---|---|---|---|
| Creator | One entity | Nothing about spends or outputs | Chooses the transaction version and the consensus branch ID. Initialises the global fields | `pczt_create` |
| Constructor | Anyone, while the transaction is modifiable | The inputs and outputs to add | Adds transparent inputs and outputs, shielded spends and outputs | `pczt_create` |
| IO Finalizer | Anyone | The value commitment randomness of every bundle | Freezes the set of inputs and outputs when the transaction has a shielded spend or output or is version 7 (Zallet's creation path already sets the modification flags as fixed). Computes the binding signature keys. Signs the dummy spends | `pczt_create` |
| Updater | Anyone | Information of its own | Adds what later roles need: key derivation paths, [full viewing keys](../glossary.md#full-viewing-key), [witnesses](../glossary.md#witness), anchors | `pczt_create` |
| Redactor | Anyone | The whole PCZT | Removes fields that a later party does not need | Not used |
| Verifier | Anyone | The whole PCZT | Checks that the fields are consistent. Not a step of the lifecycle | Not used |
| Prover | A holder of the private data of a spend or output | Note data, value commitment randomness, [proof generation key](../glossary.md#proof-generation-key) or full viewing key, witness, anchor. No spending key | Adds the proofs | `pczt_prove` |
| Signer | A holder of spending keys | Enough to check what it authorizes: amounts, recipients, and their match to the signed data | Adds signatures. Can sign a subset of the inputs | `pczt_sign` |
| Combiner | Anyone | One or more compatible PCZTs | Merges them by field-specific rules. Fails on a difference that the rules cannot reconcile | `pczt_combine`, at most 20 |
| Spend Finalizer | Anyone | The partial signatures of each transparent input | Assembles the input scripts | `pczt_extract` |
| Transaction Extractor | Anyone | The finished PCZT | Creates the shielded binding signatures from the binding signature keys, verifies the transaction, and produces it | `pczt_extract` |

Proving and signing are independent of each other and can run in either
order or in parallel, because a signature commits to no proof. In version 5
the anchors are effecting data, so signing can start once they are fixed.
In version 6 a signature does not commit to the anchors, so signing can
start before an anchor is chosen; setting or replacing an anchor clears the
proofs of that bundle
([ZIP 374, Anchors and pre-authorization](https://zips.z.cash/zip-0374#anchors-and-pre-authorization), Draft).
The pinned `pczt` crate has no Constructor module; the transaction builder of
`zcash_primitives` does that work.
[`pczt 0.11.0` `src/roles.rs` § `Constructor`](https://docs.rs/crate/pczt/0.11.0/source/src/roles.rs#L1)
[`pczt 0.11.0` `src/roles/io_finalizer/mod.rs` § `freeze_modifications`](https://docs.rs/crate/pczt/0.11.0/source/src/roles/io_finalizer/mod.rs#L89)
[`pczt 0.11.0` `src/roles/combiner/mod.rs` § `combine`](https://docs.rs/crate/pczt/0.11.0/source/src/roles/combiner/mod.rs#L31)
[`pczt 0.11.0` `src/roles/tx_extractor/mod.rs` § `binding_rng`](https://docs.rs/crate/pczt/0.11.0/source/src/roles/tx_extractor/mod.rs#L269)

A real Sapling spend needs its proof generation key before the Prover runs.
The pinned Sapling builder supplies that key only for a dummy spend, and the
client backend's Updater step adds a key derivation path to a real spend but
no key. Zallet supplies none, and the Sapling prover fails with
`MissingProofGenerationKey`, which `pczt_prove` reports as -25. A PCZT whose
proposal spends a Sapling note therefore cannot be proven by `pczt_prove` as
`pczt_create` returns it, and `z_sendfromaccount` fails for such a
proposal: at proving, or before it when the wallet cannot obtain the account's
seed (-5 or -20). A Sapling output alone does not need the key. This is derived from
the source; no test in the Zallet repository covers it.
[`sapling-crypto 0.10.0` `src/builder.rs` § `into_pczt`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/builder.rs#L380)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `update_sapling_with`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L4246)
[`sapling-crypto 0.10.0` `src/pczt/prover.rs` § `MissingProofGenerationKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/pczt/prover.rs#L34)
[`zallet-core/src/components/json_rpc/methods/pczt_prove.rs` § `create_sapling_proofs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L87)

![UML activity diagram with three swimlanes. The wallet build of Zallet runs pczt_create, pczt_sign and pczt_extract. Any build runs pczt_inspect, pczt_prove and pczt_combine. An optional parallel branch proves and signs and then combines; the other branch proves and signs in sequence. pczt_extract branches on the presence of proposal_info. Submission of the transaction happens outside Zallet.](../diagrams/p4-pczt-roles.svg)

*Figure P4-2. The roles in the order in which the Zallet methods perform
them, by the build that offers each method. Proving and signing in parallel
followed by combining is optional; one PCZT can pass from role to role and
go directly to extraction. It shows the branch in `pczt_extract` on the
presence of `zcash_client_backend:proposal_info`, and an externally supplied
or redacted PCZT entering at extraction. It omits the checks made before
`pczt_create` proposes, the error paths, and the `z_sendfromaccount` method,
which runs create, prove, strict sign and extract in sequence inside one
request, then verifies the transaction's outputs and broadcasts it, without
inspect or combine.*

### The Zallet methods

| Method | Build | Roles | Needs | Result |
|---|---|---|---|---|
| `pczt_create` | Wallet | Creator, Constructor, IO Finalizer, Updater | Wallet database, [sync gate](../glossary.md#sync-gate) | The PCZT and the privacy policy that the transaction requires |
| `pczt_inspect` | Any | None | Nothing | A description: version, branch, expiry, recorded privacy policy and signing hints, legacy transparent inputs and outputs, shielded output summaries, [value balances](../glossary.md#value-balance), `fee_zat`, the count of signed Orchard and Ironwood actions, and a proof-completion flag for each shielded bundle. `fee_zat` is computed from the values the PCZT claims and omits post-quantum transparent values and the ZIP 233 amount, so it can be wrong for an external version 7 PCZT |
| `pczt_prove` | Any | Prover | A [proving slot](../glossary.md#proving-slots) | The PCZT with the missing proofs |
| `pczt_sign` | Wallet | Signer | The seed named by the [signing hints](../glossary.md#signing-hints), which needs an unlocked [keystore](../glossary.md#keystore) | The PCZT with signatures, and the indices left unsigned |
| `pczt_combine` | Any | Combiner | 1 to 20 PCZTs (`MAX_PCZTS_TO_COMBINE`) | One PCZT |
| `pczt_extract` | Wallet | Spend Finalizer, Transaction Extractor | Wallet database, sync gate, a proving slot | The transaction in hexadecimal, its ID, and `stored` |

[`zallet-core/src/components/json_rpc/methods.rs` § `pczt_create`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L943)
[`zallet-core/src/components/json_rpc/methods.rs` § `pczt_combine`, `pczt_prove`, `pczt_inspect`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L330)
[`zallet-core/src/components/json_rpc/methods.rs` § `pczt_sign`, `pczt_extract`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L979)

Behaviour that the format does not prescribe:

- **Single step.** `pczt_create` refuses a proposal of more than one step,
  and refuses a TEX recipient before proposing, because the input selector
  pays a TEX recipient in two steps. ZIP 320 requires two transactions when
  a TEX payment is funded from shielded value
  ([ZIP 320](https://zips.z.cash/zip-0320), Active). It accepts at most 1000 recipients (`MAX_RECIPIENTS`).
  Before proposing it also refuses a [legacy Sapling child account](../glossary.md#legacy-sapling-child-account)
  with -4.
  [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `call`, `MAX_RECIPIENTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L86)
  [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179)
- **Proprietary fields.** Besides the fields that the client backend writes
  (`zcash_client_backend:proposal_info` among them), `pczt_create` records
  the fields below. The signing hints are what `pczt_sign` reads. The code
  comment gives as the reason that the native derivation metadata had no
  public accessor at `pczt` 0.8.0-rc.1; at the pinned 0.11.0 the Verifier
  role exposes parsed bundles whose derivation metadata has public getters.
  The privacy policy field is a separate acknowledgement mechanism of
  Zallet.

  | Key | Scope | Content |
  |---|---|---|
  | `zallet.v1.privacy_policy` | Global | Name of the strictest policy that permits the transaction |
  | `zallet.v1.seed_fingerprint` | Global | The 32-byte [seed fingerprint](../glossary.md#seed-fingerprint). Present only when the account has a known key derivation; absent for a [view-only account](../glossary.md#view-only-account) and for an imported account without derivation metadata |
  | `zallet.v1.account_index` | Global | The [account index](../glossary.md#wallet-account), 4 bytes, little-endian. Present under the same condition |
  | `zallet.v1.scope` | Transparent input | The [key scope](../glossary.md#key-scope), 4 bytes, little-endian. Present only when the input's address has both a recorded scope and an address index |
  | `zallet.v1.address_index` | Transparent input | The address index, 4 bytes, little-endian. Present under the same condition |

  [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROP_SEED_FINGERPRINT`, `PROP_PRIVACY_POLICY`, `PROP_ACCOUNT_INDEX`, `PROP_SCOPE`, `PROP_ADDRESS_INDEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L47)
  [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `Updater`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L279)
- **Acknowledgement of the privacy policy.** `pczt_sign` takes a privacy
  policy, `FullPrivacy` by default. When the PCZT records a required policy,
  the caller's policy has to be compatible with it, or the method fails with
  -8. A PCZT with no recorded policy passes this check. The recorded field
  is not authenticated; the source describes it as a guard against
  accident. Passing the check does not imply that anything is signed; that
  depends on the signing hints, the keys, the kinds of input, and `strict`.
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `check_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L107)
- **Partial signing.** `pczt_sign` decrypts a seed only when the PCZT
  carries account signing hints; malformed hints are -8. It then attempts
  every legacy transparent input that has per-input hints and every Sapling
  spend, and every Orchard and Ironwood action that does not already carry a
  spend authorization signature. "Unsigned" means an input that this
  invocation attempted and could not sign. It does not recognise a legacy
  transparent input or a Sapling spend that another party has signed, and
  reports it as unsigned if this wallet cannot sign it. It does not process
  the post-quantum transparent inputs of a version 7 PCZT. With `strict`
  set, a nonempty unsigned list in any of the four tracked kinds is -25;
  strict success therefore does not establish that a post-quantum input is
  signed. Without hints, the result is the PCZT with no added signature and
  needs no unlock. A seed named by the hints that this wallet cannot
  decrypt, a [locked keystore](../glossary.md#keystore-lock) included, leaves every attempted input
  unsigned: the source intends -13 for a locked keystore, but its text
  comparison does not match at the baseline (see
  [Transaction construction](../architecture/transaction-construction.md#spending-keys-and-the-locked-keystore)).
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L137)
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `usk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L234)
- **Storage.** The presence of `zcash_client_backend:proposal_info` selects
  the store path; it establishes no provenance. On that path,
  `extract_and_store_transaction_from_pczt` finalizes the spends, decodes
  the metadata (malformed metadata fails the call, -25, with no fallback to
  raw extraction), extracts and verifies, and stores the transaction in one
  database transaction, which a failure rolls back. `pczt_extract` then reads the
  stored transaction back (-20 on failure) and serializes it (-22 on
  failure); both failures leave the transaction stored and its inputs
  counted as spent while it is unexpired. Storing again under the same
  transaction ID updates the existing row. Without the field, `pczt_extract`
  extracts only and returns `stored` false, also for a wallet-created copy
  from which the field was removed. Creation locks no input, so outstanding
  PCZTs can select the same funds; until extraction nothing marks the inputs
  of a PCZT as spent.
  [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L84)
  [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L135)
  [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `extract_and_store_transaction_from_pczt`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L5050)
  [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `store_transactions_to_be_sent`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2330)
  [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `put_tx_data`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5827)
- **Verification at extraction.** Shielded proofs and signatures are
  verified, after the Transaction Extractor creates the binding signatures.
  The post-quantum transparent spends of a version 7 transaction are
  verified against the previous-output data that the PCZT supplies. Legacy
  transparent signatures receive structural checks (the signing key matches
  the script, the expected signature count) and sighash-type checks, but no
  cryptographic verification. Validation against the chain is the node's.
  [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `SpendFinalizer`, `TransactionExtractor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L146)
  [`zcash_transparent 0.13.1` `src/pczt/spend_finalizer.rs` § `finalizer_signatures`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/pczt/spend_finalizer.rs#L196)
  [`pczt 0.11.0` `src/roles/tx_extractor/mod.rs` § `extract`](https://docs.rs/crate/pczt/0.11.0/source/src/roles/tx_extractor/mod.rs#L153)
- **No submission.** `pczt_extract` does not send the transaction to the
  node, and Zallet has no method that submits a raw transaction. Only
  `z_sendmany`, `z_sendfromaccount` and `z_shieldcoinbase` broadcast, each
  for the transaction it built. The sequence of each method is on
  [Transaction construction](../architecture/transaction-construction.md).

## Where Zallet implements this

| Subject | Zallet code | Upstream code |
|---|---|---|
| Transaction types and versions | None; Zallet uses the upstream types | [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TxVersion`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L135) |
| Choice of version | [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284) | [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `suggested_for_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L283) |
| Decoding to JSON | [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `tx_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L643), [`zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs#L18) | [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `read`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2492) |
| Branch for a height | Network parameters, including the configured regtest activation schedule: [`zallet-core/src/network.rs` § `Network::from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48), [`zallet-core/src/network.rs` § `activation_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L82) | [`zcash_protocol 0.12.1` `src/consensus.rs` § `BranchId::for_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L869) |
| Transaction ID and signature hash | [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `authdigest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L737) | [`zcash_primitives 0.32.1` `src/transaction/sighash.rs` § `signature_hash`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/sighash.rs#L395) |
| Expiry | [`zallet-core/src/config.rs` § `tx_expiry_delta`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L281) (unused), [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `is_expired_tx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1182) | [`zcash_protocol 0.12.1` `src/consensus.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83) |
| Coinbase shielding | [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_shielding_coinbase`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1920) |
| Memos | [`zallet-core/src/components/json_rpc/payments.rs` § `parse_memo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1108) | [`zcash_protocol 0.12.1` `src/memo.rs` § `MemoBytes`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/memo.rs#L56) |
| Payment requests | [`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123) | `zip321` 0.11.0, re-exported by the client backend |
| PCZT creation | [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `create_pczt_from_proposal`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L3946) |
| PCZT proving | [`zallet-core/src/components/json_rpc/methods/pczt_prove.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L52) | `pczt::roles::prover` |
| PCZT signing | [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L137) | `pczt::roles::signer` |
| PCZT combining | [`zallet-core/src/components/json_rpc/methods/pczt_combine.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_combine.rs#L29) | `pczt::roles::combiner` |
| PCZT extraction | [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L84) | `pczt::roles::spend_finalizer`, `pczt::roles::tx_extractor` |
| PCZT inspection | [`zallet-core/src/components/json_rpc/methods/pczt_inspect.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_inspect.rs#L205) | `pczt::roles::prover::Prover`, for the proof-completion predicates only |

## Open questions

- The protocol specification at the pinned revision defines no rule for
  version 7 transactions or for NU8, while the pinned crates implement both.
  The authority for those rows of the matrix is two Draft ZIPs.
- Whether a full node accepts a transaction that `pczt_extract` returned is
  outside what the source of Zallet determines. Nothing was executed for
  this page.
- The effect on a caller of a transaction that is built for one branch and
  not mined before the next activation is derived from the rules. No test
  in the Zallet repository covers it.
- `pczt_create` adds no Sapling proof generation key, so a PCZT that spends
  a Sapling note cannot be proven by `pczt_prove` as created (see
  [Roles](#roles)). No Zallet method adds the key, and the source does not
  state whether Sapling spends are expected on this path.

## References

- [Protocol specification](../references.md#protocol-specification)
- [ZIP 143](../references.md#zip-143), [ZIP 200](../references.md#zip-200), [ZIP 202](../references.md#zip-202),
  [ZIP 203](../references.md#zip-203), [ZIP 213](../references.md#zip-213),
  [ZIP 218](../references.md#zip-218), [ZIP 219](../references.md#zip-219),
  [ZIP 225](../references.md#zip-225), [ZIP 229](../references.md#zip-229),
  [ZIP 231](../references.md#zip-231), [ZIP 243](../references.md#zip-243),
  [ZIP 244](../references.md#zip-244), [ZIP 248](../references.md#zip-248),
  [ZIP 280](../references.md#zip-280), [ZIP 302](../references.md#zip-302),
  [ZIP 318](../references.md#zip-318), [ZIP 321](../references.md#zip-321),
  [ZIP 374](../references.md#zip-374), [ZIP 2003](../references.md#zip-2003)
- [`zcash_primitives`](../references.md#zcash_primitives),
  [`zcash_protocol`](../references.md#zcash_protocol),
  [`zcash_transparent`](../references.md#zcash_transparent),
  [`zcash_client_backend`](../references.md#zcash_client_backend),
  [`zcash_client_sqlite`](../references.md#zcash_client_sqlite),
  [`pczt`](../references.md#pczt), [`zip321`](../references.md#zip321)
- [zcashd](../references.md#zcashd)
