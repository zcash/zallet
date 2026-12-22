# The transparent pool

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes the [transparent pool](../glossary.md#transparent-pool) as a wallet
handles it: outputs and scripts, key derivation, address discovery under a
[gap limit](../glossary.md#gap-limit), detection of spends, the maturity of [coinbase](../glossary.md#coinbase-transaction)
outputs, and [signed messages](../glossary.md#signed-message). After reading it, an engineer can predict
whether Zallet detects a given transparent receipt or spend, by which
mechanism, and which code decides.

## Terminology

This page relies on these glossary entries:
[unspent transaction output](../glossary.md#unspent-transaction-output),
[transparent address](../glossary.md#transparent-address),
[pay-to-public-key-hash address](../glossary.md#pay-to-public-key-hash-address),
[pay-to-script-hash address](../glossary.md#pay-to-script-hash-address),
[redeem script](../glossary.md#redeem-script),
[key scope](../glossary.md#key-scope),
[gap limit](../glossary.md#gap-limit),
[address reservation](../glossary.md#address-reservation),
[ephemeral address](../glossary.md#ephemeral-address),
[TEX address](../glossary.md#tex-address),
[spend index](../glossary.md#spend-index),
[transaction data request](../glossary.md#transaction-data-request),
[coinbase transaction](../glossary.md#coinbase-transaction),
[coinbase maturity](../glossary.md#coinbase-maturity),
[confirmations policy](../glossary.md#confirmations-policy),
[standalone key](../glossary.md#standalone-key),
[wallet build](../glossary.md#wallet-build) and
[merchant terminal build](../glossary.md#merchant-terminal-build).

The labels "consensus", "[relay policy](../glossary.md#relay-policy)", "wallet policy" and "[RPC](../glossary.md#json-rpc)
representation" state where a rule is enforced or what a statement describes.
[RPC](../glossary.md#json-rpc) here means the JSON-RPC interface of Zallet. A
build condition "All" means both the wallet build and the merchant terminal
build.

## Outputs and scripts

A transparent output is a pair of a value in
[zatoshis](../glossary.md#zatoshi) and a script. An input of a non-coinbase
transaction names a previous transparent output by an
[outpoint](../glossary.md#outpoint), the pair of a
[transaction ID](../glossary.md#transaction-id) and an output index, and supplies data
that satisfies the script. The named output is in a preceding block or in an
earlier transaction of the same block. The single input of a coinbase
transaction has a null outpoint. An output that no input has named is
unspent. The output of the coinbase transaction of the genesis block can never
be spent.
([Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus).)
The [chain value pool balance](../glossary.md#chain-value-pool-balance) of the transparent
pool is the sum of the unspent outputs.
[Value pools and the wallet's view of the ledger](overview.md) places the pool
among the others.

Zcash inherits the script system of Bitcoin with the changes listed in the
[protocol specification](../glossary.md#zcash-protocol-specification) ([Changes to the Script System](https://zips.z.cash/protocol/protocol.pdf#scripts),
[Bitcoin Improvement Proposals](https://zips.z.cash/protocol/protocol.pdf#bips)).

### Script kinds

The pinned `zcash_script` classifies a script into five standard kinds.
Anything else is non-standard.
[`zcash_script 0.7.1` `src/solver.rs` § `ScriptKind`](https://docs.rs/crate/zcash_script/0.7.1/source/src/solver.rs#L104)

| Kind | Script | Address form | Zallet detects as a receipt |
|---|---|---|---|
| `PubKeyHash` | `OP_DUP OP_HASH160 <20 bytes> OP_EQUALVERIFY OP_CHECKSIG` | `TransparentAddress::PublicKeyHash` | Yes, if the address is known to the wallet |
| `ScriptHash` | `OP_HASH160 <20 bytes> OP_EQUAL` | `TransparentAddress::ScriptHash` | Yes, if the address is known to the wallet |
| `MultiSig` | `m <key> ... n OP_CHECKMULTISIG`, as an output script, with 1 ≤ `m` ≤ `n` ≤ 16 and `n` keys of a valid public key length | None | No |
| `PubKey` | `<key> OP_CHECKSIG` | None | No |
| `NullData` | `OP_RETURN` followed by zero or more data pushes | None | No. The output is unspendable. |

The two address forms and their scripts:
[`zcash_transparent 0.13.1` `src/address.rs` § `TransparentAddress`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/address.rs#L95),
[`zcash_transparent 0.13.1` `src/address.rs` § `TransparentAddress::script`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/address.rs#L146).

The last column follows from how the block scan finds receipts. It asks each
output for its recipient address, which exists only for the first two kinds,
and looks that address up among the wallet's addresses.
[`zcash_transparent 0.13.1` `src/bundle.rs` § `TxOut::recipient_address`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/bundle.rs#L418),
[`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `detect_wallet_transparent_outputs`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1295)
The statement that Zallet does not detect an output of the other three kinds
is derived from this source. No test that asserts it was found.

### Address encoding

| Form | Encoding | [Mainnet](../glossary.md#zcash-network) | Testnet |
|---|---|---|---|
| Pay-to-public-key-hash | Base58Check, two lead bytes | `[0x1c, 0xb8]`, text starts `t1` | `[0x1d, 0x25]`, text starts `tm` |
| Pay-to-script-hash | Base58Check, two lead bytes | `[0x1c, 0xbd]`, text starts `t3` | `[0x1c, 0xba]`, text starts `t2` |
| TEX | Bech32m of the 20-byte public key hash | Prefix `tex` | Prefix `textest` |

Sources: [Transparent Addresses](https://zips.z.cash/protocol/protocol.pdf#transparentaddrencoding);
[`zcash_address 0.15.1` `src/constants.rs` § `B58_PUBKEY_ADDRESS_PREFIX`](https://docs.rs/crate/zcash_address/0.15.1/source/src/constants.rs#L33) (Mainnet),
[`zcash_address 0.15.1` `src/constants.rs` § `B58_PUBKEY_ADDRESS_PREFIX`](https://docs.rs/crate/zcash_address/0.15.1/source/src/constants.rs#L119) (Testnet);
[ZIP 320, "Specification"](https://zips.z.cash/zip-0320#specification) (Active).

A transparent address can also be a [receiver](../glossary.md#receiver) inside a
[unified address](../glossary.md#unified-address).
[Keys and addresses](keys-and-addresses.md) covers that composition.

### Multisignature scripts and pay-to-script-hash

A pay-to-script-hash output commits to the hash of a redeem script. The spender
reveals the script and satisfies it. The redeem script type that Zallet's
import and signing paths support is the standard `m`-of-`n` multisignature
script, which requires `m` signatures from `n` listed keys.

What Zallet does with them at the baseline:

| Operation | Behaviour | Build condition | Source |
|---|---|---|---|
| Classify a script | `decodescript` and the transaction decoding methods report `type` as `pubkey`, `pubkeyhash`, `scripthash`, `multisig`, `nulldata` or `nonstandard`. `reqSigs` and `addresses` are omitted for `nulldata` and `nonstandard`, and when no key of the script decodes. For a multisignature script the addresses are those of the member keys that decode. | All | [`zallet-core/src/components/json_rpc/methods/decode_script.rs` § `script_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_script.rs#L75) |
| Issue a pay-to-script-hash receiver for an account | Not available. `z_getaddressforaccount` refuses the receiver type `p2sh`. (`decodescript` computes the pay-to-script-hash address of any supplied script; see [Related address methods](#related-address-methods).) | All | [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `ReceiverRequirement`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L106) |
| Import a redeem script | `z_importaddress` takes hex data. Data that parses as a public key is imported as a pay-to-public-key-hash address. Other data must parse as a script; the [wallet database](../glossary.md#wallet-database) then accepts it only if it is small enough to be pushed in a pay-to-script-hash spend and the solver classifies it as `MultiSig`. A script that parses but fails either test is refused with a database error. No private key is imported by this method. | Wallet, feature `transparent-key-import`. Without the feature the method returns an error. | [`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `parse_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L155), [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `import_standalone_transparent_script`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1182) |
| Receive at an imported script address | The import is committed first, and reconciles transparent address observations already stored. With `rescan` (the default) the method then reads the [wallet birthday](../glossary.md#wallet-birthday) of the account, takes a [chain view](../glossary.md#chain-view) snapshot and rewinds the wallet to the block before the birthday, so that the [sync engine](../glossary.md#sync-engine) scans the range again in the background. An error in these later steps is returned after the address is imported. Importing the same script into the same account again succeeds without a change and retries the rewind; importing it into another account fails with a conflict. | Wallet, feature `transparent-key-import` | [`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42) |
| Spend from an imported script address | `z_sendmany` and `z_shieldcoinbase` read the member keys of the redeem script, decrypt those private keys that the [keystore](../glossary.md#keystore) holds, and pass them to the builder with the [unified spending key](../glossary.md#unified-spending-key). The pinned builder walks the member keys in script order and signs with each matching key until it has `m` signatures. It fails with `MissingSigningKey` if it has fewer than `m`, and with `UnsupportedScript` if it meets a member key that is not 33 bytes long before reaching `m`. A Zallet unit test signs a two-of-three spend with two keys and observes `MissingSigningKey` with one. | Wallet, feature `transparent-key-import` | [`zallet-core/src/components/json_rpc/utils.rs` § `multisig_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L196), [`zallet-core/src/components/json_rpc/utils.rs` § `decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L139), [`zcash_transparent 0.13.1` `src/builder.rs` § `try_apply_signatures`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/builder.rs#L950), [`zallet-core/src/components/json_rpc/utils.rs` § `collected_standalone_keys_sign_a_multisig_spend_at_its_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L1161) |
| Sign a message | Refused for every pay-to-script-hash address. | Wallet | [`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43) |

The feature `transparent-key-import` is off by default and is enabled by the
feature `zcashd-import`. The private keys of a standalone transparent address
reach the keystore through the
[zcashd wallet migration](../glossary.md#zcashd-wallet-migration); see
[Importing from zcashd](../architecture/zcashd-migration.md) and
[The keystore](../architecture/keystore.md). The operator view of imports is
in [The `import-address` command](../../cli/import-address.md).

The pinned crates also define an address source for multisignature accounts
derived under [ZIP 48](https://zips.z.cash/zip-0048) (Draft). Zallet names that
source in three places: it has no standalone key to collect for a send, no
single key for `signmessage`, and it cannot pass the check of a built
transaction's outputs as change, because it does not derive from the account's
single transparent key. An output to such an address passes that check only as
an explicitly requested payment.
[`zallet-core/src/components/json_rpc/utils.rs` § `standalone_address_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L178),
[`zallet-core/src/components/json_rpc/payments.rs` § `check_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1440)

## Keys and scopes

For a seed-derived account, transparent pay-to-public-key-hash keys are
derived from the [wallet seed](../glossary.md#wallet-seed) along the
path `m/44'/coin_type'/account'/scope/index`. The first three levels are
hardened. `coin_type` is 133 on Mainnet.
[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `AccountPrivKey::from_seed`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L701),
[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `AccountPrivKey::derive_secret_key`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L723)

| Scope | Constant | Path element | Purpose | `listaddresses` field for a bare transparent address of the scope |
|---|---|---|---|---|
| External | `TransparentKeyScope::EXTERNAL` | 0 | Addresses given to payers | `addresses` |
| Internal | `TransparentKeyScope::INTERNAL` | 1 | Transparent [change](../glossary.md#change-output) | `changeAddresses` |
| Ephemeral | `TransparentKeyScope::EPHEMERAL` | 2 | Intermediate hop of a payment to a TEX address | `ephemeralAddresses`, only for an account with an account-level derivation |

[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `TransparentKeyScope`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L380),
[`zallet-core/src/components/json_rpc/methods/list_addresses.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_addresses.rs#L157)

`listaddresses` lists only exposed addresses. A unified address that contains
a transparent receiver is listed with the unified addresses, not in these
fields. An account with an account-level derivation has its fields in
`derived_transparent`. For an account without derivation metadata, and for a
[legacy Sapling child account](../glossary.md#legacy-sapling-child-account), for which the
method reports no [account index](../glossary.md#wallet-account),
the external and [change addresses](../glossary.md#change-output) go in `transparent`, and ephemeral addresses
are omitted with a logged warning. Imported addresses are listed under
`addresses` in either place.
[`zallet-core/src/components/json_rpc/methods/list_addresses.rs` § `derived_transparent`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_addresses.rs#L259),
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `list_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1500)

Because the last two levels are not hardened, the account-level public key is
enough to derive every address of the three scopes. The
[unified full viewing key](../glossary.md#unified-full-viewing-key) of an account
carries that public key optionally. A
[view-only account](../glossary.md#view-only-account) whose viewing key includes it can
discover transparent receipts in the three scopes. A viewing key imported with
`z_importviewingkey` is Sapling-only and has none.
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `from_sapling_extended_full_viewing_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L117)
[Keys and addresses](keys-and-addresses.md) gives the derivation tree and the
capability of each key.

An address recorded as standalone has no transparent derivation scope. Its
source is one of `StandalonePubkey`, `StandaloneScript` or
`StandaloneAddress`. If an account later derives the same address, the wallet
database promotes the row in place to the derived scope, keeping its outputs
and spend-search state; when the deriving account differs from the importing
one, the row and its outputs move to the deriving account.
[`zcash_client_backend 0.26.0` `src/wallet.rs` § `TransparentAddressSource`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/wallet.rs#L1900),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `store_address_range`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1575)

## The gap limit and address discovery

A wallet restored from a seed does not know which indices were used. It
derives addresses ahead of the indices known to be used, and watches them.
The gap limit is the size of that window.

### Values

Zallet does not set gap limits. The [wallet database](../glossary.md#wallet-database) is opened with
`GapLimits::default()`, and no Zallet code calls `with_gap_limits`.
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `GapLimits`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L632)

| Scope | Constant | Value |
|---|---|---|
| External | `DEFAULT_EXTERNAL` | 10 |
| Internal | `DEFAULT_INTERNAL` | 5 |
| Ephemeral | `DEFAULT_EPHEMERAL` | 10 |
| External, [post-quantum](../glossary.md#post-quantum-receiver) keys | `DEFAULT_PQ_EXTERNAL` | 1 |

[`zcash_keys 0.18.1` `src/keys/transparent/gap_limits.rs` § `DEFAULT_EXTERNAL`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/gap_limits.rs#L27)

The fourth row has no effect in the flows that Zallet exposes at the baseline,
which store no post-quantum receiver.

### The two windows

For one account and one scope, a window of size `W` is the first run of `W`
consecutive indices, counted from index 0, that contains no used index. A used
index can lie beyond the window when at least `W` unused indices precede it.
The wallet database computes two windows that differ in what counts as used:

| Window | An index is used when | Governs |
|---|---|---|
| Watch window | A mined transaction pays an output to the address at that index | Which addresses are derived and stored for discovery |
| Issue window | Such a payment is settled: its block has `SETTLEMENT_DEPTH` (100) [confirmations](../glossary.md#confirmation) at the wallet's [chain tip](../glossary.md#chain-tip) | Which addresses are handed out or reserved |

A recently mined payment therefore extends discovery before it extends
issuance. The issue window never ends after the watch window.
[`zcash_keys 0.18.1` `src/keys/transparent/window.rs` § `Window::compute`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/window.rs#L82),
[`zcash_keys 0.18.1` `src/keys/transparent/window.rs` § `SETTLEMENT_DEPTH`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/window.rs#L22),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `watch_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L832),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `issue_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L886)
The source cites [ZIP 333](https://zips.z.cash/zip-0333) (Draft) for the procedure and
the settlement depth, which ZIP 333 marks as provisional, and
[BIP 44](../references.md#bip-44) for the concept.

### When address rows are created

The wallet database holds a row in `addresses` for every index of the watch
window. Rows are created:

1. **At account creation**, for the external, internal and ephemeral scopes.
   [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `add_account`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L481)
2. **While blocks are stored.** `put_blocks` stores each received transparent
   output with an immediate gap advance, which can extend the window of its
   scope. After the block loop it extends the windows of every account and
   scope that the stored transactions involve.
   [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `put_transparent_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3702),
   [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359),
   [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `generate_gap_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1738)
3. **When an address is handed out or derived explicitly**, as below.

Each generation step stores the new addresses and then reconciles the
transparent address observations already stored against them (see
[Discovery during the scan](#discovery-during-the-scan)). When that reveals a
used index, the window moves and the step repeats.

### Handing out an address

`z_getaddressforaccount` behaves differently with and without a
`diversifier_index`:

| Call | Behaviour | Source |
|---|---|---|
| No index, transparent receiver requested | The database selects the indices of the external issue window that are available (not exposed and not reserved), then takes the first of them that generates every requested receiver. If none does, it fails with "reached the transparent gap limit". It can fail while unused indices remain, for example when the request includes a [Sapling](../glossary.md#sapling-pool) receiver and the remaining indices are invalid for Sapling. | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_next_available_address`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L1347), [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `map_sqlite_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L262) |
| Explicit index | The address is derived at that index and stored, with no check against the issue window. A valid index beyond the window can therefore be exposed. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `get_address_for_index`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2766) |

The reason for the gap limit failure is recovery. If the wallet handed out an
eleventh unused external address and a payer used only that one, a restore
from the seed would stop its window before it and would not find the payment.
An address exposed with an explicit index beyond the window is in the same
position; this consequence is derived from the source.

### Discovery during the scan

The block scan matches every output of every transaction against a map from
transparent address to account. The map holds every transparent receiver the
wallet knows: external, internal, ephemeral and imported, plus the legacy
index-zero address of each account if it is not stored.
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_receiver_accounts`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L4277)

Matching and storing are separate steps. Zallet reads the map once per call of
`scan_blocks` and once per call of `scan_block`, scans every block of the call
against it, and only then calls `put_blocks`.
[`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134),
[`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238)

- The steady-state path scans one block per call, so each block is matched
  against the addresses that the previous block added.
- The [history recovery](../glossary.md#history-recovery) path scans a batch per call. The batch size is
  `sync.recover_batch_size`, 1000 blocks by default. An address that storing
  the batch generates is not in the map used for any block of that batch.

For each transaction that the scan identifies as involving the wallet, the
scan also records transparent address observations: the addresses that its
outputs pay and that its inputs reveal, including addresses the wallet does
not yet know. When a later generation step stores an address, reconciliation
matches it against these observations, reconstructs the receipt, queues it for
spend detection and queues retrieval of the transaction.
[`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `transparent_address_observations`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L698),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent/observations.rs` § `reconcile_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent/observations.rs#L374)

So a receipt in a later block of the same recovery batch, at an address that
the batch adds, is recovered when its transaction involves the wallet in
another way. A transaction whose only involvement is that address leaves no
observation and is not found until the block is scanned again or the
transaction reaches the wallet by another route. This is derived from the
source.

[The sync engine](../architecture/sync-engine.md) describes the two paths.

## Ephemeral addresses and TEX payments

A TEX address is a pay-to-public-key-hash address in a different encoding.
[ZIP 320](https://zips.z.cash/zip-0320#specification) (Active) requires a sender
that pays a TEX address to spend only pay-to-public-key-hash or
pay-to-script-hash outputs in that transaction, and recommends that the
transaction pay only transparent outputs.

A transaction that spends only transparent funds can pay a TEX address
directly. A wallet that pays from shielded funds uses two transactions
([ZIP 320, "Design considerations for Senders"](https://zips.z.cash/zip-0320#design-considerations-for-senders)):

1. The first spends [shielded notes](../glossary.md#shielded-note) and pays one transparent output to an
   ephemeral address of the sending account.
2. The second spends that output and pays the TEX address.

The same section requires the wallet to recognize funds that the recipient
returns to the ephemeral address and to be able to spend them.

In the pinned code the two transactions are two steps of one
[transaction proposal](../glossary.md#transaction-proposal).

| Stage | Behaviour | Source |
|---|---|---|
| Proposal | A TEX recipient becomes a pay-to-public-key-hash output of the second step. The first step gains one ephemeral output. | [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `Address::Tex`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L1146) |
| Policy | Zallet requires a [privacy policy](../glossary.md#privacy-policy) that allows revealed recipients for a transparent or TEX recipient. | [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284) |
| Address | The builder reserves an available index of the ephemeral issue window. The reservation is committed in its own database transaction and survives a failed build. | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `build_proposed_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2649), [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `reserve_next_n_ephemeral_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2377) |
| Storage | All transactions of the proposal are stored in one call. | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `create_proposed_transactions`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2140) |
| Check | After storage Zallet verifies that each transparent output either is a requested payment, matched by address and amount, or derives from the account key at the path that the database records. An ephemeral output must pass the second test. Both stored transactions remain if the check fails. | [`zallet-core/src/components/json_rpc/payments.rs` § `check_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1440) |
| Broadcast | With `external.broadcast` enabled, the transactions are submitted in order and the call fails at the first submission error, after earlier ones may have reached the node. With it disabled, the call succeeds with both `txids` and `broadcast` `false`. | [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661) |

Which methods can pay a TEX address:

| Method | TEX recipient | Source |
|---|---|---|
| `z_sendmany` | Accepted. Documented as the method that performs both steps. | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L92) |
| `pczt_create` | Refused before [input selection](../glossary.md#input-selection) with RPC error code `-8` (`LegacyCode::InvalidParameter`) and a message that names the address (localization key `err-pczt-tex-recipient`): a [partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction) holds one transaction. | [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L86) |
| `z_sendfromaccount` | Builds through the same function as `pczt_create`, which refuses a proposal of more than one step with code `-8` (localization key `err-pczt-multi-step-proposal`). A shielded source therefore cannot pay a TEX address. | [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179) |
| `z_converttex` | Converts a pay-to-public-key-hash address to its TEX encoding. Refuses a pay-to-script-hash address. Pays nothing. | [`zallet-core/src/components/json_rpc/methods/convert_tex.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L26) |

Other properties of ephemeral addresses in Zallet:

- `signmessage` refuses to sign with a key of the ephemeral scope.
- The request generator of the wallet database asks for the history of each
  ephemeral address for which no stored transaction paying the address has an
  [expiry height](../glossary.md#expiry-height) above the wallet's chain tip. A paying transaction with expiry
  height 0 or unknown does not suppress the request, and an empty ephemeral
  address is requested on every pass. In a build with the feature
  `spend-index`, Zallet drops these requests without a notification; the
  comment in the code states that the block scan covers them. Without the
  feature, they go through the address path below. See
  [Spend detection](#spend-detection).
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3711)
- An address of the ephemeral scope uses the window of 10 above. A
  reservation that no stored transaction pays is released once the block at
  its expiry height is settled. If stored transactions pay the address, each
  must also be unmined, have a settled non-zero expiry height, and have been
  observed absent from the chain at a tip at or above that expiry. An address
  that received an output in a mined transaction is not issued again. See
  [Transaction construction](../architecture/transaction-construction.md).
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `select_addrs_to_reserve`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1062)
- Selection excludes an output at an ephemeral address whose transaction has
  wallet inputs (an intermediate output of the wallet's own payment), unless
  the output was observed unspent above that transaction's expiry height. An
  output at an ephemeral address that the wallet did not fund, such as a
  returned payment, is selectable.
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `excluding_wallet_internal_ephemeral_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2333)

[Fees and wallet policy](fees-and-policy.md) covers the privacy policy, and
[Transaction construction](../architecture/transaction-construction.md)
follows a payment through the stages above.

## Lifecycle of an output

![State machine of a transparent output in the wallet database. A receipt is recorded unmined or, when mined, enters an evaluation of its depth, coinbase maturity and known spender. The mined receipt states are confirming, immature coinbase and eligible for selection. A wallet or external spender makes the spend pending, mining it makes the output spent, and expiry or a rewind moves it back.](../diagrams/p7-utxo-lifecycle.svg)

*Figure P7-1. The states of one transparent output as the wallet database
represents it. The states are not an enumeration in the code. Each is the
result of a query over the row in `transparent_received_outputs`, the row of
its transaction and the rows in `transparent_received_output_spends`,
evaluated for a [target height](../glossary.md#target-height), a confirmations policy and a spend
purpose. Omits: [output locks](../glossary.md#locked-output); the exclusion of intermediate
ephemeral outputs; outputs worth no more than the
[marginal fee](../glossary.md#marginal-fee) and outputs of addresses imported without key
material, which selection skips; the expiry of an unmined receipt; the
re-evaluation of depth that a rewind causes for a receipt that stays mined.*

The number of [confirmations](../glossary.md#confirmation) that a selection requires
comes from the confirmations policy. An output is trusted when it is change of
the account that received it or its transaction is marked trusted, and
untrusted otherwise. A required depth of zero admits an unmined output whose
transaction is unexpired; Zallet uses it only for [shielding](../glossary.md#shielding) spends.
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `transparent_confirmations_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2267)
[Fees and wallet policy](fees-and-policy.md) gives the values and how
`minconf` overrides them.

"Unspent" has three meanings, one for each consumer:

| Consumer | An output counts as unspent when | Source |
|---|---|---|
| Selection and listing | No recorded spender is mined or unexpired at the target height. A spender with expiry height 0 never expires; one with unknown expiry counts as unexpired until its first observation height plus the default expiry delta. | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `spent_utxos_clause`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2112), [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161) |
| Block scan | No recorded spender is mined. An output with only an unmined spender stays watched. | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_unspent_outpoints`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L143) |
| Spend-search requests and watermark updates | No spend row exists at all, even for an expired spender. | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3711) |

When an unmined spending transaction passes its
[expiry height](../glossary.md#expiry-height), it stops excluding the output from
selection. The output is selectable again only if no other spender excludes it
and it still meets the other selection conditions.

A [wallet rewind](../glossary.md#wallet-rewind) to a height clears the mined height and
`tx_index` of every transaction above it. An output of such a transaction
returns to unmined, and a spend by such a transaction returns to pending.
`max_observed_unspent_height` above the rewind height is lowered to it, or
cleared when the receipt itself is no longer mined. A receipt that stays mined
has fewer confirmations at the new tip and can fall below a policy or maturity
threshold.
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804)

## Spend detection

A wallet must learn that one of its outputs was spent even when it did not
create the spending transaction: another wallet with the same seed may have
spent it. Zallet learns of such a spend from any full transaction that it
stores, because storing a transaction marks every wallet outpoint that the
transaction spends. The transactions come from:

| Route | Spend learned | Source |
|---|---|---|
| Block scan | A mined spend in a scanned block, of an output tracked at scan time | [`zcash_client_backend 0.26.0` `src/scanning.rs` § `find_transparent_spends`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L1123) |
| [Mempool](../glossary.md#mempool) stream, once the wallet has caught up | A pending spend, before it is mined, when the transaction involves the wallet | [`zallet-core/src/components/sync.rs` § `decrypt_and_store_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1089), [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `mark_notes_spent`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1427) |
| Enhancement of a transaction by ID | Any spend in the fetched transaction | [`zallet-core/src/components/sync.rs` § `Enhancement`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1382) |
| Spend-search requests to the [chain backend](../glossary.md#chain-backend) | A spend of a queued output that the other routes missed | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) |

Detection of a spend does not depend on whether the wallet would itself select
the output.

![Activity diagram with two independent entry points. The block scan matches the inputs of each block against the tracked outpoints and records matches or keeps unmatched outpoints. The data requests task, woken by a signal, generates requests; with spend-index it asks for the spend status of each queued outpoint and acts on the result, and drops address requests.](../diagrams/p7-spend-detection.svg)

*Figure P7-2. Detection of a spend of a tracked transparent output by the
block scan and by outpoint requests. Omits: the other kinds of transaction
data request; the mempool and enhancement routes; the address path, shown in
Figure P7-3; detection of shielded spends by [nullifier](../glossary.md#nullifier).*

### During the block scan

Before a scan, Zallet loads the identifiers of the outputs that have no mined
spender. The scan compares the outpoint of every input of every non-coinbase
transaction with that set, and `put_blocks` records the matches. The batch
path adds the outputs recognized in each block to the set before the next
block.
[`zcash_client_backend 0.26.0` `src/scanning.rs` § `find_transparent_spends`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L1123),
[`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399)

This finds every spend in a scanned block of an output that the wallet
already tracks. It does not find a spend in a block that was scanned before
the output became known, for example the output of an address imported later
or of an address that entered the window later. For that case `put_blocks`
keeps the unmatched outpoints of each block in a locator map, and storing a
receipt later links a spend found there without a backend lookup.

- A batch that extends the contiguous fully scanned range and is longer than
  `SPEND_MAP_RETENTION_BLOCKS` (100) blocks skips the blocks more than 100
  below its last block. Other batches keep every block.
- After each `put_blocks`, locators strictly below the [fully scanned height](../glossary.md#fully-scanned-height)
  minus `PRUNING_DEPTH` (100) are deleted.

[`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `spend_tracking_floor`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L1993),
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `prune_tracked_spends`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3661),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `put_transparent_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L4452)

### By request to the chain backend

The wallet database produces transaction data requests for the outputs in its
spend-search queue. It produces none while the wallet's chain tip is unknown.
Zallet's `data_requests` task services them against a
[chain view](../glossary.md#chain-view). The task waits on a signal that the other
sync tasks and the mempool stream raise, and regenerates the requests at each
wake.
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L1859),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `transaction_data_requests`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3711),
[`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)

The kind of request depends on the cargo feature `spend-index`, which selects
both the code in `zcash_client_sqlite` that generates requests and the methods
that the `ChainView` trait requires of a [chain backend](../glossary.md#chain-backend).

| | With `spend-index` | Without `spend-index` |
|---|---|---|
| Outputs covered | Each output in the spend-search queue with no spend row whose `max_observed_unspent_height` is unset or below the wallet's chain tip | The same, less outputs at ephemeral addresses and post-quantum outputs; an unmined receipt with no watermark only while its transaction's expiry height is above the tip |
| Request per covered output | `GetSpendingTx(outpoint)` | `TransactionsInvolvingAddress` for the address of the output. Several requests can name the same address. The range starts after `max_observed_unspent_height`, or at the receipt's mined height, or at the tip for an unmined receipt, and ends after at most the default expiry delta, capped at the tip. |
| Backend method | `ChainView::outpoint_spend_status`, then `get_transaction` for a spender | `ChainView::get_address_unspent_outpoints`; only after a mismatch, `ChainView::get_address_tx_ids` over the range and `get_transaction` for each ID |
| What the backend must index | Unspent outputs by outpoint, and the spending transaction by outpoint | Unspent outputs by address, and transactions by address |
| What the backend learns | An outpoint, and possibly a spending transaction ID | An address, and possibly a height range and transaction IDs |

[`zallet-core/src/components/chain.rs` § `ChainView::outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709),
[`zallet-core/src/components/chain.rs` § `ChainView::get_address_unspent_outpoints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L718),
[`zallet-core/src/components/chain.rs` § `ChainView::get_address_tx_ids`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L727),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `mined_address_history_request`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3889)

Both builds also generate the ephemeral address requests described
[above](#ephemeral-addresses-and-tex-payments).

Which builds use which:

| Package | Default features | Consequence |
|---|---|---|
| `zallet-core` | None | Built alone, it compiles the address path. |
| `zallet-zebra` | `spend-index`, forwarded to `zallet-core` and from there to `zcash_client_sqlite` | The [backend binary](../glossary.md#backend-binary) for [Zebra](../glossary.md#zebra) uses the outpoint path. |

[`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188),
[`backends/zebra/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L66)

The block scan and the `data_requests` task run in both the wallet build and
the merchant terminal build. The feature, not the build, selects the request
path.

The Zebra backend implements `outpoint_spend_status` and has no
implementation of the two address methods, so the shipped Zebra build does not
compile the address path. Test mocks implement the address methods, and a unit
test covers the range calculation (`address_request_bounds`); no test was
found that executes `service_address_request`.
[`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590),
[`zallet-core/src/components/chain.rs` § `get_address_unspent_outpoints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1020)
The comment on the feature in `zallet-core/Cargo.toml` names the request
`SpendsOfTransparentOutput`. The variant in the pinned crate is
`GetSpendingTx`.

### Spend status and the retry action

`SpendStatus` has three cases.
[`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873)
The Zebra backend answers from two sources. It first asks whether the outpoint
is in the set of unspent outputs of the [best chain](../glossary.md#best-chain). Presence
establishes that the output is currently unspent on the best chain. Absence
alone does not establish a spend: it also describes an output whose
transaction is not, or is no longer, in the best chain. Only on absence does
the backend ask the spend index for the spending transaction. The spend index
is built lazily, so it can lack an entry for an output that is already spent;
two misses yield `SpentSpenderUnknown`.
[`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590),
[`backends/zebra/src/chain/reader.rs` § `is_unspent`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L369),
[`backends/zebra/src/chain/reader.rs` § `spending_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/reader.rs#L383)

The decision table for one request, in the order of the code. "Next wake"
means that the request is generated again at the next wake if the output is
still queued and still qualifies.

| Build | Request | Lookup result | Action | Request generated again |
|---|---|---|---|---|
| `spend-index` | `GetSpendingTx` | `Ok(SpendStatus::Unspent)` | `notify_output_verified_unspent(outpoint, view_tip)`. The database caps the height at the wallet's chain tip, never lowers `max_observed_unspent_height`, and skips an output that has a spend row. | When the wallet's chain tip is above the stored height |
| `spend-index` | `GetSpendingTx` | `Ok(SpendStatus::SpentBy(txid))` | `get_transaction(txid)`. A returned transaction goes to `decrypt_and_store_transaction`, which records the spend with the transaction's mined height, if any. A missing transaction writes nothing. A chain error is returned from the task. | Not once the spend is recorded; otherwise at the next wake |
| `spend-index` | `GetSpendingTx` | `Ok(SpendStatus::SpentSpenderUnknown)` | None. A debug message is logged. | Next wake |
| `spend-index` | `GetSpendingTx` | `Err` from the status query | None. A warning is logged. | Next wake |
| `spend-index` | `TransactionsInvolvingAddress` | Not looked up | None. The request is dropped without a notification. | Every wake while the database generates it |
| No `spend-index` | `TransactionsInvolvingAddress` | Every selected wallet output at the address is in the chain's unspent set | `notify_address_checked(request, as_of_height)` | See below |
| No `spend-index` | `TransactionsInvolvingAddress` | A selected wallet output is missing from the chain's unspent set | `get_address_tx_ids(address, range)`; for each ID, `get_transaction` and, if returned, `decrypt_and_store_transaction`; a missing transaction is skipped; then `notify_address_checked` | See below |
| No `spend-index` | `TransactionsInvolvingAddress` | Error from any step | A warning is logged. Transactions stored before the error remain. The watermark is not advanced. | Next wake |

[`zallet-core/src/components/sync.rs` § `GetSpendingTx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1428),
[`zallet-core/src/components/sync.rs` § `service_address_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1281),
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `notify_output_verified_unspent`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2464),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `update_observed_unspent_height_for_outpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3470),
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `notify_address_checked`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3396)

![Activity diagram of the address path: the range is computed, the chain's unspent outpoints at the address are compared with the wallet's selected outputs, the history is fetched and stored only on a mismatch, and the final notification can fail or advance the watermarks of every output at the address that has no spend row.](../diagrams/p7-address-request.svg)

*Figure P7-3. Servicing of one `TransactionsInvolvingAddress` request in a
build without `spend-index`. Omits: post-quantum receivers, for which the
function returns at once.*

Points that the table does not carry:

- **`SpentSpenderUnknown` is not `Unspent`.** The case exists so that a spent
  output whose spender is not yet indexed stays in the queue. Treating it as
  unspent would raise `max_observed_unspent_height` for an output that may be
  spent. The code comment refers to issue 10806 of the Zebra repository.
- **"Next wake" has no timer of its own.** The task waits on a signal that the
  other sync tasks raise. See [The sync engine](../architecture/sync-engine.md).
- **Errors differ by path.** In the outpoint path, a status query error is
  logged, while a chain error from `get_transaction` in the `SpentBy` branch
  and any database error are returned from the task. In the address path,
  every error, chain or database, is logged.
- **The address comparison uses a selection query, not every tracked output.**
  It reads the wallet's outputs at the address through
  `get_spendable_transparent_outputs` with the minimum confirmations policy,
  the shielding purpose and no lock filter. That query still excludes outputs
  worth no more than the marginal fee, known immature coinbase outputs,
  intermediate ephemeral outputs and outputs of addresses imported without key
  material, so their absence from the chain does not trigger a history fetch.
  It includes unmined receipts, whose absence from the chain triggers one
  without a spend.
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_spendable_transparent_outputs_for_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2637)
- **The notification covers more than the comparison.** A successful
  `notify_address_checked` raises `max_observed_unspent_height` of every output
  at the address that has no spend row, capped at the wallet's chain tip,
  including outputs that the comparison excluded. This is derived from the
  source.
  [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `update_observed_unspent_heights`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3426)
- **The range of an address request is clamped, and the notification can
  fail.** The range is half-open. Its end is at most one past the tip of the
  chain view and at least its start, so a start beyond the view yields an empty
  range. `as_of_height` is the end minus one. For a request with an explicit
  end, which every spend-search request has, the database accepts only the
  requested end minus one and otherwise returns `NotificationMismatch`. A range
  clipped by a chain view behind the wallet's tip therefore ends in a logged
  error and a retry.
  [`zallet-core/src/components/sync.rs` § `address_request_bounds`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1257)

[The chain interface](../architecture/chain-interface.md) defines `ChainView`
and the Zebra backend.

## Coinbase maturity

A transparent output of a coinbase transaction carries two consensus
restrictions ([Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus);
[ZIP 213, "Specification"](https://zips.z.cash/zip-0213#specification), Final):

- It cannot be spent by a transaction in a block fewer than 100 blocks after
  the block that contains it.
- A transaction that spends it has no transparent outputs. Its value goes to
  shielded outputs, less the fee.

The constant is `COINBASE_MATURITY_BLOCKS`, 100.
[`zcash_protocol 0.12.1` `src/consensus.rs` § `COINBASE_MATURITY_BLOCKS`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L590)
ZIP 213 limits the maturity rule to transparent outputs; a shielded output of
a coinbase transaction is not subject to it.

| Layer | What it does | Source |
|---|---|---|
| Consensus | The node rejects a block that breaks either rule. | Protocol specification |
| Wallet database, address-based selection | The query used for selection by address and for `z_listunspent` excludes an output whose transaction has `tx_index` 0 and for which the [target height](../glossary.md#target-height) minus the mined height is below 100. | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `excluding_immature_coinbase_outputs`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2369), [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_spendable_transparent_outputs_for_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2637) |
| Wallet database, lookup by outpoint | `get_unspent_transparent_output` applies the maturity condition only to post-quantum outputs. A legacy coinbase output found by outpoint is not filtered by maturity there. | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `get_wallet_transparent_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2450) |
| Ordinary payments | The [spend policy](../glossary.md#spend-policy) that Zallet builds for a source excludes every transparent coinbase output that the wallet identifies as one. An output whose block position is unknown is treated as non-coinbase. | [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230) |
| `z_shieldcoinbase` | Selects only coinbase outputs and requires a shielded destination. The proposal has no [change output](../glossary.md#change-output). Maturity comes from the address-based query. | [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159), [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_shielding_coinbase`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1920) |
| `z_listunspent` | Reports `generated` for every transparent output, and `blockstomaturity` as `COINBASE_MATURITY_BLOCKS` minus the confirmations, not below 0, for a coinbase output. | [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `transparent_unspent_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L583) |

Consensus rejects a premature spend whichever wallet path selected it.

The wallet identifies a coinbase output by the position of its transaction in
the block, `tx_index` 0. How the position is known depends on how the
transaction was recorded:

| Record | `tx_index` | Source |
|---|---|---|
| Transaction found by the block scan | Its position in the block | [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359) |
| Full coinbase transaction stored by any path, for example enhancement, the mempool or migration | 0, inferred from the transaction | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `put_tx_data`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5827) |
| Full non-coinbase transaction stored outside the block scan | Unset; a mined height can be known without it | Same |
| Output reconstructed without the transaction, for example from address observations | Unset until the transaction is stored | [`zcash_client_sqlite 0.24.0` `src/wallet/transparent/observations.rs` § `reconcile_output`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent/observations.rs#L374) |
| Any transaction above a rewind height | Cleared with the mined height | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804) |

An unset `tx_index` is treated as non-coinbase by both the maturity condition
and the coinbase filter. A comment in the pinned crate notes the gap for
outputs learned without their transaction.

Two further statements are derived from the source:

- `z_listunspent` reads outputs through the address-based selection query.
  A known immature coinbase output is therefore not listed, and a listed
  coinbase output has `blockstomaturity` 0. A unit test covers the rendering
  of `generated` and `blockstomaturity`; no test of the end-to-end listing was
  found.
  [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `transparent_unspent_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L583)
- `z_shieldcoinbase` does not apply the confirmations set in the Zallet
  configuration. The pinned function sets the target height to the wallet's
  chain tip plus one, uses the trusted depth of the crate's default
  confirmations policy only to choose the anchor, and returns `SyncRequired`
  if either height is unavailable. Coinbase selection uses the minimum policy,
  so maturity is the only depth requirement.

[Transactions](transactions.md) covers coinbase transactions and [shielding](../glossary.md#shielding) in
general. The operator page
[JSON-RPC altered semantics](../../zcashd/json_rpc.md#z_listunspent) lists how
`z_listunspent` differs from `zcashd`.

## Signed messages

`signmessage` and `verifymessage` implement the message signature scheme of
Bitcoin with a Zcash prefix. It is an RPC representation only. No ZIP defines
it: [ZIP 322](https://zips.z.cash/zip-0322) is Reserved.

| Element | Value |
|---|---|
| Prefix | `MESSAGE_MAGIC`, the text `Zcash Signed Message:` followed by a line feed |
| Digest | Double SHA-256 of: length of the prefix, prefix, length of the message, message. Each length is a compact-size integer. |
| Signature | Recoverable signature over the digest on the curve secp256k1 |
| Encoding | 65 bytes in base64: one header byte, then the 64-byte compact signature |
| Header byte | 31 plus the recovery identifier, range 31 to 34, meaning a compressed public key |
| Verification | Recover the public key from the signature, derive its pay-to-public-key-hash address, compare with the given address |

[`zallet-core/src/components/json_rpc/methods/verify_message.rs` § `MESSAGE_MAGIC`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L18),
[`zallet-core/src/components/json_rpc/methods/verify_message.rs` § `message_hash`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L38),
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `sign_message_with_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L183)
The prefix equals that of `zcashd`.
[`zcashd` `src/main.cpp` § `strMessageMagic`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L145)

Which keys `signmessage` uses, in the order of the checks:

| Address | Result | Build condition |
|---|---|---|
| Does not decode as transparent | Error "Invalid Zcash address" | Wallet |
| Any pay-to-script-hash address, known or not, including imported scripts and ZIP 48 addresses | Error "Address does not refer to key" | Wallet |
| Pay-to-public-key-hash, not known to any account | Error "Unknown address" | Wallet |
| Derived, ephemeral scope | Error "Private key not available" | Wallet |
| Derived, external or internal scope, account without seed derivation metadata | Error "Private key not available" | Wallet |
| Derived, external or internal scope, account whose derivation has a [legacy address index](../glossary.md#legacy-sapling-child-account) | Error -4 "Account-level key derivation is not supported for legacy Sapling child accounts." | Wallet |
| Derived, external or internal scope, seed-derived account | The key is derived from the decrypted seed at the recorded scope and index. | Wallet |
| Imported public key with a stored private key | The standalone key is decrypted from the keystore. | Wallet, feature `transparent-key-import` |
| Imported public key without a stored private key, or address imported without key material | Error "Private key not available" | Wallet, feature `transparent-key-import` |

When a key is obtained, Zallet checks that it yields the address, returns
"Sign failed" otherwise, and signs.
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `get_transparent_secret_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L70)

`signmessage` has no check of the [keystore lock](../glossary.md#keystore-lock) of its
own. A locked keystore surfaces as an error from decryption. The handler is
meant to map it to the error that asks for `walletpassphrase`, but it compares
the error's full display text, which carries further lines, with "Wallet is
locked", so at the baseline the error is returned with
`LegacyCode::Database` (-20). See
[Operations and diagnosis](../architecture/operations-and-diagnosis.md).
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `map_wallet_locked_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L169)
[The keystore](../architecture/keystore.md) describes the lock.

`verifymessage` is available in every build and reads no wallet state.

| Input | Result |
|---|---|
| Address that does not decode as transparent | Error "Invalid address" |
| Pay-to-script-hash address | Error "Address does not refer to key" |
| Signature that is not base64 | Error "Malformed base64 encoding" |
| Signature not 65 bytes long | `false` |
| Header byte 27 to 30 (uncompressed key) | Error "Uncompressed key signatures are not supported." |
| Header byte outside 27 to 34 | `false` |
| Recovery fails | `false` |
| Recovered address differs | `false` |

[`zallet-core/src/components/json_rpc/methods/verify_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L61)

## Related address methods

| Method | Behaviour | Build | Source |
|---|---|---|---|
| `validateaddress` | Decodes a transparent address only. Returns `isvalid`, and for a valid address `address`, `scriptPubKey` and `isscript`. Reads no wallet state. | All | [`zallet-core/src/components/json_rpc/methods/validate_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/validate_address.rs#L40) |
| `decodescript` | Classifies a script as in [Script kinds](#script-kinds) and returns the pay-to-script-hash address of the script itself as `p2sh`. | All | [`zallet-core/src/components/json_rpc/methods/decode_script.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_script.rs#L60) |
| `z_listunspent` | Lists transparent outputs with the notes. The transparent rows come from the address-based selection query over the external and internal receivers of each account, and its imported receivers with feature `transparent-key-import`, so they exclude ephemeral receivers, known immature coinbase outputs and the other outputs that query filters. The `addresses` parameter restricts only the notes, not the transparent rows, and `include_watchonly` is ignored. There is no `listunspent`. | Wallet | [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L159) |

[The JSON-RPC interface](../architecture/json-rpc.md) covers registration by
build, and [JSON-RPC methods](../zcashd-gap/rpc.md) compares each method with
`zcashd`.

## Where Zallet implements this

| Concept | Location | Build |
|---|---|---|
| Map from transparent address to account, used by the scan | [`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134), [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238) | All |
| Servicing of spend requests | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) | All |
| Address path of spend detection | [`zallet-core/src/components/sync.rs` § `service_address_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1281) | All, without `spend-index` |
| Spend status type | [`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873) | `spend-index` |
| Spend status from Zebra | [`backends/zebra/src/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L590) | Zebra backend |
| Feature definition | [`zallet-core/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L188) | Not applicable |
| Spend policy for a transparent source, coinbase excluded | [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230) | Wallet |
| [Dust](../glossary.md#dust) floor for a transparent recipient | [`zallet-core/src/components/json_rpc/payments.rs` § `TRANSPARENT_DUST_THRESHOLD`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L94) | Wallet |
| Verification of transparent outputs of a built transaction | [`zallet-core/src/components/json_rpc/payments.rs` § `check_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1440) | Wallet |
| Shielding of coinbase outputs | [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159) | Wallet |
| Listing of unspent outputs | [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L159) | Wallet |
| Address generation and the gap limit error | [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `map_sqlite_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L262) | All; the check of the seed's backup applies in the wallet build |
| Listing of addresses by scope | [`zallet-core/src/components/json_rpc/methods/list_addresses.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_addresses.rs#L157) | All |
| Import of a public key or redeem script | [`zallet-core/src/components/json_rpc/methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42) | Wallet, `transparent-key-import` |
| Keys for imported addresses when sending | [`zallet-core/src/components/json_rpc/utils.rs` § `standalone_transparent_receivers`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L115) | Wallet, `transparent-key-import` |
| Message signing | [`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43) | Wallet |
| Message verification | [`zallet-core/src/components/json_rpc/methods/verify_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L61) | All |
| Script decoding | [`zallet-core/src/components/json_rpc/methods/decode_script.rs` § `script_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_script.rs#L75) | All |
| TEX conversion | [`zallet-core/src/components/json_rpc/methods/convert_tex.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L26) | All |
| Address validation | [`zallet-core/src/components/json_rpc/methods/validate_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/validate_address.rs#L40) | All |
| Tables for outputs and spends | [`zcash_client_sqlite 0.24.0` `src/wallet/db.rs` § `TABLE_TRANSPARENT_RECEIVED_OUTPUTS`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L920); see [Data model](../architecture/data-model.md) | Dependency |

The registration of the address methods is in the trait shared by both builds.
[`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123)
The dust floor in the table is treated in
[Fees and wallet policy](fees-and-policy.md).

## Open questions

- **The ephemeral scope index.** The value 2 is defined in `zcash_keys`. No
  ZIP read for this page, including ZIP 320 and ZIP 333, assigns it.
- **Recurring ephemeral address requests.** An empty ephemeral address is
  requested on every wake with a known tip. In a build with `spend-index` the
  requests are dropped; without it each costs an address lookup. Whether the
  `transparent_receiver_next_check_time` that the request carries is meant to
  throttle them is not recorded in Zallet.

## References

- [Protocol specification](../references.md#protocol-specification):
  Transparent Addresses; Transaction Consensus Rules; Changes to the Script
  System; Bitcoin Improvement Proposals.
- [ZIP 48](../references.md#zip-48) (Draft),
  [ZIP 213](../references.md#zip-213) (Final),
  [ZIP 320](../references.md#zip-320) (Active),
  [ZIP 322](../references.md#zip-322) (Reserved),
  [ZIP 333](../references.md#zip-333) (Draft).
- [BIP 44](../references.md#bip-44).
- [`zcash_address`](../references.md#zcash_address),
  [`zcash_transparent`](../references.md#zcash_transparent),
  [`zcash_script`](../references.md#zcash_script),
  [`zcash_keys`](../references.md#zcash_keys),
  [`zcash_client_backend`](../references.md#zcash_client_backend),
  [`zcash_client_sqlite`](../references.md#zcash_client_sqlite),
  [`zcash_protocol`](../references.md#zcash_protocol).
- [`zcashd`](../references.md#zcashd), for the message prefix.
