# ADR 0011. The wallet crates resolve identically in every lockfile

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Dependencies](../architecture/dependencies.md#the-lockstep-rule),
[Building blocks](../architecture/building-blocks.md#workspaces-and-packages),
[Working on Zallet](../working-on-zallet.md#ci-checks-per-workspace).

## Context

[ADR 0001](0001-backend-per-workspace.md) gives each backend its own lockfile.
Zallet needs compatible types inside each backend build and compatible
wallet-database migrations across separately built
[backend binaries](../glossary.md#backend-binary). The header of the check
script states the second reason: "a drifted zcash_client_sqlite (or rusqlite, or
any other wallet-critical crate) could apply different schema migrations
depending on which binary ran first." The `zallet-core` changelog states the
first: types of these crates "appear directly in the backend seam", so a backend
moves to the same versions in [lockstep](../glossary.md#lockstep).

## Decision

The librustzcash stack resolves to one identical set of versions in every
lockfile. Contributors align the wallet-stack requirements across manifests and
reconcile the lockfiles with `utils/sync-lockfiles.sh`
([Dependencies](../architecture/dependencies.md#bumping-a-dependency)).

Continuous integration compares the resolved package identities of
wallet-critical crates present in multiple lockfiles, with an explicit
Zebra-only exception
([The lockstep rule](../architecture/dependencies.md#the-lockstep-rule);
[`utils/check-lockstep.sh` § `CHAIN_SOURCE_ONLY`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L68);
[`utils/check-lockstep.sh` § `lockstep_crates`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L131)).

## Consequences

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

- The same script checks the package versions
  ([ADR 0012](0012-single-release-version.md)).

## Alternatives visible in the record

- **A shared git patch block in every manifest.** The earlier patch-only
  mechanism derived the crate set from the `[patch.crates-io]` block and used
  `utils/sync-librustzcash.sh`
  ([commit `a414cc9`](https://github.com/zcash/zallet/commit/a414cc98a7d7ac318567f07d032a3a9a9a25a678)).
  Later git-pinned cohorts, for example `0.1.0-beta.3` and the NU8 cohort until
  [zcash/zallet#1034 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/1034),
  retained the explicit `WALLET_CRATES` list and used `utils/sync-lockfiles.sh`
  ([commit `5be0f48`](https://github.com/zcash/zallet/commit/5be0f4861feedc47978102c627c6293dea2d7838)).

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
