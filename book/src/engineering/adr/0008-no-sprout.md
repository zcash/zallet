# ADR 0008. No Sprout support

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Protocol overview](../protocol/overview.md#zallet-and-sprout),
[Context and deployment](../architecture/context.md#non-goals),
[Importing from zcashd](../architecture/zcashd-migration.md#what-the-importer-drops).

## Context

The [Sprout pool](../glossary.md#sprout-pool) is the first [shielded pool](../glossary.md#shielded-pool) of
Zcash. Since [Canopy](../glossary.md#network-upgrade) no transaction can add value to it
([ZIP 211](../references.md#zip-211), Final), and from NU7 no [transaction
version](../glossary.md#transaction-version) that can carry a JoinSplit description is valid, so Sprout value can
no longer be spent on chain ([ZIP 2003](../references.md#zip-2003), Final;
see [Protocol overview](../protocol/overview.md#zallet-and-sprout)).
[zcashd](../glossary.md#zcashd) already refused to send to a Sprout address
with "Sending funds into the Sprout pool is no longer supported."

## Decision

Zallet stores no Sprout key, note or tree, and builds no Sprout transfer.

| Surface | Behaviour |
|---|---|
| `z_sendmany`, `z_sendfromaccount`, `pczt_create` | `Payment::new` of the wallet crates returns `SproutAddress` for a Sprout recipient; `build_request` maps it to an invalid parameter with zcashd's message. |
| `z_exportviewingkey` | A Sprout address is rejected. |
| `z_getnotescount` | `sprout` is always 0, "because Sprout is not supported". |
| `getrawtransaction`, `decoderawtransaction` | JoinSplit fields are omitted; the code that would render them is compiled only under `cfg(zallet_unimplemented)`, which no build sets. |
| `zallet migrate-zcashd-wallet` | Sprout [spending keys](../glossary.md#spending-key) are counted, reported and not stored. |
| `z_getmigrationstatus`, `z_setmigration` | Not provided. |

The book states the decision ("Zallet does not support the Sprout pool") and
tells operators to move Sprout funds before leaving zcashd. That advice can be
acted on only before NU7 activates on the network: ZIP 2003 disallows from NU7
the v4 transactions that are the only format able to represent a Sprout
transfer, so after activation returning to zcashd does not restore the
ability to spend Sprout funds. ZIP 2003 also states that those funds remain
issued; they are unspendable, not removed from the supply
([ZIP 2003](https://zips.z.cash/zip-2003#abstract), Final). The rationale for
the decision is not recorded in the sources read.

## Consequences

Positive:

- No storage, scanning or transaction-building path exists for a pool whose
  value can no longer move.
- The wallet has no Sprout account, note or tree storage and no path that
  spends Sprout value, so the decision requires no code beyond rejection and
  reporting. The libraries still represent Sprout data where it occurs:
  `zcash_primitives` has `sprout::Bundle` and `JsDescription` for historical
  transactions, and the importer of `zcash_client_sqlite` has a skip reason
  for Sprout viewing keys and a callback for Sprout spending keys
  ([`zcash_primitives 0.32.1` `src/transaction/components/sprout.rs` § `Bundle`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/components/sprout.rs#L25);
  [`zcash_client_sqlite 0.24.0` `src/zewif.rs` § `store_sprout_key`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L133)).

Negative:

- A zcashd wallet that still holds Sprout funds loses access to them in
  Zallet. The [zcashd wallet migration](../glossary.md#zcashd-wallet-migration)
  processes the records it supports and reports skipped material by category;
  Sprout is one category among others, such as unsupported viewing accounts,
  transparent keys that cannot be registered with an account and
  transparent entries recorded without their public key or [redeem script](../glossary.md#redeem-script). A plaintext Sprout spending key is only counted; an
  encrypted Sprout key (`czkey`) fails the whole import
  ([Importing from zcashd](../architecture/zcashd-migration.md#what-the-parser-reads);
  [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `skipped_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1440)).
- Clients that read `vjoinsplit` from `getrawtransaction` receive no such field.

Neutral:

- The response of `z_getnotescount` retains zcashd's `sprout` field and
  always sets it to 0. The rationale for retaining the field is not recorded
  ([`zallet-core/src/components/json_rpc/methods/get_notes_count.rs` § `sprout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_notes_count.rs#L96)).

## Alternatives visible in the record

- **A pool migration method in place of `z_setmigration`.** The method status
  page records that the omission "may be revisited for a future pool
  migration" and links [zcash/zallet#481](https://github.com/zcash/zallet/issues/481).
  This concerns other pools, not Sprout.

No alternative that supports Sprout is recorded.

## Evidence

- [`zallet-core/src/components/json_rpc/payments.rs` § `SproutAddress`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L169)
  and the test `rejects_a_sprout_recipient` in the same file.
- [`zcashd` `src/wallet/asyncrpcoperation_common.cpp` § `Sprout pool is no longer supported`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/asyncrpcoperation_common.cpp#L58).
- [`zallet-core/src/components/json_rpc/methods/get_notes_count.rs` § `sprout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_notes_count.rs#L29).
- [`zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs` § `zallet_unimplemented`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L145).
- [`zallet-core/src/components/keystore/zewif.rs` § `store_sprout_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/zewif.rs#L224);
  the module documentation states that this "matches the behavior of the
  previous zcashd migration code".
- [`CHANGELOG.md` § `Sprout recipient`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L246):
  `0.1.0-beta.4`.
- Operator pages: [Migrating from `zcashd`](../../zcashd/README.md#what-is-not-migrated),
  [JSON-RPC altered semantics](../../zcashd/json_rpc.md#z_getmigrationstatus-and-z_setmigration),
  [method status](../../zcashd/rpc_status.md).

## Open questions for maintainers

1. Is the absence of Sprout a decision of Zallet, or inherited from the wallet
   crates? Neither the repository nor the issues read state a rationale.
2. Is a tool for operators who still hold Sprout funds in scope anywhere in
   the ecosystem that the book can point to?
3. Is the `sprout` field of `z_getnotescount` retained for compatibility with
   zcashd clients, and will it remain after 1.0?
