# ADR 0008. No Sprout support

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Context and deployment](../architecture/context.md#non-goals),
[Importing from zcashd](../architecture/zcashd-migration.md#what-the-importer-drops).

## Context

The protocol constraints are in
[ZIP 211](https://zips.z.cash/zip-0211#specification) (Final) and
[ZIP 2003](https://zips.z.cash/zip-2003#specification) (Final). zcashd already
refused to send to a Sprout address with "Sending funds into the Sprout pool is
no longer supported."

## Decision

Zallet stores no Sprout key, note or tree, and builds no Sprout transfer.

| Surface | Behaviour |
|---|---|
| `z_sendmany`, `z_sendfromaccount`, `pczt_create` | Zallet maps a Sprout recipient to an invalid parameter with zcashd's message ([`zip321::Payment::new`](https://docs.rs/crate/zip321/0.11.0/source/src/lib.rs#L236)). |
| `z_exportviewingkey` | A Sprout address is rejected. |
| `z_getnotescount` | `sprout` is always 0, "because Sprout is not supported". |
| `getrawtransaction`, `decoderawtransaction` | JoinSplit fields, such as `vjoinsplit`, are omitted; the code that would render them is compiled only under `cfg(zallet_unimplemented)`, which no build sets. |
| `zallet migrate-zcashd-wallet` | Sprout spending keys are counted, reported and not stored ([upstream import callback](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/zewif.rs#L133)). |
| `z_getmigrationstatus`, `z_setmigration` | Not provided. |

The book states the decision ("Zallet does not support the Sprout pool"). Its
instruction to move Sprout funds with zcashd is applicable only before NU7
([ZIP 2003](https://zips.z.cash/zip-2003#specification)). The rationale for the
decision is not recorded in the sources read.

## Consequences

Negative:

- A zcashd wallet that still holds Sprout funds loses access to them in
  Zallet. The [zcashd wallet migration](../glossary.md#zcashd-wallet-migration)
  counts a plaintext Sprout spending key and aborts on an encrypted `czkey`
  ([Importing from zcashd](../architecture/zcashd-migration.md#what-the-parser-reads);
  [Storage and keys](../zcashd-gap/storage-and-keys.md#sprout)).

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
2. Is the `sprout` field of `z_getnotescount` retained for compatibility with
   zcashd clients, and will it remain after 1.0?
