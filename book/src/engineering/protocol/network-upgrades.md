# Network upgrades

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page specifies the twelve [network upgrades](../glossary.md#network-upgrade) that Zallet recognizes, with
their [consensus branch IDs](../glossary.md#consensus-branch-id), [activation heights](../glossary.md#activation-height), specification status and
effect on the wallet. It then specifies how [regtest](../glossary.md#zcash-network) activation heights are
configured and the [consensus compatibility check](../glossary.md#consensus-compatibility-check) that refuses to start, or
schedules a [shutdown height](../glossary.md#shutdown-height), when the [full node](../glossary.md#full-node) and the Zallet build disagree.
After reading it an engineer can predict which rules Zallet applies at a given
height and why Zallet stopped at one.

## Terminology

The page relies on these glossary entries:
[block height](../glossary.md#block-height),
[chain tip](../glossary.md#chain-tip),
[Zebra](../glossary.md#zebra),
[transaction version](../glossary.md#transaction-version),
[expiry height](../glossary.md#expiry-height),
[signature hash](../glossary.md#signature-hash),
[Sapling pool](../glossary.md#sapling-pool),
[Orchard pool](../glossary.md#orchard-pool),
[Ironwood pool](../glossary.md#ironwood-pool),
[Sprout pool](../glossary.md#sprout-pool),
[coinbase transaction](../glossary.md#coinbase-transaction),
[deferred pool](../glossary.md#deferred-pool),
[funding stream](../glossary.md#funding-stream),
[unified address](../glossary.md#unified-address),
[Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration),
[sync engine](../glossary.md#sync-engine),
[mempool](../glossary.md#mempool),
[ZIP](../glossary.md#zcash-improvement-proposal),
[protocol specification](../glossary.md#zcash-protocol-specification),
[note plaintext](../glossary.md#note-plaintext),
[transaction ID](../glossary.md#transaction-id),
[target height](../glossary.md#target-height),
[transaction proposal](../glossary.md#transaction-proposal),
[note commitment tree](../glossary.md#note-commitment-tree),
[read-state service](../glossary.md#read-state-service),
[zebrad](../glossary.md#zebrad),
[chain backend](../glossary.md#chain-backend),
[wallet database](../glossary.md#wallet-database),
[JSON-RPC](../glossary.md#json-rpc),
[receiver](../glossary.md#receiver),
[post-quantum receiver](../glossary.md#post-quantum-receiver),
[PCZT](../glossary.md#partially-created-zcash-transaction),
[conventional fee](../glossary.md#conventional-fee),
[logical action](../glossary.md#logical-action),
[chain view](../glossary.md#chain-view),
[finalized state](../glossary.md#finalized-state),
[non-finalized state](../glossary.md#non-finalized-state),
[reorganization](../glossary.md#reorganization),
[sync status](../glossary.md#sync-status),
[transaction data request](../glossary.md#transaction-data-request).

## Mechanism

[ZIP 200](https://zips.z.cash/zip-0200#specification) (Final) defines a
network upgrade by two constants: `CONSENSUS_BRANCH_ID`, a nonzero 32-bit
identifier, and `ACTIVATION_HEIGHT`. The block at `ACTIVATION_HEIGHT − 1` is
the last block under the earlier rules. The chain is divided into epochs
`[ACTIVATION_HEIGHT_N, ACTIVATION_HEIGHT_{N+1})`, and every rule that depends
on an upgrade is gated by a height check
([ZIP 200 § Activation mechanism](https://zips.z.cash/zip-0200#activation-mechanism)).
A changed activation height requires a new branch ID. Since Overwinter, a
transaction's signature hash commits to the branch ID, which gives two-way
replay protection
([ZIP 200 § Two-way replay protection](https://zips.z.cash/zip-0200#two-way-replay-protection)).
The protocol specification lists the upgrades in
[§6 Network Upgrades](https://zips.z.cash/protocol/protocol.pdf#networkupgrades).

Zallet does not define heights or branch IDs. It takes them from
[`zcash_protocol`](../references.md#zcash_protocol) 0.12.1: `BranchId`,
`NetworkUpgrade`, `UPGRADES_IN_ORDER`, and the `Parameters` implementations of
`MainNetwork`, `TestNetwork` and `LocalNetwork`. Zallet's own list,
`NETWORK_UPGRADES`, names the upgrades the consensus compatibility check
examines; it excludes Sprout (branch ID 0) and `ZFuture`
([`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22)).
`zcash_protocol` also defines `NuTachyon` (branch ID 0xFFFFFFFC), only under
`cfg(zcash_unstable = "nutachyon")`, which Zallet does not set.

## The upgrades

Branch IDs are from `TryFrom<u32> for BranchId`
([`zcash_protocol 0.12.1` `src/consensus.rs` § `TryFrom<u32> for BranchId`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L817)).
Heights are from the `Parameters` implementations for
Mainnet ([`zcash_protocol 0.12.1` `src/consensus.rs` § `activation_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L371))
and Testnet ([`zcash_protocol 0.12.1` `src/consensus.rs` § `activation_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L406)).
Statuses are those recorded in [References](../references.md#zcash-improvement-proposals).

| Upgrade | Branch ID | Mainnet height | Testnet height | Deployment ZIP (status) | Wallet-visible change |
|---|---|---|---|---|---|
| Overwinter | `0x5BA81B19` | 347,500 | 207,500 | [ZIP 201](../references.md#zip-201) (Final), with [ZIP 202](../references.md#zip-202), [ZIP 203](../references.md#zip-203) and [ZIP 143](../references.md#zip-143) (Final) | Transaction version 3; transaction expiry with a default delta of 20 blocks; signatures commit to the branch ID. |
| Sapling | `0x76B809BB` | 419,200 | 280,000 | [ZIP 205](../references.md#zip-205) (Final) | Transaction version 4; the Sapling pool; signature hash of [ZIP 243](../references.md#zip-243). |
| Blossom | `0x2BB40E60` | 653,600 | 584,000 | [ZIP 206](../references.md#zip-206) (Final) | 75-second block target spacing ([ZIP 208](../references.md#zip-208)); default expiry delta 40 blocks. |
| Heartwood | `0xF5B9230B` | 903,000 | 903,800 | [ZIP 250](../references.md#zip-250) (Final) | Shielded coinbase ([ZIP 213](../references.md#zip-213)); chain history commitment ([ZIP 221](../references.md#zip-221), Final): in the activation block `hashLightClientRoot` is all zero bytes and is not a root, and later blocks carry `hashChainHistoryRoot` in that field. |
| Canopy | `0xE9FF75A6` | 1,046,400 | 1,028,500 | [ZIP 251](../references.md#zip-251) (Final) | Note plaintext lead byte `0x02` ([ZIP 212](../references.md#zip-212), Final): senders switch at activation; receivers still accept `0x01` during a grace period of 32,256 blocks; a Sapling output of a coinbase transaction requires `0x02` from activation. No new value into the Sprout pool ([ZIP 211](../references.md#zip-211)); funding streams ([ZIP 207](../references.md#zip-207), [ZIP 214](../references.md#zip-214)). |
| NU5 | `0xC2D6D0B4` | 1,687,104 | 1,842,420 | [ZIP 252](../references.md#zip-252) (Final) | Transaction version 5 ([ZIP 225](../references.md#zip-225)), whose transaction IDs are those of [ZIP 244](../references.md#zip-244) (Final); version 4 remains valid and keeps its earlier transaction ID; the Orchard pool ([ZIP 224](../references.md#zip-224)); unified addresses ([ZIP 316](../references.md#zip-316)). |
| NU6 | `0xC8E71055` | 2,726,400 | 2,976,000 | [ZIP 253](../references.md#zip-253) (Final) | No new transaction format; the deferred pool ([ZIP 2001](../references.md#zip-2001)). |
| NU6.1 | `0x4DEC4DF0` | 3,146,400 | 3,536,500 | [ZIP 255](../references.md#zip-255) (Final) | Disbursement from the deferred pool ([ZIP 271](../references.md#zip-271)). |
| NU6.2 | `0x5437F330` | 3,364,600 | 4,052,000 | [ZIP 257](../references.md#zip-257) (Final) | From height 3,363,426 (Mainnet) or 4,048,500 (Testnet) until NU6.2 activates, version 5 and later transactions contain no [Orchard actions](../glossary.md#orchard-action) (the temporary mitigation of ZIP 257). NU6.2 re-enables them with a corrected Action circuit, which changes the Orchard verifying key, and requires an Action proof of canonical length. [ZIP 256](../references.md#zip-256) (Final) documents the bug fixes that preceded this and excludes it. |
| NU6.3 | `0x37A5165B` | 3,428,143 | 4,134,000 | [ZIP 258](../references.md#zip-258) (Final) | Transaction version 6 ([ZIP 229](../references.md#zip-229)); the Ironwood pool ([ZIP 2005](../references.md#zip-2005)); no new value into the Orchard pool ([ZIP 2006](../references.md#zip-2006)); a coinbase transaction contains no Orchard-pool actions, and every Orchard-pool action has cross-address transfers disabled (ZIP 258); Orchard-to-Ironwood migration ([ZIP 318](../references.md#zip-318), Draft; [ZIP 326](../references.md#zip-326), Draft). The [input selector](../glossary.md#input-selection) Zallet uses delivers a payment to an Orchard receiver through the Ironwood pool once NU6.3 is active at the target height ([`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `ironwood_active_at`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L1183)). |
| NU7 | `0x77190AD9` | 3,543,405 | 4,465,026 | [ZIP 259](../references.md#zip-259) (Final); [ZIP 254](../references.md#zip-254) (Withdrawn) | 25-second block target spacing ([ZIP 218](../references.md#zip-218), Final), with per-pool action limits per block and a global shielded budget; a transaction that by itself exceeds any of them cannot be mined. Default expiry delta 120 blocks. Transaction version 4 disallowed ([ZIP 2003](../references.md#zip-2003), Final), so Sprout funds can no longer be spent. |
| NU8 | `0x42E13092` | 3,685,000 | 4,726,000 | [ZIP 280](../references.md#zip-280) (Draft) | Transaction version 7 ([ZIP 248](../references.md#zip-248), Draft); versions 5 and 6 remain valid, and NU8 nodes accept all three (ZIP 280 § Backward compatibility). Post-quantum transparent protocol ([ZIP 273](../references.md#zip-273), [ZIP 274](../references.md#zip-274), Draft); [ZIP 233](../references.md#zip-233), [ZIP 2002](../references.md#zip-2002) and [ZIP 1018](../references.md#zip-1018) (Draft); no new value into the Sapling pool ([ZIP 219](../references.md#zip-219), Draft); an update to [ZIP 239](../references.md#zip-239) (Final). For wallets, ZIP 280 names updates to ZIP 316 and to [ZIP 317](../references.md#zip-317) (Revision 3, Draft), and [ZIP 333](../references.md#zip-333) (Draft). ZIP 280 also applies the mechanisms of ZIP 200 and [ZIP 201](../references.md#zip-201) (Final). |

![Timeline of the twelve network upgrades in activation order, grouping Overwinter through NU7, whose deployment ZIPs are Final and which the protocol specification lists, apart from NU8, whose deployment ZIP is a Draft and which the specification does not list.](../diagrams/p6-timeline.svg)

*Figure P6-1. The upgrades in `NETWORK_UPGRADES`, in activation order, with
branch IDs and Mainnet heights. Omits Testnet heights, Sprout and
`NuTachyon`.*

NU8 differs from the other eleven in two ways. Its deployment ZIP is a Draft,
and the protocol specification at the cited revision does not list it in §6.
The heights in `zcash_protocol` 0.12.1 equal those that the Draft ZIP 280
proposes.

The specification's signature hash section requires NU5 transactions to use
branch ID `0xF919A198`, citing ZIP 252
([§4.10 SIGHASH Transaction Hashing](https://zips.z.cash/protocol/protocol.pdf#sighash)).
[ZIP 252](https://zips.z.cash/zip-0252#specification) (Final) itself gives
`0xC2D6D0B4`, as does `zcash_protocol`; Zallet applies `0xC2D6D0B4`
([`zcash_protocol 0.12.1` `src/consensus.rs` § `TryFrom<u32> for BranchId`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L817)).

### What Zallet does per upgrade

| Behaviour | Rule | Source |
|---|---|---|
| Transaction version built | The payment path requests no explicit version, so building uses the default `TxVersion::suggested_for_branch`: version 5 for NU5 to NU6.2, version 6 for NU6.3, NU7 and NU8. An ordinary payment on a chain at NU8 is therefore version 6. Draft ZIP 280 keeps versions 5 and 6 valid after NU8, and `TxVersion::valid_in_branch` in the pinned crate accepts version 6 under `Nu8`. `pczt_extract` finalizes and returns whatever version the supplied PCZT declares, including version 7. | [`zallet-core/src/components/json_rpc/payments.rs` § `propose_transfer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L406); [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `suggested_for_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L283); [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `valid_in_branch`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L320); [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `TransactionExtractor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L150) |
| Expiry delta | `default_tx_expiry_delta`: 20 blocks for Overwinter and Sapling, 40 for Blossom to NU6.3, 120 from NU7. These are the builder's defaults; `z_sendmany` passes no expiry override. A step that is a canonical Orchard-to-Ironwood crossing instead takes the rolling expiry of ZIP 318 (Draft), computed from its target height. The configuration key `builder.tx_expiry_delta` is not used; `zallet start` warns when it is set. | [`zcash_protocol 0.12.1` `src/consensus.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83); [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `step_is_canonical_crossing`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2905); [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L148) |
| Conventional fee | Zallet's change strategy uses `StandardFeeRule::Zip317`. From the NU8 activation height, at the transaction's target height, the pinned fee rule applies ZIP 317 Revision 3 (Draft): one logical action per 160 legacy transparent input bytes (`REVISION_3_INPUT_BYTES_PER_ACTION`) instead of 150 (`P2PKH_STANDARD_INPUT_SIZE`), with post-quantum input bytes weighted at one fifth (`PQ_INPUT_BYTES_PER_LEGACY_INPUT_BYTE`). The fee of a version 6 payment with legacy transparent inputs can therefore change at NU8. | [`zallet-core/src/components/json_rpc/payments.rs` § `StandardFeeRule::Zip317`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L396); [`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `revision_3_applies`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L54) |
| Sapling deposit refused | When NU8 is active at the proposal's minimum target height, a proposal step that creates a Sapling output and spends from outside the Sapling pool is rejected before proving, as ZIP 219 (Draft) requires of wallets from NU8. | [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861) |
| Post-quantum receivers | NU8 support does not extend the send path: a payment to a unified address payable only through a post-quantum receiver, and a proposal that routes a payment to a post-quantum receiver, are refused with `err-pq-receiver-unsupported`. | [`zallet-core/src/components/json_rpc/payments.rs` § `only_pq_receiver_payable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L736); [`zallet-core/src/components/json_rpc/payments.rs` § `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L749) |
| Default address receivers | `z_getaddressforaccount` without receiver types requires Orchard, Sapling and [P2PKH](../glossary.md#pay-to-public-key-hash-address) receivers at every height. ZIP 219 (Draft) recommends that from NU8 wallets not create new unified addresses that include a Sapling receiver. | [`zallet-core/src/components/json_rpc/methods/get_address_for_account.rs` § `unsafe_custom`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L149) |
| Empty tree accepted | `empty_tree_is_legitimate` holds below the activation height of Sapling, NU5 or NU6.3 for the Sapling, Orchard and Ironwood trees, or when that upgrade is not scheduled. The Zebra backend substitutes an empty tree for a missing one only for a pinned block in the finalized state where that holds. A missing tree for a pinned block in the non-finalized state is `ViewExpired` (the view is re-pinned), and a missing tree for a finalized block at or above activation is `Unavailable`. A tree that is present but empty is valid after activation. | [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610); [`backends/zebra/src/chain.rs` § `tree_state_as_of`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L320) |
| Mempool parse | The Zebra backend passes `BranchId::for_height(tip + 1)` to `Transaction::read` for mempool and side-chain transactions. The decoder uses that argument only for transactions before version 5; versions 5, 6 and 7 carry their own branch ID. | [`backends/zebra/src/chain/convert.rs` § `transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/convert.rs#L75); [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `from_bytes`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2632) |
| Raw transaction decode | `decoderawtransaction` passes `BranchId::Nu6` as the same fallback argument on every network and at every height, and performs no height-based consensus validation. | [`zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs#L24) |

Transaction formats are specified on [Transactions](transactions.md) and the
pools on [Notes and trees](notes-and-trees.md).

## Regtest activation

On Mainnet and Testnet the heights are fixed and `consensus.regtest_nuparams`
is ignored. On regtest they come from that key, a list of strings
`"<branch ID, hexadecimal>:<height>"` that defaults to the empty list
([`zallet-core/src/network.rs` § `RegTestNuParam`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L94);
[`zallet-core/src/config.rs` § `regtest_nuparams`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L355)).

| Step | Rule | Failure | Source |
|---|---|---|---|
| Parse an entry | Split at `:`; the branch ID is hexadecimal and is one that `BranchId::try_from` recognizes; the height is a decimal `u32`. Branch ID `0` parses as Sprout. | `"Invalid `regtest_nuparam`"`, while the configuration is loaded | [`zallet-core/src/network.rs` § `try_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L99) |
| Order | For each upgrade of `UPGRADES_IN_ORDER`, the first entry with its branch ID gives one step; steps are taken in that order, not in file order. A later entry with the same branch ID is ignored, so reordering conflicting duplicates changes the result. A Sprout entry has no effect, because `UPGRADES_IN_ORDER` contains no Sprout. | — | [`zallet-core/src/network.rs` § `from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48) |
| Fill | `LocalNetwork::new`: an upgrade that is not configured activates with the next configured upgrade, and never activates if no later upgrade is configured. With the empty list no upgrade activates. | — | [`zcash_protocol 0.12.1` `src/local_consensus.rs` § `new`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/local_consensus.rs#L122) |
| Validate | A height below that of an earlier upgrade is an `ActivationOrderError`. Equal heights are accepted. | `err-init-invalid-regtest-nuparams` (`ErrorKind::Init`), each time `ConsensusSection::network` is called | [`zallet-core/src/config.rs` § `network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L374) |
| Build the Zebra read-state network | `network_to_zebra` passes `before_overwinter: Some(1)` and Zallet's optional height for each of Overwinter to NU8. Zebra's `for_regtest` then fills an absent Overwinter height from `before_overwinter`, and absent Sapling, Blossom, Heartwood and Canopy heights from their predecessors. The two schedules differ only when Zallet schedules no upgrade at all (the empty list): Zallet then expects none, while the read-state network activates Overwinter to Canopy at height 1. `network_to_zebra` itself always returns `Ok`. | Zebra rejects a height of 0 or above `Height::MAX` (2,147,483,647), which Zallet's parser and `LocalNetwork` accept; `Network::new_regtest` calls `expect` on that result, so such a height panics during backend construction, before the compatibility check (derived from the source) | [`backends/zebra/src/read_state.rs` § `network_to_zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L110); [`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `for_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L465); [`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `InvalidHeightZero`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L765); [`zebra-chain 20.0.0` `src/parameters/network.rs` § `new_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network.rs#L187) |

The regtest values for the node itself are configured in zebrad, not in
Zallet. Zebra's regtest construction applies the same fill to the node's own
configuration, so a zebrad with no configured heights also activates
Overwinter to Canopy at height 1
([`zebra-chain 20.0.0` `src/parameters/network/testnet.rs` § `new_regtest`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/parameters/network/testnet.rs#L1314)).
With the empty list on the Zallet side, the compatibility check then finds
those upgrades scheduled by the node and unscheduled by Zallet, and classifies
the difference against the tip (derived from the source).

Several upgrades may share one height. `BranchId::for_height` takes the latest
active upgrade in `UPGRADES_IN_ORDER` and falls back to Sprout, so if all
twelve activate at height 1, height 0 uses Sprout, height 1 uses NU8, and the
earlier coincident upgrades have empty epochs
([`zcash_protocol 0.12.1` `src/consensus.rs` § `for_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L869)).
A regtest network with coincident activations is compatible with a node that
reports the same heights; a property test asserts this
([`zallet-core/src/components/chain.rs` § `coincident_regtest_activations_are_compatible`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1424)).

## Consensus compatibility check

`zallet start` runs the check once, after the chain backend is built and
before the wallet database is opened (see
[Startup and supervision](../architecture/startup-and-supervision.md)). No
other command runs it
([`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517)).
`migrate-zcashd-wallet` and `import-address` also build the backend, except
with `--no-scan` and `--no-rescan` respectively, and read chain data without
the check
([`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `no_scan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L77);
[`zallet-core/src/commands/import_address.rs` § `no_rescan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/import_address.rs#L85)).

### Inputs

| Input | Source |
|---|---|
| The node's upgrades: for each, `branch_id`, `name`, `activation_height` and `status` (`Active`, `Pending` or `Disabled`). The Zebra backend reads the `upgrades` map of the JSON-RPC method `getblockchaininfo`, whose keys are eight hexadecimal digits; a key that does not parse is `ErrorKind::Init`. Any error of `reported_upgrades`, including one from client setup, the call or response decoding, ends the check. Only `upgrades` is consumed. | [`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154) |
| The build's parameters, `Chain::params()`: Mainnet, Testnet, or the regtest parameters above. | [`zallet-core/src/components/chain.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L147) |
| The tip height `T` of a new chain view, read only when an incompatibility exists. In the Zebra backend this is the tip of the local read-state service (`ReadRequest::Tip`), a read separate from the validator's JSON-RPC report; the two can reflect different progress. A snapshot fails when the read state has no tip yet. | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517); [`backends/zebra/src/chain.rs` § `snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L204) |

### Algorithm

1. **Union.** Collect every branch ID that the node reports or that
   `NETWORK_UPGRADES` contains, without duplicates, in ascending numeric order
   ([`zallet-core/src/components/chain.rs` § `detect_incompatibilities`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L347)).
2. **Node height.** For each branch ID, `node` is the reported
   `activation_height` if the status is `Active` or `Pending`, and absent if the
   status is `Disabled` or the node does not report the branch.
3. **Expected height.** If the build recognizes the branch ID, `expected` is
   `scheduled_activation_height`: the minimum activation height of that upgrade
   and of every later upgrade in `NETWORK_UPGRADES`, because a later upgrade
   implies every earlier one. An upgrade without a height of its own therefore
   activates with the next scheduled one, and is unscheduled if none is.
   Sprout takes the minimum over the whole list
   ([`zallet-core/src/components/chain.rs` § `scheduled_activation_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L390)).
4. **Compare** ([`zallet-core/src/components/chain.rs` § `branch_incompatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L421)):

   | Branch ID recognized | `expected` | `node` | Result | Divergence height |
   |---|---|---|---|---|
   | yes | `e` | `n = e` | compatible | — |
   | yes | `e` | `n ≠ e` | `ActivationHeightMismatch` | `min(e, n)` |
   | yes | `e` | absent | `ActivationHeightMismatch` | `e` |
   | yes | absent | `n` | `ActivationHeightMismatch` | `n` |
   | yes | absent | absent | compatible | — |
   | no | — | `n` | `UnknownUpgrade` | `n` |
   | no | — | absent | compatible | — |

5. **No incompatibility.** Log "Backing full node consensus rules are
   compatible with this Zallet build" and return `Ok(None)` without reading
   the tip.
6. **Read the tip.** `chain.snapshot()` and the view's `tip()`; an error of
   either ends the check as `ErrorKind::Chain` without classifying.
7. **Classify** against the tip height `T`
   ([`zallet-core/src/components/chain.rs` § `classify`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L486)).
   If any incompatibility has a divergence height at or below `T`, the
   decision is `Diverged` with those incompatibilities. Otherwise it is
   `Pending` with the earliest divergence height `D`.
8. **Act.** `Diverged` logs an error and returns `ErrorKind::Init` with
   `err-init-incompatible-consensus`, which lists the diverged upgrades; startup
   fails and the process exits with status 1. `Pending` logs
   `warn-init-pending-incompatible-consensus` with `D` and returns
   `Ok(Some(D))`, which becomes the shutdown height.

![Activity diagram of check_consensus_compatibility: reported_upgrades, which can fail; detect_incompatibilities over the union of branch IDs; return Ok(None) if none; otherwise read the tip, which can fail; classify; and either return the Init error or return Ok(Some(D)) as the shutdown height.](../diagrams/p6-compatibility.svg)

*Figure P6-2. The consensus compatibility check. Shows every return,
including the propagated read failures. Omits the per-branch comparison
table, given in the table above.*

For an unrecognized branch ID, a description has the form
`"<name> (branch ID <8 hex>, unrecognized, activates at height <n>)"`, with
the node's name. For a recognized one it has the form
`"<name> (branch ID <8 hex>): full node <side>, but this Zallet build <side>"`,
where each side is independently either `activates it at height <h>` or
`does not schedule it`, so a mismatch can print two different heights; the
name is the node's when it reported the branch, otherwise the `BranchId`
debug name
([`zallet-core/src/components/chain.rs` § `describe`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L309)).

The tests cover matching, mismatched, disabled, unknown (active, pending and
disabled) and omitted upgrades, the classification, and the three results of
the check. The two rows of the comparison table for a recognized branch that
the build does not schedule (`expected` absent) have no direct assertion; the
unscheduled case is tested through `scheduled_activation_height` alone
([`zallet-core/src/components/chain.rs` § `recognized_upgrade_with_mismatched_height_is_flagged`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1135);
[`zallet-core/src/components/chain.rs` § `check_defers_shutdown_when_the_only_incompatibility_is_pending`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1558);
[`zallet-core/src/components/chain.rs` § `branch_with_no_scheduled_upgrade_is_unscheduled`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L1396)).

### Shutdown height

`zallet start` passes the shutdown height `D` to `WalletSync::spawn`
([`zallet-core/src/commands/start.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L174)).
`D` is the first height excluded from full-block scanning: the sync engine
never scans a block at or above `D`; the
[sync engine page](../architecture/sync-engine.md) describes the tasks.

| Place | Behaviour at `D` | Source |
|---|---|---|
| `steps::scan_block` | refuses a block of height `H ≥ D` and returns `Break(H)`; in a contiguous scan from below, the first refused height is `D` | [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238) |
| `steps::scan_blocks` | `clamp_to_boundary` distinguishes three cases. A range `[a, b)` with `b ≤ D` is scanned in full and returns `Continue`. A range with `a ≥ D` returns `Break(D)` without scanning. A range with `a < D < b` is trimmed to `[a, D)`; if the predecessor tree state is available, the prefix is scanned and committed and the result is `Break(D)`, otherwise nothing is written and the result is `Continue` | [`zallet-core/src/components/sync/steps.rs` § `clamp_to_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L92) |
| `initialize` | on `Break`, stops the initial scan with the tip it has | [`zallet-core/src/components/sync.rs` § `steps::scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L430) |
| `steady_state_iteration` | fetches and decodes each next block (`try_next`) before `scan_block` checks its height, and forwards a `Break(H)` from `scan_block`; after applying blocks below `D`, returns `Break(D)` if the view's tip is ≥ `D`, before it streams the mempool | [`zallet-core/src/components/sync.rs` § `shutdown_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1060) |
| `steady_state` | on `Break`, logs `warn-init-consensus-divergence-reached` with the height and returns `Ok(())` | [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L826) |
| `recover_history` | on `Break`, stops the current range | [`zallet-core/src/components/sync.rs` § `is_break`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1226) |

When steady state returns `Ok(())` after a `Break`, the end of the
steady-state task ends the supervised task set, and the process shuts down
with exit status 0 (derived from the source; see
[Startup and supervision](../architecture/startup-and-supervision.md)).
A clean exit is not guaranteed. Fetching or decoding the block at `D` happens
before the height guard, so a block this build cannot decode fails there
first: a retryable chain error re-pins the view and loops, and any other error
ends the task with an error, which can give exit status 1
([`zallet-core/src/components/sync.rs` § `try_next`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1023);
[`zallet-core/src/components/sync.rs` § `is_retryable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L483)).

`D` bounds full-block scanning only. Before scanning, `initialize` records the
chain tip it observes with `update_chain_tip`, so the wallet database can hold
an observed tip at or above `D`. The transaction-data-request task receives no
`D` and fetches and stores individual transactions on its own read path. With
the tip at `D − 1`, steady state still streams the mempool, and the Zebra
backend passes `D` as the parse height of those transactions
([`zallet-core/src/components/sync.rs` § `update_chain_tip`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L355);
[`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347);
[`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437)).

When `rpc.bind` is set, the JSON-RPC server starts before wallet sync and
answers requests until the shutdown, subject to the usual sync-status gating
of balance and spend methods. With the default empty `rpc.bind`, no listener
starts
([`zallet-core/src/components/json_rpc.rs` § `rpc.bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L84)).

`D` is held in memory only. After a restart the check obtains a fresh report
and recomputes the differences; a node, build or regtest configuration that
changed in the meantime can remove the earlier mismatch. If a difference
remains and its divergence height is at or below the new tip, the check
returns `Diverged` and Zallet does not start.

## Open questions

1. The check runs only in `zallet start`. The scan-enabled forms of
   `migrate-zcashd-wallet` and `import-address` build the chain backend
   without it.
2. The check compares activation heights but not the node's network: it
   relies on the backend being built for the configured network.
3. With the default empty `regtest_nuparams`, Zallet schedules no upgrade
   while the Zebra read-state network it builds activates Overwinter to
   Canopy at height 1; and a regtest height of 0 or above Zebra's maximum
   panics in Zebra's network construction instead of producing an
   initialization error.
4. NU8's deployment ZIP and its new rules (version 7, the post-quantum
   transparent protocol, ZIP 317 Revision 3) are Drafts at the cited
   revision; the heights and behaviour in `zcash_protocol` 0.12.1 and
   `zcash_primitives` 0.32.1 follow those Drafts.
5. The protocol specification at the cited revision gives NU5 branch ID
   `0xF919A198` in its signature hash section while citing ZIP 252, which
   gives `0xC2D6D0B4`; ZIP 252, `zcash_protocol` and Zallet agree on
   `0xC2D6D0B4`. The specification does not list NU8.

## Where Zallet implements this

| Concern | Code |
|---|---|
| Recognized upgrades | [`zallet-core/src/network.rs` § `NETWORK_UPGRADES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L22) |
| Network parameters | [`zallet-core/src/network.rs` § `Network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L11) |
| Regtest activation | [`zallet-core/src/network.rs` § `from_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/network.rs#L48); [`zallet-core/src/config.rs` § `network`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L374) |
| Regtest mirror to Zebra | [`backends/zebra/src/read_state.rs` § `network_to_zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L110) |
| Node's upgrades | [`backends/zebra/src/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L154) |
| Compatibility check | [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517) |
| Per-branch comparison | [`zallet-core/src/components/chain.rs` § `branch_incompatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L421) |
| Shutdown height in sync | [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238); [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L826) |
| Pool activation for trees | [`zallet-core/src/components/chain.rs` § `TreePool::activated_by`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L575); [`zallet-core/src/components/chain.rs` § `empty_tree_is_legitimate`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L610) |
| Sapling deposit refusal at NU8 | [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861) |

## References

- [ZIP 200](../references.md#zip-200)
- [Protocol specification](../references.md#protocol-specification)
- [`zcash_protocol`](../references.md#zcash_protocol)
- [`zcash_primitives`](../references.md#zcash_primitives)
- [Zebra](../references.md#zebra)
- [`zebra-chain`](../references.md#zebra-chain)
- The deployment ZIPs in [the upgrades table](#the-upgrades), as listed in
  [References](../references.md#zcash-improvement-proposals).
