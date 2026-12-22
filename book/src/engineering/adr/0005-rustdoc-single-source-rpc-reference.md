# ADR 0005. Rustdoc is the single source of the JSON-RPC reference

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts),
[Building blocks](../architecture/building-blocks.md#modules-of-zallet-core).

## Context

zcashd documented its methods in ad hoc help strings. Pull request 125 sourced
Zallet's `help` from the internal Rust methods instead
([zcash/zallet#125 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/125)),
issue 127 added an OpenRPC document
([zcash/zallet#127 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/127)),
and issue 601 required the book to use the same rustdoc: "No hand-written method
docs in the book: the rustdoc stays the single source of truth"
([zcash/zallet#601 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/601)).

## Decision

The rustdoc of the traits `Rpc` and `WalletRpc` supplies the method
descriptions of the generated interfaces, and the metadata in the handler
modules supplies their parameters and results
([The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts);
[`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `param`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L83)).

## Consequences

Positive:

- On other networks `help` filters regtest-only methods such as `stop`, even for
  a named lookup, while the generated book and the `rpc.discover` map include
  them
  ([`zallet-core/src/components/json_rpc/methods/help.rs` § `text`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/help.rs#L23);
  [`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L20)).

Negative:

- Build configuration changes the emitted artefacts, and the generator
  interprets signatures from source. The
  [merchant terminal build](../glossary.md#merchant-terminal-build) has neither
  `help` nor `rpc.discover`
  ([The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts);
  [`zallet-core/build.rs` § `generate_rpc_cli_params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L478)).
- Issue 655 records a merge that left the generated book stale and failed
  continuous integration on `main`
  ([zcash/zallet#655 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/655)).
- The OpenRPC document does not render in the OpenRPC playground
  ([zcash/zallet#939 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/939)).

Neutral:

- A separate registry test checks the hand-written
  [method status page](../../zcashd/rpc_status.md)
  ([The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts);
  [`zallet-core/tests/book_rpc_status.rs` § `book_rpc_status_page_matches_registry`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_status.rs#L49)).
- The [configuration reference](../../config/README.md) is generated
  separately, from the rustdoc on `config`
  ([Configuration keys](../architecture/cli-and-config.md#configuration-keys)).

## Alternatives visible in the record

- **Generation by `jsonrpsee`.** Issue #127 notes that the document "could be
  automated" if an upstream `jsonrpsee` issue were finished, and builds on the
  `help` extraction instead.
- **A shared generator crate.** An open pull request replaces the in-tree
  OpenRPC generator with the `openrpsee` crate "which Zebra also uses"; it
  leaves the book generator untouched
  ([zcash/zallet#353 (open, read 2026-12-17)](https://github.com/zcash/zallet/pull/353)).
- **Hand-written book pages.** Excluded by issue #601.
- **Generating into the build directory only, without a checked-in copy.**
  Raised as a prevention option in issue #655. The baseline keeps the
  checked-in copy, which the book includes.

## Evidence

- [`zallet-core/src/lib.rs` § `components::json_rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L35):
  the statement of the rule.
- [`zallet-core/build.rs` § `generate_rpc_book_reference`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L175),
  [`zallet-core/build.rs` § `generate_rpc_openrpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L495),
  [`zallet-core/build.rs` § `merchant_terminal`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L69).
- [`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16).
- [Commit `e08410e`](https://github.com/zcash/zallet/commit/e08410ecf624ba510a2c0be8ffc0e573aef133dd):
  adds the book reference generator and its test.
- [zcash/zallet#125](https://github.com/zcash/zallet/pull/125),
  [zcash/zallet#127](https://github.com/zcash/zallet/issues/127),
  [zcash/zallet#129](https://github.com/zcash/zallet/pull/129),
  [zcash/zallet#601](https://github.com/zcash/zallet/issues/601),
  [zcash/zallet#655](https://github.com/zcash/zallet/issues/655),
  [zcash/zallet#939](https://github.com/zcash/zallet/issues/939),
  [zcash/zallet#353](https://github.com/zcash/zallet/pull/353).

## Open questions for maintainers

1. Is the merchant terminal build expected to have `help` and `rpc.discover`?
2. Should the reference mark methods that depend on a feature or a network,
   such as `z_importaddress` and `stop`?
