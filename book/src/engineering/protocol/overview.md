# Value pools and the wallet's view of the ledger

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes the Zcash ledger as a wallet sees it: the
[value pools](../glossary.md#value-pool) in which value is held, the consensus rules that
bound the value in each pool, and the directions in which value may move
between pools. After reading it, an engineer can state, for any pool, what
Zallet stores, what it reads from the [full node](../glossary.md#full-node), and which page
of this guide treats each topic in depth.

## Terminology

This page relies on these glossary entries:
[value pool](../glossary.md#value-pool),
[transparent pool](../glossary.md#transparent-pool),
[shielded pool](../glossary.md#shielded-pool),
[Sprout pool](../glossary.md#sprout-pool),
[Sapling pool](../glossary.md#sapling-pool),
[Orchard pool](../glossary.md#orchard-pool),
[Ironwood pool](../glossary.md#ironwood-pool),
[deferred pool](../glossary.md#deferred-pool),
[chain value pool balance](../glossary.md#chain-value-pool-balance),
[turnstile](../glossary.md#turnstile),
[value balance](../glossary.md#value-balance),
[unspent transaction output](../glossary.md#unspent-transaction-output),
[shielded note](../glossary.md#shielded-note),
[nullifier](../glossary.md#nullifier),
[note commitment tree](../glossary.md#note-commitment-tree),
[network upgrade](../glossary.md#network-upgrade) and
[Orchard protocol](../glossary.md#orchard-protocol).

The labels "consensus", "[relay policy](../glossary.md#relay-policy)" and "wallet policy" state who
applies a rule. Consensus rules govern what [full validators](../glossary.md#full-node) accept.
Relay policy governs what a node admits to its [mempool](../glossary.md#mempool) and forwards; it
can differ from what can be mined. Wallet policy governs what the wallet
constructs.
([Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus);
[ZIP 209, "Specification"](https://zips.z.cash/zip-0209#specification), Final.)

## Transparent and shielded value

A reader who knows Bitcoin knows the first half of the Zcash ledger. In the
transparent pool, value is held as unspent transaction outputs. A legacy
output carries an amount and a script, both public; a transaction spends it by
naming it and satisfying its script. Not every script pays an address: an
`OP_RETURN` output has no recipient, and Zallet recognizes only scripts that
encode a pay-to-public-key-hash or [pay-to-script-hash](../glossary.md#pay-to-script-hash-address)
address.
[`zcash_transparent 0.13.1` `src/address.rs` § `from_script_kind`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/address.rs#L135)
The NU8 design ([ZIP 273](https://zips.z.cash/zip-0273), Draft) adds transparent
coins for a [post-quantum receiver](../glossary.md#post-quantum-receiver), which carry a
commitment and no output script. Zallet refuses a payment routed to such a
[receiver](../glossary.md#receiver).
[`zallet-core/src/components/json_rpc/payments.rs` § `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L749)
[The transparent pool](transparent.md) covers this half.

The second half is shielded. In a shielded pool, value is held as shielded
notes. A shielded output publishes a
[note commitment](../glossary.md#note-commitment), which is appended to the note
commitment tree of the pool, together with the note encrypted to its
recipient. Spending a note publishes its nullifier, which is added to the
nullifier set of the pool.
([Note Plaintexts and Memo Fields](https://zips.z.cash/protocol/protocol.pdf#noteptconcept),
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions).)

For an ordinary shielded payment, an observer without viewing keys cannot read
the recipient or the value of an individual note, and cannot link a nullifier
to the commitment of the note it spends. Holders of viewing keys can read more;
[Keys and addresses](keys-and-addresses.md) gives the capability of each key.
The shielded outputs of a [coinbase transaction](../glossary.md#coinbase-transaction)
are an exception: from Heartwood, consensus requires them to decrypt with the
all-zero [outgoing viewing key](../glossary.md#outgoing-viewing-key), so anyone can recover
their value and recipient.
([Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus);
[ZIP 213, "Specification"](https://zips.z.cash/zip-0213#specification), Final.)

For a Sapling or Orchard-protocol spend of a note with nonzero value, a
[zero-knowledge proof](../glossary.md#zero-knowledge-proof) establishes that the note
commitment is in the tree at the stated [tree anchor](../glossary.md#tree-anchor) and that
the nullifier is derived correctly. A separate spend authorization signature,
made with key material derived from the [spending key](../glossary.md#spending-key),
authorizes the spend. A dummy spend of a zero-valued note needs no valid path
in the tree.
([Spend Descriptions](https://zips.z.cash/protocol/protocol.pdf#spenddesc),
[Action Descriptions](https://zips.z.cash/protocol/protocol.pdf#actiondesc),
[Spend Statement (Sapling)](https://zips.z.cash/protocol/protocol.pdf#spendstatement),
[Action Statement (Orchard)](https://zips.z.cash/protocol/protocol.pdf#actionstatement).)

Two consequences shape every wallet:

1. **Receipt is not visible by address.** Within its
   [scan ranges](../glossary.md#scan-range), Zallet tries each output of the Sapling,
   Orchard and Ironwood parts of the blocks it scans against the corresponding
   [scanning keys](../glossary.md#scanning-keys) ([trial decryption](../glossary.md#trial-decryption)).
   It does not scan Sprout outputs. ZIP 326 (Draft) specifies scan ranges that
   depend on the pool, the [wallet birthday](../glossary.md#wallet-birthday) and the [key scope](../glossary.md#key-scope).
   ([`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `process_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L201);
   [ZIP 326, "Scan ranges"](https://zips.z.cash/zip-0326#scan-ranges), Draft.)
2. **Spending needs history.** A spend of a real note needs a
   [witness](../glossary.md#witness): a path from the note commitment to a valid anchor.
   Consensus accepts the final root of a qualifying earlier block (and, for
   Sprout, certain interstitial roots); choosing a recent one is wallet
   policy. Zallet maintains part of each tree locally to produce witnesses,
   and selects anchors under its [confirmations policy](../glossary.md#confirmations-policy).
   ([Spend Transfers, Output Transfers, and their Descriptions](https://zips.z.cash/protocol/protocol.pdf#spendsandoutputs);
   [ZIP 315](https://zips.z.cash/zip-0315), Draft.)

[Notes, nullifiers and commitment trees](notes-and-trees.md) treats both.

One transaction can touch several pools. Public data gives the net change of
each pool that the transaction touches: `vpub_old` and `vpub_new` of each
JoinSplit description for Sprout, the value balance fields of the Sapling,
Orchard and Ironwood parts in versions 4 to 6, and the value-pool delta map in
version 7 ([ZIP 248](https://zips.z.cash/zip-0248), Draft). In an ordinary
non-coinbase transaction before version 7, the transparent inputs and the
withdrawals from shielded pools cover the transparent outputs, the deposits
into shielded pools and the fee. A coinbase transaction has further sources
and obligations (see [The deferred pool](#the-deferred-pool)). A version 7
transaction can also remove value from circulation through its [Network
Sustainability Mechanism](../glossary.md#network-sustainability-mechanism) entry
([ZIP 233](https://zips.z.cash/zip-0233#specification), Draft). Value therefore
moves between pools only through the balance of a transaction. When value
crosses between exactly two pools, the amount that crosses is public; with
several sources and destinations, each pool's net change is public, but the
allocation from each source to each recipient is not.
([Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions);
[JoinSplit Transfers and Descriptions](https://zips.z.cash/protocol/protocol.pdf#joinsplit).)

## The value pools

Through NU7, the issued supply is the sum of six chain value pool balances.
The NU8 rules that the pinned crates implement add a seventh, the [Future Dev
and Legal Defense Fund Lockbox](../glossary.md#future-dev-and-legal-defense-fund-lockbox)
([ZIP 280](https://zips.z.cash/zip-0280#specification) and
[ZIP 1018](https://zips.z.cash/zip-1018#specification), both Draft). Five
pools can hold value addressed to keys; Zallet tracks four of them. Heights are
for [Mainnet](../glossary.md#zcash-network); [Network upgrades](network-upgrades.md)
gives the Testnet heights and the status of each upgrade.

| Pool | Value held as | Introduced | Zallet support at the baseline |
|---|---|---|---|
| Transparent | Unspent transaction outputs | Genesis | Receives, lists and spends. See [The transparent pool](transparent.md). |
| Sprout | Notes created by JoinSplit descriptions | Genesis | None. No Sprout key, note or tree is stored. |
| Sapling | Notes created by Output descriptions | Sapling, height 419,200 | Receives, lists and spends. Deposits from other pools are refused from NU8. |
| Orchard | Notes created by [Orchard actions](../glossary.md#orchard-action) | NU5, height 1,687,104 | Receives, lists and spends. No new value enters from NU6.3. |
| Ironwood | Notes created by Orchard actions, in a second state | NU6.3, height 3,428,143 | Receives, lists and spends. Destination of payments to Orchard [receivers](../glossary.md#receiver) from NU6.3. |
| Deferred | A balance only | NU6, height 2,726,400 | Not applicable. No wallet holds value in it. |
| Future Dev and Legal Defense Fund Lockbox | A balance only | NU8, height 3,685,000 (ZIP 1018, Draft) | Not applicable. No wallet holds value in it. |

Sources for the heights:
[`zcash_protocol 0.12.1` `src/consensus.rs` § `MainNetwork::activation_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L371).
Sources for the pool definitions:
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances);
[ZIP 229, "Terminology"](https://zips.z.cash/zip-0229#terminology) (Final);
[ZIP 1018, "The Future Dev and Legal Defense Fund Lockbox"](https://zips.z.cash/zip-1018#the-future-dev-and-legal-defense-fund-lockbox) (Draft).

The pinned crates model the pools that a wallet can hold value in as
`PoolType::Transparent` and `PoolType::Shielded(ShieldedPool)`, where
`ShieldedPool` is `Sapling`, `Orchard` or `Ironwood`. There is no Sprout
variant and no lockbox variant.
[`zcash_protocol 0.12.1` `src/lib.rs` § `ShieldedPool`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L72),
[`zcash_protocol 0.12.1` `src/lib.rs` § `PoolType`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L86).
Zallet's own enumeration of pools with a tree, `TreePool`, has the same three
shielded variants and records the upgrade that activates each.
[`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563)

### Zallet and Sprout

Zallet has no Sprout wallet pool:

- No type in the pinned wallet crates (`zcash_client_backend`,
  `zcash_client_sqlite`, `zcash_keys`) represents a Sprout note or key. The
  import dependency `zewif-zcashd` does: it parses the Sprout spending keys
  and note data of a [zcashd](../glossary.md#zcashd) wallet.
  [`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `SproutSpendingKey`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L727)
- The key sink of the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration)
  counts the Sprout spending keys it receives and stores none of them.
  [`zallet-core/src/components/keystore/zewif.rs` § `store_sprout_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L224)
- The decoded JSON of the transaction decoding methods omits the structured
  JoinSplit fields. The code that would render them is compiled only under
  `cfg(zallet_unimplemented)`, which no build sets. The serialized transaction
  hex, which `getrawtransaction` also returns in verbose mode, still contains
  the JoinSplit descriptions.
  [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `tx_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L643)

NU7 (Mainnet height 3,543,405) accepts only
[transaction versions](../glossary.md#transaction-version) 5 and 6; the NU8 rules also
accept version 7. None of the three can carry a JoinSplit description, so from
NU7 Sprout value can no longer be spent on chain. The remaining Sprout balance
stays part of the issued supply.
([ZIP 2003, "Specification"](https://zips.z.cash/zip-2003#specification), Final;
[ZIP 280, "Backward compatibility"](https://zips.z.cash/zip-0280#backward-compatibility), Draft;
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `valid_in_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L320).)

## Chain value pool balances and turnstiles

For each pool, consensus computes a chain value pool balance: the total value
in that pool after the last block of the chain.

| Pool | Chain value pool balance |
|---|---|
| Transparent | Sum of the values of all unspent transparent outputs |
| Sprout | Sum of `vpub_old` minus sum of `vpub_new` over all JoinSplit descriptions |
| Sapling | Negation of the sum of `valueBalanceSapling` over all transactions |
| Orchard | Negation of the sum of `valueBalanceOrchard` over all transactions |
| Ironwood | Negation of the sum of `valueBalanceIronwood` over all transactions |
| Deferred | Sum of the deferred [funding-stream](../glossary.md#funding-stream) amounts (`totalDeferredOutput`) minus the disbursed amounts (`totalDeferredInput`) |
| Future Dev and Legal Defense Fund Lockbox | Sum of the funding-stream amounts paid to `FDLDF_POOL` (ZIP 1018, Draft); no disbursement is defined |

Sources: [Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances);
[ZIP 1018, "The Future Dev and Legal Defense Fund Lockbox"](https://zips.z.cash/zip-1018#the-future-dev-and-legal-defense-fund-lockbox) (Draft).

Two consensus rules apply to these balances
([ZIP 209, "Specification"](https://zips.z.cash/zip-0209#specification), Final;
ZIP 1018 adds the seventh balance to them):

- A block that would make any chain value pool balance negative is invalid.
- A block that would make their sum, the issued supply, exceed `MAX_MONEY`
  (21,000,000 [ZEC](../glossary.md#zec)) is invalid.

The first rule is the basic turnstile. It bounds what can leave a pool by what
entered it. If a flaw in one [shielded protocol](../glossary.md#shielded-protocol) allowed value to be created
inside its pool, the counterfeit value could not leave the pool beyond the
amount that honest users had put in. The cost of the rule is that the net
movement between pools is public.

A stricter turnstile closes a pool to deposits. The next section lists the
pools to which one applies.

Both rules are enforced by full validators. Zallet does not compute any chain
value pool balance. A wallet's balance in a pool is a different quantity: the
value of the outputs attributed to the accounts the wallet tracks. Viewing
authority suffices to track shielded funds, as in a
[view-only account](../glossary.md#view-only-account); spend authority,
[confirmations](../glossary.md#confirmation) and wallet policy decide which of those funds
can be spent.
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `ironwood`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L83)

### The deferred pool

The deferred pool is a balance with no outputs. From NU6, while a
[funding stream](../glossary.md#funding-stream) whose recipient is `DEFERRED_POOL` is
active, its prescribed share of each block subsidy is credited to the deferred
pool. That share is issued and counts in the issued supply. It enters the
output-value accounting of the coinbase transaction as `totalDeferredOutput`
without creating a transparent output or a note; from NU6 the total output
value of a coinbase transaction equals its total input value. The balance
changes by deposits minus disbursements.
([ZIP 2001, "Specification"](https://zips.z.cash/zip-2001#specification), Final;
[Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus);
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances).)

Value in the deferred pool has no address, no key, no output and no note.
Nothing exists for a wallet to scan for, to hold or to spend. Value leaves the
pool only when a consensus rule names the amount and the recipients. The one
such rule to date is the single disbursement at NU6.1 activation: the coinbase
transaction of the [activation block](../glossary.md#activation-height) pays the whole
balance as ten equal [multisignature](../glossary.md#redeem-script) outputs to one
[P2SH](../glossary.md#pay-to-script-hash-address) address. These are coinbase outputs, so
their first spend is subject to [coinbase maturity](../glossary.md#coinbase-maturity) and
to the rule that a transaction spending coinbase outputs has no transparent
outputs.
([ZIP 271, "Specification"](https://zips.z.cash/zip-0271#specification), Final;
[Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus).)

The Future Dev and Legal Defense Fund Lockbox of ZIP 1018 (Draft) receives the
funding stream paid to `FDLDF_POOL` in the same way, into a separate balance.
ZIP 1018 defines no disbursement from it.

The pinned transaction types expose the lockbox deposits of a version 7
coinbase transaction, and Zallet's transaction decoding prints them as
`lockboxDeposits`, each with its `lockboxId`: 0 for the deferred pool, 1 for
the Future Dev and Legal Defense Fund Lockbox. That is a rendering of chain
data, not wallet state.
[`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `Coinbase::encode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L764),
[`zcash_primitives 0.32.1` `src/transaction/zip248.rs` § `LockboxId`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/zip248.rs#L994)

## Permitted value flows

![State diagram with one state for each value pool, including the deferred pool and the Future Dev and Legal Defense Fund Lockbox, a source state for block subsidy and miner-available fees, and a central state for the value pool of one transaction. Arrows show deposits into and withdrawals from each pool, labelled with the network upgrades that bound them, the Orchard suspension and the proposal that sets each limit.](../diagrams/p1-value-flows.svg)

*Figure P1-1. Where value can be held, and the moves that consensus permits.
Every move between pools passes through the balance of one transaction. A
guard in brackets gives the period in which the move is valid and the proposal
that sets the limit. Omits: the rules on which pools a coinbase transaction
may pay, given in the table below; wallet policy, given in the rows of the
table labelled "Wallet policy" (Zallet also builds no Sprout transfer); fees;
the Network Sustainability Mechanism balance, which is outside the issued
supply.*

| Rule | Label | Authority and status | In force from | Where enforced for Zallet |
|---|---|---|---|---|
| No chain value pool balance is negative | Consensus | [ZIP 209](https://zips.z.cash/zip-0209#specification) (Final) | Not tied to an upgrade | Node |
| `vpub_old` of every JoinSplit description is zero: no value enters Sprout | Consensus | [ZIP 211](https://zips.z.cash/zip-0211#specification) (Final) | Canopy, 1,046,400 | Node. Zallet builds no Sprout transfer. |
| Version 4 transactions are invalid: no value leaves Sprout | Consensus | [ZIP 2003](https://zips.z.cash/zip-2003#specification) (Final) | NU7, 3,543,405 | Node |
| No transaction contains an Orchard action: Orchard temporarily closed in both directions | Consensus | [ZIP 257](https://zips.z.cash/zip-0257#orchard-temporary-vulnerability-mitigation) (Final) | Mainnet 3,363,426 until NU6.2 (3,364,600) | Node |
| `valueBalanceOrchard` is nonnegative: no value enters Orchard | Consensus | [ZIP 2006](https://zips.z.cash/zip-2006#consensus-rules) (Final) | NU6.3, 3,428,143 | Node, and the pinned proposal code |
| An Orchard-pool action sends its output to the receiver of the note it spends | Consensus | [ZIP 2006](https://zips.z.cash/zip-2006#consensus-rules) (Final) | NU6.3 | Node, and the pinned `orchard` crate |
| A payment to an Orchard receiver is made in the Ironwood pool | Wallet policy | [ZIP 326](https://zips.z.cash/zip-0326#restrictions-on-sending) (Draft) | NU6.3 | `zcash_client_backend` proposal code |
| The Sapling value balance is nonnegative: no value enters Sapling | Consensus | [ZIP 219](https://zips.z.cash/zip-0219#consensus-rules) (Draft) | NU8, 3,685,000 ([ZIP 280](https://zips.z.cash/zip-0280), Draft) | Node, and the pinned transaction builder |
| No transaction has a Sapling output together with an input from outside Sapling | Wallet policy | [ZIP 219](https://zips.z.cash/zip-0219#requirements-for-wallets-and-node-software) (Draft) | NU8 | `check_sapling_pool_deposit` |
| A transparent coinbase output created at height h can first be spent at h + 100, and only in a transaction with no transparent output; the genesis coinbase output cannot be spent | Consensus | [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus); [ZIP 213](https://zips.z.cash/zip-0213#specification) (Final) | Genesis; amended at Heartwood | Node, the [wallet database](../glossary.md#wallet-database) query and `z_shieldcoinbase` |
| A coinbase transaction may pay Sapling outputs | Consensus | [ZIP 213](https://zips.z.cash/zip-0213#specification) (Final); ended by ZIP 219 (Draft) | Heartwood until NU8 | Node |
| A coinbase transaction may pay Orchard outputs | Consensus | [ZIP 213](https://zips.z.cash/zip-0213#specification) (Final) | NU5 until NU6.3, except Mainnet 3,363,426 to 3,364,599 ([ZIP 257](https://zips.z.cash/zip-0257), Final) | Node |
| A coinbase transaction may pay Ironwood outputs | Consensus | [ZIP 213](https://zips.z.cash/zip-0213#specification) (Final) | NU6.3 | Node |

Notes on the table:

- **Orchard.** The proposal code in the pinned `zcash_client_backend` maps a
  payment to a [unified address](../glossary.md#unified-address) with an Orchard receiver
  to `PoolType::IRONWOOD` when NU6.3 is active at the
  [target height](../glossary.md#target-height), and to `PoolType::ORCHARD` before.
  Zallet does not make this choice itself.
  [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ironwood_active_at`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L178)
- **Change.** A send whose [spend policy](../glossary.md#spend-policy) can spend transparent funds may return
  transparent change; otherwise change is shielded.
  [`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271)
  For shielded change in a transaction with no shielded flows, Zallet names
  Orchard as the fallback pool. The pinned change strategy sends change bound
  for Orchard to Ironwood once NU6.3 is active at the target height, unless the
  transaction spends Orchard notes worth more than the upper bound of the
  change.
  [`zallet-core/src/components/json_rpc/payments.rs` § `fallback_change_pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L382),
  [`zcash_client_backend 0.26.0` `src/fees/common.rs` § `select_change_pool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L188)
- **Sapling.** ZIP 219 and the deployment of NU8 are drafts. The NU8 heights
  are nevertheless present in the pinned `zcash_protocol`. Three checks apply
  once NU8 is active at the target height. Full validators apply the
  consensus rule. The pinned transaction builder refuses a negative Sapling
  value balance during construction.
  [`zcash_primitives 0.32.1` `src/transaction/builder.rs` § `check_sapling_pool_deposit`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/builder.rs#L1583)
  Before building, Zallet applies the stricter wallet rule to each step of a
  [transaction proposal](../glossary.md#transaction-proposal). The check looks at the shape
  of each step, not at values: a zero-valued Sapling payment or [change output](../glossary.md#change-output)
  counts.
  [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861)
- **Transparent.** No rule closes the transparent pool. A proposal to do so
  exists only as an unnumbered draft in the ZIPs repository, and no pinned
  code refers to it.
- **Label of the Sapling wallet rule.** Consensus would accept a transaction
  whose Sapling spends cover its Sapling outputs even if it also spends from
  another pool. The wallet rule refuses it.

[Fees and wallet policy](fees-and-policy.md) covers the other wallet rules
that decide which pools a payment may draw on and reveal.

## Ironwood and Orchard

Ironwood is not a third shielded protocol. It is a second pool of the Orchard
protocol. ([ZIP 229, "Abstract"](https://zips.z.cash/zip-0229#abstract), Final.)

| Aspect | Orchard pool | Ironwood pool |
|---|---|---|
| Keys | Orchard keys | The same Orchard keys |
| Address | Orchard receiver of a unified address | The same receiver. No Ironwood receiver type exists. |
| Transfer encoding | Orchard action | Orchard action |
| Note commitment tree, tree anchor | Its own | Its own |
| Nullifier set | Its own | Its own |
| Chain value pool balance | Its own | Its own |
| [Note plaintext](../glossary.md#note-plaintext) version | Lead byte `0x02` | Lead byte `0x03`, with [quantum recoverability](../glossary.md#quantum-recoverability) |
| Transaction field | Orchard part, versions 5 and later | Ironwood part, versions 6 and later |
| Deposits from NU6.3 | Forbidden | Permitted |
| Payment to another party from NU6.3 | Forbidden by the same-receiver rule | Permitted |

Sources: [ZIP 229, "Terminology"](https://zips.z.cash/zip-0229#terminology) and
["Separate state"](https://zips.z.cash/zip-0229#separate-state) (Final);
[ZIP 2005, "Abstract"](https://zips.z.cash/zip-2005#abstract) (Final);
[ZIP 2006, "Consensus rules"](https://zips.z.cash/zip-2006#consensus-rules) (Final).

The consequences for a wallet, and the pinned code that carries them:

- **One receiver, two pools.** The same Orchard receiver identifies notes in
  both pools: an address can receive in the Ironwood pool exactly when it has
  an Orchard receiver.
  [`zcash_keys 0.18.1` `src/address.rs` § `Address::can_receive_as`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/address.rs#L1025)
  From NU6.3 a sender that knows only the address can pay it only in the
  Ironwood pool, because the same-receiver rule ties the output of each
  Orchard-pool action to the receiver of the note it spends. The holder of the
  spending key can still rebalance its own Orchard notes.
  ([ZIP 2006, "Consensus rules"](https://zips.z.cash/zip-2006#consensus-rules), Final;
  [ZIP 326, "Restrictions on sending"](https://zips.z.cash/zip-0326#restrictions-on-sending), Draft.)
- **Two scans with one key.** The scanner builds separate Orchard and Ironwood
  scanning keys from the same Orchard [full viewing key](../glossary.md#full-viewing-key).
  The two pools use different note encryption domains, so each shielded
  output is tried only in the domain of the part of the transaction it is in.
  [`zcash_client_backend 0.26.0` `src/scanning.rs` § `ScanningKeys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L275),
  [`orchard 0.17.0` `src/note_encryption.rs` § `IronwoodDomain`](https://docs.rs/crate/orchard/0.17.0/source/src/note_encryption.rs#L219)
- **One note type, tagged.** A wallet note is `Note::Sapling` or
  `Note::Orchard { note, pool }`, where `pool` is `orchard::ValuePool::Orchard`
  or `Ironwood`.
  [`zcash_client_backend 0.26.0` `src/wallet.rs` § `Note`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/wallet.rs#L1344),
  [`orchard 0.17.0` `src/lib.rs` § `ValuePool`](https://docs.rs/crate/orchard/0.17.0/source/src/lib.rs#L168)
- **Storage.** Each pool has its own received-note table and its own tree
  [shard](../glossary.md#shard) tables; the nullifier of a received note is stored with the
  note. The table of nullifiers seen in out-of-order scanning,
  `nullifier_map`, is shared and distinguishes pools by its `spend_pool`
  column; sent outputs share `sent_notes`, distinguished by `output_pool`. See
  [Data model](../architecture/data-model.md).
  [`zcash_client_sqlite 0.24.0` `src/wallet/db.rs` § `TABLE_NULLIFIER_MAP`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L1384)
- **Separate reporting.** Zallet reports an `ironwood` balance and note count
  next to `orchard`.
  [`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `ironwood`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L83)
- **One source name for spending.** A source address with an Orchard receiver
  permits selection from the Orchard pool and the Ironwood pool, and from the
  Sapling pool if the address also has a Sapling receiver. The [input selector](../glossary.md#input-selection)
  chooses the actual inputs.
  [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230)

Value held in the Orchard pool stays spendable: it can be withdrawn to the
Ironwood pool or to the transparent pool. Each such
[pool crossing](../glossary.md#pool-crossing) makes its net pool changes public.
[Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration) is the
procedure that ZIP 318 (Draft) specifies to move a balance across with less
leakage. Zallet at the baseline does not invoke the migration planner or
scheduler: a search of `zallet-core/src`, `zallet/src` and `backends` finds no
reference to the migration interfaces of the pinned crates. Ordinary sends
still go through the pinned `propose_transfer`, which first attempts a ZIP 318
canonical crossing for an eligible single payment of a canonical denomination
across the Orchard turnstile, and falls back to an ordinary proposal; see
[Transaction construction](../architecture/transaction-construction.md#the-transaction-proposal).
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_transfer`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L883)
These statements are derived from the source at the baseline.

## What a full-node wallet tracks for each pool

A wallet attached to a full node reads whole blocks and discovers its shielded
receipts and spends locally. Its [chain backend](../glossary.md#chain-backend) must also supply, for each of
the three shielded pools that Zallet supports, the tree
[frontier](../glossary.md#frontier) at a given height and the completed
[subtree roots](../glossary.md#subtree-root); the [Zebra](../glossary.md#zebra) backend serves both from the
node's stored tree data. The table lists what Zallet needs for each pool from
mined data. At the tip, Zallet also scans the mempool transactions that the
backend streams and records relevant activity as unmined; see
[The sync engine](../architecture/sync-engine.md#mempool).
[`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320),
[`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)

| Need | Transparent | Sapling | Orchard and Ironwood |
|---|---|---|---|
| Detect a receipt | Compare the address encoded by each recognized legacy output script with the wallet's [transparent addresses](../glossary.md#transparent-address), which grow under a [gap limit](../glossary.md#gap-limit) | Trial decryption with the [incoming viewing key](../glossary.md#incoming-viewing-key) | The same, once for each pool |
| Detect a spend | Compare each input's [outpoint](../glossary.md#outpoint) with the tracked outputs | Compare each nullifier with the nullifiers of tracked notes | The same, once for each pool |
| Compute the identifier of a spend | The outpoint is known at receipt | Given the note, the nullifier needs the `NullifierDerivingKey` of the full viewing key and the [note position](../glossary.md#note-position); an incoming viewing key alone yields none | Given the note, the nullifier needs the Orchard full viewing key, not the position |
| Prove the right to spend | Data that satisfies the referenced output's script, normally a signature | For a nonzero note, a witness to a valid anchor, a proof and a spend authorization signature | The same |
| State kept for spending | The unspent outputs | Notes, and the part of the note commitment tree that covers them, with [tree checkpoints](../glossary.md#tree-checkpoint) | The same, with one tree for each pool |
| Read from the node | Blocks. For a spend the scan missed: with feature `spend-index`, the node's UTXO set decides spentness and the [spend index](../glossary.md#spend-index) names the spender; without it, the address's unspent outputs are compared and [address history](../glossary.md#address-history) finds the spender. An unresolved spender is retried | Blocks, the tree frontier at the block before a [scan range](../glossary.md#scan-range), and the completed subtree roots | The same, once for each pool |
| Extra rule on spending | [Coinbase maturity](../glossary.md#coinbase-maturity) | From NU8, no deposit | Orchard: from NU6.3, no deposit and no payment to another party |

Zallet tracks nothing for the Sprout pool, the deferred pool or the Future Dev
and Legal Defense Fund Lockbox.

Evidence in the pinned code and in Zallet:

- Zallet first batch-decrypts the shielded outputs of each block in the
  [batch decryptor](../glossary.md#batch-decryptor). One call of `full::scan_block` per
  block then combines those results with transparent receipt and spend
  detection. It takes the scanning keys, the identifiers of the tracked
  unspent outputs and notes, and a lookup from legacy transparent address to
  [wallet account](../glossary.md#wallet-account).
  [`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399),
  [`zcash_client_backend 0.26.0` `src/scanning.rs` § `SpendIdentifiers`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L641),
  [`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134)
- The scan of a range that starts at height h reads the chain state at h − 1,
  which carries one frontier for each of Sapling, Orchard and Ironwood.
  [`zallet-core/src/components/sync/steps.rs` § `collect_block_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L112),
  [`zcash_client_backend 0.26.0` `src/data_api/chain.rs` § `ChainState`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/chain.rs#L506)
- At initialization, Zallet fetches and writes the subtree roots of Sapling,
  then Orchard, then Ironwood, each from index 0. Each pool's write is its own
  database transaction. An error stops initialization; the next
  initialization fetches every list from index 0 again. See
  [The sync engine](../architecture/sync-engine.md#initialization).
  [`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30),
  [`zallet-core/src/components/chain.rs` § `Chain::get_ironwood_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L179)
- `empty_tree_is_legitimate` allows an absent tree to be read as empty only
  when the pool is not active at the height, including when its upgrade is not
  scheduled. The Zebra backend applies it only to a finalized height. A
  missing tree at a non-finalized height is reported as `ViewExpired`; a
  missing tree at a finalized height at or after activation is reported as
  `Unavailable`. The sync engine re-pins the [chain view](../glossary.md#chain-view) and retries both. A
  tree that is present and empty is valid.
  [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610),
  [`backends/zebra/src/chain.rs` § `pinned_finalized`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L339),
  [`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483)
- Where the wallet database stores a pool code, the codes are 0 transparent,
  2 Sapling, 3 Orchard and 4 Ironwood. Received notes are instead stored in
  pool-specific tables.
  [`zcash_client_sqlite 0.24.0` `src/wallet/encoding.rs` § `pool_code`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/encoding.rs#L33)
- With feature `spend-index`, the chain view reports whether a transparent
  output is spent from the node's UTXO set, and reports a spent output whose
  spender it cannot resolve as `SpentSpenderUnknown`, which stays queued. The
  Zebra backend package enables the feature by default.
  [`zallet-core/src/components/chain.rs` § `outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709),
  [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347),
  [`zallet-core/src/components/sync.rs` § `service_address_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1281)

Both the [wallet build](../glossary.md#wallet-build) and the
[merchant terminal build](../glossary.md#merchant-terminal-build) compile and run the sync
engine: both scan blocks, fetch subtree roots and maintain wallet state.
Startup opens the database, builds the decryptor and calls `WalletSync::spawn`
in both builds. The wallet build adds the [keystore](../glossary.md#keystore) and particular
[JSON-RPC](../glossary.md#json-rpc) methods, including the balance and spending methods. See
[Building blocks](../architecture/building-blocks.md) and
[The sync engine](../architecture/sync-engine.md#overview).
[`zallet-core/src/components.rs` § `sync`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L13),
[`zallet-core/src/components.rs` § `keystore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components.rs#L17),
[`zallet-core/src/commands/start.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L208)

## Concept model

![Class diagram relating value pool, transparent pool, shielded pool, funding lockbox, transaction, pool transfer bundle, transparent output, shielded note, note commitment tree, nullifier set, the three levels of shielded key, shielded receiver and transparent address.](../diagrams/p1-concepts.svg)

*Figure P1-2. The protocol concepts that a wallet handles and the relations
between them. The figure shows the transfer bundles of the transparent and
shielded pools; a transaction contains at most one for each pool. A version 7
transaction also has accounting bundles (coinbase, fee, Network
Sustainability Mechanism) and holds at most one entry for each bundle type in
each map ([ZIP 248](https://zips.z.cash/zip-0248), Draft). A transfer bundle can have
zero net effect on its pool, and a shielded bundle can be output-only.
Attributes marked "/" are derived. The figure shows selected multiplicities.
Omits: the Sprout pool; the split of keys by key scope; the outgoing viewing
key; transparent key derivation; unified encodings; tree shards and
checkpoints.*

## Where each topic continues

| Topic | Page |
|---|---|
| Seeds, derivation, the capability of each key, unified addresses, the address types of each pool | [Keys and addresses](keys-and-addresses.md) |
| Notes, commitments, nullifiers, trial decryption, trees, anchors, witnesses, shards, checkpoints | [Notes, nullifiers and commitment trees](notes-and-trees.md) |
| Transaction versions and bundles, identifiers, signatures, expiry, coinbase, [memos](../glossary.md#memo) | [Transactions](transactions.md) |
| Fees, [dust](../glossary.md#dust), confirmations, change, the [privacy policy](../glossary.md#privacy-policy), pool deposit rules | [Fees and wallet policy](fees-and-policy.md) |
| The upgrade mechanism, the table of upgrades, the node compatibility check | [Network upgrades](network-upgrades.md) |
| Transparent outputs, scripts, the gap limit, spend detection, coinbase maturity, [signed messages](../glossary.md#signed-message) | [The transparent pool](transparent.md) |
| How Zallet reads the chain | [The chain interface](../architecture/chain-interface.md) |
| How Zallet scans and keeps trees current | [The sync engine](../architecture/sync-engine.md) |
| What Zallet stores | [Data model](../architecture/data-model.md) |
| How Zallet builds a payment | [Transaction construction](../architecture/transaction-construction.md) |

The operator pages [Accounts and keys](../../concepts/accounts.md) and
[Notes, confirmations, and fees](../../concepts/notes.md) describe the same
ground from the point of view of a user of the wallet.

## Where Zallet implements this

| Concept | Location | Build |
|---|---|---|
| Pools with a note commitment tree, and the upgrade that activates each | [`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563) | All |
| Absent tree versus empty tree | [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610) | All |
| Final tree state at a height, for the three pools; the scan of a range starting at h queries h − 1 | [`zallet-core/src/components/chain.rs` § `ChainView::tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654) | All |
| Absent tree in the Zebra backend | [`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320) | `zallet-zebra` |
| Subtree roots for the three pools | [`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30) | All |
| Scan of blocks for all supported pools | [`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134), [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238) | All |
| Mempool scan at the tip | [`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956) | All |
| Transparent spends missed by the scan | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347) | All; feature `spend-index` selects the method |
| Pools a source address may spend from | [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230) | Wallet |
| Pools an account source may spend from | [`zallet-core/src/components/json_rpc/fund_source.rs` § `spend_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L107) | Wallet |
| Transparent change policy and fallback change pool | [`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271) | Wallet |
| Sapling deposit rule from NU8 | [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861) | Wallet |
| Payments to post-quantum receivers refused | [`zallet-core/src/components/json_rpc/payments.rs` § `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L749) | Wallet |
| Balances for each pool | [`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `ironwood`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L83) | Wallet |
| Spending transparent coinbase outputs into a shielded pool | [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159) | Wallet |
| Sprout keys counted and not stored on import | [`zallet-core/src/components/keystore/zewif.rs` § `store_sprout_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L224) | Wallet, feature `zcashd-import` |
| Rendering of the parts of a transaction by pool | [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `tx_to_json`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L643) | All |
| Upgrades that Zallet knows | [`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22) | All |
| Pool types | [`zcash_protocol 0.12.1` `src/lib.rs` § `PoolType`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L86) | Dependency |
| Orchard receiver to Ironwood pool from NU6.3 | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ironwood_active_at`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L178) | Dependency |
| Change bound for Orchard sent to Ironwood from NU6.3 | [`zcash_client_backend 0.26.0` `src/fees/common.rs` § `select_change_pool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L188) | Dependency |

## Open questions

- ZIP 219, ZIP 280, ZIP 1018, ZIP 273, ZIP 233 and ZIP 248 are drafts, and the
  [protocol specification](../glossary.md#zcash-protocol-specification) at the pinned
  revision does not mention NU8. The pinned `zcash_protocol` nevertheless
  fixes NU8 at Mainnet height 3,685,000, and the pinned `zcash_primitives`
  implements version 7 transactions and the two lockbox identifiers. This page
  reports the rules and the height as the code and the drafts have them.
  Whether they are final is not established by any source read for this page.

## References

- [Protocol specification](../references.md#protocol-specification): Chain
  Value Pool Balances; Note Plaintexts and Memo Fields; JoinSplit Transfers
  and Descriptions; Spend Transfers, Output Transfers, and their Descriptions;
  Spend Descriptions; Action Descriptions; Spend Statement (Sapling); Action
  Statement (Orchard); Transactions and Treestates; Transaction Consensus
  Rules.
- [ZIP 209](../references.md#zip-209) (Final),
  [ZIP 211](../references.md#zip-211) (Final),
  [ZIP 213](../references.md#zip-213) (Final),
  [ZIP 219](../references.md#zip-219) (Draft),
  [ZIP 229](../references.md#zip-229) (Final),
  [ZIP 233](../references.md#zip-233) (Draft),
  [ZIP 248](../references.md#zip-248) (Draft),
  [ZIP 257](../references.md#zip-257) (Final),
  [ZIP 271](../references.md#zip-271) (Final),
  [ZIP 273](../references.md#zip-273) (Draft),
  [ZIP 280](../references.md#zip-280) (Draft),
  [ZIP 315](../references.md#zip-315) (Draft),
  [ZIP 318](../references.md#zip-318) (Draft),
  [ZIP 326](../references.md#zip-326) (Draft),
  [ZIP 1018](../references.md#zip-1018) (Draft),
  [ZIP 2001](../references.md#zip-2001) (Final),
  [ZIP 2003](../references.md#zip-2003) (Final),
  [ZIP 2005](../references.md#zip-2005) (Final),
  [ZIP 2006](../references.md#zip-2006) (Final).
- [`zcash_protocol`](../references.md#zcash_protocol),
  [`zcash_primitives`](../references.md#zcash_primitives),
  [`zcash_client_backend`](../references.md#zcash_client_backend),
  [`zcash_client_sqlite`](../references.md#zcash_client_sqlite),
  [`zcash_keys`](../references.md#zcash_keys),
  [`zcash_transparent`](../references.md#zcash_transparent),
  [`orchard`](../references.md#orchard).
