# ADR 0007. Partially created transactions in place of raw-transaction methods

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods),
[The JSON-RPC interface](../architecture/json-rpc.md#method-inventory),
[End-to-end traces](../architecture/end-to-end-traces.md#7-pczt-round-trip).

## Context

[zcashd](../glossary.md#zcashd) offered `createrawtransaction`,
`fundrawtransaction` and `signrawtransaction` for transactions assembled
outside the wallet. The issue that requested a replacement describes those
methods as operating "directly on transaction encodings" and "thus very
brittle"
([zcash/zallet#99 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/99)).
The `pczt` crate implements the
[partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction)
format and its [PCZT roles](../glossary.md#pczt-role).

## Decision

Zallet does not implement the three raw-transaction methods. It provides six
methods, `pczt_create`, `pczt_combine`, `pczt_inspect`, `pczt_prove`,
`pczt_sign` and `pczt_extract`, each of which plays one or more PCZT roles.
`z_sendfromaccount` runs the same pipeline inside one request.

The methods are not behind a Cargo feature. A maintainer answered the question
in the issue: "No, PCZTs are going to be first-class in `zallet`; I don't
think we need to gate them." The changelog of `0.1.0-beta.2` describes them as
"the robust replacements for `createrawtransaction`, `fundrawtransaction`, and
`signrawtransaction`".

## Consequences

Positive:

- Each step operates on a structured object that records what it commits to.
  `pczt_inspect` decodes it for review before signing, and `pczt_create`
  records the [privacy policy](../glossary.md#privacy-policy) that
  `pczt_sign` compares with the caller's acknowledgement.
- For a PCZT received from another party these checks give no independent
  assurance. `pczt_inspect` reports what the creator recorded and verifies
  none of it. `pczt_sign` accepts any acknowledgement when the policy field is
  absent, and the rustdoc of `pczt_sign` warns that an intermediary can alter
  the outputs, amounts or recorded policy
  ([`zallet-core/src/components/json_rpc/methods/pczt_inspect.rs` § `claims`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_inspect.rs#L11);
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `check_privacy_policy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L104)).
- `pczt_combine`, `pczt_prove` and `pczt_inspect` need no wallet state and
  compile in every build.

Negative:

- A client written for the zcashd raw-transaction flow must be rewritten.
- `pczt_extract` returns `hex`, `txid` and `stored`. For a PCZT that carries
  this wallet's proposal metadata it records the transaction before
  returning, so its inputs become pending-spent before any broadcast
  (`stored: true`); for any other PCZT it only extracts (`stored: false`).
  Extraction verifies shielded proofs and signatures but not transparent
  scripts, which the network executes
  ([`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `stored`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L57)).
- Standalone `pczt_extract` does not submit its output, and no Zallet method
  accepts that hex for submission; the client submits the transaction through
  other means. `z_sendfromaccount` extracts internally, verifies the result
  and submits it through the backend
  ([`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `pczt_extract::call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L152);
  [Transaction construction](../architecture/transaction-construction.md#the-pczt_-methods)).
- `pczt_create` creates a funded PCZT for one transaction from a single-step
  proposal; signing, proving and extraction complete it. The pull request explains
  that adding funds to an existing PCZT, the analogue of
  `fundrawtransaction`, "is effectively infeasible at the pinned
  `librustzcash` rev"
  ([zcash/zallet#541 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/541)).
- A [TEX address](../glossary.md#tex-address) recipient is rejected, because
  paying one takes two transactions and a PCZT holds one
  ([`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `TEX`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L104)).
- A transaction with a real [Sapling](../glossary.md#sapling-pool) spend
  cannot be proven on the PCZT path at the baseline (derived from source, not
  executed). `pczt_create` builds the PCZT from the account's viewing key, so
  no Sapling spend carries a
  [proof generation key](../glossary.md#proof-generation-key), and
  `pczt_prove`, and therefore `z_sendfromaccount`, fails with -25
  (`MissingProofGenerationKey`). Sapling proving itself is implemented: a PCZT
  from another creator that supplies the key can be proved. `z_sendmany` and
  Sapling outputs are not affected
  ([`zallet-core/src/components/json_rpc/methods/pczt_prove.rs` § `create_sapling_proofs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L87);
  [`sapling-crypto 0.10.0` `src/pczt/prover.rs` § `MissingProofGenerationKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/pczt/prover.rs#L34);
  [zcash/zallet#964 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/964)).
- Zallet's transparent signer signs an input only when the PCZT carries
  Zallet's derivation hints for it and the wallet derives the matching key. An
  input without usable hints, such as an imported
  [P2SH](../glossary.md#pay-to-script-hash-address) input, is left unsigned
  and reported as unsigned; with `strict` set, signing then fails. The
  transparent signer of the dependency can sign matching P2SH
  [multisignature scripts](../glossary.md#redeem-script)
  ([`zcash_transparent 0.13.1` `src/pczt/signer.rs` § `MultiSig`](https://docs.rs/crate/zcash_transparent/0.13.1/source/src/pczt/signer.rs#L222))
  ([`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `unsigned`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L283);
  [zcash/zallet#994 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/994)).

Neutral:

- Zallet records its own key derivation hints (`zallet.v1.*`) in the PCZT,
  because the native derivation type of the `pczt` crate is crate-private at
  the pinned version.
- The book page [JSON-RPC altered semantics](../../zcashd/json_rpc.md#omitted-rpc-methods)
  still lists the replacements as "To-be-implemented"; the method status page
  lists them as implemented.

## Alternatives visible in the record

- **Implementing the raw-transaction methods.** Rejected by issue #99, on the
  ground quoted above.
- **A feature gate for the `pczt` dependency.** Proposed in issue #99 and
  declined by a maintainer.
- **`pczt_fund` operating on an existing PCZT.** The name of an earlier
  implementation; replaced by `pczt_create`, which builds a funded PCZT from a
  [payment request](../glossary.md#payment-request), for the reason quoted above
  ([zcash/zallet#354 (closed, read 2026-12-17)](https://github.com/zcash/zallet/pull/354),
  superseded by #541).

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
2. The PCZT methods are listed as "To-be-implemented" on the altered-semantics
   page of the book. Is that page due for an update?
