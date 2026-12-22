# ADR 0011. The wallet crates resolve identically in every lockfile

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Dependencies](../architecture/dependencies.md#the-lockstep-rule),
[Building blocks](../architecture/building-blocks.md#workspaces-and-packages),
[Working on Zallet](../working-on-zallet.md#ci-checks-per-workspace).

## Context

[ADR 0001](0001-backend-per-workspace.md) gives each backend its own lockfile
so that its [Zebra](../glossary.md#zebra) crates can diverge. Every [backend binary](../glossary.md#backend-binary) opens the same
[wallet database](../glossary.md#wallet-database). Its core wallet schema and
[schema migrations](../glossary.md#schema-migration) belong to
`zcash_client_sqlite`; Zallet owns the schema and migrations of its own
`ext_zallet_*` tables
([`zallet-core/src/components/database/ext/migrations/initial_setup.rs` § `ext_zallet_db_wallet_metadata`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext/migrations/initial_setup.rs#L34)).
The header of the check script states the risk: "a
drifted zcash_client_sqlite (or rusqlite, or any other wallet-critical crate)
could apply different schema migrations depending on which binary ran first."
A second reason is stated in the `zallet-core` changelog: types of these
crates "appear directly in the backend seam", and "types from two
semver-incompatible versions of a crate do not unify, so a backend
implementation must move to the same versions in [lockstep](../glossary.md#lockstep)".

## Decision

The lockstep rule: the librustzcash stack resolves
to one identical set of versions in every lockfile. `AGENTS.md` states it as a
requirement on contributors: these crates must "resolve to one identical
version across every lockfile", a bump applies "the identical version
requirement to every manifest", and the lockfiles are reconciled with
`utils/sync-lockfiles.sh`, "never hand-edit a single lockfile".

`utils/check-lockstep.sh` implements a narrower check in the required
continuous integration job. For each crate in `WALLET_CRATES` (20 crates),
`rusqlite`, and every crate patched in a manifest except the `zebra-*` crates,
it compares the full set of resolved `(version, source)` pairs across the
lockfiles in which the crate occurs. A crate that occurs in one lockfile and
not in the other passes: `zcash_history`, which is in the list, occurs only in
the backend lockfile, and `zip32`, which occurs in both, is not in the list.
One exception is coded for Zebra's transitive `zcash_encoding 0.5.x`, required
by `zebra-chain` through `zcash_history`; the filter removes every
`zcash_encoding` entry with that version prefix from both lockfiles before
comparison, whichever dependency introduced it. At the baseline only the
backend lockfile contains that version
([`utils/check-lockstep.sh` § `CHAIN_SOURCE_ONLY`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L68);
[`utils/check-lockstep.sh` § `lockstep_crates`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L131)).

## Consequences

Positive:

- For the checked crates present in both graphs, a database written by one
  binary of a release has the core schema that every other binary of that
  release expects.
- Type compatibility at the seam is decided inside each backend's own
  compilation graph, where the backend links `zallet-core` by path and must
  use the same instances of the types it exposes. The cross-lockfile check
  addresses a separate risk: drift between the separately built binaries.

Negative:

- A Zebra release that requires a different version of a wallet crate than
  the root workspace uses cannot be adopted alone; the exception list grows,
  or both workspaces move.
- The crate list is maintained by hand. When the stack moved from a git patch
  to released crates, the script, which had derived its list from the patch
  block, "silently stopped checking the wallet-critical stack
  (zcash_client_sqlite et al.) entirely" until the list was made explicit
  ([commit `5be0f48`](https://github.com/zcash/zallet/commit/5be0f4861feedc47978102c627c6293dea2d7838)).

Neutral:

- The `zebra-*` crates are deliberately not checked: "that is the point of the
  split".
- The same script checks the package versions
  ([ADR 0012](0012-single-release-version.md)).

## Alternatives visible in the record

- **A shared git patch block in every manifest.** The stack has been consumed
  from a git revision through `[patch.crates-io]` at several points, for
  example for the `0.1.0-beta.3` cohort and for the [NU8](../glossary.md#network-upgrade) cohort until
  [zcash/zallet#1034 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/1034).
  In the first period, when the patch was the only mechanism, the check
  derived its crate set from the patch block, and `utils/sync-librustzcash.sh`
  rewrote the pinned revision in every manifest
  ([commit `a414cc9`](https://github.com/zcash/zallet/commit/a414cc98a7d7ac318567f07d032a3a9a9a25a678)).
  Later git-pinned cohorts kept the explicit `WALLET_CRATES` list beside the
  patch discovery and used `utils/sync-lockfiles.sh`; the `v0.1.0-beta.3` tag
  has both and no `sync-librustzcash.sh`
  ([commit `5be0f48`](https://github.com/zcash/zallet/commit/5be0f4861feedc47978102c627c6293dea2d7838)).
  At the baseline the wallet crates are released versions, and the patch block
  holds no librustzcash crate.

## Evidence

- [`utils/check-lockstep.sh` § `zcash_client_sqlite`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L10):
  the header quoted above.
- [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35).
- [`AGENTS.md` § `check-lockstep.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L127):
  the contributor rule.
- [`zallet-core/CHANGELOG.md` § `backend seam`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L128):
  `0.1.0-beta.2`.
- [Commit `1f23229`](https://github.com/zcash/zallet/commit/1f232290a200a73ea43cc5087dcdc62c44b6c8a4):
  adds the check; its message states that "all three binaries open the same
  wallet database".
- [Commit `5be0f48`](https://github.com/zcash/zallet/commit/5be0f4861feedc47978102c627c6293dea2d7838)
  and [commit `a414cc9`](https://github.com/zcash/zallet/commit/a414cc98a7d7ac318567f07d032a3a9a9a25a678).

## Open questions for maintainers

1. Should the check also cover crates that are not wallet-critical but whose
   types cross the `Chain` seam, if any are added?
2. Should a listed crate that occurs in only one lockfile fail the check, and
   should `zip32` be in the list?
