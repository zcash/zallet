# Notes, nullifiers and commitment trees

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page explains the objects that a shielded wallet tracks: the
[shielded note](../glossary.md#shielded-note), its
[note commitment](../glossary.md#note-commitment) and
[nullifier](../glossary.md#nullifier), the encryption that hides it, and the
[note commitment tree](../glossary.md#note-commitment-tree) against which it is
spent. It then shows how Zallet and the crates it uses store these objects,
and states the conditions under which the pinned wallet crates select a
received note as an input to a payment.

## Terminology

The page relies on these glossary entries:
[anchor height](../glossary.md#anchor-height),
[activation height](../glossary.md#activation-height),
[batch decryptor](../glossary.md#batch-decryptor),
[block height](../glossary.md#block-height),
[chain tip](../glossary.md#chain-tip),
[chain view](../glossary.md#chain-view),
[chain backend](../glossary.md#chain-backend),
[confirmation](../glossary.md#confirmation),
[confirmations policy](../glossary.md#confirmations-policy),
[diversifier](../glossary.md#diversifier),
[frontier](../glossary.md#frontier),
[full node](../glossary.md#full-node),
[full viewing key](../glossary.md#full-viewing-key),
[incoming viewing key](../glossary.md#incoming-viewing-key),
[Ironwood pool](../glossary.md#ironwood-pool),
[key scope](../glossary.md#key-scope),
[locked output](../glossary.md#locked-output),
[marginal fee](../glossary.md#marginal-fee),
[memo](../glossary.md#memo),
[mempool](../glossary.md#mempool),
[network upgrade](../glossary.md#network-upgrade),
[note plaintext](../glossary.md#note-plaintext),
[note position](../glossary.md#note-position),
[Orchard action](../glossary.md#orchard-action),
[Orchard pool](../glossary.md#orchard-pool),
[Orchard protocol](../glossary.md#orchard-protocol),
[outgoing viewing key](../glossary.md#outgoing-viewing-key),
[pending balance](../glossary.md#pending-balance),
[pruning depth](../glossary.md#pruning-depth),
[quantum recoverability](../glossary.md#quantum-recoverability),
[reorganization](../glossary.md#reorganization),
[Sapling pool](../glossary.md#sapling-pool),
[scan queue](../glossary.md#scan-queue),
[scan range](../glossary.md#scan-range),
[scanning keys](../glossary.md#scanning-keys),
[shard](../glossary.md#shard),
[shielded payment address](../glossary.md#shielded-payment-address),
[shielded pool](../glossary.md#shielded-pool),
[shielded protocol](../glossary.md#shielded-protocol),
[shielding](../glossary.md#shielding),
[shutdown height](../glossary.md#shutdown-height),
[spendable balance](../glossary.md#spendable-balance),
[Sprout pool](../glossary.md#sprout-pool),
[subtree root](../glossary.md#subtree-root),
[sync engine](../glossary.md#sync-engine),
[target height](../glossary.md#target-height),
[transaction bundle](../glossary.md#transaction-bundle),
[transaction data request](../glossary.md#transaction-data-request),
[tree anchor](../glossary.md#tree-anchor),
[tree checkpoint](../glossary.md#tree-checkpoint),
[treestate](../glossary.md#treestate),
[trial decryption](../glossary.md#trial-decryption),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[unspent transaction output](../glossary.md#unspent-transaction-output),
[wallet birthday](../glossary.md#wallet-birthday),
[wallet build](../glossary.md#wallet-build),
[wallet database](../glossary.md#wallet-database),
[wallet rewind](../glossary.md#wallet-rewind),
[witness](../glossary.md#witness),
[Zcash protocol specification](../glossary.md#zcash-protocol-specification),
[Zebra](../glossary.md#zebra).

[Value pools and the protocol](overview.md) introduces the pools, and
[Keys and addresses](keys-and-addresses.md) the keys named here.
[The sync engine](../architecture/sync-engine.md) describes the tasks that
drive the scan.

## Notes and note commitments

A note records a value and the address that may spend it. Its fields depend
on the shielded protocol
([Protocol specification, Shielded Pools and Notes](https://zips.z.cash/protocol/protocol.pdf#notes)):

| Protocol | Note fields | Pools |
|---|---|---|
| Sapling | diversifier `d`, transmission key `pk_d`, value `v`, commitment randomness `rcm` | Sapling |
| Orchard protocol | `d`, `pk_d`, `v`, `rho`, `psi` and `rcm` | Orchard and Ironwood |

A Sapling note always contains `rcm`. A legacy note plaintext carries `rcm`
directly; a plaintext under [ZIP 212](https://zips.z.cash/zip-0212) (Final)
carries a seed `rseed` from which `rcm` is derived. `zcash_client_sqlite`
stores `rcm` for both
([`zcash_client_sqlite 0.24.0` `src/wallet/sapling.rs` § `to_received_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/sapling.rs#L36)).
For the Orchard protocol, a new note takes `rho` from the nullifier spent in
the same [Orchard action](../glossary.md#orchard-action); `psi` and `rcm` are
derived from `rseed` and `rho`, and for an Ironwood note the derivation of
`rcm` also binds the [receiver](../glossary.md#receiver), the value and `psi`
([Protocol specification, Action Statement](https://zips.z.cash/protocol/protocol.pdf#actionstatement);
[ZIP 2005](https://zips.z.cash/zip-2005#specification), Final).
`zcash_client_sqlite` stores `rho`, `rseed` and the note version
([`zcash_client_sqlite 0.24.0` `src/wallet/orchard.rs` § `put_received_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/orchard.rs#L499)).

A transfer hides the note fields and the recipient address. A Sapling output
publishes a value commitment, the extracted note commitment (a binding and
hiding commitment to the note fields), an ephemeral public key and two
ciphertexts; an Orchard or Ironwood action publishes these together with the
fields of its spend, including a nullifier and a randomized verification key
([Protocol specification, Output Description Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#outputencodingandconsensus);
[Action Description Encoding and Consensus](https://zips.z.cash/protocol/protocol.pdf#actionencodingandconsensus)).

The first byte of the note plaintext is its version:

| Lead byte | Used by | Receiver acceptance |
|---|---|---|
| 0x01 | Sapling before ZIP 212 activation (Canopy) | Accepted until 32,256 blocks after ZIP 212 activation |
| 0x02 | Sapling from ZIP 212 activation; Orchard pool | Accepted from ZIP 212 activation (Sapling) and always (Orchard) |
| 0x03 | Ironwood pool | Required in the Ironwood pool |

During the 32,256-block grace period a Sapling receiver accepts either 0x01 or
0x02, while a Sapling or Orchard output of a [coinbase transaction](../glossary.md#coinbase-transaction) already
requires 0x02
([ZIP 212, Specification](https://zips.z.cash/zip-0212#specification), Final;
[Protocol specification, Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus)).
The 0x03 format commits to the information intended to support a
quantum-resistant recovery protocol that a future upgrade might introduce;
ZIP 2005 does not deploy that protocol (see
[quantum recoverability](../glossary.md#quantum-recoverability);
[ZIP 2005, Ironwood Quantum Recoverability](https://zips.z.cash/zip-2005#requirements), Final;
[`orchard 0.17.0` `src/note.rs` § `NoteVersion`](https://docs.rs/crate/orchard/0.17.0/source/src/note.rs#L33)).
The plaintext also carries a 512-byte memo.

The wallet crates represent a received note as `Note::Sapling` or as
`Note::Orchard { note, pool }`: an Ironwood note is an `orchard::Note` tagged
with its pool
([`zcash_client_backend 0.26.0` `src/wallet.rs` § `Note`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/wallet.rs#L1344)).

## Nullifiers

Spending a note reveals its nullifier, a value that only the holder of the
nullifier deriving key `nk` can compute and that does not reveal which note
it belongs to. Each shielded pool keeps a set of revealed nullifiers, and
consensus rejects a second spend
([Protocol specification, Nullifiers](https://zips.z.cash/protocol/protocol.pdf#nullifierconcept);
[Nullifier Sets](https://zips.z.cash/protocol/protocol.pdf#nullifierset)).
The Ironwood pool has its own set, separate from the Orchard set.

| Protocol | Derivation | Needs the note position | Code |
|---|---|---|---|
| Sapling | A pseudo-random function of `nk` and `rho`, where `rho` depends on the position of the note commitment | yes | [`sapling-crypto 0.10.0` `src/note.rs` § `Note::nf`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/note.rs#L112) |
| Orchard protocol | `DeriveNullifier` over `nk`, `rho`, `psi` and the commitment | no | [`orchard 0.17.0` `src/note.rs` § `Note::nullifier`](https://docs.rs/crate/orchard/0.17.0/source/src/note.rs#L439) |

Source: [Protocol specification, Computing rho and Nullifiers](https://zips.z.cash/protocol/protocol.pdf#rhoandnullifiers).

Two consequences for a wallet follow. A key without `nk`, such as an incoming
viewing key, can find received notes but cannot derive their nullifiers, so it
cannot use the ordinary nullifier scan to learn whether a particular received
note was spent
([Protocol specification, Block Chain Scanning](https://zips.z.cash/protocol/protocol.pdf#scan)).
A Sapling note found outside a scanned block, for example in the mempool, has
no nullifier until its position is known.

## Note encryption and trial decryption

In the normal case the sender encrypts each note plaintext to the recipient's
[shielded payment address](../glossary.md#shielded-payment-address) with an
ephemeral key, and encrypts the data needed to recover the note under a key
derived from the sender's outgoing viewing key
([Protocol specification, In-band secret distribution](https://zips.z.cash/protocol/protocol.pdf#saplingandorchardinband);
[Encryption](https://zips.z.cash/protocol/protocol.pdf#saplingandorchardencrypt)).
The variations are:

| Case | Behaviour | Source |
|---|---|---|
| ZIP 212 plaintext (0x02, 0x03) | The ephemeral secret key is derived from `rseed` | [ZIP 212](https://zips.z.cash/zip-0212#specification), Final |
| Legacy Sapling plaintext (0x01) | The ephemeral secret key is random | [`sapling-crypto 0.10.0` `src/note.rs` § `generate_or_derive_esk`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/note.rs#L127) |
| No outgoing viewing key | The outgoing ciphertext is encrypted under a random key with a random plaintext, so no key recovers the note | [Encryption](https://zips.z.cash/protocol/protocol.pdf#saplingandorchardencrypt) |
| Shielded coinbase output | Recoverable with the all-zero outgoing viewing key, which consensus requires | [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus) |
| Out-of-band transmission | The recipient ciphertext may be an undecryptable dummy | [Encryption](https://zips.z.cash/protocol/protocol.pdf#saplingandorchardencrypt) |

Outgoing recovery succeeds only when the output was constructed for that
outgoing viewing key. An output does not name its recipient, so a wallet runs
trial decryption:

| Direction | Key | Result | Code |
|---|---|---|---|
| Incoming | incoming viewing key | The note, if the output is addressed to the key | [`zcash_note_encryption 0.5.1` `src/lib.rs` § `try_note_decryption`](https://docs.rs/crate/zcash_note_encryption/0.5.1/source/src/lib.rs#L602) |
| Outgoing | outgoing viewing key | A note sent in a transaction that used this key for its outgoing ciphertexts | [`zcash_note_encryption 0.5.1` `src/lib.rs` § `try_output_recovery_with_ovk`](https://docs.rs/crate/zcash_note_encryption/0.5.1/source/src/lib.rs#L746) |

Sources: [Protocol specification, Decryption using an Incoming Viewing Key](https://zips.z.cash/protocol/protocol.pdf#decryptivk);
[Decryption using an Outgoing Viewing Key](https://zips.z.cash/protocol/protocol.pdf#decryptovk);
[Block Chain Scanning](https://zips.z.cash/protocol/protocol.pdf#scan).

The Orchard and Ironwood pools use separate encryption domains, so each
ciphertext is tried in the domain of the pool that carries it. The sync engine
ingests notes through two paths, and one [JSON-RPC](../glossary.md#json-rpc) method decrypts on its own:

- **Block scanning.** The batch decryptor queues every Sapling output and
  every Orchard and Ironwood action of each block in its pool's domain, and
  tries the incoming viewing keys that the scanning keys hold for that
  protocol: the external and internal key scopes of each account that has a
  unified full viewing key with a component for the protocol. The batch returns
  the first key that decrypts each output. The same Orchard keys serve the
  Ironwood pool
  ([`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `process_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L201);
  [`zcash_client_backend 0.26.0` `src/scanning.rs` § `ScanningKeys::from_account_ufvks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L374);
  [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_unified_full_viewing_keys`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L2050)).
  Block scanning does not use outgoing viewing keys.
- **Single transactions.** A mempool transaction, which the sync engine reads
  after reaching the tip when the chain offers a mempool stream, or a mined
  transaction fetched for a transaction data request, goes through
  `decrypt_transaction`. For each tracked account it tries the external
  incoming viewing key (`Incoming`), the internal one (`AccountInternal`, which
  covers change and shielding outputs) and then up to six candidate outgoing
  viewing keys (the external and internal keys derived from the Orchard,
  Sapling and transparent components) until one recovers the output
  (`Outgoing`). It reads the viewing keys from the database on each call
  ([`zcash_client_backend 0.26.0` `src/decrypt.rs` § `candidate_ovks`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/decrypt.rs#L130);
  [`zcash_client_backend 0.26.0` `src/decrypt.rs` § `decrypt_transaction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/decrypt.rs#L170)).
- **`z_viewtransaction`.** The method performs its own incoming decryption and
  outgoing recovery to build its response, and stores nothing
  ([`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L316)).

## Note commitment trees

Each shielded pool has one note commitment tree: an append-only incremental
Merkle tree of depth 32 for Sapling, Orchard and Ironwood (29 for Sprout,
which Zallet does not support). Commitments are appended in block and
transaction order; the index of a commitment among the leaves is its note
position
([Protocol specification, Note Commitment Trees](https://zips.z.cash/protocol/protocol.pdf#notecommitmenttrees);
[`sapling-crypto 0.10.0` `src/tree.rs` § `NOTE_COMMITMENT_TREE_DEPTH`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/tree.rs#L14);
[`orchard 0.17.0` `src/constants.rs` § `MERKLE_DEPTH_ORCHARD`](https://docs.rs/crate/orchard/0.17.0/source/src/constants.rs#L14)).

The tree and the nullifier set of a pool form its treestate. The final
treestate of a block is the input treestate of the next block. A tree anchor
is the root of a tree at some state. Consensus requires the anchor of each
Sapling spend, and of each Orchard or Ironwood bundle, to refer to the final
treestate of some earlier block
([Protocol specification, Transactions and Treestates](https://zips.z.cash/protocol/protocol.pdf#transactions);
[Spend Transfers, Output Transfers, and their Descriptions](https://zips.z.cash/protocol/protocol.pdf#spendsandoutputs);
[Action Transfers and their Descriptions](https://zips.z.cash/protocol/protocol.pdf#actions)).
To spend a note of positive value the wallet proves that its commitment is a
leaf of the tree with that root, which needs the note's witness at the anchor;
the proof statements exempt a zero-valued spent note from this check, which
dummy spends use
([Merkle Path Validity](https://zips.z.cash/protocol/protocol.pdf#merklepath);
[Spend Statement](https://zips.z.cash/protocol/protocol.pdf#spendstatement);
[Action Statement](https://zips.z.cash/protocol/protocol.pdf#actionstatement)).

A wallet does not keep the whole tree. Two structures let it build witnesses
for its own notes only:

- The frontier of a tree at a block: the last leaf and the hashes needed to
  continue the tree. The chain view supplies the frontier of each pool at the
  block before every scanned range, as a `ChainState`
  ([`zcash_client_backend 0.26.0` `src/data_api/chain.rs` § `ChainState`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/chain.rs#L506)).
- Subtree roots: the root of every completed shard of 2^16 leaves, with the
  height of the block that completed it
  ([`zcash_client_backend 0.26.0` `src/data_api/chain.rs` § `CommitmentTreeRoot`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/chain.rs#L185)).
  No ZIP specifies this feed of height-16 subtree roots for the shielded
  trees; Zallet obtains them from the node through the chain interface.

## Shards, checkpoints and the pruning depth

`zcash_client_sqlite` stores each pool's tree as a `ShardTree` of depth 32 with
shards of height 16, backed by `SqliteShardStore` tables with the pool's
prefix (`sapling`, `orchard`, `ironwood`), with a pruning budget of
`PRUNING_DEPTH` (100) ordinary checkpoints
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `sapling_tree`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L3829);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `SAPLING_SHARD_HEIGHT`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L189)).

| Part | Table | Content |
|---|---|---|
| Cap | `*_tree_cap` (at most one row, `cap_id` 0) | The levels above the shards, serialized; one leaf position per shard root |
| Shards | `*_tree_shards` | One row per shard: index, a serialized prunable subtree, and, when known, `subtree_end_height` and root hash |
| Checkpoints | `*_tree_checkpoints` | One row per checkpointed block height: the tree position at the end of that block, `NULL` for an empty tree |
| Retained checkpoints | `*_tree_retained_checkpoints` | The heights of checkpoints on an anchor grid, which pruning does not remove |

Sources: [`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `get_cap`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L627);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `put_shard_roots`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1204);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `retained_checkpoints`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1146).

When a block is scanned, each commitment enters its pool's tree with a
retention mark. The last commitment of the block **in each pool** gets
`Checkpoint`, so that the tree can be rewound to or witnessed at the block, and
is also marked if it belongs to a decrypted wallet note. Any other commitment
of a wallet note gets `Marked`, so that its witness is kept, and every other
commitment gets `Ephemeral`, so that it can be pruned
([`zcash_client_backend 0.26.0` `src/scanning.rs` § `find_received`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning.rs#L1146)).
Upstream `put_blocks` then applies the checkpoint policy: a block keeps its
checkpoint when it lies above the checkpoint floor (`PRUNING_DEPTH` below the
later of the known tip and the last scanned height) or on a retained anchor
grid; a checkpoint below the floor is demoted and the wallet mark is kept.
Every scanned height above the floor, and every retained grid height, receives
a checkpoint even when the block has no commitment in that pool; its position
is the last leaf at or before that height, or empty
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `checkpoint_floor`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2226);
[`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `batch_checkpoints`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2285)).

Pruning removes the oldest ordinary checkpoints once more than 100 exist;
retained checkpoints are exempt and do not count against the budget. Checkpoints
that `put_blocks` adds for heights that have no block-end commitment are
written directly to the store after tree insertion, without a further prune, so
neither the budget nor the floor gives the exact set of rows after every write,
and older ordinary checkpoints can survive
([`shardtree 0.8.2` `src/lib.rs` § `prune_excess_checkpoints`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L935);
[`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `update_tree`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137)).

The anchor grid applies from NU6.3 activation. The wallet retains boundaries on
its configured grid and on the grid of every in-flight
[Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration),
so that a migration's anchors survive a reopen. The configured interval
defaults to `AnchorBucketInterval::ZIP_318`, 144 reference blocks
([ZIP 318](https://zips.z.cash/zip-0318), Draft), and Zallet does not change it
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `anchor_retention`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L722);
[`zcash_protocol 0.12.1` `src/zip318.rs` § `ZIP_318`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L641)).

![Object diagram of one tree: a ShardTree of depth 32 and shard height 16 with a pruning budget of 100 ordinary checkpoints holds a cap, shard rows 0 (a root imported from the node), k and n (end height unknown), a marked leaf for a wallet note inside shard k, a checkpoint row per scanned height above the checkpoint floor and per retained height, and a retained checkpoint on an anchor grid.](../diagrams/p3-tree-structure.svg)

*Figure P3-2. The wallet's copy of one note commitment tree. The three pools
have the same structure in separate tables. Omits: the
`*_tree_checkpoint_marks_removed` rows and the in-memory pruning of leaves.*

A wallet rewind with `truncate_to_height` chooses the highest height at or
below the request that has a `blocks` row and that every pool's tree
tolerates: the pool has a checkpoint at that height, retains no checkpoint
above it, or retains checkpoints only above it and holds no note witness at or
below it that a reset to its subtree roots would destroy. Each tree is then
truncated to its checkpoint, left unchanged, or reset to its subtree roots, and
the achieved height is returned. If no height qualifies, the call fails with
`RequestedRewindInvalid`, whose optional safe height, the lowest checkpoint
height the trees share, then lies above the request; the sync engine retries
once at it
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `pool_truncation_tolerance_sql`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4542);
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `select_truncation_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4574);
[`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702)).
The achieved height can lie well below the request where ordinary checkpoints
have been pruned. A rewind to a supplied `ChainState` takes a separate path
([`zcash_client_sqlite 0.24.0` `src/lib.rs` § `rewind_to_chain_state`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2351)).
[The data model](../architecture/data-model.md#truncate_to_height) lists every
row that a truncation changes.

## Scanning one block

![Sequence diagram of steps::scan_block: read the tree state before the block from the chain view, queue the block on the batch decryptor, read the tracked nullifiers and transparent addresses, await the decryption results, call full::scan_block, and write the result with put_blocks in one SQLite transaction that stores rows, extends the trees, keeps a checkpoint at h when the policy requires one and updates the scan queue; an error rolls the whole batch back.](../diagrams/p3-scan-block.svg)

*Figure P3-3. Scan of one block at height h by
[`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238).
`scan_blocks` does the same for a range: it collects the whole range from one
chain view before queuing any block, discards a partial batch if the range
stream fails, and stores the batch with one `put_blocks` call. An error inside
`put_blocks` rolls back the entire batch, including the rows written before
tree insertion. Omits: the refusal at the shutdown height and the error
mapping.*

`full::scan_block` checks that the block follows the previous block's height
and hash, finds spends by nullifier in each pool (`find_spent`) and by
transparent [prevout](../glossary.md#outpoint) for non-coinbase transactions
(`find_transparent_spends`), and finds received notes with their positions and
nullifiers
([`zcash_client_backend 0.26.0` `src/scanning/full.rs` § `scan_block`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/scanning/full.rs#L399)).
The tree sizes in the `BlockMetadata` passed to it come from the same
`ChainState` that `put_blocks` later checks against, so that size check cannot
detect a wrong frontier
([`zallet-core/src/components/chain.rs` § `ChainView::tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L654)).
Inserting the frontier into the shard tree, and storing the checkpoint, does
check it against the stored shards, cap and checkpoints: a frontier that
contradicts stored data is rejected and the whole `put_blocks` transaction
rolls back. A wrong frontier that no stored data contradicts is committed
([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `update_tree`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2137);
[`shardtree 0.8.2` `src/lib.rs` § `insert_frontier_nodes`](https://docs.rs/crate/shardtree/0.8.2/source/src/lib.rs#L727);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `add_checkpoint`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L796)).
[The sync engine](../architecture/sync-engine.md#tree-divergence-and-the-recovery-ladder)
describes the recovery when a wrong tree is detected.

## Why the anchor is behind the tip

[ZIP 315, Anchor selection](https://zips.z.cash/zip-0315#anchor-selection)
(Draft) recommends that, with the current block at height `H`, the anchor
reflect the final treestate of block `H − 3`, the trusted confirmation depth.
Its [rationale](https://zips.z.cash/zip-0315#rationale-for-anchor-selection)
gives three reasons: a rollback past the anchor block invalidates the
transaction after its nullifiers have been revealed, which links it to later
spends of the same notes; an anchor too far back prevents the spending of
recently received notes; and a fixed depth avoids revealing whether the spent
notes were trusted.

The implementation:

- `ConfirmationsPolicy::anchor_height(target)` is `target − trusted`, and the
  default policy is 3 trusted and 10 untrusted confirmations
  ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `anchor_height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L645)).
  Zallet's `trusted_confirmations` and `untrusted_confirmations` settings
  default to the same values and impose no upper bound
  ([`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309)).
  The target height is the chain tip plus one, so with tip `H` the default
  policy depth is `(H + 1) − 3 = H − 2`, one block shallower than the ZIP 315
  example.
- `get_anchor_height(target, min_conf)` takes, in each pool's tree that has
  one, the highest checkpoint at or below the policy depth `target − min_conf`.
  It requires those values to be equal and every height between that
  checkpoint and the policy depth to be recorded as `Scanned` in the scan
  queue; otherwise there is no anchor. It does not search farther back for a
  shared checkpoint. The returned height can lie below the policy depth when
  the intervening blocks are scanned but not checkpointed, so the tree state it
  names can be older than the policy depth. Its doc comment states that it
  never substitutes an older tree state; the code permits this case
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740);
  [`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `range_fully_scanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L142)).
  A candidate note's own pool must also have a checkpoint at the returned
  height (condition 6.3 below).
- With the default depths and a fully scanned recent window, the policy depth
  lies above the checkpoint floor and has a checkpoint, so the anchor is the
  policy depth itself. A configured trusted depth beyond the pruning depth, or
  a ZIP 318 [pool crossing](../glossary.md#pool-crossing) whose policy `ConfirmationsPolicy::bucketed` raises
  to land on an earlier grid boundary, reaches outside that window, where only
  scanned heights that kept a checkpoint (including retained grid heights)
  qualify. An unscanned height is never guaranteed a checkpoint
  ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `bucketed`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L678)).

## Absent versus empty tree at activation

A pool's tree exists only from the network upgrade that activates the pool:
Sapling, NU5 for Orchard, NU6.3 for Ironwood
([`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563)).
Below the activation height the empty tree is the correct frontier; a
backend can report it as a serialized empty tree, as `zebra-state` does for an
Ironwood tree below NU6.3
([`zebra-state 22.0.0` `src/service/finalized_state/zebra_db/shielded.rs` § `ironwood_tree_by_height`](https://docs.rs/crate/zebra-state/22.0.0/source/src/service/finalized_state/zebra_db/shielded.rs#L517)),
or report no tree. From the activation height on, a missing tree means that
the validator could not read it, while a tree that is present but empty is
legitimate, for example just after activation.
`empty_tree_is_legitimate(params, pool, height)` returns true only below
activation, or when the upgrade is not scheduled
([`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610)).

The distinction matters because an empty placeholder substituted for a tree
that exists would be committed unless it contradicts tree data the wallet
already holds (see [Scanning one block](#scanning-one-block)). The Zebra
backend decodes tree bytes that are present, and maps malformed bytes to
invalid data. For an absent tree it substitutes the empty tree only at a
finalized height for which `empty_tree_is_legitimate` holds; a missing tree at
a finalized height at or above activation is `Unavailable`, and at a
non-finalized height `ViewExpired`; the sync engine retries both. A height that
the view cannot resolve yields no chain state
([`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320)).
The backend tests cover the absent-tree branches before, at and above
activation and on a non-finalized view; they do not decode a present,
serialized empty tree
([`backends/zebra/src/chain.rs` § `tree_state_as_of_supplies_an_empty_tree_before_activation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L859);
[`backends/zebra/src/chain.rs` § `tree_state_as_of_rejects_a_missing_tree_after_activation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L880)).

## The lifecycle of a note in the wallet

![State machine of a received note: it enters Unscanned from single-transaction decryption or from the wallet's own sent transaction, or Scanned from a block scan, possibly already Spent; Unscanned becomes Scanned when the block containing its transaction is scanned; Scanned becomes Settled at first settlement; Settled is Eligible for a request at a target height when the anchor, confirmation, value, spend, exclusion and lock conditions hold, and stops being eligible when they lapse; storing a spending transaction makes it Spend pending, which returns to Settled for re-evaluation when that transaction expires unmined; a spend in a scanned block makes it Spent; a rewind to the achieved height h returns notes above h to Unscanned, clears settlement above h, and returns a spend above h to Spend pending.](../diagrams/p3-note-lifecycle.svg)

*Figure P3-1. Lifecycle of a received note in the wallet database, with the
guard of each transition; `h` is the height that a truncation achieves.
"Eligible" is evaluated for one request, target height and confirmations
policy; it is not stored. Omits: change and value pending balances, notes at
or below the marginal fee, and the return of a spent note to an unspent state
when a rewind unmines a spend whose transaction has expired.*

The stored facts behind the states:

- A note found by single-transaction decryption is stored without a position
  or a nullifier, for both protocols
  ([`zcash_client_backend 0.26.0` `src/data_api/ll.rs` § `ReceivedShieldedOutput`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll.rs#L905)).
  Block scanning fills both; an existing row keeps its values where the new
  ones are absent. Enhancement can record the mined height of a transaction
  (`transactions.mined_height`) before its block is scanned; the `block`
  column is set only when a `blocks` row exists at that height
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `set_transaction_status`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4395)).
  A known mined height does not supply a position or a nullifier.
- The wallet also stores a received note when it records its own transaction
  that pays an internal shielded output, before the transaction is seen in the
  mempool or in a block
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `store_transaction_to_be_sent`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4037)).
- The block-scan write supplies no memo: scanned outputs carry none, and an
  upsert keeps an existing memo. The sync engine requests the full transaction
  for each relevant scanned transaction, and single-transaction decryption then
  supplies the memo
  ([`zcash_client_backend 0.26.0` `src/data_api/ll.rs` § `memo`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll.rs#L881);
  [`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359)).
- `witness_settled_height` is set by `mark_stabilized_notes` after a scan.
  First settlement requires the note's block to be scanned and no range above
  `Scanned` priority after the note's block, through the recorded end of the
  note's shard, or through the known tip when no end height is recorded. The
  stored value is the shard end when recorded, otherwise the greater of the
  note's block and the pruning floor (tip minus 100). Later scans promote it to
  the shard end once the shard completes at or below the pruning floor, or to
  the pruning floor once every block up to it is scanned
  ([`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `NOTE_SCANNED_ABOVE_CONDITION`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L742);
  [`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `mark_stabilized_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L780)).
- A rewind marks the transactions above the achieved height as unmined but
  keeps every received and sent note, and clears every
  `witness_settled_height` above that height, including that of a note mined
  at or below it, which then waits for settlement again
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804)).
- Spends are recorded when a scanned block reveals the nullifier or prevout of
  a known note, and also when a newly found receipt matches a spend that an
  earlier scan recorded in the nullifier map, so a note can be discovered
  already spent
  ([`zcash_client_backend 0.26.0` `src/data_api/ll/wallet.rs` § `put_blocks_rows`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L359)).

### Conditions for spendability

The conditions below are those of ordinary
[input selection](../glossary.md#input-selection) for a payment,
`select_spendable_notes`, for the requested account and each permitted pool.
It returns nothing when `get_anchor_height` finds no anchor. For a transaction
at target height `T` under a confirmations policy with trusted depth `t` and
untrusted depth `u`, with anchor height `A` from `get_anchor_height(T, t)`, a
note is selected only when all of these hold
([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `select_spendable_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L523);
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `select_unspent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L638)):

1. Its value exceeds the [ZIP 317](https://zips.z.cash/zip-0317) marginal fee
   applicable at `T` (revisions 0 and 1 of ZIP 317 are Active; revision 2 is
   Proposed and revision 3 Draft).
2. It belongs to the requested account, which has a unified full viewing key,
   and the note has a recipient key scope and a nullifier.
3. Its transaction is mined at or below `A` (condition 6.4). The all-funds
   path also applies the unexpired test of condition 4 to that transaction,
   which a mined transaction passes.
4. No spend of it is recorded in a transaction that is mined below `T`, has no
   expiry (`expiry_height` 0), or has an [expiry height](../glossary.md#expiry-height) at or above `T`. When
   the expiry height is unknown, the transaction counts as unexpired while its
   first observed height plus the default expiry delta is at or above `T`. A
   pending spend therefore stops excluding the note at its expiry height
   ([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161);
   [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `spent_notes_clause`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L184)).
5. It is not excluded by the caller and is eligible under the lock filter: the
   filter is absent, the note's lock has expired, or its owner is permitted
   ([`zcash_client_sqlite 0.24.0` `src/wallet/locking.rs` § `output_eligible_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/locking.rs#L275)).
6. The anchor checks of `note_spendable_at_anchor_condition` hold
   ([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `note_spendable_at_anchor_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L494)):
   1. `witness_settled_height` is set.
   2. No scan range above `Scanned` priority overlaps the heights from the
      pruning floor (exclusive) to `min(T − t, tip)`. This describes the query
      when that interval is non-empty; when `min(T − t, tip)` is at or below
      the floor, the query still rejects a single range that spans both bounds
      ([`zcash_client_sqlite 0.24.0` `src/wallet/scanning.rs` § `prunable_window_fully_scanned`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/scanning.rs#L104)).
   3. The note's pool tree has a checkpoint at `A`.
   4. The note's block is at or below `A`.
   5. The note's witness region is scanned: `witness_settled_height` is at
      least `min(A, shard end)`, or no scan range above `Scanned` priority
      overlaps the heights between them.
7. `confirmations_until_spendable` is 0. A note of a trusted transaction needs
   its block at or below `T − t`. Otherwise a note received on the internal key
   scope uses, when the highest mined height of the transparent inputs it
   shields is known, that height with `T − t` or `T − u` according to the
   aggregate trust of those inputs, and otherwise its own block with `T − t`.
   Any other note needs its block at or below `T − u`. An unmined note never
   qualifies, and fails condition 6.4 independently
   ([`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769)).

Listing unspent notes, selecting inputs and constructing their witnesses are
distinct steps. A request for unspent notes without an anchor returns notes
that fail conditions 6 and 7, and a request that demands eligibility fails with
`IneligibleNotes` instead of filtering. A selected note is reconstructed from
its stored fields and position, and its witness is computed later, when the
transaction is built
([`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `select_unspent_notes`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L638);
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `witness_at_checkpoint_id_caching`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2741)).

The balance query applies conditions 6 and 7 with `T` equal to the chain tip
plus one and the trusted depth of the policy, over unspent notes. A note at or
below the economic threshold counts as uneconomic. Above it, a note that meets
conditions 6 and 7 and holds an active lock counts as locked rather than
spendable
([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `is_spendable`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3169)).

An Ironwood note needs no completed Ironwood shard to meet condition 6: an
upstream test receives one Ironwood note, scans its block and five empty
blocks, and spends it
([`zcash_client_sqlite 0.24.0` `src/wallet/orchard.rs` § `spend_received_ironwood_note`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/orchard.rs#L1782)).
Zallet inserts the completed Ironwood subtree roots that the node reports at
every start, and `put_shard_roots` accepts an empty list. The comment in
`update_subtree_roots` states that Ironwood notes cannot become spendable
without these roots; derived from the source at the baseline, a note in the
open shard settles from scanned commitments alone
([`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30)).
[The data model](../architecture/data-model.md) maps these conditions to the
fields of the balance methods, and [Fees and policy](fees-and-policy.md)
describes the confirmations policy.

## Where Zallet implements this

| Concept | Zallet location | Upstream | Build condition |
|---|---|---|---|
| Pools with a tree, activation | [`zallet-core/src/components/chain.rs` § `TreePool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L563) | | all builds |
| Absent versus empty tree | [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610); [`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320) | | all builds |
| Subtree roots | [`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30), once per start | `put_shard_roots` | all builds |
| Scanning keys | [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467) | `ScanningKeys::from_account_ufvks` | all builds |
| Trial decryption of blocks | [`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134) | `sync::decryptor`, `scanning::full` | all builds |
| Decryption of single transactions | [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347); mempool in `steady_state_iteration` | `decrypt_and_store_transaction` | all builds |
| Tree and checkpoint storage | none (delegated) | `ShardTree`, `SqliteShardStore`, `put_blocks` | all builds |
| Rewind to a checkpoint | [`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702) | `truncate_to_height` | all builds |
| Confirmations policy | [`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309) | `ConfirmationsPolicy` | all builds |
| Spendable note selection | none (delegated) | `select_spendable_notes` | wallet build (callers) |
| Decryption for `z_viewtransaction` | [`zallet-core/src/components/json_rpc/methods/view_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L316) | `try_note_decryption`, `try_output_recovery_with_ovk` | all builds |
| Witness check | [`zallet-core/src/components/database/connection.rs` § `DbConnection::check_witnesses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L249) | `check_witnesses` | all builds ([check-witnesses](../../cli/repair/check-witnesses.md)) |

`zallet repair check-witnesses` reaches the older metadata selector
`select_unspent_note_meta` for all three pools. That selector applies the
older rule (no unscanned range of the note's shard at or below the anchor and
above the birthday) instead of `note_spendable_at_anchor_condition`; the
command takes the chain tip as the anchor and attempts each candidate's witness
at checkpoint depth zero to report the ranges to rescan. Ordinary payment
input selection uses the newer anchor predicate
([`zallet-core/src/commands/repair/check_witnesses.rs` § `check_witnesses`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/repair/check_witnesses.rs#L22);
[`zcash_client_sqlite 0.24.0` `src/lib.rs` § `check_witnesses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L857);
[`zcash_client_sqlite 0.24.0` `src/wallet/commitment_tree.rs` § `check_witnesses`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/commitment_tree.rs#L1325);
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `select_unspent_note_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L1087)).

## Open questions

None at this baseline.

## References

- [Protocol specification](../references.md#protocol-specification)
- [ZIP 212](../references.md#zip-212)
- [ZIP 315](../references.md#zip-315)
- [ZIP 317](../references.md#zip-317)
- [ZIP 318](../references.md#zip-318)
- [ZIP 2005](../references.md#zip-2005)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_note_encryption`](../references.md#zcash_note_encryption)
- [`sapling-crypto`](../references.md#sapling-crypto)
- [`orchard`](../references.md#orchard)
- [`shardtree`](../references.md#shardtree)
- [`zebra-state`](../references.md#zebra-state)
- [`incrementalmerkletree`](../references.md#incrementalmerkletree)
