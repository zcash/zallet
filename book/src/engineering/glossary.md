# Glossary

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

This page defines every term and acronym that the engineering guide uses. It
is the only place where a term is defined. Every other page links a term to
its entry here at the first use on that page, as the
[conventions](conventions.md#terminology-and-the-glossary) require.

Each entry has up to five parts, in this order.

- The heading is the spelling that the guide uses.
- "Aliases" lists other spellings, acronyms and irregular plurals, and also
  the related names that the guide links to the same entry: an identifier of
  the concept, a part of it, or a member of the category that the entry
  defines. An alias links to the same entry; it is not always a synonym.
- The definition is concise, generally one to three sentences. Where a short
  form is used in prose after the first mention, the definition says so.
- "Source" names the normative or authoritative source. The status of a ZIP is
  the status recorded in [References](references.md).
- "In Zallet" cites the place in the code where the concept appears, in the
  [citation format](conventions.md#citations) of the guide. It is omitted
  where no Zallet code corresponds to the concept.

Several ordinary words have a narrower meaning in this guide. Their entries
carry a qualified heading, such as [wallet account](#wallet-account),
[shielded note](#shielded-note) or [tree anchor](#tree-anchor), so that the
heading does not collide with the ordinary word.

The entries are grouped by subject. Inside a group they are in alphabetical
order.

## Protocol

### Activation height

Aliases: activation block.

The [block height](#block-height) at which the consensus rules of a
[network upgrade](#network-upgrade) come into effect on a given
[Zcash network](#zcash-network). The block at the activation height is the first block
subject to the new rules, and the block one below it is the last block subject
to the previous rules.

Source: [ZIP 200](https://zips.z.cash/zip-0200#specification), "Specification",
`ACTIVATION_HEIGHT` (Final).

In Zallet: [`zallet-core/src/network.rs` § `Network::activation_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L82).

### Best chain

Aliases: best valid block chain, best block chain.

The valid block chain with the greatest total work among the candidate chains
that a [full node](#full-node) knows. A wallet follows the best chain of its
node, and the best chain can change in a
[reorganization](#reorganization).

Source: [Protocol specification](references.md#protocol-specification),
[The Block Chain](https://zips.z.cash/protocol/protocol.pdf#blockchain).

### Bitcoin Improvement Proposal

Aliases: BIP.

A document in the Bitcoin specification series. Zcash inherits several of
them, among them BIP 32 and BIP 44 for
[hierarchical derivation](#hierarchical-derivation) of transparent keys and
BIP 39 for the [mnemonic phrase](#mnemonic-phrase).

Source: [BIP 32](references.md#bip-32), [BIP 39](references.md#bip-39),
[BIP 44](references.md#bip-44).

### Block height

A non-negative integer that numbers a block by its distance from the genesis
block, which has block height 0. In prose the guide writes "height" after the
first mention.

Source: [Protocol specification](references.md#protocol-specification),
[The Block Chain](https://zips.z.cash/protocol/protocol.pdf#blockchain).

### Chain value pool balance

Aliases: chain value pool.

For one [value pool](#value-pool) and one block chain, the total value held in
that pool after the last block of the chain, as computed by consensus: from
the transactions in the chain for the transparent and shielded pools, and from
the height-dependent funding-stream schedule for the
[deferred pool](#deferred-pool) and the
[Future Dev and Legal Defense Fund Lockbox](#future-dev-and-legal-defense-fund-lockbox).
Consensus rejects a block that would make any chain value pool balance
negative. The [Network Sustainability Mechanism](#network-sustainability-mechanism)
balance is tracked alongside these balances and is not one of them.

Source: [Protocol specification](references.md#protocol-specification),
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances);
[ZIP 209](https://zips.z.cash/zip-0209#specification), "Specification" (Final).

### Deferred pool

Aliases: deferred development fund lockbox, Deferred Dev Fund Lockbox, deferred chain value pool, lockbox.

The [value pool](#value-pool) that accumulates the part of the block subsidy
that a [funding stream](#funding-stream) with the recipient `DEFERRED_POOL`
allocates, without any [coinbase transaction](#coinbase-transaction) output.
No address, key or [shielded note](#shielded-note) belongs to it, so a wallet
never holds value in it. Its [chain value pool balance](#chain-value-pool-balance)
is the sum of the deferred amounts minus the amounts disbursed from it.

Source: [ZIP 2001](https://zips.z.cash/zip-2001#specification), "Specification" (Final);
[ZIP 207](https://zips.z.cash/zip-0207#deferred-development-fund-chain-value-pool-balance),
"Deferred Development Fund Chain Value Pool Balance" (Final);
[Protocol specification](references.md#protocol-specification),
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances).

### Frontier

The minimal part of a [note commitment tree](#note-commitment-tree) that is
needed to append further leaves and to compute the root. A nonempty frontier
holds the rightmost leaf, its [note position](#note-position) and the roots
of the complete left sibling subtrees on the path from that leaf to the root;
the frontier of an empty tree holds nothing. A wallet that knows the frontier
at the end of a block can continue the tree from the next block without the
earlier leaves.

Source: [`incrementalmerkletree 0.9.2` `src/frontier.rs` § `NonEmptyFrontier`](https://docs.rs/crate/incrementalmerkletree/0.9.2/source/src/frontier.rs#L38);
[`incrementalmerkletree 0.9.2` `src/frontier.rs` § `Frontier`](https://docs.rs/crate/incrementalmerkletree/0.9.2/source/src/frontier.rs#L654).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654).

### Funding stream

A consensus rule that directs a fixed fraction of the block subsidy, over a
half-open range of [block heights](#block-height) (start inclusive, end
exclusive), to a sequence of recipients, one for each address period. A
recipient is either an address that the
[coinbase transaction](#coinbase-transaction) pays or a lockbox, such as the
[deferred pool](#deferred-pool), which receives the amount without any output.

Source: [ZIP 207](https://zips.z.cash/zip-0207#funding-streams), "Funding streams" (Final).

### Future Dev and Legal Defense Fund Lockbox

Aliases: FDLDF, Future Dev and Legal Defense Fund.

A second lockbox, proposed by ZIP 1018, with its own
[chain value pool balance](#chain-value-pool-balance), separate from that of
the [deferred pool](#deferred-pool). From the activation of ZIP 1018 to the
end of the third-halving funding period, a [funding stream](#funding-stream)
pays 8% of the block subsidy to the recipient `FDLDF_POOL`, which creates no
[coinbase transaction](#coinbase-transaction) output. No address, key or
[shielded note](#shielded-note) belongs to it, and no consensus rule moves
value out of it.

Source: [ZIP 1018](https://zips.z.cash/zip-1018#the-future-dev-and-legal-defense-fund-lockbox),
"The Future Dev and Legal Defense Fund Lockbox" (Draft).

### Ironwood pool

Aliases: Ironwood, Ironwood shielded pool.

The [shielded pool](#shielded-pool) of the [Orchard protocol](#orchard-protocol)
that [NU6.3](#network-upgrade) introduces, with its own
[note commitment tree](#note-commitment-tree), [nullifier](#nullifier) set and
[chain value pool balance](#chain-value-pool-balance), distinct from the
[Orchard pool](#orchard-pool). It uses the same keys and the same
[receiver](#receiver) as the Orchard pool, and its notes have
[quantum recoverability](#quantum-recoverability).

Source: [ZIP 229](https://zips.z.cash/zip-0229#terminology), "Terminology" (Final);
[ZIP 2005](https://zips.z.cash/zip-2005#abstract), "Abstract" (Final).

In Zallet: [`zallet-core/src/components/chain.rs` § `TreePool::Ironwood`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563).

### Memo

Aliases: memo field.

A 512-byte field that accompanies a [shielded note](#shielded-note) inside its
encrypted [note plaintext](#note-plaintext). In an ordinary output it is
readable by the recipient and by the holder of the
[outgoing viewing key](#outgoing-viewing-key) used to encrypt the output; a
shielded output of a [coinbase transaction](#coinbase-transaction) is
decryptable by anyone. ZIP 302 distinguishes a text, an empty memo,
arbitrary data marked by the first byte `0xFF`, and byte patterns reserved
for future use. A transparent output carries no memo.

Source: [Protocol specification](references.md#protocol-specification),
[Note Plaintexts and Memo Fields](https://zips.z.cash/protocol/protocol.pdf#noteptconcept);
[ZIP 302](https://zips.z.cash/zip-0302#specification), "Specification" (Draft);
[ZIP 213](https://zips.z.cash/zip-0213#specification), "Specification" (Final).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `parse_memo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1108).

### Network Sustainability Mechanism

Aliases: NSM, NSM Value Balance.

The consensus mechanism that tracks value removed from circulation in a
balance, the NSM Value Balance, and returns that value to circulation through
later block subsidies. The balance is consensus state kept alongside the
[chain value pool balances](#chain-value-pool-balance), but it is not a
spendable [value pool](#value-pool) and is not part of the issued supply.
From NU7 the value removed is the part of the transaction fees that ZIP 235
specifies; ZIP 233 proposes that a version 7 transaction can also remove an
explicit amount.

Source: [Protocol specification](references.md#protocol-specification),
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances);
[ZIP 237](references.md#zip-237) (Final);
[ZIP 235](references.md#zip-235) (Final);
[ZIP 233](references.md#zip-233) (Draft).

### Network upgrade

Aliases: NU, Overwinter, Blossom, Heartwood, Canopy, NU5, NU6, NU6.1, NU6.2, NU6.3, NU7, NU8.

An intentional change of the consensus rules that takes effect at an
[activation height](#activation-height) and is identified by a
[consensus branch ID](#consensus-branch-id). Zallet knows twelve upgrades:
Overwinter, Sapling, Blossom, Heartwood, Canopy, NU5, NU6, NU6.1, NU6.2, NU6.3,
NU7 and NU8, where "Sapling" also names the [Sapling pool](#sapling-pool) that
the upgrade introduced. The
[network upgrades page](protocol/network-upgrades.md) gives the specification
status, the activation heights and the wallet support of each one.

Source: [ZIP 200](https://zips.z.cash/zip-0200#terminology), "Terminology" (Final);
[Protocol specification](references.md#protocol-specification),
[Network Upgrades](https://zips.z.cash/protocol/protocol.pdf#networkupgrades).

In Zallet: [`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22).

### Note commitment

A commitment to the contents of a [shielded note](#shielded-note). The output
that creates a note publishes the note commitment together with the encrypted
[note plaintext](#note-plaintext), and the commitment is appended as a leaf
to the [note commitment tree](#note-commitment-tree) of the note's
[shielded pool](#shielded-pool) when the creating transaction is mined.

Source: [Protocol specification](references.md#protocol-specification),
[Note Commitments](https://zips.z.cash/protocol/protocol.pdf#notecommitmentconcept).

### Note commitment tree

Aliases: commitment tree.

The append-only incremental Merkle tree, of fixed depth, that holds every
[note commitment](#note-commitment) of one [shielded pool](#shielded-pool) in
the order of the block chain. The depth is 32 for the Sapling, Orchard and
Ironwood pools. In prose the guide writes "tree" after the first mention where
no other tree is in view.

Source: [Protocol specification](references.md#protocol-specification),
[Note Commitment Trees](https://zips.z.cash/protocol/protocol.pdf#notecommitmenttrees).

In Zallet: [`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563).

### Note plaintext

The encoding of a [shielded note](#shielded-note) and its [memo](#memo) that
the sender encrypts to the recipient inside a transaction. Its first byte, the
lead byte, selects the plaintext version and depends on the pool and the
height: `0x00` for Sprout; for Sapling `0x01` before Canopy, either `0x01` or
`0x02` during the ZIP 212 grace period after Canopy, and `0x02` afterwards;
`0x02` for the Orchard pool; and `0x03` for the Ironwood pool.

Source: [Protocol specification](references.md#protocol-specification),
[Note Plaintexts and Memo Fields](https://zips.z.cash/protocol/protocol.pdf#noteptconcept).

### Note position

Aliases: commitment tree position.

The index of a [note commitment](#note-commitment) among the leaves of its
[note commitment tree](#note-commitment-tree), counted from 0 in the order in
which the commitments enter the block chain. A wallet needs the position to
build a [witness](#witness), and for a Sapling note also to compute the
[nullifier](#nullifier).

Source: [Protocol specification](references.md#protocol-specification),
[Note Commitment Trees](https://zips.z.cash/protocol/protocol.pdf#notecommitmenttrees).

### Nullifier

Aliases: nullifier set.

A value, unique to one [shielded note](#shielded-note), that a transaction
reveals when it spends the note. Consensus keeps a nullifier set for each
[shielded pool](#shielded-pool) and rejects a transaction that reveals a
nullifier already in the set, which prevents double spending without revealing
which note was spent. The inputs of the derivation depend on the protocol: a
Sprout nullifier uses the spending key, a Sapling nullifier the nullifier
deriving key `nk` and the [note position](#note-position), and an Orchard
nullifier `nk`, values derived from the note and its
[note commitment](#note-commitment).

Source: [Protocol specification](references.md#protocol-specification),
[Nullifiers](https://zips.z.cash/protocol/protocol.pdf#nullifierconcept) and [Nullifier Sets](https://zips.z.cash/protocol/protocol.pdf#nullifierset).

### Orchard action

Aliases: Action transfer, Action description.

The unit of an [Orchard protocol](#orchard-protocol) transfer: it spends one
[shielded note](#shielded-note) and creates one, and either half can be a dummy.
A transaction describes each one in an Action description, which carries a
[nullifier](#nullifier), a [note commitment](#note-commitment) and an
encrypted [note plaintext](#note-plaintext); the
[zero-knowledge proof](#zero-knowledge-proof) for all the actions of a bundle
is one aggregated proof at bundle level. In prose the guide writes
"action" after the first mention; a [logical action](#logical-action) is a
different thing.

Source: [Protocol specification](references.md#protocol-specification),
[Action Transfers and their Descriptions](https://zips.z.cash/protocol/protocol.pdf#actions).

### Orchard pool

Aliases: Orchard, Orchard shielded pool.

The [shielded pool](#shielded-pool) of the [Orchard protocol](#orchard-protocol)
that [NU5](#network-upgrade) introduced. From NU6.3, consensus forbids any
transaction to increase the pool's
[chain value pool balance](#chain-value-pool-balance) (see
[turnstile](#turnstile)) and forbids an Orchard-pool action to transfer value
to an address other than that of the note it spends; value can still leave
the pool, and notes can be rebalanced within it at the same address. From
NU6.3, ordinary payments to an Orchard [receiver](#receiver) therefore go to
the [Ironwood pool](#ironwood-pool).

Source: [ZIP 229](https://zips.z.cash/zip-0229#terminology), "Terminology" (Final);
[ZIP 2006](https://zips.z.cash/zip-2006#requirements), "Requirements" (Final);
[ZIP 2006](https://zips.z.cash/zip-2006#consensusrules), "Consensus rules" (Final).

In Zallet: [`zallet-core/src/components/chain.rs` § `TreePool::Orchard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563).

### Orchard protocol

Aliases: Orchard shielded protocol.

The [shielded protocol](#shielded-protocol) built on
[Orchard actions](#orchard-action), which serves two pools: the
[Orchard pool](#orchard-pool) and the [Ironwood pool](#ironwood-pool). The two
pools share the key, address and [nullifier](#nullifier) constructions and
differ in state and in the version of the [note plaintext](#note-plaintext).

Source: [ZIP 229](https://zips.z.cash/zip-0229#terminology), "Terminology" (Final);
[ZIP 224](references.md#zip-224) (Final).

### Quantum recoverability

Aliases: recoverable note, quantum-recoverable.

The property of a [shielded note](#shielded-note) whose
[note commitment](#note-commitment) is constructed so that its value could
still be claimed through a future recovery protocol if the present
[shielded protocols](#shielded-protocol) had to be disabled because discrete
logarithms became computable. As deployed, only notes of the
[Ironwood pool](#ironwood-pool) have it.

Source: [ZIP 2005](https://zips.z.cash/zip-2005#terminology), "Terminology" (Final).

### Sapling pool

Aliases: Sapling, Sapling shielded pool.

The [shielded pool](#shielded-pool) of the Sapling
[shielded protocol](#shielded-protocol), introduced by the Sapling
[network upgrade](#network-upgrade). A Sapling transfer consists of Spend
descriptions and Output descriptions in place of
[Orchard actions](#orchard-action).

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes) and
[Spend Transfers, Output Transfers, and their Descriptions](https://zips.z.cash/protocol/protocol.pdf#spendsandoutputs).

In Zallet: [`zallet-core/src/components/chain.rs` § `TreePool::Sapling`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563).

### Shielded note

A record of value held in a [shielded pool](#shielded-pool): it states that a
value is spendable by the holder of the [spending key](#spending-key) that
corresponds to a given [shielded payment address](#shielded-payment-address).
A note is created as a transaction output, which publishes its
[note commitment](#note-commitment) and its encrypted
[note plaintext](#note-plaintext), and is spent by revealing its
[nullifier](#nullifier). In prose the guide writes "note" after the first
mention.

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes).

### Shielded pool

Aliases: shielded value pool.

A [value pool](#value-pool) in which value is held as
[shielded notes](#shielded-note). An ordinary shielded output publishes a
[note commitment](#note-commitment) and a ciphertext, so that its amount and
recipient are not public, but the [value balance](#value-balance) of each
pool is, and the shielded outputs of a
[coinbase transaction](#coinbase-transaction) are decryptable by anyone. Each
shielded pool operates under the rules of one
[shielded protocol](#shielded-protocol) and has its own
[treestate](#treestate). The shielded pools are the
[Sprout pool](#sprout-pool), the [Sapling pool](#sapling-pool), the
[Orchard pool](#orchard-pool) and the [Ironwood pool](#ironwood-pool).

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes) and
[Note Plaintexts and Memo Fields](https://zips.z.cash/protocol/protocol.pdf#noteptconcept);
[ZIP 213](https://zips.z.cash/zip-0213#specification), "Specification" (Final).

In Zallet: [`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563).

### Shielded protocol

The set of cryptographic rules that defines the
[shielded notes](#shielded-note), keys, addresses and proofs of one or more
[shielded pools](#shielded-pool). There are three: Sprout, Sapling and the
[Orchard protocol](#orchard-protocol).

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes).

### Sprout pool

Aliases: Sprout.

The first [shielded pool](#shielded-pool), in which transfers are JoinSplit
descriptions. Since the Canopy [network upgrade](#network-upgrade), value can
leave the Sprout pool but cannot enter it (see [turnstile](#turnstile)).
Zallet does not hold Sprout keys or notes.

Source: [Protocol specification](references.md#protocol-specification),
[JoinSplit Transfers and Descriptions](https://zips.z.cash/protocol/protocol.pdf#joinsplit);
[ZIP 211](https://zips.z.cash/zip-0211#specification), "Specification" (Final).

### Transaction value pool

Aliases: transparent transaction value pool.

The balance inside one transaction into which its transparent inputs put
value and from which its transparent outputs take value; the
[value balance](#value-balance) of each shielded part of the transaction adds
to it or takes from it. Before transaction version 7, what remains in it in a
non-coinbase transaction is the implicit transaction fee, and a consensus rule
requires the remainder to be nonnegative. The draft version 7 format of
ZIP 248 replaces this remainder rule with value pool deltas that sum to zero,
including an explicit fee bundle.

Source: [Protocol specification](references.md#protocol-specification),
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions);
[ZIP 248](https://zips.z.cash/zip-0248#protocol-bundles), "Protocol Bundles" (Draft).

### Transparent pool

Aliases: transparent value pool, transparent chain value pool.

The [value pool](#value-pool) in which value is held as
[unspent transaction outputs](#unspent-transaction-output). Every output's
value and script are public, and a script of a standard form encodes a
[transparent address](#transparent-address). Its
[chain value pool balance](#chain-value-pool-balance) is the sum of the values
of all unspent transparent outputs. It is distinct from the
[transparent transaction value pool](#transaction-value-pool), the balance
inside one transaction.

Source: [Protocol specification](references.md#protocol-specification),
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances) and
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions).

### Tree anchor

The root of a [note commitment tree](#note-commitment-tree) at some past
state. A shielded spend names a tree anchor and proves that the spent
[shielded note](#shielded-note) has a [note commitment](#note-commitment) in
the tree with that root, without revealing which one. In prose the guide
writes "anchor" after the first mention; the
[anchor height](#anchor-height) is the block height whose final tree state a
wallet uses.

Source: [Protocol specification](references.md#protocol-specification),
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions).

### Treestate

The state of one [shielded pool](#shielded-pool) at a point of the block
chain: its [note commitment tree](#note-commitment-tree) and its
[nullifier](#nullifier) set. The final treestate of a block is the input
treestate of the next block.

Source: [Protocol specification](references.md#protocol-specification),
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions).

### Trial decryption

The attempt to decrypt the encrypted [note plaintext](#note-plaintext) of a
shielded output with an [incoming viewing key](#incoming-viewing-key), to
learn whether the output is addressed to the wallet. Because an output does
not name its recipient, a wallet tries every output of each supported pool in
the blocks and transactions that it processes with each of its keys for that
pool; Zallet tries the Sapling, Orchard and Ironwood outputs within its
[scan ranges](#scan-range) and does not scan Sprout. Recovery of a sent
output with an [outgoing viewing key](#outgoing-viewing-key) is a different
procedure.

Source: [Protocol specification](references.md#protocol-specification),
[Block Chain Scanning (Sapling and Orchard)](https://zips.z.cash/protocol/protocol.pdf#scan) and
[Decryption using an Incoming Viewing Key (Sapling and Orchard)](https://zips.z.cash/protocol/protocol.pdf#decryptivk).

In Zallet: [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238).

### Turnstile

A consensus rule on the [chain value pool balance](#chain-value-pool-balance)
of a [value pool](#value-pool), or on the sign of its
[value balance](#value-balance) in each transaction. The rule that the balance
cannot become negative bounds what can leave a pool by what entered it. A
stricter rule forbids any net increase of the balance: it applies to the
[Sprout pool](#sprout-pool) since Canopy and to the
[Orchard pool](#orchard-pool) since NU6.3, and ZIP 219 proposes it for the
[Sapling pool](#sapling-pool) at NU8.

Source: [ZIP 209](https://zips.z.cash/zip-0209#specification), "Specification" (Final);
[ZIP 211](https://zips.z.cash/zip-0211#specification), "Specification" (Final);
[ZIP 2006](https://zips.z.cash/zip-2006#consensusrules), "Consensus rules" (Final);
[ZIP 219](https://zips.z.cash/zip-0219#consensusrules), "Consensus rules" (Draft).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861).

### Value balance

Aliases: balancing value.

For one shielded part of one transaction, the net value that the part moves
out of its [shielded pool](#shielded-pool) into the
[transparent transaction value pool](#transaction-value-pool) of that
transaction: the value of the notes spent minus the value
of the notes created. It is public, so a transaction reveals the net change
of each shielded pool; when value moves between exactly two pools this is the
amount moved, but with several sources and destinations it does not identify
an individual payment.

Source: [Protocol specification](references.md#protocol-specification),
[Balance and Binding Signature (Sapling)](https://zips.z.cash/protocol/protocol.pdf#saplingbalance) and
[Balance and Binding Signature (Orchard)](https://zips.z.cash/protocol/protocol.pdf#orchardbalance).

### Value pool

A consensus-level account of where value is held: the
[transparent pool](#transparent-pool), one of the
[shielded pools](#shielded-pool), the [deferred pool](#deferred-pool), or,
under the draft ZIP 1018, the
[Future Dev and Legal Defense Fund Lockbox](#future-dev-and-legal-defense-fund-lockbox). In
prose the guide writes "pool" after the first mention; the unrelated
[connection pool](#connection-pool), [keypool](#keypool) and
[mempool](#mempool) are always written in full.

Source: [Protocol specification](references.md#protocol-specification),
[Chain Value Pool Balances](https://zips.z.cash/protocol/protocol.pdf#chainvaluepoolbalances);
[`zcash_protocol 0.12.1` `src/lib.rs` § `PoolType`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/lib.rs#L86).

### Witness

Aliases: Merkle path, note witness, incremental witness.

The authentication path from one [note commitment](#note-commitment) to a
[tree anchor](#tree-anchor): the sibling hashes at each level of the
[note commitment tree](#note-commitment-tree), together with the
[note position](#note-position). A spender needs the witness of a note, at the
anchor that the transaction names, to prove that the note exists.

Source: [Protocol specification](references.md#protocol-specification),
[Merkle Path Validity](https://zips.z.cash/protocol/protocol.pdf#merklepath);
[`incrementalmerkletree 0.9.2` `src/lib.rs` § `MerklePath`](https://docs.rs/crate/incrementalmerkletree/0.9.2/source/src/lib.rs#L619).

In Zallet: [`zallet-core/src/components/database/connection.rs` § `DbConnection::check_witnesses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L249).

### Zatoshi

Aliases: zat.

The smallest unit of value, in which all protocol amounts are integers. One
[ZEC](#zec) is 10^8 zatoshi.

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes);
[`zcash_protocol 0.12.1` `src/value.rs` § `Zatoshis`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/value.rs#L267).

### Zcash Improvement Proposal

Aliases: ZIP.

A document in the Zcash specification series, identified by a number and
carrying a status such as Draft, Proposed, Active, Final or Withdrawn. The
status of a ZIP, whether the pinned code implements it, and whether it is
activated on a network are separate facts; the guide states the status
wherever it cites a ZIP and states the other two where they matter.

Source: [ZIP 0](references.md#zip-0) (Active).

### Zcash network

Aliases: Mainnet, Testnet, regtest.

One instance of the Zcash block chain with its own consensus parameters.
Mainnet is the production network that carries [ZEC](#zec), Testnet is the
public test network, and regtest is a private test network whose
[activation heights](#activation-height) are set by configuration. In prose
the guide writes "network" after the first mention.

Source: [Protocol specification](references.md#protocol-specification),
[Mainnet and Testnet](https://zips.z.cash/protocol/protocol.pdf#networks).

In Zallet: [`zallet-core/src/network.rs` § `Network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L11).

### Zcash protocol specification

Aliases: protocol specification.

The normative description of the Zcash consensus protocol, its cryptography
and its encodings. The guide cites a section by its title and by its label in
the specification source.

Source: [Protocol specification](references.md#protocol-specification).

### ZEC

The currency unit of the Zcash [Mainnet](#zcash-network). One ZEC is 10^8
[zatoshi](#zatoshi).

Source: [Protocol specification](references.md#protocol-specification),
[Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes).

### Zero-knowledge proof

Aliases: zk-SNARK, zk-SNARK proof.

A proof that the hidden values of a shielded transfer satisfy the rules of
the [shielded protocol](#shielded-protocol), without revealing them. Each
Sapling spend and each Sapling output carries one, and an Orchard-protocol
bundle carries one aggregated proof for all its
[Orchard actions](#orchard-action). The inputs differ: a Sapling spend needs
the note, the [proof generation key](#proof-generation-key) and the
[witness](#witness); a Sapling output needs only the output note data; an
Orchard action needs the spent note, the
[full viewing key](#full-viewing-key), the witness and the output note data.
None needs the spend authorizing key, and proving is CPU-intensive.

Source: [Protocol specification](references.md#protocol-specification),
[Zk-SNARK Statements](https://zips.z.cash/protocol/protocol.pdf#snarkstatements);
[ZIP 374](https://zips.z.cash/zip-0374#prover), "Prover" (Revision 0 Draft).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L165).

## Keys and addresses

### Coin type

Aliases: SLIP 44, SLIP.

The constant at the second level of a
[hierarchical derivation](#hierarchical-derivation) path that separates the
keys of one currency from those of another. It is 133 on Mainnet and 1 on
Testnet and regtest, as registered in SLIP 44.

Source: [ZIP 32](https://zips.z.cash/zip-0032#key-path-levels), "Key path levels" (Final);
[SLIP 44](references.md#slip-44).

### Diversifiable full viewing key

Aliases: DFVK.

The Sapling [full viewing key](#full-viewing-key) together with the
diversifier key `dk`, that is, the components `(ak, nk, ovk, dk)` of a ZIP 32
extended full viewing key without its derivation metadata. It derives the
[shielded payment addresses](#shielded-payment-address) of its key and the
viewing keys of both the external and the internal
[key scope](#key-scope), and its encoding is the Sapling item of a
[unified full viewing key](#unified-full-viewing-key).

Source: [ZIP 316](https://zips.z.cash/zip-0316#encoding-of-unified-full-incoming-viewing-keys),
"Encoding of Unified Full/Incoming Viewing Keys" (Revision 0 Active);
[`sapling-crypto 0.10.0` `src/zip32.rs` § `DiversifiableFullViewingKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/zip32.rs#L798).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L820).

### Diversifier

An 11-byte value that, with an [incoming viewing key](#incoming-viewing-key),
determines one [shielded payment address](#shielded-payment-address). Different
diversifiers under the same key give addresses that cannot be linked to each
other by an observer, yet all are detected by the same
[trial decryption](#trial-decryption).

Source: [Protocol specification](references.md#protocol-specification),
[Sapling Key Components](https://zips.z.cash/protocol/protocol.pdf#saplingkeycomponents) and
[Orchard Key Components](https://zips.z.cash/protocol/protocol.pdf#orchardkeycomponents).

### Diversifier index

An integer of 88 bits from which a [diversifier](#diversifier) is derived
pseudorandomly under the diversifier key of an account. Every index is valid
for Orchard, about half are valid for Sapling, and an index used for a
[transparent address](#transparent-address) is below 2^31. A
[unified address](#unified-address) is derived at one index that is valid for
all of its [receivers](#receiver).

Source: [ZIP 32](https://zips.z.cash/zip-0032#sapling-diversifier-derivation),
"Sapling diversifier derivation" (Final);
[ZIP 316](https://zips.z.cash/zip-0316#deriving-a-unified-address-from-a-uivk),
"Deriving a Unified Address from a UIVK" (Revision 0 Active).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `parse_diversifier_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L393).

### Ephemeral address

Aliases: ephemeral transparent address.

A [transparent address](#transparent-address), derived in the
ephemeral [key scope](#key-scope) and intended to receive one payment, that a
wallet uses as the intermediate hop
when it pays a [TEX address](#tex-address) from shielded funds: the first
transaction moves the funds to the ephemeral address and the second pays the
TEX address from it. Because it is derived from the
[wallet seed](#wallet-seed), funds returned to it can be recovered. The
wallet never reissues one that received a mined payment, but can release the
[address reservation](#address-reservation) of an unused one.

Source: [ZIP 320](https://zips.z.cash/zip-0320#design-considerations-for-senders),
"Design considerations for Senders" (Active);
[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `TransparentKeyScope::EPHEMERAL`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L405).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `check_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1440).

### F4Jumble

The unkeyed, length-preserving permutation, a four-round Feistel
construction over BLAKE2b, that the encoding of a
[unified address](#unified-address) or unified viewing key applies to the
raw encoding and its padding before the Bech32m encoding. Its security goals
are that an adversary cannot feasibly produce a valid encoding that matches
chosen characters, such as the first and last, of an existing encoding while
either controlling a key of the result or giving it a usefully different
meaning, such as the removal of a [receiver](#receiver). It does not prevent
anyone from encoding a new valid set of receivers. The decoder applies the
inverse and rejects a result that does not end in the expected padding.

Source: [ZIP 316](https://zips.z.cash/zip-0316#jumbling), "Jumbling" (Revision 0 Active);
[`f4jumble 0.1.2` `src/lib.rs` § `f4jumble`](https://docs.rs/crate/f4jumble/0.1.2/source/src/lib.rs#L277).

### Full viewing key

Aliases: FVK.

A key of one [shielded protocol](#shielded-protocol) that detects the
payments to the addresses under it, allows the [nullifiers](#nullifier) of
its notes to be computed, and recovers the outputs that a sender encrypted
with its [outgoing viewing key](#outgoing-viewing-key), but does not allow
spending. Outputs that the sender encrypted with another outgoing viewing key,
or with none, are not recoverable with it. The
[incoming viewing key](#incoming-viewing-key) and the outgoing viewing key
are derived from it.

Source: [Protocol specification](references.md#protocol-specification),
[Payment Addresses and Keys](https://zips.z.cash/protocol/protocol.pdf#addressesandkeys) and
[Decryption using an Outgoing Viewing Key (Sapling and Orchard)](https://zips.z.cash/protocol/protocol.pdf#decryptovk);
[ZIP 316](https://zips.z.cash/zip-0316#usage-of-outgoing-viewing-keys),
"Usage of Outgoing Viewing Keys" (Revision 0 Active).

### Gap limit

The number of consecutive unused
[transparent addresses](#transparent-address), in one account and
[key scope](#key-scope), that ends the window of addresses a wallet watches.
The pinned wallet derives, stores and watches every address from index 0
through the first window of that size that contains no used index, where an
index is used once a mined transaction pays an address at it, transparently
or shielded; it issues new addresses only within a second window that counts
only settled payments. A used index above an earlier unused window of full
size is therefore not discovered by recovery from a
[wallet seed](#wallet-seed). The pinned defaults are 10 for the external
scope, 5 for the internal scope and 10 for the ephemeral scope.

Source: [BIP 44](references.md#bip-44);
[`zcash_keys 0.18.1` `src/keys/transparent/gap_limits.rs` § `GapLimits`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/gap_limits.rs#L57);
[`zcash_keys 0.18.1` `src/keys/transparent/window.rs` § `compute`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/window.rs#L82);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `watch_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L832);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `issue_window`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L886).

In Zallet: [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `ReachedGapLimit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L274).

### Hierarchical derivation

Aliases: hierarchical deterministic derivation, hierarchical deterministic wallet, HD, HD wallet.

The derivation of a tree of keys from one [wallet seed](#wallet-seed), so that
the seed alone suffices to regenerate every key derived in it. Sapling and
Orchard account keys follow ZIP 32 at the path `m/32'/coin_type'/account'`,
and transparent keys follow BIP 32 and BIP 44 at the path
`m/44'/coin_type'/account'/scope/index`. Sprout keys are not derived this way,
and [zcashd](#zcashd) also used a nonstandard Sapling path for its
[legacy account](#legacy-account).

Source: [ZIP 32](https://zips.z.cash/zip-0032#specification-wallet-usage),
"Specification: Wallet usage" (Final); [BIP 32](references.md#bip-32);
[BIP 44](references.md#bip-44).

### Incoming viewing key

Aliases: IVK.

A key of one [shielded protocol](#shielded-protocol) that detects and decrypts
payments to the addresses under it by [trial decryption](#trial-decryption),
and from which those addresses are derived. It cannot compute
[nullifiers](#nullifier), so its holder cannot tell whether a received note
has been spent, and it does not reveal outgoing payments.

Source: [Protocol specification](references.md#protocol-specification),
[Payment Addresses and Keys](https://zips.z.cash/protocol/protocol.pdf#addressesandkeys).

### Key scope

Aliases: external scope, internal scope, ephemeral scope, transparent key scope.

The branch of an account's keys that an address or viewing key belongs to.
The external scope gives addresses handed to other parties, the internal scope
gives addresses for [change outputs](#change-output) and other wallet-internal
transfers, and the ephemeral scope, which exists for transparent keys only,
gives [ephemeral addresses](#ephemeral-address). In prose the guide writes
"scope" after the first mention.

Source: [ZIP 32](https://zips.z.cash/zip-0032#sapling-internal-key-derivation),
"Sapling internal key derivation" (Final);
[`zip32 0.3.0` `src/lib.rs` § `Scope`](https://docs.rs/crate/zip32/0.3.0/source/src/lib.rs#L346);
[`zcash_keys 0.18.1` `src/keys/transparent.rs` § `TransparentKeyScope`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent.rs#L380).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `encode_key_scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L80).

### Legacy account

Aliases: zcashd legacy account.

The [wallet account](#wallet-account) at account index `0x7FFFFFFF` of a
[wallet seed](#wallet-seed). From version 4.7.0, [zcashd](#zcashd) derived
the new transparent addresses of its pre-account methods at this account
index under BIP 44, and their new Sapling addresses at the nonstandard path
`m/32'/coin_type'/0x7FFFFFFF'/address_index'`; Sprout keys, imported keys and
keys created before 4.7.0 are not derived there. In zcashd the account stands
for the funds managed outside its numbered accounts. In a migrated Zallet
wallet it holds the transparent part of them, and a Sapling key that no other
imported account already covers has an account of its own, such as a
[legacy Sapling child account](#legacy-sapling-child-account). The legacy
account cannot be selected by number: Zallet accepts only a lower index there.
`z_recoveraccounts`, which takes the index to derive, accepts `0x7FFFFFFF`.

Source: [ZIP 32](https://zips.z.cash/zip-0032#sapling-key-path), "Sapling key path" (Final);
[`zcashd` `src/zcash/address/zip32.h` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/zip32.h#L76);
[`zcashd` `src/wallet/wallet.cpp` § `GenerateNewKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L330);
[`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `Post470LegacySapling`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L81).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L49);
[`zallet-core/src/components/json_rpc/methods/recover_accounts.rs` § `zip32_account_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L86).

### Legacy Sapling child account

Aliases: legacy Sapling child, legacy address index.

A [wallet account](#wallet-account) that represents one Sapling key derived
at the path `m/32'/coin_type'/0x7FFFFFFF'/address_index'`, a hardened child
of the Sapling key of the [legacy account](#legacy-account), and not that
account itself. [zcashd](#zcashd) derived such a key for each new Sapling
address of `z_getnewaddress` from version 4.7.0. The account's recorded
derivation has the [seed fingerprint](#seed-fingerprint) and account index of
the legacy account, and in addition the child index, which Zallet reports as
`legacy_address_index` in place of an account number. A caller names the
account by UUID or, where a method takes an address, by one of its addresses,
and never by number. It is not the
[legacy pool account](#legacy-pool-account). At this baseline Zallet detects
its funds but refuses with −4 to spend them, to create a
[partially created Zcash transaction](#partially-created-zcash-transaction)
from them, or to export the Sapling extended full viewing key.

Source: [`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `Post470LegacySapling`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L81);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `sapling_key_source`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L488).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `ensure_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L292);
[`zallet-core/src/components/json_rpc/methods/list_accounts.rs` § `legacy_address_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_accounts.rs#L136).

### Mnemonic phrase

Aliases: mnemonic, mnemonic seed phrase, seed phrase.

A sequence of words from a fixed word list that encodes random entropy and a
checksum, and from which the [wallet seed](#wallet-seed) is computed. Zallet
generates phrases of 24 words and derives the seed with an empty passphrase.

Source: [BIP 39](references.md#bip-39).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638).

### Outgoing viewing key

Aliases: OVK.

A key with which the sender of a shielded output encrypts an outgoing
ciphertext, which holds the recipient's transmission key and the ephemeral
secret of the output. A holder of the key decrypts the outgoing ciphertext
first and then uses that material to decrypt the original note ciphertext.
The sender chooses which outgoing viewing key to use, or none, and the key
reveals nothing about incoming payments.

Source: [Protocol specification](references.md#protocol-specification),
[Decryption using an Outgoing Viewing Key (Sapling and Orchard)](https://zips.z.cash/protocol/protocol.pdf#decryptovk);
[ZIP 316](https://zips.z.cash/zip-0316#usage-of-outgoing-viewing-keys),
"Usage of Outgoing Viewing Keys" (Revision 0 Active).

### Pay-to-public-key-hash address

Aliases: P2PKH, P2PKH address.

A [transparent address](#transparent-address) that encodes the 20-byte hash of
a public key. An output paid to it is spent with a signature by the
corresponding private key. On Mainnet its string encoding begins with `t1`.

Source: [Protocol specification](references.md#protocol-specification),
[Transparent Addresses](https://zips.z.cash/protocol/protocol.pdf#transparentaddrencoding).

### Pay-to-script-hash address

Aliases: P2SH, P2SH address.

A [transparent address](#transparent-address) that encodes the 20-byte hash of
a [redeem script](#redeem-script). An output paid to it is spent by presenting
the script and the data that satisfies it. On Mainnet its string encoding
begins with `t3`.

Source: [Protocol specification](references.md#protocol-specification),
[Transparent Addresses](https://zips.z.cash/protocol/protocol.pdf#transparentaddrencoding).

### Post-quantum receiver

Aliases: PQ, PQ receiver, PQ P2SH receiver, post-quantum.

A [receiver](#receiver) proposed in ZIP 273, with [typecode](#typecode)
`0x04`, for a transparent output that is spent with a hash-based signature.
The pinned address crate parses it, but the feature that implements it is not
enabled in Zallet, and Zallet refuses a payment that could only go to such a
receiver.

Source: [ZIP 273](https://zips.z.cash/zip-0273#unifiedaddressreceiver), "Unified Address receiver"
(Draft).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284).

### Proof generation key

Aliases: proof authorizing key.

The Sapling key pair `(ak, nsk)`, derived from an expanded
[spending key](#spending-key), that suffices to create the
[zero-knowledge proof](#zero-knowledge-proof) of a Sapling spend but not to
sign it. A wallet can give it to a separate prover without giving up spend
authority, but not privacy: the pair yields the nullifier deriving key, which
recognizes the wallet's spends, and with it the incoming viewing key, which
detects its incoming payments. The name is that of `sapling-crypto`; the
protocol specification calls the pair, and in places `nsk` alone, the proof
authorizing key. Zallet's PCZT creation does not record it for a real Sapling
spend, so at the baseline such a spend cannot be proven on the PCZT path
(derived from source, not executed).

Source: [Protocol specification](references.md#protocol-specification),
[Sapling Key Components](https://zips.z.cash/protocol/protocol.pdf#saplingkeycomponents);
[`sapling-crypto 0.10.0` `src/keys.rs` § `ProofGenerationKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/keys.rs#L439).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179).

### Receiver

The information needed to pay a recipient through one transfer protocol: for
example a Sapling address, an Orchard address, or a transparent address hash.
A [unified address](#unified-address) contains one or more receivers, each
identified by a [typecode](#typecode). The Orchard receiver serves both the
[Orchard pool](#orchard-pool) and the [Ironwood pool](#ironwood-pool).

Source: [ZIP 316](https://zips.z.cash/zip-0316#terminology), "Terminology" (Revision 0 Active).

### Redeem script

Aliases: multisignature script, multisignature, multisig.

The script whose hash a
[pay-to-script-hash address](#pay-to-script-hash-address) encodes. The form
that Zallet supports for import and signing is the standard m-of-n
multisignature script, which lists n public keys and requires signatures by m
of them.

Source: [Protocol specification](references.md#protocol-specification),
[Bitcoin Improvement Proposals](https://zips.z.cash/protocol/protocol.pdf#bips) (BIP 16 applies from genesis).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `multisig_pubkeys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L196).

### Seed fingerprint

A 32-byte identifier of a [wallet seed](#wallet-seed): the BLAKE2b-256 hash,
with personalization `Zcash_HD_Seed_FP`, of the seed prefixed with its length.
It identifies a seed without revealing it, and Zallet uses it as the key of
stored seeds. With the account index, and the child index of a
[legacy Sapling child account](#legacy-sapling-child-account), it identifies
a [wallet account](#wallet-account) with a recorded derivation in the wallet
database; without the child index it does not distinguish such an account from
its parent or its siblings.

Source: [ZIP 32](https://zips.z.cash/zip-0032#seed-fingerprints), "Seed Fingerprints" (Final);
[`zcash_client_sqlite 0.24.0` `src/wallet/db.rs` § `INDEX_HD_ACCOUNT`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/db.rs#L125).

In Zallet: [`zallet-core/src/components/keystore.rs` § `seed_matches_fingerprint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1366).

### Shielded payment address

Aliases: payment address, diversified payment address, Sapling address, Orchard address.

An address of one [shielded protocol](#shielded-protocol). A Sapling or
Orchard address consists of a [diversifier](#diversifier) and a public key
derived from it and the [incoming viewing key](#incoming-viewing-key); a
Sprout address is not diversified and consists of two public keys. A Sapling
address has a string encoding of its own. An Orchard address is exchanged
only as a [receiver](#receiver) of a [unified address](#unified-address).

Source: [Protocol specification](references.md#protocol-specification),
[Payment Addresses and Keys](https://zips.z.cash/protocol/protocol.pdf#addressesandkeys).

### Signed message

Aliases: message signature.

A text message together with a recoverable ECDSA signature, encoded in
base64, by the key of a [P2PKH address](#pay-to-public-key-hash-address)
over the double SHA-256 hash of the prefix `Zcash Signed Message:` with a
line feed, followed by the message, each preceded by its length. A verifier
recovers the public key from the signature and compares its address with
the claimed one. Zallet signs and verifies only with P2PKH addresses and
compressed public keys, as `signmessage` and `verifymessage`.

Source: [`zcashd` `src/rpc/misc.cpp` § `verifymessage`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/misc.cpp#L447);
[`zcashd` `src/main.cpp` § `strMessageMagic`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L145).

In Zallet: [`zallet-core/src/components/json_rpc/methods/verify_message.rs` § `MESSAGE_MAGIC`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L18);
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43).

### Spending key

Aliases: extended spending key, spend authority, spending authority.

The secret key of one [shielded protocol](#shielded-protocol) from which the
other keys of that protocol for an account are derived and which authorizes
spending its [shielded notes](#shielded-note). The extended spending key of
ZIP 32 adds the data needed for
[hierarchical derivation](#hierarchical-derivation). For transparent funds the
corresponding secret is the private key of a
[P2PKH address](#pay-to-public-key-hash-address); a
[P2SH address](#pay-to-script-hash-address) is spent by satisfying its
[redeem script](#redeem-script), which can require several keys.

Source: [Protocol specification](references.md#protocol-specification),
[Payment Addresses and Keys](https://zips.z.cash/protocol/protocol.pdf#addressesandkeys).

### TEX address

Aliases: TEX, transparent-source-only address.

A Bech32m re-encoding of a
[pay-to-public-key-hash address](#pay-to-public-key-hash-address) which
signals that the recipient accepts payment only from transparent funds. A
sender spends only transparent outputs in the transaction that pays it, and
reaches it from shielded funds through an
[ephemeral address](#ephemeral-address).

Source: [ZIP 320](https://zips.z.cash/zip-0320#specification), "Specification" (Active).

In Zallet: [`zallet-core/src/components/json_rpc/methods/convert_tex.rs` § `ZcashAddress::from_tex`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L40).

### Transparent address

Aliases: t-address.

An address of the [transparent pool](#transparent-pool): a
[pay-to-public-key-hash address](#pay-to-public-key-hash-address) or a
[pay-to-script-hash address](#pay-to-script-hash-address), in a
Base58Check string encoding.

Source: [Protocol specification](references.md#protocol-specification),
[Transparent Addresses](https://zips.z.cash/protocol/protocol.pdf#transparentaddrencoding);
[`zcash_transparent 0.13.1` `src/address.rs` § `TransparentAddress`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/address.rs#L95).

### Typecode

The integer that identifies the kind of one item inside a
[unified address](#unified-address) or unified viewing key: `0x00` for P2PKH,
`0x01` for P2SH, `0x02` for Sapling, `0x03` for Orchard, and `0xC0` to `0xFC`
inclusive for metadata items; Revision 2 makes `0xE0` to `0xFC` the
must-understand metadata typecodes, which Revision 0 rejects. ZIP 273 (Draft)
proposes `0x04` for a [post-quantum receiver](#post-quantum-receiver). No
typecode exists for the [Ironwood pool](#ironwood-pool).

Source: [ZIP 316](https://zips.z.cash/zip-0316#typecode-registry), "Typecode Registry"
(Revision 0 Active);
[ZIP 316](https://zips.z.cash/zip-0316#metadata-items), "Metadata Items" (Revision 2 Draft).

### Unified address

Aliases: UA.

An address that combines one or more [receivers](#receiver), and optionally
metadata, in one string. A sender pays the most preferred receiver that it
supports, so one address serves senders with different capabilities. Expiry
metadata and must-understand metadata belong to Revision 2 of the encoding
(see [unified encoding revision](#unified-encoding-revision)).

Source: [ZIP 316](https://zips.z.cash/zip-0316#terminology), "Terminology" (Revision 0 Active);
[ZIP 316](https://zips.z.cash/zip-0316#revisions), "Revisions" (Revision 2 Draft).

In Zallet: [`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_unified_address`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L26).

### Unified encoding revision

Aliases: R0, R2.

The version of the string encoding of a [unified address](#unified-address) or
unified viewing key. Revision 0 is the original encoding, Revision 1 is
withdrawn, and Revision 2 adds metadata items such as an expiry and uses
different prefixes. Zallet emits Revision 0 where the value can be represented
in it and Revision 2 otherwise.

Source: [ZIP 316](https://zips.z.cash/zip-0316#revisions), "Revisions" (Revision 0 Active,
Revision 1 Withdrawn, Revision 2 Draft).

In Zallet: [`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L34).

### Unified full viewing key

Aliases: UFVK.

A key that combines, in one string, the
[full viewing keys](#full-viewing-key) of an account for one or more
protocols, possibly including the transparent one; Zallet, for example,
imports a Sapling viewing key as a UFVK with a Sapling item only. The wallet
database stores a UFVK for an account that has one, and the stored UFVKs are
the source of the [scanning keys](#scanning-keys).

Source: [ZIP 316](https://zips.z.cash/zip-0316#terminology), "Terminology" (Revision 0 Active);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `ufvk`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L774).

In Zallet: [`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L34);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `from_sapling_extended_full_viewing_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L118).

### Unified incoming viewing key

Aliases: UIVK.

A key that combines, in one string, the
[incoming viewing keys](#incoming-viewing-key) of an account for one or more
protocols. It is derived from a
[unified full viewing key](#unified-full-viewing-key), and
[unified addresses](#unified-address) are derived from it. Every account in
the wallet database has one, whether or not it has a UFVK.

Source: [ZIP 316](https://zips.z.cash/zip-0316#deriving-a-uivk-from-a-ufvk),
"Deriving a UIVK from a UFVK" (Revision 0 Active).

In Zallet: [`zallet-core/src/components/json_rpc/unified_encoding.rs` § `encode_uivk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/unified_encoding.rs#L45).

### Unified spending key

Aliases: USK.

The set of [spending keys](#spending-key) of one
[wallet account](#wallet-account), at most one for each of the transparent,
Sapling and Orchard protocols. Derived from a [wallet seed](#wallet-seed) and
an account index it holds a key for every protocol that the build supports;
built from parts it can hold any nonempty subset. It is a type of the pinned
key crate and has no standard string encoding. Zallet derives it in memory
when it signs and does not store it.

Source: [`zcash_keys 0.18.1` `src/keys.rs` § `UnifiedSpendingKey`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys.rs#L259).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960).

### View-only account

Aliases: watch-only, watch-only account.

A [wallet account](#wallet-account) for which the wallet holds viewing keys
but no [spending key](#spending-key), so that it tracks the account's
transactions and cannot spend. [zcashd](#zcashd) calls the same property
watch-only.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `AccountPurpose::ViewOnly`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L682).

In Zallet: [`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `AccountPurpose::ViewOnly`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L159).

### Wallet account

Aliases: ZIP 32 account, account index, account UUID.

A set of funds under one spending authority, or under none for a
[view-only account](#view-only-account). The wallet database stores a
[unified incoming viewing key](#unified-incoming-viewing-key) for every
account and a [unified full viewing key](#unified-full-viewing-key) for an
account that has one. A derived account is the subtree at one account index,
from 0 to 2^31 − 1, under one [wallet seed](#wallet-seed); an imported account
has only the keys that were imported, and can record the derivation of its
key. Zallet's general identifier of an
account in its interface is a UUID that the wallet database assigns. Some
wallet methods also accept, as zcashd did, a ZIP 32 account index below
`0x7FFFFFFF`, if the accounts that are counted for this purpose all have the
same seed. An account without a recorded derivation, an account of a
[legacy seed](#legacy-seed) and a
[legacy Sapling child account](#legacy-sapling-child-account) are not counted
and cannot be selected by number. A [legacy account](#legacy-account) cannot
be selected by number either, but it is counted. In prose the guide writes
"account" after the first mention.

Source: [ZIP 32](https://zips.z.cash/zip-0032#key-path-levels), "Key path levels" (Final);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `Account`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L744).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307).

### Wallet seed

Aliases: HD seed, master seed.

The byte sequence, of 32 to 252 bytes and at least 256 bits of entropy, from
which all keys of a hierarchical deterministic wallet are derived. In Zallet
it is computed from a [mnemonic phrase](#mnemonic-phrase), or it is a
[legacy seed](#legacy-seed). In prose the guide writes "seed" after the first
mention.

Source: [ZIP 32](https://zips.z.cash/zip-0032#specification-wallet-seeds),
"Specification: Wallet seeds" (Final).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960).

## Transactions and fees

### Authorizing data

Aliases: authorizing data commitment, auth digest.

The part of a transaction that proves it is permitted: signatures, proofs and
transparent input scripts, and from transaction version 6 also the shielded
[tree anchors](#tree-anchor). From transaction version 5 it is committed to by
the authorizing data commitment, a digest separate from the
[transaction ID](#transaction-id), so that changing a signature does not
change the transaction ID. The remainder of the transaction is its
[effecting data](#effecting-data).

Source: [ZIP 244](https://zips.z.cash/zip-0244#authorizing-data-commitment),
"Authorizing Data Commitment" (Final);
[ZIP 229](https://zips.z.cash/zip-0229#anchor-commitment-version-6),
"Anchor commitment (version 6)" (Final).

In Zallet: [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `auth_commitment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L729).

### Change output

Aliases: change note, change address.

An output of a transaction that returns to the sending
[wallet account](#wallet-account) the part of the input value that exceeds the
payments and the fee. Shielded change is a [shielded note](#shielded-note)
sent to an address of the internal [key scope](#key-scope), except that from
NU6.3 the pinned builder returns change kept in the
[Orchard pool](#orchard-pool) to the address of a spent Orchard note, which
can be an external address, as the Orchard cross-address restriction
requires. In prose the guide writes "change" after the first mention.

Source: [ZIP 32](https://zips.z.cash/zip-0032#sapling-internal-key-derivation),
"Sapling internal key derivation" (Final);
[`zcash_client_backend 0.26.0` `src/fees.rs` § `ChangeStrategy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees.rs#L732);
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `orchard_external_ivk`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L3705);
[ZIP 2006](https://zips.z.cash/zip-2006#requirements), "Requirements" (Final).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `MultiOutputChangeStrategy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L395).

### Coinbase maturity

The consensus rule that a transparent output of a
[coinbase transaction](#coinbase-transaction) cannot be spent by a transaction
mined fewer than 100 blocks after it. A transaction that spends such an output
also cannot have transparent outputs. Shielded coinbase outputs are not
subject to either rule.

Source: [Protocol specification](references.md#protocol-specification),
[Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus);
[ZIP 213](https://zips.z.cash/zip-0213#specification), "Specification" (Final).

In Zallet: [`zallet-core/src/components/json_rpc/methods/list_unspent.rs` § `COINBASE_MATURITY_BLOCKS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L605).

### Coinbase transaction

Aliases: coinbase, shielded coinbase.

The first transaction of a block, which creates the block subsidy and collects
the fees. Before version 7 it has a single transparent input with a null
previous output, which refers to no
[unspent transaction output](#unspent-transaction-output); in the draft
version 7 format of ZIP 248 it is identified by its coinbase bundle. It pays
out the miner's share and the [funding streams](#funding-stream) paid to
addresses, while the amounts allocated to a lockbox create no output; the
miner's share of the fees depends on the epoch. From the Heartwood
[network upgrade](#network-upgrade) it can have shielded outputs, which are
called shielded coinbase.

Source: [Protocol specification](references.md#protocol-specification),
[Coinbase Transactions](https://zips.z.cash/protocol/protocol.pdf#coinbasetransactions);
[ZIP 213](https://zips.z.cash/zip-0213#specification), "Specification" (Final);
[ZIP 2001](https://zips.z.cash/zip-2001#specification), "Specification" (Final);
[ZIP 248](https://zips.z.cash/zip-0248#protocol-bundles), "Protocol Bundles" (Draft).

In Zallet: [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `propose_shielding_coinbase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L241).

### Confirmation

Aliases: confirmation depth.

One block of the [best chain](#best-chain) at or above the block that contains
a transaction. A transaction mined in the [chain tip](#chain-tip) block has
one confirmation, and an unmined transaction has none.

Source: [ZIP 315](https://zips.z.cash/zip-0315#trusted-and-untrusted-txos),
"Trusted and untrusted TXOs" (Draft).

### Confirmations policy

Aliases: trusted confirmations, untrusted confirmations, trusted output, untrusted output, trusted TXO, untrusted TXO.

The number of [confirmations](#confirmation) that a received output needs
before the wallet spends it, given separately for trusted and untrusted
outputs, and evaluated for a purpose: a payment or a shielding transaction.
In the pinned crate a transparent output is trusted if it was received at an
internal-scope address, sent by the wallet to itself, or produced by a
transaction marked as trusted; a shielded output is trusted if it was
received at an internal-scope address or its transaction is marked as
trusted, and change of a shielding transaction counts from its shielding
inputs. A policy can also allow zero-confirmation transparent inputs in a
shielding transaction. Zallet builds payments with the `builder` defaults of
3 trusted and 10 untrusted confirmations, while its balance methods evaluate
a symmetrical policy from `minconf`, 1 when omitted. The trusted number also
fixes the [anchor height](#anchor-height).

Source: [ZIP 315](https://zips.z.cash/zip-0315#trusted-and-untrusted-txos),
"Trusted and untrusted TXOs" (Draft);
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ConfirmationsPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L481);
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769).

In Zallet: [`zallet-core/src/config.rs` § `BuilderSection::confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309);
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156).

### Consensus branch ID

Aliases: consensus branch identifier, branch ID, branch identifier.

The 32-bit identifier of the consensus rule set that one
[network upgrade](#network-upgrade) introduces. From Overwinter, every
[signature hash](#signature-hash) commits to it, and from transaction version
5 the transaction encodes it, so that a transaction signed under one rule set
is invalid under any other. The signature hash of version 1 and 2
transactions, from before Overwinter, does not commit to it.

Source: [ZIP 200](https://zips.z.cash/zip-0200#specification), "Specification",
`CONSENSUS_BRANCH_ID` (Final).

In Zallet: [`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22).

### Conventional fee

Aliases: conventional transaction fee, grace actions.

The fee that wallets pay by convention and that miners can be expected to
accept: the [marginal fee](#marginal-fee) multiplied by the larger of the
number of [logical actions](#logical-action) of the transaction and 2, the
number of grace actions. It is not a consensus rule. It informs the
[relay policy](#relay-policy) and block template construction of nodes,
which can admit some transactions that pay less and can decline transactions
that pay it for other reasons.

Source: [ZIP 317](https://zips.z.cash/zip-0317#fee-calculation), "Fee calculation"
(Revision 0 Active, Revision 1 Active, Revision 2 Proposed, Revision 3 Draft);
[ZIP 317](https://zips.z.cash/zip-0317#transaction-relaying), "Transaction relaying"
(Revision 0 Active).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `StandardFeeRule::Zip317`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L396).

### Dust

Aliases: dust threshold, dust output.

An output whose value is so small that nodes do not relay the transaction
that creates it. Zallet refuses a transparent payment below 54
[zatoshi](#zatoshi), the threshold that node [relay policy](#relay-policy)
applies to a P2PKH or P2SH output. It is a different test from
[uneconomic value](#uneconomic-value), which classifies wallet-held outputs,
transparent or shielded, worth at most the [marginal fee](#marginal-fee).

Source: [`zcashd` `src/primitives/transaction.cpp` § `CTxOut::GetDustThreshold`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/primitives/transaction.cpp#L67).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `TRANSPARENT_DUST_THRESHOLD`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L94).

### Effecting data

The part of a transaction that determines what it does: the inputs it spends,
the outputs it creates and the values it moves; in version 5 it also includes
the shielded [tree anchors](#tree-anchor), which version 6 moves to the
authorizing data. The [transaction ID](#transaction-id) of a version 5 or
later transaction commits to the effecting data only. The remainder is the
[authorizing data](#authorizing-data).

Source: [ZIP 244](https://zips.z.cash/zip-0244#txid-digest), "TxId Digest" (Final);
[ZIP 229](https://zips.z.cash/zip-0229#anchor-commitment-version-6),
"Anchor commitment (version 6)" (Final);
[ZIP 248](https://zips.z.cash/zip-0248#protocol-bundles), "Protocol Bundles" (Draft).

### Expiry height

Aliases: transaction expiry, expiry delta.

A field of a non-coinbase transaction that gives the last
[block height](#block-height) at which the transaction can be mined; the
value 0 means that it does not expire. From NU5 a coinbase transaction uses
the field for its own block height instead. A wallet sets it to the
[target height](#target-height) plus an expiry delta, whose default in the
pinned code is 20 blocks before Blossom, 40 blocks from Blossom to NU6.3 and
120 blocks from NU7; Zallet does not use its `builder.tx_expiry_delta`
setting.

Source: [ZIP 203](https://zips.z.cash/zip-0203#specification), "Specification" (Final);
[`zcash_protocol 0.12.1` `src/consensus.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83).

In Zallet: [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `is_expired_tx`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1182);
[`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L149).

### Input selection

Aliases: input selector.

The step of transaction construction that chooses which
[shielded notes](#shielded-note) and
[unspent transaction outputs](#unspent-transaction-output) of an account fund
a [payment request](#payment-request), within a [spend policy](#spend-policy)
and a [confirmations policy](#confirmations-policy). Its result is a
[transaction proposal](#transaction-proposal).

Source: [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `GreedyInputSelector`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L878).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284).

### Logical action

The unit in which the [conventional fee](#conventional-fee) measures the size
of a transaction. The count is the sum of a transparent term, computed from
the byte sizes of the inputs and of the outputs, twice the number of Sprout
JoinSplits, the larger of the numbers of Sapling spends and outputs, and the
numbers of [Orchard actions](#orchard-action) for the Orchard pool and for
the Ironwood pool.

Source: [ZIP 317](https://zips.z.cash/zip-0317#fee-calculation), "Fee calculation"
(Revision 0 Active, Revision 1 Active, Revision 2 Proposed, Revision 3 Draft).

### Marginal fee

The fee per [logical action](#logical-action): 5000 [zatoshi](#zatoshi)
before Revision 2 of ZIP 317 and 1000 from Revision 2. The pinned code applies
Revision 2 to transactions whose [target height](#target-height) is at least
3,590,000 on Mainnet.

Source: [ZIP 317](https://zips.z.cash/zip-0317#fee-calculation), "Fee calculation"
(Revision 0 Active, Revision 2 Proposed); [ZIP 2009](references.md#zip-2009)
(Proposed);
[`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `marginal_fee`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L76).

### Orchard-to-Ironwood migration

Aliases: ZIP 318 migration.

The procedure by which a wallet moves an account's funds from the
[Orchard pool](#orchard-pool) to the [Ironwood pool](#ironwood-pool). Draft
ZIP 318 offers an immediate migration in one
[pool crossing](#pool-crossing), and a scheduled migration in crossings of
quantized amounts designed to reduce the linkage of the revealed amounts; the
latter leaves a residual below the smallest denomination in the Orchard pool
and does not guarantee that the balance stays private. Zallet does not run
it: a payment to an Orchard [receiver](#receiver) lands in the Ironwood pool
from NU6.3, and no code in Zallet starts a migration. It is
unrelated to the [zcashd wallet migration](#zcashd-wallet-migration) and to a
[schema migration](#schema-migration).

Source: [ZIP 318](https://zips.z.cash/zip-0318#terminology), "Terminology" (Draft);
[ZIP 318](https://zips.z.cash/zip-0318#migration-entry-point-and-user-consent),
"Migration entry point and user consent" (Draft).

### Outpoint

Aliases: prevout.

The reference to one transparent output: the
[transaction ID](#transaction-id) of the transaction that contains it and the
index of the output in that transaction. A transparent input names the
output it spends by its outpoint, which must point to an
[unspent transaction output](#unspent-transaction-output); the null outpoint
of a pre-version-7 [coinbase transaction](#coinbase-transaction) refers to
none. With the build
feature `spend-index`, Zallet asks the node for the spend status of a wallet
output by its outpoint.

Source: [Protocol specification](references.md#protocol-specification),
[Transaction Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#txnencoding);
[`zcash_transparent 0.13.1` `src/bundle.rs` § `OutPoint`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/bundle.rs#L289).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::outpoint_spend_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L709).

### Partially created Zcash transaction

Aliases: PCZT.

A binary format for a transaction that is still being created. It carries
what each participant needs to perform its step, and it accumulates proofs
and signatures until the transaction is complete, so that the steps can be
divided among parties and devices, some of them offline. The participants act
in [PCZT roles](#pczt-role).

Source: [ZIP 374](https://zips.z.cash/zip-0374#abstract), "Abstract" (Revision 0 Draft);
[`pczt 0.11.0` `src/lib.rs` § `Pczt`](https://docs.rs/crate/pczt/0.11.0/source/src/lib.rs#L344).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179).

### Payment request

Aliases: transaction request, payment URI.

A list of payments, each with a recipient address and optionally an amount,
a [memo](#memo) and other fields, in the form that ZIP 321 also encodes as a
`zcash:` URI. The pinned crate's type can represent an empty request. Zallet
builds payment requests in memory from the parameters of its send methods,
which require a nonempty list with an amount for every payment and distinct
recipients, and does not parse or emit the URI form.

Source: [ZIP 321](https://zips.z.cash/zip-0321#specification), "Specification" (Active);
[`zip321 0.11.0` `src/lib.rs` § `TransactionRequest`](https://docs.rs/crate/zip321/0.11.0/source/src/lib.rs#L324).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123).

### PCZT role

Aliases: IO Finalizer, Spend Finalizer, Transaction Extractor.

One of the functions that act on a
[partially created Zcash transaction](#partially-created-zcash-transaction):
Creator, Constructor, IO Finalizer, Updater, Redactor, Verifier, Prover,
Signer, Combiner, Spend Finalizer and Transaction Extractor. The Signer needs
spend authorizing keys and the Prover needs the private proving inputs of
each spend and output; a Constructor or Updater may have to supply data that
the transaction lacks, such as a [witness](#witness). A participant can
perform a role when the fields or external inputs that the role requires are
available.

Source: [ZIP 374](https://zips.z.cash/zip-0374#roles), "Roles" (Revision 0 Draft).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `TransactionExtractor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L22).

### Pool crossing

Aliases: pool-crossing transfer.

A transaction that moves value from one [value pool](#value-pool) to another.
The net change of each pool is public, because it appears in a
[value balance](#value-balance) or in transparent amounts; with one source
and one destination pool this is the amount that crosses.

Source: [ZIP 318](https://zips.z.cash/zip-0318#terminology), "Terminology" (Draft);
[ZIP 315](https://zips.z.cash/zip-0315#information-leakage-for-transfers-between-pools),
"Information leakage for transfers between pools" (Draft).

### Privacy policy

The caller's statement of the most information that a transaction created by
a send method is allowed to reveal. It has seven values, ordered as a lattice:
`FullPrivacy`, `AllowRevealedAmounts`, `AllowRevealedRecipients`,
`AllowRevealedSenders`, `AllowFullyTransparent`,
`AllowLinkingAccountAddresses` and `NoPrivacy`. Zallet rejects a
[transaction proposal](#transaction-proposal) that reveals more than the
stated value permits.

Source: [`zcashd` `src/wallet/wallet.h` § `PrivacyPolicy`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L783).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L479).

### Relay policy

The rules by which a [full node](#full-node) decides whether to accept a
transaction into its [mempool](#mempool) and pass it to its peers. They are
not consensus rules: a transaction that fails them can still be valid in a
block. They include the [conventional fee](#conventional-fee), the
[dust](#dust) threshold and size limits.

Source: [ZIP 317](https://zips.z.cash/zip-0317#transaction-relaying), "Transaction relaying"
(Revision 0 Active); [ZIP 401](references.md#zip-401) (Active).

### Shielding

Aliases: shielding transaction, auto-shielding.

The transfer of a wallet's own transparent funds into a
[shielded pool](#shielded-pool). Auto-shielding is shielding that a wallet
performs without a request when transparent funds arrive; Zallet shields only
on request.

Source: [ZIP 315](https://zips.z.cash/zip-0315#auto-shielding), "Auto-shielding" (Draft).

In Zallet: [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `propose_shielding_coinbase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L241).

### Signature hash

Aliases: sighash, signature digest.

The digest of a transaction that a signature in that transaction signs. The
algorithm depends on the [transaction version](#transaction-version): from
Overwinter it binds the signature to the
[consensus branch ID](#consensus-branch-id), from version 5 to the
transaction's [effecting data](#effecting-data), and for a transparent input
to the output being spent. For a transparent input the hash type selects
which inputs and outputs are committed to.

Source: [Protocol specification](references.md#protocol-specification),
[SIGHASH Transaction Hashing](https://zips.z.cash/protocol/protocol.pdf#sighash);
[ZIP 244](https://zips.z.cash/zip-0244#signature-digest), "Signature Digest" (Final).

### Target height

The [block height](#block-height) at which a transaction under construction
is expected to be mined: one above the [chain tip](#chain-tip) that the wallet
knows. The [consensus branch ID](#consensus-branch-id), the
[marginal fee](#marginal-fee), the [expiry height](#expiry-height) and the
[anchor height](#anchor-height) of the transaction are computed from it.

Source: [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `TargetHeight`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L403).

### Transaction bundle

Aliases: protocol bundle, transparent bundle, Sapling bundle, Orchard bundle, Ironwood bundle, coinbase bundle.

The self-contained part of a transaction that belongs to one protocol or
[value pool](#value-pool): transparent, Sprout, Sapling, Orchard or Ironwood,
and in the draft version 7 format also the coinbase and fee bundles. A
bundle consists of [effecting data](#effecting-data) and, where the bundle
needs authorization, [authorizing data](#authorizing-data); the version 7
coinbase bundle has none. In prose the guide writes "bundle" after the first
mention.

Source: [ZIP 248](https://zips.z.cash/zip-0248#protocol-bundles), "Protocol Bundles" (Draft);
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TransactionData`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L700).

### Transaction ID

Aliases: txid, transaction identifier.

The 32-byte identifier of a transaction. For versions 1 to 4 it is the double
SHA-256 hash of the encoded transaction; from version 5 it is a digest of the
[effecting data](#effecting-data) only, so that it does not change when the
[authorizing data](#authorizing-data) changes.

Source: [Protocol specification](references.md#protocol-specification),
[Transaction Identifiers](https://zips.z.cash/protocol/protocol.pdf#txnidentifiers);
[ZIP 244](https://zips.z.cash/zip-0244#txid-digest), "TxId Digest" (Final).

### Transaction proposal

Aliases: proposal step.

The plan for one or more transactions that [input selection](#input-selection)
produces before anything is built: for each step, the inputs, the payments,
the [change outputs](#change-output) and the fee. Each proposal step becomes
one transaction, and a proposal has one or more steps; one concrete source of
a second step is a payment to a [TEX address](#tex-address), which the
greedy input selector stages through an
[ephemeral address](#ephemeral-address) when it processes that recipient. In
prose the guide writes "proposal" after the first mention.

Source: [`zcash_client_backend 0.26.0` `src/proposal.rs` § `Proposal`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L533);
[`zcash_client_backend 0.26.0` `src/proposal.rs` § `multi_step`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L558).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284).

### Transaction version

Aliases: transaction format, version group ID, V4, V5, V6, V7.

The number in the header of a transaction that, from version 3 together with
the version group ID, selects its encoding and the
[transaction bundles](#transaction-bundle) it can carry; versions 1 and 2
have no version group ID. Version 4 carries Sprout and Sapling, version 5
adds Orchard and removes Sprout, version 6 adds Ironwood, and version 7,
proposed in ZIP 248, restructures the format. Zallet decodes versions 1 to 7;
the pinned builder's default version is 4 from Sapling to Canopy, 5 from NU5
to NU6.2 and 6 from NU6.3 to NU8.

Source: [Protocol specification](references.md#protocol-specification),
[Transaction Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#txnencoding);
[ZIP 225](references.md#zip-225) (Final); [ZIP 229](references.md#zip-229)
(Final); [ZIP 248](references.md#zip-248) (Draft);
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `TxVersion`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L135);
[`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `suggested_for_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L283).

### Unspent transaction output

Aliases: UTXO, transparent output, transaction output, TXO.

A transparent output of a mined transaction that no later transaction has
spent. It holds a value and a script that states the condition for spending
it, and it is identified by the [transaction ID](#transaction-id) and the
index of the output. The consensus UTXO set holds mined outputs only, while
the wallet also tracks transparent outputs of unmined transactions and, under
a policy that allows it, can spend them with zero confirmations in a
shielding transaction. ZIP 315 uses "transaction output" (TXO) for a
transparent output or a [shielded note](#shielded-note) alike.

Source: [Protocol specification](references.md#protocol-specification),
[Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions);
[ZIP 315](https://zips.z.cash/zip-0315#terminology), "Terminology" (Draft);
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769).

## Wallet state and synchronization

### Address history

The node's list of the transactions that involve a
[transparent address](#transparent-address) within a range of blocks. A
[chain backend](#chain-backend) built without the feature `spend-index`
provides it, and Zallet uses it to find the transaction that spent a wallet
output that has left the unspent set of its address; with the feature, the
[spend index](#spend-index) takes its place. The Zebra backend always enables
`spend-index` and does not provide it.

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::get_address_tx_ids`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L727);
[`backends/zebra/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L66).

### Address reservation

The marking of the next available transparent addresses of an account and
[key scope](#key-scope), such as the change and ephemeral addresses of a
proposal, as taken by a transaction being
built, together with the [expiry height](#expiry-height) of that
transaction; until released, the address occupies a slot of the
[gap limit](#gap-limit). An address that received an output in a mined
transaction is never issued again. The wallet releases the reservation of an
unused internal or ephemeral address once the block at the expiry height has
`SETTLEMENT_DEPTH` (100) [confirmations](#confirmation) and, for every stored
transaction that pays the address, the transaction is unmined, has a nonzero
expiry height that is equally settled, and was observed absent from the
chain at a tip at or above that expiry height. A reservation without an
expiry height, an unknown chain tip, or an external address prevents the
release.

Source: [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `reserve_next_n_addresses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1452);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `select_addrs_to_reserve`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L1062);
[`zcash_keys 0.18.1` `src/keys/transparent/window.rs` § `SETTLEMENT_DEPTH`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/transparent/window.rs#L22).

### Anchor height

The [block height](#block-height) whose final
[note commitment tree](#note-commitment-tree) state a transaction uses as its
[tree anchor](#tree-anchor): the highest [tree checkpoint](#tree-checkpoint)
at or below the policy depth, which is the [target height](#target-height)
minus the trusted number of the
[confirmations policy](#confirmations-policy). Only scanned heights are
checkpointed. The pinned wallet database returns no anchor height when no
tree holds such a checkpoint, when the trees of the pools disagree on it, or
when a block between it and the policy depth is unscanned; otherwise the
wallet uses one anchor height for all shielded pools of a transaction.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletRead::get_target_and_anchor_heights`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2738);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740).

### Batch decryptor

The task of the [sync engine](#sync-engine) that performs
[trial decryption](#trial-decryption) of queued transactions with the
[scanning keys](#scanning-keys), in batches. It rebuilds those keys from the
stored [unified full viewing keys](#unified-full-viewing-key) when it receives
a reload request. Account-creation paths differ: `z_getnewaccount`,
`z_recoveraccounts` and `z_importkey` send one, while `z_importviewingkey`
adds its account without sending one.

Source: [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `Engine`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L327).

In Zallet: [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467);
[`zallet-core/src/components/json_rpc/methods/get_new_account.rs` § `reload_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L190);
[`zallet-core/src/components/json_rpc/methods/import_viewing_key.rs` § `import_account_ufvk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L155).

### Block locator

A list of the wallet's own block hashes at sampled heights, highest first:
the wallet's tip, then heights at exponentially growing distances below it,
then the floor 1000 blocks below the tip, saturating at genesis; heights for
which the wallet has no hash are skipped. The wallet gives it to the node to
find the [fork point](#fork-point).

In Zallet: [`zallet-core/src/components/sync/locator.rs` § `build_block_locator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/locator.rs#L42);
[`zallet-core/src/components/chain.rs` § `BlockLocator`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L772).

### Chain tip

Aliases: wallet tip.

The highest block of the [best chain](#best-chain) that a party knows. The
tip of the node, the tip of a [chain view](#chain-view) and the wallet tip
can differ at any moment. The pinned wallet database's chain tip is the end
of its [scan queue](#scan-queue), which can be above the highest scanned
block, which in turn can be above the
[fully scanned height](#fully-scanned-height). In prose the guide writes
"tip" after the first mention and says whose tip is meant.

Source: [Protocol specification](references.md#protocol-specification),
[The Block Chain](https://zips.z.cash/protocol/protocol.pdf#blockchain);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `chain_tip_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3712).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L624).

### Chain view

Aliases: chain snapshot.

A handle through which Zallet reads chain data as of one captured
[chain tip](#chain-tip). The trait documents a view as mutually consistent.
The Zebra [chain backend](#chain-backend) pins block, header and tree reads
by height to the ancestry of the captured tip, and fails such a read with
`ViewExpired` when it can no longer serve it; its fork-point, transaction,
transaction-status, spend-status and mempool queries consult the node's live
state, and its mempool stream reports a changed tip as an absent result. In
prose the guide writes "view" after the first mention.

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622);
[`zallet-core/src/components/chain.rs` § `Chain::snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L189);
[`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250);
[`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437).

### Finalized floor

In the Zebra [chain backend](#chain-backend), the height `MAX_REORG_DEPTH`
(1000) blocks below the tip of a [chain view](#chain-view), saturating at
zero: a conservative lookup rule, not Zebra's actual
[finalized state](#finalized-state) boundary. At or below it the backend
resolves a height directly to the hash of the best-chain block at that
height, as data that no longer changes; above it, it walks the view's own
chain from the captured tip to find the hash. Either way it then reads the
block by that hash.

In Zallet: [`backends/zebra/src/chain.rs` § `ZebraChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L239);
[`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250).

### Finalized state

The part of the [best chain](#best-chain) that [Zebra](#zebra) will no longer
reorganize and stores on disk. Zebra finalizes the lowest non-finalized block
when the best chain is longer than its reorganization limit, and can finalize
earlier when its indexes pass a configured size. Zallet's Zebra backend does
not query this boundary: it uses its own
[finalized floor](#finalized-floor), the tip minus 1000, as a conservative
rule.

Source: [`zebra-state 22.0.0` `src/service/finalized_state.rs` § `FinalizedState`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state.rs#L149);
[`zebra-state 22.0.0` `src/service/non_finalized_state.rs` § `should_finalize_root`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/non_finalized_state.rs#L447).

In Zallet: [`backends/zebra/src/chain.rs` § `MAX_REORG_DEPTH`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L55).

### Fork point

The highest block that is both in the wallet's recorded history and on the
node's [best chain](#best-chain). Zallet does not search for it exactly: it
takes the highest entry of its [block locator](#block-locator) that is on the
best chain, or, failing that, steps back 10 blocks at a time until one of its
blocks is, so the block it finds is a common block at or below the true fork
point. After a [reorganization](#reorganization) the wallet performs a
[wallet rewind](#wallet-rewind) to that block, landing on an available
[tree checkpoint](#tree-checkpoint) that can be lower, and scans the new
chain from where it landed.

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L629);
[`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510);
[`zallet-core/src/components/sync.rs` § `FORK_SEARCH_STEP`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L494).

### Full node

Aliases: full validator, validator, backing full node.

A program that downloads every block, checks it against all consensus rules
and maintains the [best chain](#best-chain), the
[treestates](#treestate) and the [mempool](#mempool), and that takes part in
the peer-to-peer network. Zallet is not a full node: it reads chain data from
one and submits transactions to it. The specification distinguishes a full
node, which by definition participates in the peer-to-peer network, from a
full validator, which validates a copy of the block chain obtained from
anywhere.

Source: [Protocol specification](references.md#protocol-specification),
[The Block Chain](https://zips.z.cash/protocol/protocol.pdf#blockchain) and the
change history entry that replaces "full node" by "full validator".

### Fully scanned height

The highest [block height](#block-height) such that the wallet has performed
[trial decryption](#trial-decryption) on that block and on every block below
it down to the [wallet birthday](#wallet-birthday). Because scanning is not
in height order, it can be far below the highest scanned block.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletRead::block_fully_scanned`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2694).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusWriter::set_fully_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L93).

### History recovery

The task of the [sync engine](#sync-engine) that scans the ranges of the
[scan queue](#scan-queue) below the [sync boundary](#sync-boundary), in
batches and in priority order, until the wallet's history is complete back to
the [wallet birthday](#wallet-birthday). It does not handle
[reorganizations](#reorganization).

In Zallet: [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126).

### Lock threshold

The largest number of blocks by which the
[fully scanned height](#fully-scanned-height) can trail the node's
[chain tip](#chain-tip) while the [sync status](#sync-status) still counts as
synced. It is the configuration option `sync.lock_threshold`, with default
100.

In Zallet: [`zallet-core/src/config.rs` § `SyncSection::lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921).

### Locked output

Aliases: output lock.

A [shielded note](#shielded-note) or
[unspent transaction output](#unspent-transaction-output) that the wallet
database marks as reserved for a transaction in preparation, until a recorded
height. By default [input selection](#input-selection) for another
transaction does not choose it; the pinned [spend policy](#spend-policy) can
instead prefer unlocked inputs or prefer locked ones. Balance accounting
reports locked value apart from spendable and pending value. It is unrelated
to the
[keystore lock](#keystore-lock) and the [datadir lock](#datadir-lock).

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance::locked_value`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L283);
[`zcash_client_backend 0.26.0` `src/data_api/locking.rs` § `LockedInputPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/locking.rs#L442).

In Zallet: [`zallet-core/src/components/database/connection.rs` § `lock_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L1034).

### Mempool

Aliases: memory pool.

The set of valid transactions that a [full node](#full-node) holds and relays
but that are not yet in a block. Zallet reads the node's mempool to show
unmined transactions that concern the wallet.

Source: [ZIP 200](https://zips.z.cash/zip-0200#memory-pool), "Memory pool" (Final);
[ZIP 401](references.md#zip-401) (Active).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L684).

### Non-finalized state

The blocks near the node's tip that [Zebra](#zebra) can still replace in a
[reorganization](#reorganization), held in memory as one or more candidate
chains above the [finalized state](#finalized-state).

Source: [`zebra-state 22.0.0` `src/service/non_finalized_state.rs` § `NonFinalizedState`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/non_finalized_state.rs#L55).

In Zallet: [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163).

### Pending balance

Aliases: change pending confirmation, value pending spendability.

The part of an account's balance in one pool that belongs to the wallet but
cannot be spent yet and is neither [uneconomic value](#uneconomic-value) nor
[locked](#locked-output). The wallet database divides it into change that
lacks [confirmations](#confirmation), and all other received value that lacks
confirmations or cannot be spent for another reason, such as a
[witness](#witness) that cannot be built until more blocks are scanned. It
classifies each output in that order: uneconomic first, then locked, then
pending change, then pending spendability.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance::value_pending_spendability`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L319).

In Zallet: [`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `Balance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L114).

### Pruning depth

Aliases: pruning window.

The number of blocks below the wallet's [chain tip](#chain-tip), 100, within
which the wallet keeps a [tree checkpoint](#tree-checkpoint) for every block.
It bounds how far the wallet can rewind without repeating a scan. A
[shielded note](#shielded-note) is reported as spendable only if the blocks
from the start of this window through the policy
[anchor height](#anchor-height) are scanned, not necessarily those up to the
tip; transparent outputs are not subject to this condition.

Source: [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `PRUNING_DEPTH`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L75);
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `note_spendable_at_anchor_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L494).

In Zallet: [`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L557).

### Read-state service

The service of the Zebra state crate that answers read requests about blocks,
transactions, trees and transparent outputs. Zallet's Zebra backend runs one
inside its own process: it opens the database of [zebrad](#zebrad) read-only
for the [finalized state](#finalized-state) and follows zebrad's
[non-finalized state](#non-finalized-state) over a network connection.

Source: [`zebra-state 22.0.0` `src/service.rs` § `ReadStateService`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service.rs#L231).

In Zallet: [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163).

### Reorganization

Aliases: reorg, chain reorganization.

The replacement of the upper blocks of the [best chain](#best-chain) by a
different sequence of blocks with more total work. Transactions in the
replaced blocks return to the unmined state unless the new blocks also
contain them, and the wallet has to undo what it recorded above the
[fork point](#fork-point).

Source: [ZIP 200](https://zips.z.cash/zip-0200#chain-reorganization), "Chain reorganization"
(Final); [Protocol specification](references.md#protocol-specification),
[The Block Chain](https://zips.z.cash/protocol/protocol.pdf#blockchain).

In Zallet: [`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510).

### Scan queue

The table of the wallet database that holds the
[scan ranges](#scan-range). Together the ranges cover every height from the
[wallet birthday](#wallet-birthday) to the wallet's
[chain tip](#chain-tip), and the queue is the wallet's record of what has
been scanned.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletRead::suggest_scan_ranges`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L2723).

In Zallet: [`zallet-core/src/components/sync.rs` § `select_initial_scan_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L304).

### Scan range

Aliases: scan priority.

A half-open interval of [block heights](#block-height) with a scan priority.
The priority says whether the range is already scanned, is to be ignored, or
is to be scanned, and how urgently: a range that verifies continuity after a
[reorganization](#reorganization) comes first.

Source: [`zcash_client_backend 0.26.0` `src/data_api/scanning.rs` § `ScanRange`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/scanning.rs#L39).

### Scanning keys

The keys with which the wallet performs
[trial decryption](#trial-decryption): for each account, for each shielded
pool for which its [unified full viewing key](#unified-full-viewing-key) has
an item, and for each [key scope](#key-scope), an
[incoming viewing key](#incoming-viewing-key) and the key that derives
[nullifiers](#nullifier). They are derived from the accounts' stored unified
full viewing keys and rebuilt only when the
[batch decryptor](#batch-decryptor) reloads them.

Source: [`zcash_client_backend 0.26.0` `src/scanning.rs` § `ScanningKeys`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L275).

In Zallet: [`zallet-core/src/components/sync.rs` § `WalletSync::build_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L144).

### Shard

A subtree of a [note commitment tree](#note-commitment-tree) that covers 2^16
consecutive leaves. The wallet stores each tree as shards plus the levels
above them, so that it can hold the parts of the tree that contain its own
notes and leave the rest as [subtree roots](#subtree-root).

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `SAPLING_SHARD_HEIGHT`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L189);
[`shardtree 0.8.2` `src/lib.rs` § `ShardTree`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L150).

### Spend index

An index of the node, from a spent input to the transaction that spends it.
With the build feature `spend-index`, Zallet's Zebra backend first decides
from the node's UTXO set whether a transparent output is spent, and only then
uses the index to name the spending transaction; a spent output without an
index entry is reported as spent by an unknown transaction. Without the
feature, Zallet detects transparent spends from the history of each
address.

Source: [`zebra-state 22.0.0` `src/request.rs` § `Spend`](https://docs.rs/crate/zebra-state/22.0.0/source/src/request.rs#L50).

In Zallet: [`zallet-core/src/components/chain.rs` § `SpendStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L873);
[`zallet-core/src/components/chain.rs` § `SpentSpenderUnknown`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L880).

### Spendable balance

The part of an account's balance in one pool that the wallet could spend under
a given [confirmations policy](#confirmations-policy): the value of the
outputs that have the [confirmations](#confirmation) that the policy
requires, are not
[locked outputs](#locked-output), are not
[uneconomic value](#uneconomic-value) and, for a note, have a
[witness](#witness) that can be built at the
[anchor height](#anchor-height). Zallet's balance methods evaluate it under
a symmetrical policy derived from `minconf`, which differs from the policy
its send methods build with, and do not report the locked value.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance::spendable_value`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L275).

In Zallet: [`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `Balance`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L114).

### Steady-state sync

The task of the [sync engine](#sync-engine) that applies each new block above
the wallet's [chain tip](#chain-tip) in order, detects and resolves
[reorganizations](#reorganization) and
[tree divergence](#tree-divergence), and follows the [mempool](#mempool).

In Zallet: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824).

### Subtree root

The root hash of one complete [shard](#shard), with the height of the block
that completed it. The wallet obtains the subtree roots of each tree from the
node, which lets it build a [witness](#witness) for a note without scanning
the blocks that filled the other shards.

Source: [`zcash_client_backend 0.26.0` `src/data_api/chain.rs` § `CommitmentTreeRoot`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/chain.rs#L185).

In Zallet: [`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30).

### Sync boundary

The [block height](#block-height) that divides the work of the
[sync engine](#sync-engine): [steady-state sync](#steady-state-sync) works
above it and [history recovery](#history-recovery) below it. It is the larger
of its previous value and the node's tip minus 100, so it never decreases
while the process runs. When steady-state sync starts, it takes a range that
verifies continuity as it is and truncates any other initial range to start
at the boundary, inclusive; history recovery scans the remainder below it. In prose the guide writes "boundary" after the first
mention.

In Zallet: [`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282);
[`zallet-core/src/components/sync.rs` § `select_initial_scan_range`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L304).

### Sync engine

The component of Zallet that keeps the wallet database consistent with the
chain. It runs four long-lived tasks: [steady-state sync](#steady-state-sync),
[history recovery](#history-recovery), the
[batch decryptor](#batch-decryptor) and the service of
[transaction data requests](#transaction-data-request).

In Zallet: [`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160).

### Sync gate

The check that the [sync status](#sync-status) is synced, made at the start
of `getbalances`, `z_getbalanceforaccount`, `z_gettotalbalance`,
`listunspent`, `getnotescount`, `z_sendmany`, `z_shieldcoinbase`,
`pczt_create` and `pczt_extract`; `z_sendfromaccount` does not make it.
Otherwise the method fails with a [legacy error code](#legacy-error-code):
−10 while catching up and −2 while recovering.

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131);
[`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047).

### Sync status

The state that the [sync engine](#sync-engine) publishes about the usability
of the wallet. It has three values. Recovering, when a divergence from the
chain was detected and the wallet is rolling back and scanning again, takes
precedence. Synced means that the wallet has reached the node's tip and its
[fully scanned height](#fully-scanned-height) is within the
[lock threshold](#lock-threshold) of that tip; it does not mean that all
history is scanned. Otherwise the status is catching up.

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L28);
[`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59).

### Transaction data request

Aliases: enhancement request, transaction enhancement.

A request that the wallet database issues for chain data that scanning did
not provide: the full data of a transaction (enhancement), the mined status
of a transaction, the transactions that involve a transparent address in a
range of heights, or the spend of a transparent output. One task of the
[sync engine](#sync-engine) answers these requests from the node.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `TransactionDataRequest`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L1427).

In Zallet: [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347).

### Tree checkpoint

Aliases: retained checkpoint.

A record, in the wallet's copy of a
[note commitment tree](#note-commitment-tree), of the size of the tree at the
end of one block. The wallet can compute a [tree anchor](#tree-anchor) and
[witnesses](#witness) at a checkpoint and can rewind the tree to one. It keeps
the checkpoints within the [pruning depth](#pruning-depth), and it retains
those on a fixed grid of heights for longer. In prose the guide writes
"checkpoint" after the first mention.

Source: [`shardtree 0.8.2` `src/store.rs` § `Checkpoint`](https://docs.rs/crate/shardtree/0.8.2/source/src/store.rs#L314).

In Zallet: [`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702).

### Tree divergence

The condition in which the wallet's copy of a
[note commitment tree](#note-commitment-tree) contradicts the tree state that
the chain reports, so that a scan or a tree update fails. It can occur with
the wallet on the [best chain](#best-chain), so the search for a
[fork point](#fork-point) does not resolve it.

In Zallet: [`zallet-core/src/components/sync.rs` § `is_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L586).

### Tree recovery ladder

The sequence of increasing depths, 1, 100, 288, 1152, 4608 and 18432 blocks
below the wallet's tip, to which [steady-state sync](#steady-state-sync)
rewinds the wallet on successive attempts to resolve a
[tree divergence](#tree-divergence). Each target is floored at the
[wallet birthday](#wallet-birthday). Recovery gives up when the ladder is
exhausted or a rewind makes no downward progress, and the attempt count is
reset only after sync passes the highest height that the failed attempts
reached.

In Zallet: [`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L557);
[`zallet-core/src/components/sync.rs` § `tree_recovery_target`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L652);
[`zallet-core/src/components/sync.rs` § `recover_from_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L741).

### Uneconomic value

The value of the [shielded notes](#shielded-note) and transparent outputs of
an account whose individual value is at most the
[marginal fee](#marginal-fee), so that spending one costs at least what it
holds. Input selection does not choose such an output, and the value is
reported apart from the [spendable balance](#spendable-balance). It is a
different test from relay [dust](#dust).

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `Balance::uneconomic_value`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L332);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3112);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3148).

### Wallet birthday

Aliases: birthday height, account birthday.

The [block height](#block-height) below which an account is taken to have no
transactions, so that the wallet does not scan below it. Each account has a
birthday, and the wallet birthday is the lowest of them.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `AccountBirthday`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L3949).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `fetch_account_birthday`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L215).

### Wallet rewind

Aliases: wallet truncation.

The removal from the wallet database of chain state above a given
[block height](#block-height): the wallet truncates its note commitment trees
to a [tree checkpoint](#tree-checkpoint) at or below that height, marks the
heights above it as unscanned in the [scan queue](#scan-queue), deletes the
blocks above it, and returns the transactions and transparent outputs mined
above it to the unmined state. It keeps the sent and received notes, which
can hold data that rescanning cannot recover. The caller resumes from the
height that the rewind actually reached, which can be lower than the
requested one.

Source: [`zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletWrite::truncate_to_height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L4814);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804).

In Zallet: [`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702).

### Zebra

The [full node](#full-node) implementation maintained by the Zcash Foundation.
It is the only node that Zallet's shipped
[backend binary](#backend-binary) supports.

Source: [Zebra](references.md#zebra).

### zebrad

The executable of [Zebra](#zebra). Zallet runs beside one zebrad process on
the same host, reads its state database and uses its JSON-RPC interface.

Source: [Zebra](references.md#zebra).

In Zallet: [`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59).

## Zallet architecture

### Backend binary

Aliases: backend name.

An executable named `zallet-<backend>` that contains the whole wallet,
compiled together with the code for one [chain backend](#chain-backend). The
only backend binary that Zallet ships is `zallet-zebra`. The
[launcher](#launcher) selects one and executes it.

In Zallet: [`zallet/src/main.rs` § `backend_binary_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L61);
[`zallet-core/src/config.rs` § `BackendName`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L36).

### Beta acknowledgement flag

A command-line flag with a deliberately long name beginning
`--this-is-beta-code-and-you-will-need-to-`, which some commands require while
Zallet is in beta. The operator passes it to acknowledge that the result of
the command, such as an example configuration or a migrated wallet, will have
to be created again with a later release.

In Zallet: [`zallet-core/src/cli.rs` § `this_is_beta_code_and_you_will_need_to_recreate_the_example_later`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L141).

### Chain backend

Aliases: chain source, chain interface.

The implementation of Zallet's chain interface for one
[full node](#full-node): the code that supplies [chain views](#chain-view),
the [mempool](#mempool) and transaction submission. The chain interface is a
set of traits in the core crate, and the Zebra backend, in its own crate,
implements them.

In Zallet: [`zallet-core/src/components/chain.rs` § `Chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L141);
[`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59).

### Consensus compatibility check

The comparison, made at startup, between the
[network upgrades](#network-upgrade) and [activation heights](#activation-height)
that the node reports and those that this build of Zallet schedules. Zallet
refuses to start if a disagreement has already taken effect on the node's
chain, and sets a [shutdown height](#shutdown-height) if the first
disagreement is still ahead.

In Zallet: [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517).

### Launcher

The executable named `zallet`. It contains no wallet code: it uses the
command-line arguments that locate the configuration file to find it, takes
the [backend binary](#backend-binary) from its `backend` key or the default
`zebra`, looks for that binary beside itself and then on `PATH`, and runs it
with the same arguments: on Unix it replaces itself with the backend, on
Windows it runs the backend as a child process.

In Zallet: [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220);
[`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181);
[`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198).

### Lockstep

The rule that every crate of the wallet stack, that is, the wallet database
crate and the crates whose types it stores, resolves to the same set of
versions and sources in the lockfile of every workspace, and that the shipped
packages carry one version. A script run in continuous integration compares
these sets across the lockfiles; it does not require a single version within
one graph, and it exempts a listed chain-source-only crate version. Every
[backend binary](#backend-binary) opens the same wallet database, so
different versions could read and write it with different rules.

In Zallet: [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35);
[`utils/check-lockstep.sh` § `CHAIN_SOURCE_ONLY`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L68);
[`utils/check-lockstep.sh` § `resolved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L91).

### Merchant terminal build

The build of Zallet, selected by the compile-time setting
`zallet_build = "merchant_terminal"`, that omits everything that handles
spending keys: it can watch for payments and cannot spend. The alternative is
the [wallet build](#wallet-build).

In Zallet: [`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L45).

### Shutdown height

The [block height](#block-height) at which the
[sync engine](#sync-engine) stops Zallet deliberately, because the
[consensus compatibility check](#consensus-compatibility-check) found that
the node and this build disagree about the rules from that height.

In Zallet: [`zallet-core/src/components/sync.rs` § `shutdown_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L164).

### Wallet build

The default build of Zallet, selected by the compile-time setting
`zallet_build = "wallet"`, which includes the [keystore](#keystore) and every
method that creates or signs transactions. The alternative is the
[merchant terminal build](#merchant-terminal-build).

In Zallet: [`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L45).

## Storage and key custody

### age encryption

Aliases: age.

A file encryption format in which a file is encrypted to one or more
[age recipients](#age-recipient) and decrypted with a matching
[age identity](#age-identity). Zallet uses it to encrypt every secret that the
[keystore](#keystore) stores.

Source: [age](references.md#age);
[`age 0.12.1` `src/lib.rs` § `Recipient`](https://docs.rs/crate/age/0.12.1/source/src/lib.rs#L331).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191).

### age identity

The private half of an [age encryption](#age-encryption) key pair, with which
a file is decrypted. Zallet keeps its identity in the
[encryption identity file](#encryption-identity-file), in plain or
passphrase-encrypted form; with a plain file the decrypted identity stays in
memory for the life of the process, and with an encrypted one only while the
keystore is unlocked.

Source: [`age 0.12.1` `src/lib.rs` § `Identity`](https://docs.rs/crate/age/0.12.1/source/src/lib.rs#L293).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::unlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L354).

### age recipient

The public half of an [age encryption](#age-encryption) key pair, to which a
file is encrypted. The keystore records its recipients in the wallet database,
so it can encrypt and store new secrets while it is locked.

Source: [`age 0.12.1` `src/lib.rs` § `Recipient`](https://docs.rs/crate/age/0.12.1/source/src/lib.rs#L331).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482).

### Backup confirmation

Aliases: confirmed backup, unconfirmed backup.

The operator's statement that a [mnemonic phrase](#mnemonic-phrase) in the
[keystore](#keystore) has been recorded outside the wallet, given with
`zallet confirm-backup`. A phrase that Zallet generated or that the
[zcashd wallet migration](#zcashd-wallet-migration) stored starts unconfirmed;
one supplied with `zallet import-mnemonic` counts as confirmed. Unless the
option `keystore.require_backup` is disabled (its default on regtest),
`z_getnewaccount`, `z_recoveraccounts` and, for an account with a recorded
derivation, `z_getaddressforaccount` refuse with −18 while the phrase of the
[wallet seed](#wallet-seed) is unconfirmed. Of the commands, only
`zallet regtest generate-account-and-miner-address` makes the check, and
`pczt_sign` derives spending keys without it. A [legacy seed](#legacy-seed)
has no phrase to confirm, so the check always fails for an account derived
from one.

In Zallet: [`zallet-core/src/components/keystore.rs` § `BackupStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L159);
[`zallet-core/src/components/keystore.rs` § `KeyStore::confirm_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L755);
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82);
[`zallet-core/src/components/keystore/zewif.rs` § `BackupStatus::Unconfirmed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L155);
[`zallet-core/src/commands/regtest/generate_account_and_miner_address.rs` § `backup_required`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/regtest/generate_account_and_miner_address.rs#L61);
[`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192).

### Connection pool

The bounded set of open SQLite connections to the
[wallet database](#wallet-database) that the tasks of the process share. By
default its size is twice the number of processors and at least 8, because
the [sync engine](#sync-engine) keeps 4 connections for the life of the
process and 4 are reserved for other work. A size set with
`database.max_connections` is used as given, without that floor, so a small
value can leave no connection for foreground requests.

In Zallet: [`zallet-core/src/components/database/connection.rs` § `pool_max_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L76);
[`zallet-core/src/components/database/connection.rs` § `with_foreground_headroom`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L86);
[`zallet-core/src/components/database/connection.rs` § `pool_with_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L103).

### Data directory

Aliases: datadir.

The directory against which Zallet resolves the paths of what it stores for
one wallet: by default the configuration file, the
[wallet database](#wallet-database), the
[encryption identity file](#encryption-identity-file), the
[datadir lock](#datadir-lock) and the cookie file. A relative path is joined
to it, while an absolute path configured for a file places that file outside
it. Its default is `$HOME/.zallet`.

In Zallet: [`zallet-core/src/commands.rs` § `resolve_datadir_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L101);
[`zallet-core/src/commands.rs` § `resolve_config_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L115).

### Datadir lock

An exclusive lock on a file in the [data directory](#data-directory), held for
the life of the process, which prevents two Zallet processes from using the
same data directory at once.

In Zallet: [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58).

### Encryption identity file

The file, by default in the [data directory](#data-directory), that
contains the [age identity](#age-identity) of the keystore. It is either a
plain identity file, in which case the keystore is never locked and a lock
request does nothing, or an identity file that is itself encrypted with a
passphrase, in which case the keystore starts locked.
The wallet database is useless for spending without it.

In Zallet: [`zallet-core/src/config.rs` § `KeyStoreSection::encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L180);
[`zallet-core/src/components/keystore.rs` § `lock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L446).

### Extension tables

The tables that Zallet adds to the [wallet database](#wallet-database) beside
the tables of the upstream wallet schema. Their names begin with `ext_zallet_`.
They hold the keystore's ciphertexts and recipients and Zallet's own metadata.

Source: [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `ExtensionTransaction`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509).

In Zallet: [`zallet-core/src/components/database/ext.rs` § `TABLE_WALLET_METADATA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext.rs#L25);
[`zallet-core/src/components/keystore/db.rs` § `TABLE_MNEMONICS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L60).

### Extension transaction

One database transaction of the [wallet database](#wallet-database) that
carries both upstream wallet operations and statements on the
[extension tables](#extension-tables), so that they commit or roll back
together. The extension handle may read any table but may write only to
tables whose names begin with `ext_`, and may not change the schema or
control the transaction.

Source: [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transactionally_with_extension`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L825);
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `ExtensionTransaction`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509).

In Zallet: [`zallet-core/src/components/json_rpc/methods/import_key.rs` § `transactionally_with_extension`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L193).

### Keystore

The component of Zallet that stores secret key material, encrypted with
[age encryption](#age-encryption), in
[extension tables](#extension-tables), and that decrypts it when a
transaction is to be signed. It stores
[mnemonic phrases](#mnemonic-phrase), [legacy seeds](#legacy-seed) and
[standalone keys](#standalone-key).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191).

### Keystore lock

Aliases: locked keystore, unlocked keystore.

The state of the [keystore](#keystore) in which no
[age identity](#age-identity) is in memory, so that no secret it stores can be
decrypted and Zallet cannot sign with its own keys. Viewing, synchronization,
the storage of new secrets, the creation of a watch-only
[partially created Zcash transaction](#partially-created-zcash-transaction)
and signing outside Zallet do not depend on it. Only a passphrase-encrypted
[encryption identity file](#encryption-identity-file) can be locked;
unlocking decrypts it with the passphrase. Methods that check the lock up
front fail with −13; `z_sendmany`, `z_shieldcoinbase`, `z_sendfromaccount`
and `signmessage` fail with −20 instead. In prose the guide writes "locked"
and "unlocked" after the first mention.

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::is_locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L309);
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64);
[`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `map_wallet_locked_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L169).

### Legacy seed

Aliases: legacy HD seed.

The 32-byte [wallet seed](#wallet-seed) of a [zcashd](#zcashd) wallet created
with HD support before version 4.7.0, which was generated directly as random
bytes and has no [mnemonic phrase](#mnemonic-phrase); a wallet older still,
from before HD support, has no seed at all. The
[zcashd wallet migration](#zcashd-wallet-migration) reads it from the
`hdseed` or `chdseed` record and computes from it the
[reconstructed mnemonic](#reconstructed-mnemonic) of a wallet that has no
recorded phrase. The keystore stores the seed itself encrypted, apart from the
mnemonic phrases.

Source: [`zcashd` `src/wallet/wallet.cpp` § `GenerateNewSeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4204);
[`zewif-zcashd 0.1.0-rc.9` `src/zcashd_parser.rs` § `parse_hdseed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/zcashd_parser.rs#L839).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L783).

### Relock

Aliases: relock task, unlock timeout.

The automatic return of the [keystore](#keystore) to the locked state when
the timeout given to the unlock method expires. A task started at unlocking
performs it by discarding the [age identities](#age-identity) from memory. An
unlock at the terminal at startup has no timeout and lasts for the process.

In Zallet: [`zallet-core/src/components/keystore.rs` § `RelockTask`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L150);
[`zallet-core/src/components/keystore.rs` § `unlock_on_terminal`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L429).

### Schema migration

Aliases: database migration.

A versioned change to the [wallet database](#wallet-database), to its table
definitions or to the data it holds, applied when the database is opened; if
a migration that needs the wallet seed cannot run, opening fails. The
upstream wallet schema and Zallet's [extension tables](#extension-tables)
each have their own series, and each migration is identified by a UUID and
names the migrations it depends on.

Source: [schemerz](references.md#schemerz).

In Zallet: [`zallet-core/src/components/database.rs` § `Database::open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66).

### Standalone key

Aliases: imported key, standalone transparent key, standalone Sapling key.

A transparent private key or a Sapling extended [spending key](#spending-key)
that the [keystore](#keystore) stores by itself, encrypted, and not only as
part of a [wallet seed](#wallet-seed). A key that is not derived from a seed
of the wallet can be stored only in this form, and a backup of the mnemonic
phrases does not cover it. The form does not show the origin of a key: the
[zcashd wallet migration](#zcashd-wallet-migration) stores in it the
transparent and Sapling spending keys that it reads from the zcashd wallet,
including those derived from its seed, and skips with a warning a transparent
key that it cannot convert. At this baseline Zallet reads a stored Sapling key
only to export it, and does not spend with it.

Source: [`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L82).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_standalone_transparent_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L866);
[`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047).

### Wallet database

Aliases: `wallet.db`.

The SQLite database file, by default `wallet.db` in the
[data directory](#data-directory), that holds the persistent wallet state;
the [encryption identity file](#encryption-identity-file) is separate, and
[asynchronous operations](#asynchronous-operation) are held only in memory.
Its schema is
that of the pinned upstream wallet crate, to which Zallet adds
[extension tables](#extension-tables).

Source: [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `WalletDb`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L337).

In Zallet: [`zallet-core/src/components/database.rs` § `Database`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L55).

## JSON-RPC and operations

### Asynchronous operation

Aliases: async operation, operation ID, operation identifier, opid.

A long-running request that a method starts in the background, returning at
once an operation ID of the form `opid-<UUID>`. The caller polls for the
state of the operation, reported as `queued`, `executing`, `cancelled`,
`failed` or `success`, and for its result; retrieving the result of a
finished operation removes it. Operations are held in a bounded queue in
memory, which evicts the oldest finished operations when full and refuses a
new one when every held operation is unfinished, and they do not survive a
restart. In prose the guide writes "operation" after the first
mention.

Source: [`zcashd` `src/asyncrpcoperation.h` § `AsyncRPCOperation`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/asyncrpcoperation.h#L40).

In Zallet: [`zallet-core/src/components/json_rpc/asyncop.rs` § `AsyncOperation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L106);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationId`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L24);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationQueue`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L259).

### Bind policy

The rule that decides whether the [JSON-RPC](#json-rpc) server will listen on
a configured address. A loopback address is accepted. Any other address is
refused at startup unless the operator has explicitly accepted that the
interface is served without transport encryption.

In Zallet: [`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45).

### Cookie authentication

Aliases: cookie file.

The authentication scheme in which Zallet generates a random password at
startup, writes it with the user name `__cookie__` to the file `.cookie` in
the [data directory](#data-directory), replacing a file left by an earlier
run, and attempts to delete the file at shutdown, logging a failure. A
client that can read the file can authenticate, without any configured
credentials.

Source: [`zcashd` `src/rpc/protocol.cpp` § `GenerateAuthCookie`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.cpp#L82).

In Zallet: [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44);
[`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L26).

### Fund source

The parsed form of the `fund_source` parameter of `z_sendfromaccount` and
`pczt_create`, which restricts the funds of the given account that can be
spent: `"orchard"` for Orchard-protocol notes, in the Orchard and Ironwood
pools; `"sapling"`; `"any_transparent"`; or a nonempty array of transparent
addresses of the account, sorted and deduplicated when parsed. It determines
the [spend policy](#spend-policy), which never spends coinbase outputs.

In Zallet: [`zallet-core/src/components/json_rpc/fund_source.rs` § `FundSource`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L24).

### JSON-RPC

Aliases: RPC, RPC method, JSON-RPC method.

The request and response protocol, carried over HTTP, through which every
client uses a running Zallet. Zallet's methods keep the names and, where
possible, the behaviour of the wallet methods of [zcashd](#zcashd). In prose
the guide writes "method" for one named procedure.

Source: [JSON-RPC](references.md#json-rpc).

In Zallet: [`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123).

### Legacy error code

Aliases: legacy code.

A negative integer error code with the meaning that [zcashd](#zcashd), and
Bitcoin Core before it, gave it, such as −4 for a wallet error or −13 for a
locked wallet. Zallet returns these codes so that existing clients can keep
their error handling, though not always with zcashd's choice: its send
methods and `signmessage` report a locked [keystore](#keystore) with −20.

Source: [`zcashd` `src/rpc/protocol.h` § `RPCErrorCode`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.h#L33).

In Zallet: [`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13).

### Legacy pool account

Aliases: legacy pool, legacy pool of funds.

The one [wallet account](#wallet-account) that Zallet treats as the pool of
funds that a [zcashd](#zcashd) wallet held outside its numbered accounts: the
[legacy account](#legacy-account) of the seed whose
[seed fingerprint](#seed-fingerprint) the option
`features.legacy_pool_seed_fingerprint` names. A
[legacy Sapling child account](#legacy-sapling-child-account) of the same seed
is not part of it. The seed is that of a mnemonic phrase, and not a
[legacy seed](#legacy-seed). `z_sendmany` with the source `ANY_TADDR` spends
from it, and the `import-address` command imports into it when no account is
given; with the option unset, the wallet has none and such requests are
rejected. Not every method that zcashd defined over the whole wallet uses it:
`z_gettotalbalance`, for example, sums all accounts.

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1372);
[`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332);
[`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `get_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L129);
[`zallet-core/src/commands/import_address.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L49).

### OpenRPC

A format for a machine-readable description of a
[JSON-RPC](#json-rpc) interface: its methods, parameters and results. Zallet
generates the method descriptions at build time and assembles the document
from them on each call of `rpc.discover`, a method of the wallet interface.

In Zallet: [`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `RpcMethod`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L41);
[`zallet-core/build.rs` § `generate_rpc_openrpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L70);
[`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L20).

### Proving slots

The two permits that bound how many transactions the process proves at the
same time: `z_sendmany`, `z_shieldcoinbase`, `pczt_prove` and the
finalization step of `pczt_extract` each take one before creating or
verifying a [zero-knowledge proof](#zero-knowledge-proof). The proving step
takes its permit before its database connection, so the limit bounds the
connections that proving work holds; earlier steps of a method, such as the
preflight of `z_sendmany`, can use a connection before any permit.

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L165);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L262).

### Signing hints

The two proprietary fields, the [seed fingerprint](#seed-fingerprint) and the
account index, that Zallet writes into a
[partially created Zcash transaction](#partially-created-zcash-transaction)
when it creates one for an account with a recorded derivation, so that the
signing method can find the keys of the spending account. Zallet writes none
for an account without one, such as a view-only account, and creates no such
transaction for a
[legacy Sapling child account](#legacy-sapling-child-account). Another
producer can write the same fields, so their presence does not prove where the
transaction came from. If the fields are absent, or name a seed for which the
keystore has no mnemonic phrase, such as a [legacy seed](#legacy-seed),
`pczt_sign` adds no signature, and with `strict` set it fails with −25 if an
input remains unsigned.

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `SigningHints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L91);
[`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `key_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L225);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `read_signing_hints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L110);
[`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `read_signing_hints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L152).

### Spend policy

The restriction on which funds [input selection](#input-selection) can
choose: the set of [shielded pools](#shielded-pool) whose notes it can spend,
and whether, and from which addresses, it can spend transparent outputs. The
pinned type also carries how [locked outputs](#locked-output) are treated
(excluded by default, or preferred last or first) and a note-selection
strategy. Zallet derives it from the [fund source](#fund-source) where one is
given.

Source: [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `SpendPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L641);
[`zcash_client_backend 0.26.0` `src/data_api/locking.rs` § `LockedInputPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/locking.rs#L442).

In Zallet: [`zallet-core/src/components/json_rpc/fund_source.rs` § `FundSource::spend_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L107).

## zcashd

### Berkeley DB

Aliases: BDB.

The embedded key-value database library in which [zcashd](#zcashd) stores its
wallet. The file format depends on the library version. Zallet does not link
the library: it reads the text record dump of the `db_dump` utility, taken
from the given zcashd installation, else from the vendored Berkeley DB 6.2
build, else from `PATH`.

Source: [ZIP 400](https://zips.z.cash/zip-0400#specification), "Specification" (Draft);
[`zcashd` `src/wallet/db.h` § `CDB`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.h#L94).

In Zallet: [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `collect_records`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L114);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `db_dump`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L142).

### Emergency recovery phrase

The name that [zcashd](#zcashd) gives to the
[mnemonic phrase](#mnemonic-phrase) of its wallet. From version 4.7.0, zcashd
by default requires the operator to confirm a backup of it before the wallet
generates new spending keys and addresses from it; the option
`-walletrequirebackup=false` lifts the requirement, and on regtest it is off.
Zallet's counterpart is the [backup confirmation](#backup-confirmation).

Source: [`zcashd` `src/wallet/rpcwallet.cpp` § `walletconfirmbackup`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L2210);
[`zcashd` `src/wallet/rpcwallet.cpp` § `EnsureWalletIsBackedUp`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L105);
[`zcashd` `src/chainparams.cpp` § `fRequireWalletBackup`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/chainparams.cpp#L941).

### Initial block download

Aliases: IBD.

The state of [zcashd](#zcashd) while it is still downloading and validating
the chain up to the present. In this state the zcashd send methods fail with
error code −10, and wallet methods not marked safe in safe mode fail with −28.
Zallet returns −10 from the [sync gate](#sync-gate) while its
[sync status](#sync-status) is catching up.

Source: [`zcashd` `src/main.cpp` § `IsInitialBlockDownload`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L2350);
[`zcashd` `src/wallet/rpcwallet.cpp` § `ThrowIfInitialBlockDownload`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L121);
[`zcashd` `src/wallet/rpcwallet.cpp` § `OnWalletRPCPreCommand`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L6058).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131).

### Keypool

Aliases: key pool.

The set of transparent keys that [zcashd](#zcashd) generates ahead of use and
stores in its wallet, so that a backup of the wallet file also covers the
next addresses to be handed out. Zallet has no pool of pregenerated keys: it
derives and stores the transparent addresses of the watch window of the
[gap limit](#gap-limit) ahead of use, and every key is recoverable from the
[wallet seed](#wallet-seed).

Source: [`zcashd` `src/wallet/wallet.h` § `CKeyPool`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L107).

### Master key

Aliases: wallet passphrase, encrypted wallet.

In an encrypted [zcashd](#zcashd) wallet, the random key that encrypts the
wallet's secret keys and that is itself stored encrypted under a key derived
from the wallet passphrase. It is not a [spending key](#spending-key) and has
no relation to [hierarchical derivation](#hierarchical-derivation).

Source: [`zcashd` `src/wallet/crypter.h` § `CMasterKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/crypter.h#L39).

### Minted mnemonic

A fresh 24-word [mnemonic phrase](#mnemonic-phrase) that the
[zcashd wallet migration](#zcashd-wallet-migration) generates when the
[interchange document](#zcash-wallet-interchange-format) has neither a
recorded nor a [reconstructed mnemonic](#reconstructed-mnemonic), so that the
[legacy account](#legacy-account) has a derivation root. This is the case for
a wallet from before HD support, and for one whose reconstructed mnemonic is
withheld. The phrase never existed in [zcashd](#zcashd), is unrelated to any
seed of the wallet, and differs in each run of the migration.

In Zallet: [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mint_legacy_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1174);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `has_seedless_legacy_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1149).

### Opportunistic shielding

The rule of [zcashd](#zcashd)'s [input selection](#input-selection) that,
when the send may draw on more than one pool, the available Sapling and
Orchard notes together do not cover the amount, and transparent outputs must
therefore be spent, selects every available transparent output rather than
only as many as the amount needs. The transaction reveals its
transparent sender in either case, and the excess value becomes the change of
the transaction, so it leaves the [transparent pool](#transparent-pool)
whenever the change goes to a shielded address.

Source: [`zcashd` `src/wallet/wallet.cpp` § `SpendableInputs::LimitToAmount`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L7901);
[`zcashd` `src/wallet/wallet.cpp` § `opportunisticShielding`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L8076).

### Payment disclosure

An experimental feature of [zcashd](#zcashd) by which the sender of a Sprout
payment could prove to a third party that the payment was made, using data
kept in a separate database. Zallet has no counterpart.

Source: [`zcashd` `src/wallet/paymentdisclosure.h` § `PaymentDisclosure`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/paymentdisclosure.h#L121).

### Rebroadcast

Aliases: resend.

The periodic relay, by [zcashd](#zcashd), of its own wallet transactions that
are not yet mined, when transaction broadcast is enabled. The first call only
schedules the next attempt, at a random delay of up to 30 minutes; at an
attempt, and only if the best block is not older than the last resend, it
relays the non-coinbase wallet transactions that are in its
[mempool](#mempool), at depth 0, and were received at least five minutes
before that block's time. Zallet has no counterpart: it submits a
transaction to its node at most once, at the end of the method that created
it, and only when the option `external.broadcast` is enabled.

Source: [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ResendWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5124);
[`zcashd` `src/wallet/wallet.cpp` § `CWalletTx::RelayWalletTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4874);
[`zcashd` `src/wallet/wallet.cpp` § `ResendWalletTransactionsBefore`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5100).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661).

### Reconstructed mnemonic

The [mnemonic phrase](#mnemonic-phrase) that the
[zcashd wallet migration](#zcashd-wallet-migration) computes from the
[legacy seed](#legacy-seed) of a wallet with no recorded phrase: the English
BIP 39 phrase whose entropy is the 32-byte seed. The crate that reads
[`wallet.dat`](#walletdat) computes it, and withholds it if the
[seed fingerprint](#seed-fingerprint) in the mnemonic HD chain record names
another seed; it does not compare the fingerprints of the legacy seed or of
the Sapling key metadata. [zcashd](#zcashd) 4.7.0, on upgrading such a wallet,
used its selected language and incremented the first byte until the account 0
and legacy keys derived; the two agree if that language was English and zcashd
accepted the first candidate. The keystore stores the phrase and the legacy
seed, or the legacy seed alone if the phrase is withheld. It differs from a
[minted mnemonic](#minted-mnemonic), which is new.

Source: [`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15);
[`zcashd` `src/zcash/address/mnemonic.cpp` § `MnemonicSeed::FromLegacySeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/mnemonic.cpp#L50);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `derive_legacy_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L26);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `fallback_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L39).

In Zallet: [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mnemonic_fingerprint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1140).

### Record type

Aliases: wallet record.

The string at the start of the key of each [Berkeley DB](#berkeley-db) entry
in [`wallet.dat`](#walletdat), which says what the entry holds: for example a
key, a transaction, the seed or the account metadata.

Source: [ZIP 400](https://zips.z.cash/zip-0400#specification), "Specification" (Draft);
[`zcashd` `src/wallet/walletdb.cpp` § `ReadKeyValue`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L365).

### RPC warm-up

Aliases: warm-up error.

The period at the start of [zcashd](#zcashd), until its initialization
finishes, during which its [JSON-RPC](#json-rpc) server answers every call
with error code −28 (`RPC_IN_WARMUP`) and a message that names the current
startup step. Zallet keeps the code as `InWarmup` and returns it, with the
message "Wallet sync required", from methods that need wallet state that the
[sync engine](#sync-engine) has not produced yet.

Source: [`zcashd` `src/rpc/server.cpp` § `fRPCInWarmup`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/server.cpp#L474);
[`zcashd` `src/rpc/protocol.h` § `RPC_IN_WARMUP`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.h#L54).

In Zallet: [`zallet-core/src/components/json_rpc/server/error.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L39);
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173).

### Safe mode

The state in which [zcashd](#zcashd) refused wallet methods because it had
detected a possible problem with the chain, such as a long fork: while a
warning was active and the option `-disablesafemode` was not set, every
method not marked safe in safe mode failed with error code −2. Zallet returns the same code from the
[sync gate](#sync-gate) while its [sync status](#sync-status) is recovering.

Source: [`zcashd` `src/init.cpp` § `OnRPCPreCommand`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L306).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131).

### Smart time

The time that [zcashd](#zcashd) records for a wallet transaction when it first
adds it, and reports as the `time` of the transaction. For a transaction not
yet in a block it is the time of receipt. For one in a block it is the block
time, capped at the time of receipt and raised to the time of the latest
earlier wallet entry, where entries dated more than 300 seconds after the
receipt time are ignored, so that a transaction is never dated before the
wallet entry that precedes it.

Source: [`zcashd` `src/wallet/wallet.cpp` § `nTimeSmart`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3424);
[`zcashd` `src/wallet/wallet.cpp` § `CWalletTx::GetTxTime`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4504).

### Sprout-to-Sapling migration

The [zcashd](#zcashd) feature that, when enabled, moved a wallet's funds from
the [Sprout pool](#sprout-pool) to the [Sapling pool](#sapling-pool) in
batches of transactions at fixed block heights. Zallet has no counterpart,
because it holds no Sprout funds.

Source: [ZIP 308](references.md#zip-308) (Active);
[`zcashd` `src/wallet/asyncrpcoperation_saplingmigration.h` § `AsyncRPCOperation_saplingmigration`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/asyncrpcoperation_saplingmigration.h#L9).

### Uncovered Sapling key

Aliases: uncovered key.

A Sapling spending or viewing key read from [`wallet.dat`](#walletdat) whose
external [incoming viewing key](#incoming-viewing-key) is neither the external
nor the internal incoming viewing key of an account that the
[zcashd wallet migration](#zcashd-wallet-migration) has already exported. The
migration gives each such key a [wallet account](#wallet-account) of its own; a
covered key, such as a key of a unified account or the change key of a retained
key, adds none. The account of a spending key records a derivation only if an
exported seed reproduces the key at its recorded path. Whether Zallet can spend
from the account depends on that derivation: only one that a stored
[mnemonic phrase](#mnemonic-phrase) reproduces at an account-level path permits
it. A [legacy Sapling child account](#legacy-sapling-child-account) is the
account of one kind of uncovered key.

Source: [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `sapling_key_source`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L488).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `ensure_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L292);
[`zallet-core/src/components/keystore.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960).

### Validation interface

The set of callbacks through which the node part of [zcashd](#zcashd)
notifies its wallet, in the same process, of connected and disconnected
blocks and of [mempool](#mempool) transactions. It takes the place that the
[chain backend](#chain-backend) and the [sync engine](#sync-engine) have in
Zallet.

Source: [`zcashd` `src/validationinterface.h` § `CValidationInterface`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.h#L85).

### Wallet conflict

In [zcashd](#zcashd), a wallet transaction that spends a transparent output,
or reveals a [nullifier](#nullifier), that another wallet transaction also
spends or reveals. zcashd lists the conflicting transactions of each wallet
transaction in the field `walletconflicts` of its transaction responses,
without regard to [expiry height](#expiry-height).

Source: [`zcashd` `src/wallet/wallet.cpp` § `CWallet::GetConflicts`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1693);
[`zcashd` `src/wallet/rpcwallet.cpp` § `walletconflicts`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L159).

### `wallet.dat`

The file, a [Berkeley DB](#berkeley-db) database, in which
[zcashd](#zcashd) stores keys, transactions, [shielded notes](#shielded-note)
and metadata of its wallet. It is the input of the
[zcashd wallet migration](#zcashd-wallet-migration).

Source: [ZIP 400](https://zips.z.cash/zip-0400#abstract), "Abstract" (Draft);
[`zcashd` `src/wallet/wallet.cpp` § `DEFAULT_WALLET_DAT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L56).

### Witness cache

The [witnesses](#witness) that [zcashd](#zcashd) stores for each of its
Sprout and Sapling notes, up to 100 entries, one per recent block, updated as
every block is connected and kept for a spent note until 100 blocks after its
spend, so that a note can be spent at a recent
[tree anchor](#tree-anchor) and a short
[reorganization](#reorganization) can be undone. Zallet stores each tree as
[shards](#shard) with [tree checkpoints](#tree-checkpoint) and computes a
witness when it is needed.

Source: [`zcashd` `src/wallet/wallet.h` § `WITNESS_CACHE_SIZE`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L73);
[`zcashd` `src/main.h` § `MAX_REORG_LENGTH`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.h#L64).

### Zcash Wallet Interchange Format

Aliases: ZeWIF.

A wallet-neutral format for the contents of a Zcash wallet, meant as the
intermediate form when a wallet is moved from one implementation to another.
Zallet uses the crates that implement it to read a
[`wallet.dat`](#walletdat) file.

Source: [`zewif 1.0.0-rc.3` `src/zewif_impl.rs` § `Zewif`](https://docs.rs/crate/zewif/1.0.0-rc.3/source/src/zewif_impl.rs#L19);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/migrate_to_zewif.rs` § `migrate_to_zewif`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/migrate_to_zewif.rs#L122).

In Zallet: [`zallet-core/src/components/keystore/zewif.rs` § `KeyStoreSecretSink`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L67).

### zcashd

The original [full node](#full-node) implementation of Zcash, which contains
a wallet in the same process. It has reached its end of life: unmodified
nodes halted at block height 3,417,100 on July 18, 2026. Zallet is the
replacement for its wallet. The guide compares Zallet with zcashd at one fixed commit.

Source: [zcashd](references.md#zcashd).

### zcashd wallet migration

Aliases: zcashd import, wallet import.

The one-time command `zallet migrate-zcashd-wallet`, which reads a
[`wallet.dat`](#walletdat) file and creates the corresponding accounts, keys
and transaction history in a Zallet wallet. Each unified account becomes an
account, as does each stored
[unified full viewing key](#unified-full-viewing-key) that no unified account
claims, the [legacy account](#legacy-account), and each Sapling spending or
viewing key whose [incoming viewing key](#incoming-viewing-key) no other
account already covers. It does not modify the zcashd wallet. It exists only
in a [wallet build](#wallet-build) with the feature `zcashd-import`. Sprout
keys are counted and skipped. Three steps run after the import commits; if one
fails, the import stays committed with only some addresses registered. A
second run, for the same or another zcashd wallet, is then refused, unless
`--allow-multiple-wallet-imports` is given; with that option only a wallet
with an already imported mnemonic fingerprint is refused, which does not
detect a wallet that had a [minted mnemonic](#minted-mnemonic). In prose the
guide writes "import" after the first mention; a
[schema migration](#schema-migration) and the
[Orchard-to-Ironwood migration](#orchard-to-ironwood-migration) are different
things.

Source: [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `build_accounts`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L98).

In Zallet: [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `finish_import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L563);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `check_reimport`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1494);
[`zallet-core/src/commands.rs` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L44).

## Tools and methods

### arc42

A template for the documentation of a software architecture, in twelve
sections. The architecture part of the guide follows its order.

Source: [arc42](references.md#arc42).

### Architecture decision record

Aliases: ADR.

A short document that records one architectural decision: its context, the
decision, its status and its consequences.

Source: [Architecture decision records](references.md#architecture-decision-records).

### BCP 14

Aliases: BCP.

The convention that gives the capitalized requirement words of a
specification, such as "must" and "should" written in capitals, a fixed
meaning. The guide uses those words only in that sense.

Source: [BCP 14](references.md#bcp-14).

### C4 model

Aliases: C4.

A way of describing a software architecture at four levels of detail: system
context, containers, components and code. The guide draws its context,
container and component diagrams in this model.

Source: [C4](references.md#c4).

### Golden file test

Aliases: golden file, golden test, trycmd golden.

A test that compares an output of the code with an expected output committed
to the repository, and fails on any difference. Zallet's command-line golden
file tests run the backend binary with `trycmd` on the cases in
`backends/zebra/tests/cmd/`, where `...` in an expected output matches any
text, and `TRYCMD=overwrite` rewrites the expected files from the actual
output; the book test compares the generated [JSON-RPC](#json-rpc) method
reference with its copy in the book, ignoring line-ending differences, and
setting `ZALLET_BLESS` to any value rewrites the copy.

Source: [`trycmd 1.2.1` `src/cases.rs` § `parse_mode`](https://docs.rs/crate/trycmd/1.2.1/source/src/cases.rs#L232).

In Zallet: [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3);
[`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16).

### ZIT-Revision

The line `ZIT-Revision: <revision>` in the description of a Zallet pull
request, which names the branch or commit of the `zcash/integration-tests`
repository to run against the pull request. The integration workflow reads
it only for a pull request from a branch of the Zallet repository, and
dispatches it with `github.sha`, which for such a pull request is the test
merge commit. For a pull request from a fork the workflow sends the head
commit and ignores `ZIT-Revision`.

Source: [`AGENTS.md` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L237).

In Zallet: [`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140);
[`.github/workflows/integration.yml` § `github.sha`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L149).
