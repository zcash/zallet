# ADR 0001. One Cargo workspace per chain backend, behind a launcher

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Building blocks](../architecture/building-blocks.md#workspaces-and-packages),
[Startup and supervision](../architecture/startup-and-supervision.md#launcher-dispatch),
[Dependencies](../architecture/dependencies.md#two-workspaces-two-lockfiles).

## Context

In mid-2026 Zallet had two [chain backends](../glossary.md#chain-backend):
one that read [Zebra](../glossary.md#zebra)'s state in process, and one that
embedded the Zaino indexer. They were selected by Cargo features that a
`compile_error!` made mutually exclusive. The proposal that led to the split
names the obstacle: both backends depend on `zebra-state`, which depends on
`librocksdb-sys`, which declares `links = "rocksdb"`. Cargo allows one package
per `links` value in one resolution graph. The proposal concludes that both
backends had to resolve the same `zebra-state` version, and adds that the
Zaino crates expose Zebra types in their public API, which requires identical
`zebra-*` versions even without the `links` rule. At the time the project
pinned both trees to git revisions that agreed on one. The proposal calls this "the fork-maintenance treadmill we
want to escape", and states the goal: "both backends to be available from a
single installation, with the backend chosen by configuration rather than at
compile time"
([zcash/zallet#540 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/540)).

## Decision

Each chain backend is its own Cargo workspace under `backends/`, with its own
lockfile, and produces its own [backend binary](../glossary.md#backend-binary)
`zallet-<name>`. The wallet is the library `zallet-core`, generic over the
chain traits, which every backend binary links statically. A
[launcher](../glossary.md#launcher) binary named `zallet` reads the
configuration's top-level `backend` key and runs the matching backend binary,
found beside the launcher first and then on `PATH`. An absent `backend` key, or
a configuration file that is absent or unreadable, selects `zebra`; a readable
file that is not valid TOML, a non-string `backend` value or an invalid name is
an error before any backend runs. On Unix the launcher replaces itself with the
backend binary through `exec`; on other platforms it runs the backend as a
child process and returns its exit status
([`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181);
[`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198)).

At the baseline there are two workspaces: the root (`zallet-core`, the
launcher, `tools/gen-copyright`) and `backends/zebra` (`zallet-zebra`). The
backend manifest states the reason in a comment: "This package is deliberately
its own workspace root with its own lockfile, so its zebra-* dependency
versions can move independently of the other workspaces".

## Consequences

Positive:

- The `zebra-*` crates of a backend resolve in its own graph, independently
  of the root workspace. `zallet-core` has no Zebra dependency. A Zebra upgrade
  can still require changes beyond the backend manifest and lockfile: backend
  source changes, a move of the shared wallet crates in every workspace
  ([ADR 0011](0011-librustzcash-lockstep.md)), and new operator requirements
  on the node's on-disk format. The move to Zebra 7 did all three
  ([commit `0d433b3`](https://github.com/zcash/zallet/commit/0d433b322408c30ee48765a98a81af9001108e7d);
  [`backends/zebra/CHANGELOG.md` § `v29.0.0`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L50)).
- Within a backend binary, operations over `Chain` are statically dispatched.
  A command that needs the chain dispatches its body once through
  `ChainRuntime` (for `zallet start`, `run_start`); configuration validation
  can add one more virtual call, `backend_name`, when the loaded file names a
  backend ([ADR 0002](0002-chain-snapshot-seam.md);
  [`zallet-core/src/commands/start.rs` § `run_start`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L241)).
- The launcher compiles in no list of backends. A name `foo` dispatches to
  `zallet-foo`. The name must be nonempty and contain only ASCII lowercase
  letters, digits and hyphens
  ([`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46)).

Negative:

- `zallet-core` is compiled once per workspace, and its unit tests run only in
  the root workspace, against the root resolution. That resolution also builds
  the released launcher; the copy of `zallet-core` linked into `zallet-zebra`
  uses the backend's resolution
  ([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them);
  [`.github/workflows/ci.yml` § `Run tests (zallet-core)`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L55)).
- Two lockfiles can drift on the crates that touch the shared [wallet database](../glossary.md#wallet-database).
  A separate script and rule are needed to keep them identical
  ([ADR 0011](0011-librustzcash-lockstep.md)), and another to keep the package
  versions identical ([ADR 0012](0012-single-release-version.md)).
- The launcher repeats the configuration file name and the backend name syntax
  of `zallet-core`, because it must not link the wallet. The two copies are
  kept in step by hand.
- A user can invoke a backend binary directly, bypassing the launcher. Each
  backend binary therefore checks the `backend` key itself, because "All
  backend binaries operate on the same wallet database": a loaded
  configuration file that names a different backend is a `ConfigError` before
  any component is configured. An absent key, or no configuration file, places
  no constraint
  ([`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151)).

Neutral:

- Since the removal of the Zaino backend
  ([ADR 0009](0009-remove-embedded-indexer.md)) one backend remains. The
  layout remains and can accommodate another backend; the rationale for
  keeping it is not recorded.
- On Unix the launcher calls `exec`, so signals, exit codes and standard
  streams behave as if the backend binary had been invoked directly
  ([`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220)).

## Alternatives visible in the record

- **Mutually exclusive Cargo features in one workspace.** This was the design
  before the split. The proposal states that it "does nothing about the
  resolution-level handcuff", because the conflict arises at lockfile
  resolution, before features are considered
  ([zcash/zallet#540](https://github.com/zcash/zallet/issues/540)).
- **One binary containing every backend.** The proposal lists, as an
  assumption, that "A single fat binary is *not* a requirement" and that
  per-backend binaries behind a launcher satisfy "both backends enabled".
- **A shared crate for the read-state wiring.** The proposal placed it in
  `crates/zebra-read-state`. It was later dissolved into each backend, because
  its one manifest bound both graphs to the same `zebra-state` range, "exactly
  the coupling the split-workspace design (#540) exists to remove"
  ([commit `e8cc6c3`](https://github.com/zcash/zallet/commit/e8cc6c34c48dd21870abb2cf83d743f8030ca926)).
- **Enum or `dyn` dispatch over backends.** The proposal rejects it implicitly:
  "No enum dispatch, no `dyn`, no changes to the RPITIT-based trait design".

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
  Is the third expected to return with another backend?
2. Is the open backend-name namespace intended for backends maintained outside
   this repository?
3. The two-workspace layout remains after the removal of the Zaino backend.
   The rationale for keeping it is not recorded. Is it kept for a planned
   backend?
