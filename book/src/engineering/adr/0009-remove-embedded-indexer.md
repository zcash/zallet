# ADR 0009. The embedded indexer is removed; the Zebra backend reads the node's state

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [The chain interface](../architecture/chain-interface.md#the-zebra-backend),
[Context and deployment](../architecture/context.md#constraints),
[Building blocks](../architecture/building-blocks.md#workspaces-and-packages).

## Context

Zallet first obtained chain data from the Zaino indexer, embedded as a library
([zcash/zallet#37 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/37)).
In `0.1.0-alpha.4` the [sync engine](../glossary.md#sync-engine) moved to Zaino's chain index and to full
blocks, and the release notes record that "The embedded Zaino chain indexer
made a backwards-incompatible change to its database format", which made that
release unable to open older wallets. A second backend, which reads
[zebrad](../glossary.md#zebrad)'s state through a
[read-state service](../glossary.md#read-state-service), was added beside it
([zcash/zallet#493 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/493)),
and from `0.1.0-beta.1` both were release artefacts, as separate binaries
([ADR 0001](0001-backend-per-workspace.md)). The `0.1.0-beta.1` `linux/arm64`
container image omitted both backend binaries by mistake; `0.1.0-beta.2`
fixed it
([`CHANGELOG.md` § `linux/arm64`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L858)).

The issue that removed the Zaino backend states the reason: "The Zaino project
is now concentrating on light-client use cases, so Zallet should stop shipping
the `zallet-zaino` chain backend"
([zcash/zallet#899 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/899)).

## Decision

`0.1.0-beta.4` removes the `zaino` backend, its workspace and its binary. The
only backend is `zallet-zebra`, the [Zebra](../glossary.md#zebra) backend,
which opens zebrad's database as a RocksDB secondary in process, follows the
tip over zebrad's indexer gRPC interface, and uses three
[JSON-RPC](../glossary.md#json-rpc) methods of zebrad for reads
(`getblockchaininfo`, `getrawmempool`, `getrawtransaction`) and
`sendrawtransaction` for submission
([The chain interface](../architecture/chain-interface.md#data-sources);
[`backends/zebra/src/chain/rpc.rs` § `send_raw_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L105)).
`indexer.db_path`, which configured only Zaino's state directory, is
deprecated and ignored with a warning.

## Consequences

Positive:

- One backend is built, tested, vetted and shipped. The removal deletes the
  Zaino entries from the [lockstep](../glossary.md#lockstep) and version scripts, continuous integration,
  the release workflows, the Debian package, the container image, the Nix
  flake and the copyright generator.
- The [wallet database](../glossary.md#wallet-database) needs no migration, and the `zaino` directory in the
  [data directory](../glossary.md#data-directory) is no longer used.

Negative:

- The changelog records that "No chain backend currently runs on macOS or
  Windows, because the `zebra` backend is Linux-only."
- zebrad and Zallet must run on the same host, and zebrad must be built with
  its `indexer` feature ([Context and deployment](../architecture/context.md#constraints)).
  The issue states that deployments that ran `zallet-zaino` against a zebrad
  in another container "have no supported equivalent until a network-only
  backend replaces it".
- An upgrade that changes zebrad's on-disk state format, or the consensus
  rules it follows, must be coordinated with `zallet-zebra`. `0.1.0-beta.4`
  (format v29) and `0.1.0-beta.5` (format v30) required this, and
  `0.1.0-beta.2` kept the format unchanged. A matching format number alone is
  not sufficient: for `0.1.0-beta.5` the Zebra 8.0.0 release candidates also
  write v30 but are excluded. The backend refuses to start against a state
  database of another format
  ([`backends/zebra/CHANGELOG.md` § `v30.0.0`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L31);
  [`backends/zebra/src/read_state.rs` § `state_database_format_version_on_disk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L195)).

Neutral:

- A configuration with `backend = "zaino"` must change to `backend = "zebra"`.
  The Zebra backend also requires an `[indexer.read_state_service]` section
  with a local, compatible `zebra_state_path` and the `grpc_address` of
  zebrad's indexer, and `indexer.validator_address` for JSON-RPC; zebrad must
  be built with `indexer` and configure `indexer_listen_addr`
  ([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73);
  [Wallet setup](../../guide/setup.md)).
- The changelog of the removed binary remains available at the
  `v0.1.0-beta.3` tag.

## Alternatives visible in the record

- **A network-only backend.** The issue names "an `rpc` backend that talks to
  a remote zebrad or Zakura over JSON-RPC and the gRPC indexer" as the
  replacement for remote deployments, "proposed separately". It does not exist
  at the baseline.
- **An external Zaino process.** The split proposal assumed that "The Zaino
  backend stays embedded: `zallet + zebrad` must remain a sufficient
  deployment; we will not require an external `zainod` process"
  ([zcash/zallet#540 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/540)).

## Evidence

- [zcash/zallet#899 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/899)
  and [zcash/zallet#900 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/900):
  the removal, its reason and its consequences.
- [Commit `9e71ec8`](https://github.com/zcash/zallet/commit/9e71ec8c05afa422966c8146941364c60c3e7d73):
  "Remove the zaino backend".
- [`CHANGELOG.md` § `zallet-zaino`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L265):
  `0.1.0-beta.4`, Removed.
- [`CHANGELOG.md` § `embedded Zaino`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L997):
  `0.1.0-alpha.4`.
- [`zallet-core/CHANGELOG.md` § `indexer_db_path`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L67).
- [zcash/zallet#493 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/493):
  the read-state backend.

## Open questions for maintainers

1. Is the network-only backend still planned, and would it restore support
   for macOS, Windows and remote nodes?
2. Issue #7, which agreed the overall architecture, discussed whether the
   scanner should read blocks from an indexer or from Zebra's database. Was a
   decision recorded there that this record should cite?
