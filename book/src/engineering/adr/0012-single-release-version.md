# ADR 0012. All shipped packages carry one version

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Dependencies](../architecture/dependencies.md#bumping-a-dependency),
[Building blocks](../architecture/building-blocks.md#workspaces-and-packages).

## Context

Zallet ships three packages from two workspaces: the
[launcher](../glossary.md#launcher) `zallet` and the library `zallet-core` in
the root workspace, and the [backend binary](../glossary.md#backend-binary)
`zallet-zebra` in its own ([ADR 0001](0001-backend-per-workspace.md)). The
header of `utils/bump-version.sh` states the difficulty: "They live in
separate workspaces (zcash/zallet#540), so no single `cargo` invocation can
bump them together, and a hand-edit that misses one is only caught later by
utils/check-lockstep.sh."

## Decision

The three packages "ship as one release" and carry one identical version
(`0.1.0-beta.5` at the baseline). `utils/check-lockstep.sh` fails when their
manifests disagree. `utils/bump-version.sh` changes all three together, with
the artefacts it recognizes as embedding the version: the `as_of_version` of
the `trycmd` fixtures, prose of the form "latest Zallet `<phase>` release
(`<version>`)" in `README.md` and the book, the changelogs and the lockfiles. It
promotes the `## [Unreleased]` section of each changelog to a release heading
and leaves a fresh, empty `## [Unreleased]` heading. Other version-bearing
text needs a manual update: the book's sample `migrate-zcash-conf` output
still names `0.1.0-beta.4` at the baseline, and the `0.1.0-beta.4` release
commit updated that example by hand. A change of release phase also needs the
manual steps of `RELEASE.md`; the script only warns about it.
`AGENTS.md` requires contributors to use the script "rather than editing the
manifests by hand"
([`utils/bump-version.sh` § `DOC_PATHS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L41);
[`book/src/cli/migrate-zcash-conf.md` § `as_of_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/book/src/cli/migrate-zcash-conf.md#L180);
[commit `f6817d6`](https://github.com/zcash/zallet/commit/f6817d6b919752e3dc4830f065623fbf88633201);
[`RELEASE.md` § `Phase changes`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md#L73)).

The rationale for one version, rather than one per package, is not recorded.

## Consequences

Positive:

- A version number names one combination of launcher, library and backend.
- Since `0.1.0-beta.2`, each component's changelog carries a heading for
  every release in its lifetime; earlier releases appear only in the root
  changelog ([ADR 0013](0013-changelogs-by-audience.md)).

Negative:

- A release of one package bumps the others, even with no change for them.
  A component with no change for its audience gets an empty changelog section,
  which `CONTRIBUTING.md` calls "expected".

Neutral:

- `tools/gen-copyright` is "deliberately NOT bumped: it is a build-time tool
  with its own version, not part of the shipped release".
- By default the script dates the promoted heading `PLANNED`, because "the
  bump happens on a release branch, before the release date is known";
  `--date` accepts a date or `today`. The release procedure applies the bump
  with `--date today`, so the documented release invocation writes the actual
  date in Coordinated Universal Time
  ([`utils/bump-version.sh` § `PLANNED`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L55);
  [`RELEASE.md` § `--date today`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/RELEASE.md#L55)).

## Alternatives visible in the record

No alternative is recorded.

## Evidence

- [`utils/bump-version.sh` § `bump-version.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/bump-version.sh#L5):
  the header quoted above.
- [`utils/check-lockstep.sh` § `PACKAGES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L23).
- [`AGENTS.md` § `bump-version.sh`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L137).
- [`CHANGELOG.md` § `release lockstep`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CHANGELOG.md#L20):
  "All packages move in release [lockstep](../glossary.md#lockstep) and share one version number".
- [`CONTRIBUTING.md` § `release lockstep`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L399).

## Open questions for maintainers

1. Is the single version intended to continue after 1.0, when `zallet-core`
   may follow Semantic Versioning for backend implementors?
