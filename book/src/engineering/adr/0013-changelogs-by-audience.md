# ADR 0013. Three changelogs, one per audience

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Dependencies](../architecture/dependencies.md#bumping-a-dependency),
[The chain interface](../architecture/chain-interface.md#adding-a-backend),
[Working on Zallet](../working-on-zallet.md#contribution-rules).

## Context

After the workspace split ([ADR 0001](0001-backend-per-workspace.md)), Zallet
adopted separate changelogs for its three release audiences.

## Decision

| File | Documents | Audience |
|---|---|---|
| `CHANGELOG.md` | The `zallet` user interface: JSON-RPC methods, commands, configuration, the wallet database, release artefacts | People who run Zallet and integrate against it |
| `zallet-core/CHANGELOG.md` | The public Rust API of `zallet-core`: the `Chain` and `ChainView` traits, the types they exchange, and dependencies whose types appear there | Implementors of a [chain backend](../glossary.md#chain-backend) |
| `backends/zebra/CHANGELOG.md` | What `zallet-zebra` requires of its chain source: zebrad versions, on-disk formats, backend configuration | Operators of the Zebra backend |

An entry is routed "by who needs to read it, not by which crate the diff
touched". A change that serves two audiences gets two entries, written
differently. The entry is part of the commit that makes the change.

Whether a change needs an entry is decided by what its audience can observe.
An entry is required for every bug fix and every change to the semantics of
existing behaviour, including privacy, security and cost properties.
Documentation-only changes and implementation details that no audience can
observe get none. An entry records the net change since the last release
([`CONTRIBUTING.md` § `entry is required`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L435);
[`CONTRIBUTING.md` § `Entries describe the change since the last release`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L453);
[`CONTRIBUTING.md` § `Documentation-only`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L476)).

The two narrower changelogs begin at `0.1.0-beta.2`. The same release also
added a changelog for the then-shipped Zaino backend
([commit `bd7f020`](https://github.com/zcash/zallet/commit/bd7f020eb9e1de6f79da947e8102281832b05f83)).

## Consequences

Negative:

- A user-visible change implemented in `zallet-core` belongs in the root
  changelog.
- An audience with no changes gets an empty release section
  ([ADR 0012](0012-single-release-version.md)). At the baseline every released
  section of the two narrower files has entries, and their `## [Unreleased]`
  sections are empty.

Neutral:

- `AGENTS.md` forbids relocating a published entry that was placed in the wrong
  file.

## Alternatives visible in the record

- **One changelog for the whole project.** Before `0.1.0-beta.2` the root
  changelog held the project's entire release history
  ([`zallet-core/CHANGELOG.md` § `zallet-core`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L1)).

## Evidence

- [`CONTRIBUTING.md` § `three changelogs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/CONTRIBUTING.md#L389):
  the rationale and the routing rules.
- [`AGENTS.md` § `THREE changelogs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L367).
- [`zallet-core/CHANGELOG.md` § `zallet-core`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/CHANGELOG.md#L1)
  and [`backends/zebra/CHANGELOG.md` § `zallet-zebra`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/CHANGELOG.md#L1):
  the headers that state each audience.
- [Commit `bd7f020`](https://github.com/zcash/zallet/commit/bd7f020eb9e1de6f79da947e8102281832b05f83):
  the release of `0.1.0-beta.2`, the first commit in which the two narrower
  changelogs and the Zaino backend's changelog exist.

## Open questions for maintainers

1. When a second backend is added, does it get its own changelog under
   `backends/<name>/`, as the routing rule for "a backend's changelog"
   implies?
