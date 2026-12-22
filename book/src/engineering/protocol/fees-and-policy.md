# Fees and wallet policy

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

A wallet applies rules of four kinds when it builds a transaction, and only
one kind is enforced by every node. This page lists the rules that Zallet
applies to fees, [dust](../glossary.md#dust), [confirmations](../glossary.md#confirmation), change, privacy, pool deposits, limits
and expiry, and states for each one its kind, its authority, the code that
enforces it and the error that the caller receives. The reader can then tell
whether a refusal comes from consensus, from [relay policy](../glossary.md#relay-policy), from a choice of
the wallet, or from the shape of a [JSON-RPC](../glossary.md#json-rpc) parameter.

## Terminology

This page relies on these glossary entries:
[conventional fee](../glossary.md#conventional-fee),
[logical action](../glossary.md#logical-action),
[marginal fee](../glossary.md#marginal-fee),
[relay policy](../glossary.md#relay-policy),
[dust](../glossary.md#dust),
[uneconomic value](../glossary.md#uneconomic-value),
[confirmations policy](../glossary.md#confirmations-policy),
[confirmation](../glossary.md#confirmation),
[anchor height](../glossary.md#anchor-height),
[target height](../glossary.md#target-height),
[change output](../glossary.md#change-output),
[input selection](../glossary.md#input-selection),
[transaction proposal](../glossary.md#transaction-proposal),
[spend policy](../glossary.md#spend-policy),
[privacy policy](../glossary.md#privacy-policy),
[pool crossing](../glossary.md#pool-crossing),
[turnstile](../glossary.md#turnstile),
[legacy error code](../glossary.md#legacy-error-code) and
[wallet build](../glossary.md#wallet-build).

The structure of a transaction is on [Transactions](transactions.md). The
order in which Zallet runs these checks while it builds a transaction is on
[Transaction construction](../architecture/transaction-construction.md). The
payment JSON-RPC methods cited on this page are compiled only in the wallet
build. The configuration types and accessors (`BuilderSection`,
`confirmations_policy`, `orchard_actions`) and the startup warnings for
unused options compile in every build.
[`zallet-core/src/lib.rs` § `config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L65)
[`zallet-core/src/commands.rs` § `start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L28)

## Kinds of rule

| Kind | Who enforces it | Result of breaking it |
|---|---|---|
| Consensus rule | Every [full node](../glossary.md#full-node), when it validates a block | A block that includes the transaction at a height where it breaks the rule is invalid. Some rules depend on the height: a spend of an immature [coinbase](../glossary.md#coinbase-transaction) output becomes valid later |
| Relay policy | A node, when it admits a transaction to its [mempool](../glossary.md#mempool) or relays it | The node keeps the transaction out of its mempool. A relay rejection alone does not establish that the transaction is consensus-valid |
| Wallet policy | The wallet, when it proposes or builds | The wallet refuses, or chooses differently. Another wallet could produce the transaction |
| RPC representation | The [JSON-RPC](../glossary.md#json-rpc) layer of Zallet | A parameter is refused or mapped. The rule has no meaning outside the interface |

A wallet often enforces a rule of the first two kinds itself, earlier than the
node would, to return a clear error before proofs are made. The inventory
names the kind of the underlying rule and the place where Zallet checks it.

## Rule inventory

Legacy error codes: -1 `Misc`, -3 `Type`, -4 `Wallet`, -8 `InvalidParameter`,
-25 `Verify`. For `z_sendmany`, `z_sendfromaccount` and `pczt_create`, a
failure inside upstream `propose_transfer` is reported as -4 with the message
key `err-propose-transaction-failed`, whatever its cause; the table writes
"-4 (proposal)" for it. `z_shieldcoinbase` calls `propose_shielding_coinbase`
instead and reports its failures as -4 with the message
`Failed to propose shielding transaction: …`.
[`zallet-core/src/components/json_rpc/payments.rs` § `err-propose-transaction-failed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L432)
[`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `propose_shielding_coinbase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L241)

A failure that occurs after `z_sendmany` or `z_shieldcoinbase` has returned
its [operation ID](../glossary.md#asynchronous-operation) (a build error, a
verification error, a node rejection) is reported only in the operation's
status. `z_sendfromaccount` returns it directly. See
[Transaction construction](../architecture/transaction-construction.md#checks-in-order).

| # | Rule | Kind | Authority | Enforcing code | Error returned |
|---|---|---|---|---|---|
| 1 | The fee is the conventional fee | Wallet policy | [ZIP 317, Fee calculation](https://zips.z.cash/zip-0317#fee-calculation) ([Revision 0](https://zips.z.cash/zip-0317#revisions) Active, Revision 1 Active, [Revision 2](https://zips.z.cash/zip-0317#revisions) Proposed, Revision 3 Draft). The pinned code applies the Proposed and Draft revisions; see [Revisions](#revisions) | [`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `fee_required`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L342) through [`zallet-core/src/components/json_rpc/payments.rs` § `StandardFeeRule::Zip317`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L396) | Insufficient funds for payments and fee: -4 (proposal) |
| 2 | A caller cannot choose the fee | RPC representation | None | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `fee`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L108) [`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `fee`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L178) | -8 when `fee` is not null |
| 3 | A transaction that pays less than the conventional fee may be dropped | Relay policy | [ZIP 317, Transaction relaying](https://zips.z.cash/zip-0317#transaction-relaying) | The node. Zallet has no check, because rule 1 always holds | A node rejection is reported at broadcast as -4 |
| 4 | A spendable [transparent output](../glossary.md#unspent-transaction-output) is at least 54 [zatoshis](../glossary.md#zatoshi) | Relay policy | No ZIP for existing outputs; `zcashd` [`zcashd` `src/primitives/transaction.cpp` § `GetDustThreshold`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/primitives/transaction.cpp#L67) | [`zallet-core/src/components/json_rpc/payments.rs` § `TRANSPARENT_DUST_THRESHOLD`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L94) in [`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123), for transparent, [TEX](../glossary.md#tex-address) and transparent-only [unified addresses](../glossary.md#unified-address) | -8 |
| 5 | Nonzero total change below the marginal fee is not created | Wallet policy | None; a default of the change strategy | [`zcash_client_backend 0.26.0` `src/fees/common.rs` § `DustAction::Reject`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L858) | None if selection can add inputs; otherwise -4 (proposal): insufficient funds |
| 6 | A received note or transparent output worth no more than the marginal fee is not selected | Wallet policy | None. [ZIP 315, Reporting of balances](https://zips.z.cash/zip-0315#reporting-of-balances) (Draft) permits a balance to ignore notes below the marginal fee | [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `marginal_fee`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L730), [`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `min_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2985) | None. The output is left out |
| 7 | A received output is selected only after the trusted or untrusted number of confirmations | Wallet policy | [ZIP 315, Trusted and untrusted TXOs](https://zips.z.cash/zip-0315#trusted-and-untrusted-txos) (Draft) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769) | -4 (proposal): insufficient funds |
| 8 | The trusted count does not exceed the untrusted count | Wallet policy | None; a check of `ConfirmationsPolicy::new`. ZIP 315 recommends 3 and 10 but states no such constraint | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ConfirmationsPolicy::new`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L549) called by [`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309) | -4 `err-confirmations-policy-invalid`, on each send that omits `minconf` |
| 9 | `minconf` replaces both counts | RPC representation | None; parameter inherited from `zcashd` | [`zallet-core/src/components/json_rpc/payments.rs` § `confirmations_policy_for_minconf`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L191) | None |
| 10 | The anchor is at the trusted depth below the target height, except for a canonical [Orchard-to-Ironwood migration](../glossary.md#orchard-to-ironwood-migration) payment | Wallet policy | [ZIP 315, Anchor selection](https://zips.z.cash/zip-0315#anchor-selection) (Draft); [ZIP 218, Anchor selection depth](https://zips.z.cash/zip-0218#anchor-selection-depth) (Final); [ZIP 318](https://zips.z.cash/zip-0318) (Draft) for the canonical case | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740) | -4 (proposal) when no anchor exists |
| 11 | Shielded change prefers a receivable pool that the transaction already uses; from [NU6.3](../glossary.md#network-upgrade), change bound for [Orchard](../glossary.md#orchard-pool) goes to [Ironwood](../glossary.md#ironwood-pool) unless the turnstile allows it | Wallet policy | None | [`zcash_client_backend 0.26.0` `src/fees/common.rs` § `select_change_pool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L188) | -4 (proposal) if the account cannot receive the resulting change |
| 12 | Ordinary transparent change only when the spend policy permits transparent inputs and the value flows are fully transparent | Wallet policy | None | [`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271) | None |
| 13 | A transaction reveals no more than the caller's privacy policy permits | Wallet policy | [ZIP 315, Information leakage for transfers between pools](https://zips.z.cash/zip-0315#information-leakage-for-transfers-between-pools) (Draft); `zcashd` [`zcashd` `src/wallet/wallet.h` § `PrivacyPolicy`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L783) | [`zallet-core/src/components/json_rpc/payments.rs` § `enforce_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L769) | -8, suggesting a policy for the first failed check |
| 14 | No value enters the [Sprout pool](../glossary.md#sprout-pool): each JoinSplit has `vpub_old` = 0 | Consensus, from Canopy | [ZIP 211](https://zips.z.cash/zip-0211) (Final) | None needed: the builder makes no JoinSplit. Every Sprout recipient is refused by `Payment::new` under [ZIP 321](https://zips.z.cash/zip-0321) (Active), in [`zallet-core/src/components/json_rpc/payments.rs` § `build_request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L123) | -8; `z_shieldcoinbase`: -4 (proposal) |
| 15 | No value enters the Orchard pool from NU6.3 | Consensus | [ZIP 2006](https://zips.z.cash/zip-2006) (Final) | Upstream routing; see [Pool deposit restrictions](#pool-deposit-restrictions) | None from Zallet |
| 16 | No value enters the [Sapling pool](../glossary.md#sapling-pool) from NU8 | Consensus | [ZIP 219, Consensus rules](https://zips.z.cash/zip-0219#consensus-rules) (Draft) | The transaction builder | -4 at build, if rule 17 did not apply first |
| 17 | From NU8, no Sapling output together with an input from outside the Sapling pool | Wallet policy, stricter than rule 16 | [ZIP 219, Requirements for wallets and node software](https://zips.z.cash/zip-0219#requirements-for-wallets-and-node-software) (Draft) | [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861) | -8 `err-sapling-pool-deposit` |
| 18 | No payment to a [post-quantum receiver](../glossary.md#post-quantum-receiver) | Wallet policy | None; a limit of Zallet at the baseline | [`zallet-core/src/components/json_rpc/payments.rs` § `only_pq_receiver_payable`, `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L736), for `z_sendmany`, `z_sendfromaccount` and `pczt_create` | -8 `err-pq-receiver-unsupported`; `z_shieldcoinbase`: -4 (proposal) |
| 19 | A transaction paying a [TEX address](../glossary.md#tex-address) spends only [P2PKH](../glossary.md#pay-to-public-key-hash-address) or [P2SH](../glossary.md#pay-to-script-hash-address) outputs, and should pay only transparent outputs | Wallet policy | [ZIP 320, Specification](https://zips.z.cash/zip-0320#specification) (Active) | Upstream two-step proposal, executed by `z_sendmany`. Refused by [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L86) and, as a multi-step proposal, by [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `err-pczt-multi-step-proposal`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L213) | `pczt_create`: -8 `err-pczt-tex-recipient`; `z_sendfromaccount`: -8 `err-pczt-multi-step-proposal` |
| 20 | The size estimate of each proposed step is at most 320,000 bytes | Relay policy | [ZIP 273, Relay policy](https://zips.z.cash/zip-0273#relay-policy) (Draft) | [`zcash_client_backend 0.26.0` `src/proposal.rs` § `check_transaction_size`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L771) with [`zallet-core/src/components/json_rpc/payments.rs` § `MaxTransactionSize::ZIP_273_DEFAULT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L417) | -4 (proposal) |
| 21 | The size estimate of each step is at most the block size, 2,000,000 bytes | Necessary for consensus, not sufficient | [Protocol specification](../glossary.md#zcash-protocol-specification) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `check_transaction_size`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2164), before building | -4 |
| 22 | From NU7, a transaction stays within the shielded limits of a block | Consensus | [ZIP 218, Transactions exceeding a block limit](https://zips.z.cash/zip-0218#transactions-exceeding-a-block-limit) (Final) | [`zcash_client_backend 0.26.0` `src/proposal.rs` § `check_shielded_action_limits`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L796) | -4 (proposal), -4 at build |
| 23 | At most `builder.limits.orchard_actions` spends or outputs in each [shielded pool](../glossary.md#shielded-pool) | Wallet policy | None; `zcashd` option `-orchardactionlimit` | [`zallet-core/src/components/json_rpc/payments.rs` § `check_shielded_action_limits`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L924) | -1 `err-excess-shielded-actions` |
| 24 | `z_sendmany` takes at most that number of recipients | RPC representation | None | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `orchard_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L159) | -1 `err-excess-recipients` |
| 25 | Transparent coinbase outputs mature after 100 blocks and are spent only to shielded outputs | Consensus | Protocol specification, [Transaction Consensus Rules](https://zips.z.cash/protocol/protocol.pdf#txnconsensus) | See [Transactions](transactions.md#coinbase-transactions-and-shielding) | Immature outputs are not selected, whatever `minconf` says |
| 26 | A transaction expires a default number of blocks after its target height, or at the ZIP 318 rolling expiry | Wallet policy over a consensus field | [ZIP 203](https://zips.z.cash/zip-0203) (Final); ZIP 218; ZIP 318 (Draft) | See [Expiry](#expiry) | None |
| 27 | A transaction to a unified address that carries an expiry does not outlive it | Wallet policy | [ZIP 316, Address expiration metadata](https://zips.z.cash/zip-0316#address-expiration-metadata) (Revision 2, Draft) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `check_recipient_expiry`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2425) | -4 at build |

## Conventional fee

### Formula

ZIP 317 defines the fee that a wallet pays and that a node expects. It states
that the formula is not a consensus requirement.

```text
fee             = marginal_fee * max(grace_actions, logical_actions)

logical_actions = max(input_actions, output_actions)      transparent
                + max(nSpendsSapling, nOutputsSapling)    Sapling
                + nActionsOrchard                         Orchard
                + nActionsIronwood                        Ironwood

T = legacy transparent input bytes, P = post-quantum input bytes
input_actions   = ceil((T + P) / 150)                     before NU8
input_actions   = ceil((5T + P) / 800)                    from NU8
output_actions  = ceil(transparent output bytes / 34)
```

The input term is rounded once, over the legacy and post-quantum bytes
together.

| Parameter | Value | Constant in the pinned code |
|---|---|---|
| Grace actions | 2 | `GRACE_ACTIONS` |
| Marginal fee | 5,000 zatoshis; 1,000 from the height of the second revision | `MARGINAL_FEE`, `REVISION_2_MARGINAL_FEE` |
| Bytes for each input action | 150; 160 from NU8 | `P2PKH_STANDARD_INPUT_SIZE`, `REVISION_3_INPUT_BYTES_PER_ACTION` |
| Bytes for each output action | 34 | `P2PKH_STANDARD_OUTPUT_SIZE` |
| Post-quantum input bytes that weigh as one ordinary byte, from NU8 | 5 | `PQ_INPUT_BYTES_PER_LEGACY_INPUT_BYTE` |

The grace actions set a floor: a transaction with one or two logical actions
pays for two. The minimum fee is therefore 10,000 zatoshis before
the reduction and 2,000 after it. The counts of Sapling spends and outputs
and of Orchard and Ironwood [actions](../glossary.md#orchard-action) are those of the built
bundles, which include the padding that the builder adds. The transparent
input bytes are the sizes that the wallet supplies to the fee rule: a
[pay-to-public-key-hash](../glossary.md#pay-to-public-key-hash-address) input
counts at its standard size, 150 bytes through version 6 and 151 bytes in a
version 7 transaction, even when its serialization is shorter.
[`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `fee_required`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L342)
[`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `GRACE_ACTIONS`, `P2PKH_STANDARD_INPUT_SIZE`, `REVISION_3_INPUT_BYTES_PER_ACTION`, `P2PKH_STANDARD_OUTPUT_SIZE`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L101)
[`zcash_primitives 0.32.1` `src/transaction/fees/transparent.rs` § `standard_p2pkh_input_size`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/transparent.rs#L91)

![UML activity diagram of the fee computation: sum the legacy and post-quantum transparent input bytes, fail on an input of unknown size, choose the input formula by whether an NU8 activation height exists and the target height reaches it, compute the logical actions, choose the marginal fee by whether a reduction height exists and the target height reaches it, and multiply by the larger of two and the logical actions.](../diagrams/p5-fee.svg)

*Figure P5-1. The computation in `zip317::FeeRule::fee_required` for the
standard schedule. It shows the two decisions that depend on the target
height. It omits the overflow checks, the custom schedules of the
`non-standard-fees` feature, and the node-side block-template policy of
ZIP 317.*

### Revisions

ZIP 317 has four revisions. The pinned fee rule implements the wallet fee
calculation of all four and selects by the target height, which is the
height at which the wallet expects the transaction to be mined.

| Revision | Content | Status in the ZIP | Applied by the pinned code |
|---|---|---|---|
| 0 | The original mechanism | Active | At every height, as the base |
| 1 | Adds the count of Ironwood actions | Active, from NU6.3 | At every height. The count is zero for a transaction with no [Ironwood bundle](../glossary.md#transaction-bundle) |
| 2 | Marginal fee 5,000 to 1,000 zatoshis. For nodes, a change to the block-template algorithm | Proposed; specified by [ZIP 2009](https://zips.z.cash/zip-2009) (Proposed) | From target height 3,590,000 on [Mainnet](../glossary.md#zcash-network) and 4,465,026 on Testnet. On regtest, from the activation of NU7, or never if NU7 has no [activation height](../glossary.md#activation-height) |
| 3 | One input action for each 160 ordinary or 800 post-quantum transparent input bytes | Draft, for NU8 | From the [activation height](../glossary.md#activation-height) of NU8, if the network has one |

The pinned code applies Revision 2 (Proposed, with ZIP 2009 Proposed) at its
heights and Revision 3 (Draft) from NU8, with no configuration switch. The
ZIP formula also has a term for Sprout JoinSplits. `fee_required` has no
such parameter; Zallet cannot build a transaction with a Sprout bundle.
Zallet selects the standard schedule. The [Zebra](../glossary.md#zebra) backend depends on
`zebra-rpc`, which enables the `non-standard-fees` feature of
`zcash_primitives` in the same build; Zallet does not construct a
non-standard rule.
[`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `revision_2_height`, `marginal_fee`, `revision_3_applies`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L42)
[`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `legacy_input_bytes_per_action`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L276)
[`backends/zebra/Cargo.toml` § `zebra-rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L50)

### How Zallet applies it

- Every transfer proposal uses `StandardFeeRule::Zip317`, which delegates to
  `zip317::FeeRule::standard()`. For `z_sendmany`, `z_sendfromaccount` and
  `pczt_create` the change strategy computes the fee while it balances the
  transaction; see [Change](#change). For `z_shieldcoinbase` the [shielding](../glossary.md#shielding)
  selector calls the fee rule directly and builds a balance with no change.
  [`zcash_client_backend 0.26.0` `src/fees.rs` § `StandardFeeRule`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees.rs#L36)
  [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `fee_required`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L3585)
- `z_sendmany` refuses a `fee` argument that is not null. `z_shieldcoinbase`
  accepts an omitted or null `fee` and refuses any other value.
  `z_sendfromaccount` and `pczt_create` have no fee parameter.
- Zallet does not compute unpaid actions or a weight ratio. Those belong to
  the node's relay and block-template policy in ZIP 317.

## Dust

Three thresholds are called dust. They differ in what they measure and in
their kind.

| Notion | Threshold | Applies to | Kind | Effect in Zallet |
|---|---|---|---|---|
| Transparent dust threshold | 54 zatoshis, `TRANSPARENT_DUST_THRESHOLD` | A requested payment to an address for which `is_transparent_only()` holds: a [transparent address](../glossary.md#transparent-address), a TEX address, or a unified address with a transparent [receiver](../glossary.md#receiver) and neither a Sapling nor an Orchard receiver. A unified address with a Sapling or Orchard receiver bypasses it | Relay policy, checked by the wallet at the request | -8 before any proposal |
| Change dust | The marginal fee at the target height | The total change of a proposed transaction | Wallet policy | `DustAction::Reject`: nonzero total change below the threshold asks selection for more input value; the caller sees a failure only if selection cannot rebalance. Zero change is allowed |
| Uneconomic value | The marginal fee at the target height | A received [shielded note](../glossary.md#shielded-note) or transparent output | Wallet policy | Not selected as an input. Balances count it apart; `z_getbalances` reports a nonzero uneconomic amount as `dust` |

The transparent threshold is `3 * (100 * (size + 148) / 1000)` in integer
arithmetic, for an output of `size` bytes. A pay-to-public-key-hash output is
34 bytes and a [pay-to-script-hash](../glossary.md#pay-to-script-hash-address)
output is 32 bytes; both give 54. The comment on the constant states that
`zcashd` and [Zebra](../glossary.md#zebra) reject a smaller output as
non-standard when the transaction is broadcast, which is after the wallet has
stored it. In `zcashd` the threshold depends on the output script: it is 0
for an unspendable script, and the standardness check that applies it runs
only on networks that require standard transactions, which excludes regtest.
[ZIP 273](https://zips.z.cash/zip-0273#relay-policy) (Draft) gives 57
zatoshis for a post-quantum output; Zallet does not pay such outputs.
[`zallet-core/src/components/json_rpc/payments.rs` § `TRANSPARENT_DUST_THRESHOLD`, `transparent_dust_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L94)
[`zcash_address 0.15.1` `src/lib.rs` § `is_transparent_only`](https://docs.rs/crate/zcash_address/0.15.1/source/src/lib.rs#L360)
[`zcashd` `src/main.cpp` § `RequireStandard`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L1870)

The change threshold is a default. Zallet passes
`DustOutputPolicy::default()`, which is `DustAction::Reject` with no explicit
threshold, and the strategy then uses the marginal fee. A comment beside the
call in Zallet says that small change is added to the fee; the pinned default
does not do that. The test applies to the total change; the greedy selector
treats the resulting `InsufficientFunds` as a request for more inputs.
[`zallet-core/src/components/json_rpc/payments.rs` § `DustOutputPolicy::default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L389)
[`zcash_client_backend 0.26.0` `src/fees.rs` § `DustOutputPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees.rs#L532)
[`zcash_client_backend 0.26.0` `src/fees/zip317.rs` § `compute_balance`, `marginal_fee`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/zip317.rs#L331)

The selection queries require `value > marginal_fee` for shielded notes and
for transparent outputs, and the balance computation places a note with
`value <= marginal_fee` in the uneconomic part. This is a conservative
selection policy: ZIP 315 permits a balance to ignore notes worth less than
the marginal fee, while the storage layer also excludes a note worth exactly
the fee. The incremental fee of a particular spend can be zero, because a
spend can fit within logical actions that the transaction already pays for.
Account balances classify comparable legacy transparent outputs as
uneconomic by their total, and each post-quantum output by its own value.
All of these use the fee at the target height, so an output can change
class at the fee reduction height. `z_getbalanceforaccount` and
`z_gettotalbalance` have no `dust` field.
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `min_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L689)
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3112)
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `add_transparent_account_balances`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3218)
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `dust`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L271)

## Confirmations policy

### Trusted and untrusted outputs

ZIP 315 (Draft) recommends 3 confirmations before spending an output that the
wallet's own transaction created, and 10 for an output received from another
party. `ConfirmationsPolicy` holds the two counts and one flag,
`allow_zero_conf_shielding`.

| Source | Trusted | Untrusted | `allow_zero_conf_shielding` |
|---|---|---|---|
| `ConfirmationsPolicy::default()` | 3 | 10 | true |
| Zallet configuration, defaults | `builder.trusted_confirmations` = 3 | `builder.untrusted_confirmations` = 10 | false |
| Zallet configuration, `untrusted_confirmations = 0` and `trusted_confirmations` 0 or 1 | 1 | 1 | true |
| Zallet configuration, `untrusted_confirmations = 0` and `trusted_confirmations` above 1 | Error `err-confirmations-policy-invalid` | | |

Zallet raises a configured count of zero to 1 before the comparison, sets
the flag only when the untrusted count is zero, and returns an error when
the effective trusted count exceeds the effective untrusted count. With the
default trusted count of 3, setting only `untrusted_confirmations = 0`
therefore fails. The documentation comment of the option says that such a
value is ignored; the code refuses it each time a send omits `minconf`. An
explicit `minconf` bypasses this validation. The keys are described on
[Configuration and command line](../architecture/cli-and-config.md).
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ConfirmationsPolicy::default`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L516)
[`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309)

`confirmations_until_spendable` decides which count applies to an output:

| Output | Count that applies |
|---|---|
| Transparent, spent in a [shielding](../glossary.md#shielding) transaction, with the flag set | 0 |
| Transparent, from a transaction marked trusted, or sent by the wallet to itself, or received on an internal [key scope](../glossary.md#key-scope) | Trusted |
| Transparent, otherwise | Untrusted |
| Shielded, from a transaction marked trusted | Trusted |
| Shielded, received on the internal scope (change) | Trusted. If the transaction shielded transparent funds, the count runs from the height of those funds, with their trust |
| Shielded, otherwise | Untrusted |

Both counts are at least 1, so a received shielded note always needs one
confirmation. The counts govern the selection of outputs already received.
Two cases follow other rules: the second transaction of a TEX payment spends
the first transaction's [ephemeral address](../glossary.md#ephemeral-address)
output by reference, within the same proposal, with no confirmation, as
ZIP 315 allows; and a transparent coinbase output also needs
[coinbase maturity](../glossary.md#coinbase-maturity), whatever the counts.
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `confirmations_until_spendable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L769)
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `coinbase_maturity_sql`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L2566)

### The `minconf` parameter

`minconf` is an RPC representation. The sending methods map it onto a policy:

| `minconf` | Policy |
|---|---|
| Omitted | The configured policy |
| 0 | `new_symmetrical(1, true)`: one confirmation for every output, and zero-confirmation shielding allowed |
| `n`, 1 or more | `new_symmetrical(n, false)`: `n` confirmations for trusted and untrusted outputs alike |

`z_sendmany`, `z_sendfromaccount` and `pczt_create` propose payments, not
shielding. For them `minconf = 0` gives the same result as `minconf = 1`:
the zero-confirmation allowance applies only to transparent inputs of a
shielding transaction. This is derived from the two functions cited; the
documentation comment on the Zallet function says that `minconf = 0` permits
spending unconfirmed funds. The balance and listing methods take a `minconf`
of their own, described on
[The JSON-RPC interface](../architecture/json-rpc.md).
[`zallet-core/src/components/json_rpc/payments.rs` § `confirmations_policy_for_minconf`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L191)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `new_symmetrical`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L571)

`z_shieldcoinbase` has no `minconf`. The upstream function that it calls
takes its heights with the trusted count of `ConfirmationsPolicy::default()`,
which is 3, whatever the configuration says.
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_shielding_coinbase`, `ConfirmationsPolicy::default`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1920)

### Anchor depth

A shielded spend proves that its note is in the
[note commitment tree](../glossary.md#note-commitment-tree) as of some earlier block: the
anchor. The wallet chooses how far back. For an ordinary proposal:

1. The target height is the height `H` of the [chain tip](../glossary.md#chain-tip) in the
   [wallet database](../glossary.md#wallet-database), plus one.
2. The policy depth is the target height less the trusted count, saturating
   at zero.
3. The anchor height is the highest [tree checkpoint](../glossary.md#tree-checkpoint) at or
   below the policy depth. At least one of the Sapling, Orchard and Ironwood
   trees has to hold such a checkpoint; the trees that hold one have to agree
   on its height; a tree with no checkpoint there is not consulted. Every
   block between the checkpoint and the policy depth has to be scanned.
4. If any condition fails there is no anchor, and the proposal fails. The
   storage layer does not fall back to an older tree state; its comment
   gives the reason that an old anchor would reveal how far behind the wallet
   was.

With the default trusted count of 3 the policy depth is the target height
less 3, which is `H - 2`. ZIP 315 recommends the final tree state of block
`H - 3`, one block older; ZIP 218 keeps that depth after NU7. With
`minconf = n` the policy depth is the target height less `n`. A note mined
after the anchor height cannot be spent, whatever its confirmations. The
conditions under which a note is spendable at an anchor are on
[Notes, nullifiers and commitment trees](notes-and-trees.md) and
[Data model](../architecture/data-model.md).
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_transfer`, `get_target_and_anchor_heights`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L883)
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740)
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_target_and_anchor_heights`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3768)

A payment can instead take an older anchor. From NU6.3, for a request of a
single payment of a canonical denomination, `propose_transfer` first
attempts a canonical crossing of [ZIP 318](https://zips.z.cash/zip-0318)
(Draft). It derives a bucketed confirmations policy whose anchor lies on the
ZIP 318 anchor grid, requires the spend policy to permit Orchard and the
Orchard anchor at that height to be computable, and selects a single Orchard
note. A canonical result keeps that older anchor. If the attempt is not
made, reports insufficient funds or is not canonical, ordinary selection
runs with the anchor above; any other selection error ends the proposal.
The conditions are listed on
[Transaction construction](../architecture/transaction-construction.md#the-transaction-proposal).
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `bucketed`, `anchor_computable`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L954)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `canonical_crossing_candidate`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1076)

## Change

Change is the value of the inputs that remains after the payments and the
fee. Every rule in this section is wallet policy.

Zallet builds one change strategy for `z_sendmany`, `z_sendfromaccount` and
`pczt_create`:

| Setting | Value | Source |
|---|---|---|
| Strategy | `MultiOutputChangeStrategy` | [`zallet-core/src/components/json_rpc/payments.rs` § `MultiOutputChangeStrategy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L395) |
| Fee rule | `StandardFeeRule::Zip317` | The same |
| Change [memo](../glossary.md#memo) | None | [`zallet-core/src/components/json_rpc/payments.rs` § `change_memo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L393) |
| Fallback change pool | `ShieldedPool::Orchard` | [`zallet-core/src/components/json_rpc/payments.rs` § `fallback_change_pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L382) |
| Dust policy | `DustOutputPolicy::default()` | See [Dust](#dust) |
| Split policy | A target inventory of `note_management.target_note_count` = 4 notes in the account, split into outputs of at least `note_management.min_note_value` = 1,000,000 zatoshis. The strategy subtracts the account's existing notes and reduces the split count down to one output, which may be smaller | [`zallet-core/src/config.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L759), [`zcash_client_backend 0.26.0` `src/fees.rs` § `split_count`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees.rs#L607) |
| Transparent change | Permitted only when the spend policy permits transparent inputs | [`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271) |
| Input selector | `GreedyInputSelector::new()` | [`zallet-core/src/components/json_rpc/payments.rs` § `GreedyInputSelector`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L404) |

### Which pool

`select_change_pool` decides the pool of shielded change:

1. Take the pools with a positive input or output flow in this transaction,
   in the order Orchard, Ironwood, Sapling. An output pool can therefore
   come before the funding pool.
2. Append the fallback pool, then Orchard, then Sapling.
3. Choose the first pool in which the account can receive change. If there
   is none, keep the first flow pool, or the fallback pool when there is no
   flow.
4. From NU6.3, if the choice is Orchard, change it to Ironwood unless the
   transaction spends Orchard notes and the change is certain to be less
   than the value those notes remove. This keeps the transaction within the
   consensus rule that no value enters the Orchard pool.

The balancing step then checks every change output against the account's
receivers; change in a pool that the account cannot receive fails with
`UnsupportedChangePool`, reported as -4 (proposal). A transaction with no
shielded flow sends shielded change to the fallback pool, Orchard, promoted
to Ironwood from NU6.3. Zallet permits transparent change whenever the
inputs may be transparent, so this case arises only when the strategy does
not produce transparent change.
[`zcash_client_backend 0.26.0` `src/fees/common.rs` § `select_change_pool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L188)
[`zcash_client_backend 0.26.0` `src/fees/common.rs` § `UnsupportedChangePool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L919)

### Transparent change

Zallet permits change to return to the
[transparent pool](../glossary.md#transparent-pool) when the spend policy
permits transparent inputs. That is the case for a `z_sendmany` send from a
transparent address or from the
[legacy pool account](../glossary.md#legacy-pool-account), and for a
`z_sendfromaccount` [fund source](../glossary.md#fund-source) `any_transparent` or a list of transparent
addresses. The upstream strategy then produces ordinary transparent change
only when the value flows are fully transparent (no shielded input or output)
and there is no change memo. A send from a shielded source never produces
ordinary transparent change. The privacy check accepts or rejects the
result afterwards; transparent change counts for the privacy policy as a
transparent recipient does.
[`zallet-core/src/components/json_rpc/payments.rs` § `transparent_change_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L271)
[`zallet-core/src/components/json_rpc/fund_source.rs` § `spend_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L107)
[`zcash_client_backend 0.26.0` `src/fees/common.rs` § `wants_transparent_change`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/common.rs#L419)

The first transaction of a TEX payment has a transparent output to an
ephemeral address. The strategy appends it to the change list separately,
whatever the funding; it is not change returned to the wallet's own use,
but the privacy classifier counts it as transparent change.

### When change is spendable

A change note is received on the internal key scope, so the trusted count
applies to it. The option `builder.spend_zeroconf_change` is parsed and has
no effect; `zallet start` logs a warning when it is set.
[`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L141)

`z_shieldcoinbase` creates no change: it makes one payment of the selected
value less the fee. The serialized bundle can still contain padding outputs.
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `fee_required`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L3585)

## Privacy policy

A privacy policy is the most that a caller allows a transaction to reveal.
It is wallet policy with no consensus meaning. Zallet inherits the seven
policy names from `zcashd`; the string `LegacyCompat` of `zcashd` is refused
with -8.
[`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L479)
[`zallet-core/src/components/json_rpc/payments.rs` § `parse_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L971)

### The policies and their order

| Policy | Permits, beyond the policies above it in Figure P5-2 |
|---|---|
| `FullPrivacy` | A transaction within one [shielded pool](../glossary.md#shielded-pool) |
| `AllowRevealedAmounts` | Inputs and outputs in different shielded pools |
| `AllowRevealedRecipients` | Transparent recipients, and transparent change |
| `AllowRevealedSenders` | Spending transparent funds received at one address |
| `AllowFullyTransparent` | Transparent funds from one address together with transparent outputs |
| `AllowLinkingAccountAddresses` | Spending transparent funds received at more than one address of the account |
| `NoPrivacy` | Anything needed to create the transaction |

The policies are not a chain. `AllowRevealedRecipients` and
`AllowRevealedSenders` are incomparable, as are `AllowFullyTransparent` and
`AllowLinkingAccountAddresses`. The type does not implement `PartialOrd`;
the order is defined by `PrivacyPolicy::meet`, which returns the strictest
policy that permits everything either argument permits.

![Hasse diagram of the seven privacy policies. FullPrivacy is at the top and NoPrivacy at the bottom. AllowRevealedAmounts covers AllowRevealedRecipients and AllowRevealedSenders. Both cover AllowFullyTransparent. AllowRevealedSenders also covers AllowLinkingAccountAddresses. AllowFullyTransparent and AllowLinkingAccountAddresses cover NoPrivacy.](../diagrams/p5-privacy-lattice.svg)

*Figure P5-2. The order that `PrivacyPolicy::meet` defines, strictest at the
top. An edge joins two policies with no policy between them. Each box names
the steps for which that policy is the effective minimum; a step for which
the classifier returns no requirement leaves `FullPrivacy` sufficient. It
omits the checks made on recipients before a proposal exists, and the
prior-step input of a TEX payment, which the classifier does not count.*

Two operations use the order:

- `a.meet(b)` is the nearest policy that lies at or below both `a` and `b`
  in the figure. Example: the meet of `AllowRevealedRecipients` and
  `AllowLinkingAccountAddresses` is `NoPrivacy`.
- `p.is_compatible_with(r)` is `p == p.meet(r)`: `p` lies at or below `r`.
  A caller's policy `p` permits a step that requires `r` exactly when this
  holds.

[`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy::meet`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L567)
[`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy::is_compatible_with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L618)

### Which property requires which policy

`step_privacy_requirement` classifies one step of a proposal. It is the only
classifier: `enforce_privacy_policy` refuses the first step whose requirement
the caller's policy does not permit, and `required_privacy_policy` folds
`meet` over the steps, from `FullPrivacy`, to report the strictest
sufficient policy for the whole proposal. The rows are tested in this order.

| Property of the step | Required policy | Error variant |
|---|---|---|
| Direct transparent inputs received at more than one address, and a transparent recipient or transparent change | `NoPrivacy` | `NoPrivacy` |
| Direct transparent inputs received at more than one address | `AllowLinkingAccountAddresses` | `LinkingAccountAddresses` |
| Direct transparent inputs from one address, and a transparent recipient or transparent change | `AllowFullyTransparent` | `FullyTransparent` |
| Direct transparent inputs from one address | `AllowRevealedSenders` | `TransparentSender` |
| No direct transparent input; a transparent recipient | `AllowRevealedRecipients` | `TransparentRecipient` |
| No direct transparent input; transparent change, ephemeral outputs included | `AllowRevealedRecipients` | `TransparentChange` |
| No transparent part; a payment or change in a shielded pool, with a shielded input from a different pool | `AllowRevealedAmounts` | `RevealingShieldedAmount(pool)` |
| None of the above | None: `FullPrivacy` suffices | |

A direct transparent input is one for which `Step::input_in_pool` holds: the
step is a shielding or has its own transparent inputs. An output of a prior
step that this step spends is not counted. The last classified row tests
the presence of pools, not a net amount: a step with a shielded input in one
pool and a payment or change in another requires `AllowRevealedAmounts`
whether or not value crosses, and a comment at the branch marks the missing
[value balance](../glossary.md#value-balance) test.
[`zallet-core/src/components/json_rpc/payments.rs` § `step_privacy_requirement`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L639)
[`zallet-core/src/components/json_rpc/payments.rs` § `shielded_pool_crossed_into`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L721)
[`zallet-core/src/components/json_rpc/payments.rs` § `enforce_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L769)
[`zallet-core/src/components/json_rpc/payments.rs` § `required_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L801)
[`zcash_client_backend 0.26.0` `src/proposal.rs` § `input_in_pool`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L1179)

For a two-step TEX payment funded from shielded notes, the first step has
the ephemeral transparent output and requires `AllowRevealedRecipients`.
The second step spends that output on chain, but only as a prior-step input,
so the classifier sees only its transparent recipient and requires
`AllowRevealedRecipients`. `AllowRevealedRecipients` therefore permits the
pair. A first step funded from transparent outputs requires a weaker policy
by the rows above. This is derived from source; no Zallet test covers TEX
proposals.
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `ephemeral_step`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L3193)

`propose_and_check` also examines each recipient before it proposes, so that
an obvious conflict is reported without selecting inputs:

| Recipient | Outcome |
|---|---|
| A transparent address or a TEX address | `TransparentRecipient` unless the policy permits `AllowRevealedRecipients` |
| A unified address with an Orchard or a Sapling receiver | No requirement at this stage |
| A unified address whose only payable receiver is a post-quantum transparent receiver | -8 `err-pq-receiver-unsupported`, whatever the policy |
| Another unified address with neither an Orchard nor a Sapling receiver | Passes if the policy permits `AllowRevealedRecipients`. Otherwise `TransparentReceiver` if it permits `AllowRevealedAmounts`, and `RevealingReceiverAmounts` if not |

The pre-proposal pass also has branches for a pool with too little value to
avoid a crossing. At the baseline it does not read the account's balances:
the available amounts start at the maximum money supply, and a comment marks
the work as pending. Pool crossings are therefore detected by the
classification of the proposal, not by this pass.
[`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284)

Every `IncompatiblePrivacyPolicy` error has code -8. Its message identifies
the first check that failed and suggests the policy that would pass that
check. A later check can require more: a transparent recipient refused
before the proposal suggests `AllowRevealedRecipients`, and a proposal that
then spends a direct transparent input for that recipient requires
`AllowFullyTransparent`; `RevealingReceiverAmounts` suggests
`AllowRevealedAmounts`, which does not satisfy the transparent-receiver
check. For a completed proposal, `required_privacy_policy` gives the
sufficient policy across all steps.
[`zallet-core/src/components/json_rpc/payments.rs` § `IncompatiblePrivacyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L984)

### Defaults by method

| Method | Default | Accepted |
|---|---|---|
| `z_sendmany` | `FullPrivacy` | All seven |
| `pczt_create` | `FullPrivacy` | All seven |
| `pczt_sign` | `FullPrivacy`, as an acknowledgement | All seven |
| `z_sendfromaccount` | None: the parameter is required | All seven |
| `z_shieldcoinbase` | `AllowRevealedSenders` when the source is one transparent address; `AllowLinkingAccountAddresses` when it is an account | Those two only |

`pczt_create` returns the result of `required_privacy_policy` and records it
in the [PCZT](../glossary.md#partially-created-zcash-transaction).
`pczt_sign` compares the caller's acknowledgement with a recorded
requirement when one is present, and returns -8 when the recorded value is
malformed or the acknowledgement is incompatible with it. A PCZT without the
recorded field, such as one created elsewhere, is accepted on the caller's
acknowledgement; `pczt_sign` does not classify the transaction itself. See
[Transactions](transactions.md#partially-created-zcash-transactions).
[`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `check_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L107)
[`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `parse_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L515)

A TEX payment can be executed only by `z_sendmany`. `pczt_create` refuses a
TEX recipient before it proposes, with -8 `err-pczt-tex-recipient`.
`z_sendfromaccount` calls `build_pczt` directly; a successful two-step
proposal is then refused with -8 `err-pczt-multi-step-proposal`. Earlier
proposal or privacy checks can fail first.
[`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L97)

## Pool deposit restrictions

Three pools accept no new value. The consensus rules differ in form.

| Pool | From | Consensus rule | Authority | What the wallet does |
|---|---|---|---|---|
| [Sprout](../glossary.md#sprout-pool) | [Canopy](../glossary.md#network-upgrade) | The `vpub_old` field of each JoinSplit is zero. A nonnegative aggregate balance does not suffice | [ZIP 211](https://zips.z.cash/zip-0211) (Final) | Zallet builds no JoinSplit. Independently, [ZIP 321](https://zips.z.cash/zip-0321) (Active) disallows every Sprout recipient in a [payment request](../glossary.md#payment-request), and `Payment::new` refuses one; `build_request` maps the refusal to -8, "Sending funds into the Sprout pool is no longer supported." `z_shieldcoinbase` does not use `build_request`; its upstream proposal cannot resolve a Sprout destination and fails with -4 |
| [Orchard](../glossary.md#orchard-pool) | NU6.3 | The Orchard [value balance](../glossary.md#value-balance) of a transaction is nonnegative | [ZIP 2006](https://zips.z.cash/zip-2006) (Final) | No check in Zallet. The upstream code routes value to the [Ironwood pool](../glossary.md#ironwood-pool): a payment to an Orchard receiver by the greedy selector, change by `select_change_pool`, a shielding destination by `resolve_shielded_destination` |
| [Sapling](../glossary.md#sapling-pool) | NU8 | The Sapling value balance of a transaction is nonnegative | [ZIP 219](https://zips.z.cash/zip-0219) (Draft) | `check_sapling_pool_deposit` refuses the proposal: -8 `err-sapling-pool-deposit` |

ZIP 211 also requires wallets not to create a transaction with an output to
a Sprout address and an input from outside Sprout, which is stricter than
its consensus rule.
[`zip321 0.11.0` `src/lib.rs` § `is_sprout`](https://docs.rs/crate/zip321/0.11.0/source/src/lib.rs#L244)
[`zallet-core/src/components/json_rpc/payments.rs` § `SproutAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L170)
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `has_orchard`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L1179)
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `resolve_shielded_destination`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L3971)

The Sapling check is wallet policy and is stricter than the consensus rule.
ZIP 219 asks a wallet not to create a transaction that has a Sapling output
together with any input from outside the Sapling pool, even where the Sapling
spends would cover the Sapling outputs. `check_sapling_pool_deposit` applies
that shape to every step of a proposal:

- It does nothing unless NU8 is active at the proposal's minimum target
  height.
- A step creates a Sapling output if a payment is routed to the Sapling pool
  or change returns to it. The value is not consulted, so a zero-valued
  payment that carries only a memo counts.
- A step spends from outside the Sapling pool if it has a transparent input,
  an input that is the output of an earlier step, or a shielded note of
  another pool.
- A step with both properties fails.

A step funded only by Sapling notes passes, as does a step with no Sapling
output. A step that withdraws value from the pool on balance still fails if
it has both a Sapling output and an outside input. ZIP 219 separately
forbids Sapling outputs in a coinbase transaction itself; that consensus
rule concerns the miner's transaction, not a wallet transaction that spends
mature coinbase outputs. The check runs for `z_sendmany`, `z_sendfromaccount`,
`pczt_create` and `z_shieldcoinbase`, before the privacy policy is
enforced. The transaction builder enforces the consensus rule itself at
build time.
[`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861)
[`zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L265)

## Action and size limits

| Limit | Value | Kind | Checked at | Error |
|---|---|---|---|---|
| Relay size | 320,000 bytes, `MaxTransactionSize::ZIP_273_DEFAULT` | Relay policy, ZIP 273 (Draft) | Proposal, by `propose_transfer` and `propose_shielding_coinbase`, on a per-step size estimate | -4 (proposal) |
| Block size | 2,000,000 bytes, `MaxTransactionSize::BLOCK` | Necessary for consensus | Before building, by `create_proposed_transactions` and `create_pczt_from_proposal`, on the same estimate | -4 |
| [Orchard actions](../glossary.md#orchard-action) in a transaction | 330, `ORCHARD_PROTOCOL_BLOCK_ACTION_LIMIT` | Consensus from NU7, ZIP 218 (Final) | `propose_transfer` and both build entry points, by `Proposal::check_shielded_action_limits` (the PCZT path with its padding-aware variant). `propose_shielding_coinbase` does not call it. No effect before NU7 | -4 |
| Ironwood actions in a transaction | 330, the same constant | The same | The same | -4 |
| Sapling spends plus outputs in a transaction | 300, `SAPLING_BLOCK_IO_LIMIT` | The same | The same | -4 |
| Sprout JoinSplits in a transaction | 0, `SPROUT_BLOCK_JOINSPLIT_LIMIT` | The same | The same | -4 |
| Total shielded cost of a transaction: Orchard actions + Ironwood actions + Sapling spends + Sapling outputs + 2 × JoinSplits | 330, `GLOBAL_SHIELDED_BUDGET` | The same | The same | -4 |
| Transparent inputs of one transaction | `DEFAULT_SHIELDING_BLOCK_SPACE_PERCENT` = 10 % of the block (200,000 bytes), or less if the size bound leaves less, divided by the standard input size | Wallet policy | During greedy selection | None; selection stops gathering |
| Wallet action limit | `builder.limits.orchard_actions`, default 50 | Wallet policy | After the proposal, by Zallet's `check_shielded_action_limits` | -1 `err-excess-shielded-actions` |
| Recipients of `z_sendmany` | The wallet action limit | RPC representation | Before the proposal | -1 `err-excess-recipients` |
| Recipients of `pczt_create` | 1000, `MAX_RECIPIENTS` | RPC representation | Before the proposal | -8 |

The size estimate is conservative. Passing the block-size check is
necessary for mining but not sufficient: a block also carries its header and
its coinbase transaction, so a transaction just under 2,000,000 bytes cannot
be included. The ZIP 218 limits are limits on a block; a transaction that
exceeds one by itself can never be included at a height where NU7 is active,
and ZIP 218 asks wallets not to create one. Their counts include padding.
When a candidate exceeds the size or action bound, the greedy transfer
selector can retry with different inputs before the final proposal is
validated. `z_shieldcoinbase` also applies the caller's `limit` on the
number of inputs and prefers higher-value outputs; the remaining eligible
funds can need another transaction.
[`zcash_protocol 0.12.1` `src/zip218.rs` § `GLOBAL_SHIELDED_BUDGET`, `ORCHARD_PROTOCOL_BLOCK_ACTION_LIMIT`, `SAPLING_BLOCK_IO_LIMIT`, `SPROUT_BLOCK_JOINSPLIT_LIMIT`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip218.rs#L17)
[`zcash_protocol 0.12.1` `src/zip218.rs` § `action_limits_apply`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip218.rs#L44)
[`zcash_protocol 0.12.1` `src/zip218.rs` § `shielded_cost`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip218.rs#L120)
[`zcash_client_backend 0.26.0` `src/proposal.rs` § `MaxTransactionSize`, `ZIP_273_DEFAULT`, `BLOCK`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L54)
[`zcash_client_backend 0.26.0` `src/proposal.rs` § `MAX_BLOCK_BYTES`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L1634)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `check_shielded_action_limits`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1056)
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `DEFAULT_SHIELDING_BLOCK_SPACE_PERCENT`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L582)
[`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `transparent_input_bytes`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L1048)

The wallet action limit bounds the memory and time needed to prove. Its
configuration key names Orchard, but the check applies it to each of the
Sapling, Orchard and Ironwood pools, in each step. The count for a pool is
the larger of its spends and its outputs, where outputs are payments plus
change; padding is not counted. The error names `inputs`, `outputs` or
`actions` according to which side exceeds the limit.
[`zallet-core/src/components/json_rpc/payments.rs` § `check_shielded_action_limits`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L924)
[`zallet-core/src/config.rs` § `orchard_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L333)

## Expiry

The bound on `nExpiryHeight` and the rule that an expired transaction cannot
be mined are consensus rules. The choice of the
[expiry height](../glossary.md#expiry-height) is wallet policy, with no
override in Zallet:

| Step | Expiry height | Authority |
|---|---|---|
| Ordinary | Target height plus `default_tx_expiry_delta`: 20 before Blossom, 40 from Blossom until NU7, 120 from NU7 | ZIP 203 (Final); ZIP 218 (Final) for 120 |
| Canonical ZIP 318 crossing | The rolling expiry: the most recent multiple of the expiry modulus at or below the target height, plus twice the modulus. This leaves between one and two modulus periods, about 30 to 60 days | [ZIP 318](https://zips.z.cash/zip-0318) (Draft) |

The rules, the unused configuration option and the treatment of expired
transactions are on [Transactions](transactions.md#expiry-height).
[`zcash_protocol 0.12.1` `src/consensus.rs` § `default_tx_expiry_delta`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/consensus.rs#L83)
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `expiry_height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2903)
[`zcash_protocol 0.12.1` `src/zip318.rs` § `expiry_height`](https://docs.rs/crate/zcash_protocol/0.12.1/source/src/zip318.rs#L199)

`create_proposed_transactions` stores every built transaction of a proposal
in one database transaction before any is broadcast. Broadcasting then
submits them in order and stops at the first node error, so after a
later-step failure an earlier step may already have been submitted while all
steps stay recorded. With `external.broadcast` false, the wallet stores the
transactions and submits none. A recorded transaction that is not mined, for
example after a node refused it under a relay policy, keeps its inputs out of
selection while it is unexpired at the target height: until the target
height exceeds its stored expiry height. An expiry height of 0 never
expires, and an unknown expiry is estimated from the height at which the
wallet first observed the transaction plus the default delta. For a
canonical crossing this period is weeks, not minutes.
[`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661)
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161)

A recipient unified address can carry expiry metadata
([ZIP 316](https://zips.z.cash/zip-0316#address-expiration-metadata),
Revision 2, Draft). At build time the pinned code refuses the payment when
the chain tip has passed the address's expiry height, when the transaction
has no expiry, when the transaction's expiry height exceeds the address's,
or when the clock has passed the address's expiry time. The build fails
with -4 even while the address is current, if the derived transaction
expiry is later than the address expiry.
[`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `check_recipient_expiry`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2425)

## Where Zallet implements this

| Subject | Zallet code | Upstream code |
|---|---|---|
| Fee rule | [`zallet-core/src/components/json_rpc/payments.rs` § `StandardFeeRule::Zip317`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L396) | [`zcash_primitives 0.32.1` `src/transaction/fees/zip317.rs` § `fee_required`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/fees/zip317.rs#L342) |
| Refusal of a caller's fee | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `fee`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L108) | None |
| Transparent dust | [`zallet-core/src/components/json_rpc/payments.rs` § `TRANSPARENT_DUST_THRESHOLD`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L94) | None |
| Change dust | [`zallet-core/src/components/json_rpc/payments.rs` § `DustOutputPolicy::default`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L389) | [`zcash_client_backend 0.26.0` `src/fees.rs` § `DustAction`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees.rs#L490) |
| Uneconomic value | None | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `uneconomic_threshold`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3112) |
| Confirmations policy | [`zallet-core/src/config.rs` § `confirmations_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L309), [`zallet-core/src/components/json_rpc/payments.rs` § `confirmations_policy_for_minconf`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L191) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `ConfirmationsPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L481) |
| Anchor | None | [`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_anchor_height`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3740), [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `canonical_crossing_candidate`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L1076) |
| Change | [`zallet-core/src/components/json_rpc/payments.rs` § `MultiOutputChangeStrategy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L395), [`zallet-core/src/config.rs` § `split_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L759) | [`zcash_client_backend 0.26.0` `src/fees/zip317.rs` § `MultiOutputChangeStrategy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/fees/zip317.rs#L227) |
| Sources of funds | [`zallet-core/src/components/json_rpc/payments.rs` § `spend_policy_for`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L230), [`zallet-core/src/components/json_rpc/fund_source.rs` § `spend_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L107) | [`zcash_client_backend 0.26.0` `src/data_api/wallet/input_selection.rs` § `SpendPolicy`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet/input_selection.rs#L641) |
| Privacy policy | [`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L479), [`zallet-core/src/components/json_rpc/payments.rs` § `step_privacy_requirement`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L639), [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `check_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L107) | None |
| Sapling deposit restriction | [`zallet-core/src/components/json_rpc/payments.rs` § `check_sapling_pool_deposit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L861) | The transaction builder |
| Post-quantum receivers | [`zallet-core/src/components/json_rpc/payments.rs` § `pq_receiver_payment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L749) | None |
| Size limits | [`zallet-core/src/components/json_rpc/payments.rs` § `MaxTransactionSize::ZIP_273_DEFAULT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L417) | [`zcash_client_backend 0.26.0` `src/proposal.rs` § `check_transaction_size`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L771) |
| Action limits | [`zallet-core/src/components/json_rpc/payments.rs` § `check_shielded_action_limits`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L924), [`zallet-core/src/config.rs` § `orchard_actions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L333) | [`zcash_client_backend 0.26.0` `src/proposal.rs` § `check_shielded_action_limits`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/proposal.rs#L796) |
| Expiry and storage before broadcast | [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `expiry_height`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L2903), [`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `tx_unexpired_condition`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L161) |
| Order of the checks | [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284) | [`zcash_client_backend 0.26.0` `src/data_api/wallet.rs` § `propose_transfer`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/wallet.rs#L883) |

## Open questions

- Relay policy depends on the node that Zallet runs with, whose version and
  configuration a wallet checkout does not establish. The Zebra crates
  pinned in the Zebra backend lockfile, which the deployed node need not
  match, reject a transaction above 320,000 bytes, allow no unpaid actions,
  and use an internal marginal fee of 400 zatoshis per action. Their
  `getstandardfee` recommendation is separate: 1,000 zatoshis on test
  networks, and on Mainnet 5,000 before height 3,590,000 and 1,000 from it.
  [`zebra-consensus 24.0.0` `src/transaction/check.rs` § `MAX_STANDARD_TX_SIZE`](https://docs.rs/crate/zebra-consensus/24.0.0/source/src/transaction/check.rs#L830)
  [`zebra-chain 20.0.0` `src/transaction/unmined/zip317.rs` § `MARGINAL_FEE`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/transaction/unmined/zip317.rs#L24)
  [`zebra-chain 20.0.0` `src/transaction/unmined/zip317.rs` § `BLOCK_UNPAID_ACTION_LIMIT`](https://docs.rs/crate/zebra-chain/20.0.0/source/src/transaction/unmined/zip317.rs#L73)
  [`zebra-rpc 25.0.0` `src/methods/types/get_standard_fee.rs` § `standard_fee`](https://docs.rs/crate/zebra-rpc/25.0.0/source/src/methods/types/get_standard_fee.rs#L36)
- Rule 15 has no test in Zallet that shows a payment to an Orchard receiver
  landing in the Ironwood pool. The upstream greedy selector assigns such a
  payment to the Ironwood pool from NU6.3, and upstream tests assert
  Ironwood delivery.
  [`zcash_client_backend 0.26.0` `src/data_api/testing/pool.rs` § `shielding_coinbase_to_orchard_receiver_delivers_via_ironwood`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/testing/pool.rs#L13572)
  [`zcash_client_backend 0.26.0` `src/data_api/testing/pool.rs` § `orchard_to_ironwood_payment_reports_net_value_delta`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/testing/pool.rs#L14295)
- The privacy classification of a two-step TEX payment is derived from
  source and not covered by a Zallet test.
- Nothing on this page was observed by running Zallet. Each consequence is
  derived from the cited code.

## References

- [Protocol specification](../references.md#protocol-specification)
- [ZIP 203](../references.md#zip-203), [ZIP 211](../references.md#zip-211),
  [ZIP 218](../references.md#zip-218), [ZIP 219](../references.md#zip-219),
  [ZIP 273](../references.md#zip-273), [ZIP 315](../references.md#zip-315),
  [ZIP 316](../references.md#zip-316), [ZIP 317](../references.md#zip-317),
  [ZIP 318](../references.md#zip-318), [ZIP 320](../references.md#zip-320),
  [ZIP 321](../references.md#zip-321), [ZIP 2006](../references.md#zip-2006),
  [ZIP 2009](../references.md#zip-2009)
- [`zcash_primitives`](../references.md#zcash_primitives),
  [`zcash_protocol`](../references.md#zcash_protocol),
  [`zcash_client_backend`](../references.md#zcash_client_backend),
  [`zcash_client_sqlite`](../references.md#zcash_client_sqlite),
  [`zcash_address`](../references.md#zcash_address),
  [`zip321`](../references.md#zip321),
  [`zebra-chain`](../references.md#zebra-chain),
  [`zebra-rpc`](../references.md#zebra-rpc)
- [zcashd](../references.md#zcashd)
