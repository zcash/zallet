# ADR 0005. Rustdoc is the single source of the JSON-RPC reference

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts),
[Building blocks](../architecture/building-blocks.md#modules-of-zallet-core).

## Context

[zcashd](../glossary.md#zcashd) documented its methods in ad hoc help strings
and in a separately published reference. The pull request that added Zallet's
`help` method states that it returns "the documentation from the internal Rust
method (which is easy for us to maintain)" instead of "the ad-hoc format used
in `zcashd`"
([zcash/zallet#125 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/125)).
An [OpenRPC](../glossary.md#openrpc) document followed
([zcash/zallet#127 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/127)).
The book then lacked a method reference; the issue that requested one sets
the constraint "No hand-written method docs in the book: the rustdoc stays the
single source of truth", and gives the reason "Generating from code keeps the
book from drifting"
([zcash/zallet#601 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/601)).

## Decision

The documentation comments on the method traits `Rpc` and `WalletRpc` in
`zallet-core/src/components/json_rpc/methods.rs` are the common source of
method descriptions. The other parts of the reference come from the handler
modules: parameter descriptions from `PARAM_<NAME>_DESC` constants,
requiredness from `PARAM_<NAME>_REQUIRED` constants and the signatures, result
documentation from the result type's `DOCS`, and schemas from the Rust types
([`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `param`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L83)).
The build script of `zallet-core` parses `methods.rs` and generates:

| Artefact | Consumer |
|---|---|
| `rpc_openrpc.rs` | the `help` and `rpc.discover` methods |
| `rpc_methods.md` | the checked-in book page `book/src/rpc/methods.md` |
| `rpc_cli_params.rs` (feature `rpc-cli`, every build) | the `zallet rpc` client |

The test `book_rpc_reference_is_current` fails when the checked-in book page
differs from the generated one. The crate documentation states the rule: "The
rustdoc on the RPC traits is the single source of truth for method
documentation".

## Consequences

Positive:

- The book reference, `help` and `rpc.discover` share one description per
  method, and continuous integration fails when the book copy is stale. Their
  method inventories can differ by design: `help` hides regtest-only methods
  such as `stop` on other networks, even when asked for by name, while the
  book and `rpc.discover` list every method of the generated map
  ([`zallet-core/src/components/json_rpc/methods/help.rs` § `text`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/help.rs#L23);
  [`zallet-core/src/components/json_rpc/methods/openrpc.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L20)).
- Pull request #129 states that the generator "enforces correct addition of
  future RPC methods via the type system"
  ([zcash/zallet#129 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/129)).

Negative:

- The build script reads the source text, so the generated reference
  describes the [wallet build](../glossary.md#wallet-build) with every feature,
  whatever the build being compiled
  ([The JSON-RPC interface](../architecture/json-rpc.md#generated-artefacts)).
- The [merchant terminal build](../glossary.md#merchant-terminal-build)
  skips the book and OpenRPC generators, and `help` and `rpc.discover`, which
  belong to `WalletRpc`, do not exist; a comment in the build script says that
  non-wallet builds need more work. With `rpc-cli` that build still generates
  the client parameter table, from `Rpc` only
  ([`zallet-core/build.rs` § `generate_rpc_cli_params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L478)).
- A checked-in snapshot can go stale through a merge with no textual conflict.
  This happened once and turned the main branch red
  ([zcash/zallet#655 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/655)).
- The OpenRPC document does not render in the OpenRPC playground
  ([zcash/zallet#939 (open, read 2026-12-17)](https://github.com/zcash/zallet/issues/939)).
- A parser in the build script must understand the method signatures (handler
  module from the return type, optionality from `Option<T>`, a
  `PARAM_<NAME>_REQUIRED` constant for vectors).

Neutral:

- The hand-written [method status page](../../zcashd/rpc_status.md) is not
  generated. A second test checks it against the method headings of the
  generated `rpc_methods.md` and against the permitted status labels. It
  queries no server and does not establish availability on a particular
  network or build; a feature-disabled handler can remain listed and return an
  error
  ([`zallet-core/tests/book_rpc_status.rs` § `book_rpc_status_page_matches_registry`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_status.rs#L49)).
- The same principle is applied to configuration: the rustdoc on `config`
  generates `zallet example-config` and the book's configuration reference.

## Alternatives visible in the record

- **Generation by `jsonrpsee`.** Issue #127 notes that the document "could be
  automated" if an upstream `jsonrpsee` issue were finished, and builds on the
  `help` extraction instead.
- **A shared generator crate.** An open pull request replaces the in-tree
  OpenRPC generator with the `openrpsee` crate "which [Zebra](../glossary.md#zebra) also uses"; it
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
