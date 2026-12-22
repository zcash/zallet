# ADR 0007. Partially created transactions in place of raw-transaction methods

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods),
[The JSON-RPC interface](../architecture/json-rpc.md#method-inventory),
[End-to-end traces](../architecture/end-to-end-traces.md#7-pczt-round-trip).

## Context

zcashd offered `createrawtransaction`, `fundrawtransaction` and
`signrawtransaction` for transactions assembled outside the wallet. Issue 99
rejected encoding-level raw-transaction methods, and a maintainer declined
there to put their PCZT replacements behind a Cargo feature
([zcash/zallet#99 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/99)).

## Decision

Zallet does not implement the three raw-transaction methods. It provides six
methods, not behind a Cargo feature: `pczt_create`, `pczt_combine`,
`pczt_inspect`, `pczt_prove`, `pczt_sign` and `pczt_extract`. Each except
`pczt_inspect` plays one or more of the
[ZIP 374 roles](https://zips.z.cash/zip-0374#roles) (Draft).
`z_sendfromaccount` runs the same pipeline inside one request.

## Consequences

Positive:

- `pczt_inspect` reports creator-supplied metadata without verifying it, and
  `pczt_sign` compares the caller's acknowledgement with the recorded
  [privacy policy](../glossary.md#privacy-policy) but permits an absent policy
  field
  ([Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods);
  [`zallet-core/src/components/json_rpc/methods/pczt_inspect.rs` § `claims`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_inspect.rs#L11);
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `check_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L104)).
- `pczt_combine`, `pczt_prove` and `pczt_inspect` need no wallet state and
  compile in every build.

Negative:

- Standalone extraction can store a wallet-created transaction before returning
  its hex, and the client must arrange submission. `z_sendfromaccount` submits
  through the backend
  ([Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods);
  [`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `stored`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L57);
  [`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `pczt_extract::call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L152)).
- `pczt_create` rejects multi-step proposals, including Zallet's
  [TEX payment path](../architecture/transaction-construction.md#the-transaction-proposal)
  ([ZIP 320](https://zips.z.cash/zip-0320#design-considerations-for-senders);
  [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `TEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L104)).
- A Zallet-created PCZT with a real Sapling spend fails at proving with -25, as
  tracked in issue 964 (derived from source, not executed;
  [Transaction construction](../architecture/transaction-construction.md#z_sendfromaccount);
  [`zallet-core/src/components/json_rpc/methods/pczt_prove.rs` § `create_sapling_proofs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L87);
  [zcash/zallet#964 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/964)).
- Zallet can leave an imported P2SH input unsigned when its
  [signing hints](../glossary.md#signing-hints) are unusable
  ([Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods);
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `unsigned`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L283);
  [zcash/zallet#994 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/994)).

Neutral:

- Zallet records its own signing hints (`zallet.v1.*`) in the PCZT;
  [Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods)
  gives the rationale in the code and its limits.
- The book still lists the replacements as "To-be-implemented"
  ([zcashd gap overview](../zcashd-gap/README.md#reconciliation-with-the-operator-documentation),
  correction 15).

## Alternatives visible in the record

- **Implementing the raw-transaction methods**, and **a feature gate for the
  `pczt` dependency.** Both rejected in issue #99, the second by a maintainer.
- **`pczt_fund` operating on an existing PCZT.** Pull request 541 replaced it
  with the request-based `pczt_create`, because adding funds to an existing
  PCZT "is effectively infeasible at the pinned `librustzcash` rev"
  ([zcash/zallet#354 (closed, read 2026-12-17)](https://github.com/zcash/zallet/pull/354),
  superseded by
  [zcash/zallet#541 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/541)).

## Evidence

- [zcash/zallet#99 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/99):
  the request, its rationale and the maintainer's answer on gating.
- [zcash/zallet#541 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/541):
  the implementation, with review notes.
- [`CHANGELOG.md` § `createrawtransaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L671):
  `0.1.0-beta.2`.
- [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L179),
  [`zallet-core/src/components/json_rpc/methods.rs` § `pczt_combine`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1226).
- [Methods Zallet adds](../../zcashd/rpc_status.md#methods-zallet-adds): the operator
  documentation.

## Open questions for maintainers

1. Is a broadcast method for an extracted transaction planned, or is
   submission deliberately left to the node?
