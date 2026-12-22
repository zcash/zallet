# ADR 0001. One Cargo workspace per chain backend, behind a launcher

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Building blocks](../architecture/building-blocks.md#workspaces-and-packages),
[Startup and supervision](../architecture/startup-and-supervision.md#launcher-dispatch),
[Dependencies](../architecture/dependencies.md#two-workspaces-two-lockfiles).

## Context

In mid-2026 Zallet had two [chain backends](../glossary.md#chain-backend): one
that read Zebra's state in process, and one that embedded the Zaino indexer.
They were selected by Cargo features that a `compile_error!` made mutually
exclusive. Two constraints forced matching Zebra versions: both backends
depended on `zebra-state`, whose `librocksdb-sys` dependency declares
`links = "rocksdb"`
([Cargo, `links`](https://doc.rust-lang.org/cargo/reference/resolver.html#links)),
and the Zaino crates expose Zebra types in their public API. The project then
pinned both trees to git revisions that agreed on one version. The proposal
asked for "both backends to be available from a single installation, with the
backend chosen by configuration rather than at compile time"
([zcash/zallet#540 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/540)).

## Decision

Each chain backend is its own Cargo workspace under `backends/`, with its own
lockfile, and produces its own [backend binary](../glossary.md#backend-binary)
`zallet-<name>`. The wallet is the library `zallet-core`, generic over the
chain traits, which every backend binary links statically. A
[launcher](../glossary.md#launcher) binary named `zallet` selects
`zallet-<backend>` from the configuration's top-level `backend` key
([Startup and supervision](../architecture/startup-and-supervision.md#launcher-dispatch);
[`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181)).

At the baseline there are two workspaces: the root (`zallet-core`, the
launcher, `tools/gen-copyright`) and `backends/zebra` (`zallet-zebra`)
([`backends/zebra/Cargo.toml` § `[workspace]`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L16)).

## Consequences

Positive:

- `zallet-core` has no Zebra dependency. A Zebra upgrade
  can still require changes beyond the backend manifest and lockfile: backend
  source changes, a move of the shared wallet crates in every workspace
  ([ADR 0011](0011-librustzcash-lockstep.md)), and new operator requirements
  on the node's on-disk format. The move to Zebra 7 did all three
  ([commit `0d433b3`](https://github.com/zcash/zallet/commit/0d433b322408c30ee48765a98a81af9001108e7d);
  [`backends/zebra/CHANGELOG.md` § `v29.0.0`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L50)).
- The backend statically links `zallet-core` and dispatches chain-dependent
  commands through `ChainRuntime`
  ([The chain interface](../architecture/chain-interface.md#chainruntime);
  [`zallet-core/src/commands/start.rs` § `run_start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L241)).
- The launcher compiles in no list of backends. A name `foo` dispatches to
  `zallet-foo`; only the syntax of the name is checked
  ([`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46)).

Negative:

- The unit tests of `zallet-core` run against the root resolution, while
  `zallet-zebra` ships the backend's
  ([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them);
  [`.github/workflows/ci.yml` § `Run tests (zallet-core)`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L55)).
- Separate resolutions require the project's wallet-crate
  ([ADR 0011](0011-librustzcash-lockstep.md)) and package-version
  ([ADR 0012](0012-single-release-version.md)) checks.
- The launcher repeats the configuration file name and the backend name syntax
  of `zallet-core`, because it must not link the wallet. The two copies are
  kept in step by hand.
- Direct invocation of a backend binary is supported, so the backend checks
  the configured name in `after_config`
  ([Startup and supervision](../architecture/startup-and-supervision.md#boot);
  [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)).

Neutral:

- Since the removal of the Zaino backend
  ([ADR 0009](0009-remove-embedded-indexer.md)) one backend remains, in the
  same layout.

## Alternatives visible in the record

- **Mutually exclusive Cargo features in one workspace.** This was the design
  before the split. The conflict arises at lockfile resolution, before
  features are considered
  ([zcash/zallet#540](https://github.com/zcash/zallet/issues/540)).
- **One binary containing every backend.** The proposal lists, as an
  assumption, that "A single fat binary is *not* a requirement" and that
  per-backend binaries behind a launcher satisfy "both backends enabled".
- **A shared crate for the read-state wiring.** The proposal placed it in
  `crates/zebra-read-state`. It was later dissolved into each backend, because
  its one manifest bound both graphs to the same `zebra-state` range
  ([commit `e8cc6c3`](https://github.com/zcash/zallet/commit/e8cc6c34c48dd21870abb2cf83d743f8030ca926)).
- **Enum or `dyn` dispatch over backends.** Excluded by the proposal: "No enum
  dispatch, no `dyn`, no changes to the RPITIT-based trait design".

## Evidence

- [zcash/zallet#540 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/540):
  the proposal, with the problem statement, layout and assumptions.
- [Commit `504f834`](https://github.com/zcash/zallet/commit/504f834348f411b10ba791c63c185e3bf2c13909):
  moves the Zebra backend into its own workspace; the message repeats the
  `links = "rocksdb"` reason.
- [Commit `102cb19`](https://github.com/zcash/zallet/commit/102cb192a8b7d92328da5313f1da5511fffbe254):
  adds the launcher; the message states that backend names are an open
  namespace and that the default backend is the launcher's decision.
- [Commit `e8cc6c3`](https://github.com/zcash/zallet/commit/e8cc6c34c48dd21870abb2cf83d743f8030ca926):
  dissolves the shared read-state crate.
- [`backends/zebra/Cargo.toml` § `[workspace]`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L16):
  the comment that gives the reason for the separate workspace.
- [`zallet/src/main.rs` § `DEFAULT_BACKEND`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L36),
  [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46),
  [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220):
  the launcher, its duplicated rules and its use of `exec` on Unix.
- [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151):
  the backend binary's own check of the `backend` key.
- [`zallet-core/src/lib.rs` § `zallet-zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L14):
  the crate documentation of the architecture.

## Open questions for maintainers

1. The crate documentation of `zallet-core` and one workflow comment still
   speak of three workspaces; the manifests define two
  ([Building blocks](../architecture/building-blocks.md#workspaces-and-packages)).
   Do these references, and the retained two-workspace layout, reflect a
   planned backend?
2. Is the open backend-name namespace intended for backends maintained outside
   this repository?
