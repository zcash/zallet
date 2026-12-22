# ADR 0013. Three changelogs, one per audience

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Dependencies](../architecture/dependencies.md#bumping-a-dependency),
[The chain interface](../architecture/chain-interface.md#adding-a-backend),
[Working on Zallet](../working-on-zallet.md#contribution-rules).

## Context

After the split into a shared library and backend binaries
([ADR 0001](0001-backend-per-workspace.md)), a change can matter to three
different readers: an operator or integrator of the wallet, an implementor of
a [chain backend](../glossary.md#chain-backend) against `zallet-core`, and an
operator of a particular backend and its node. `CONTRIBUTING.md` states the
reason for separate files: "Zallet keeps three changelogs, because the things
it ships have three different audiences. They are how each of those audiences
discovers what it must do in order to upgrade".

## Decision

| File | Documents | Audience |
|---|---|---|
| `CHANGELOG.md` | The `zallet` user interface: [JSON-RPC](../glossary.md#json-rpc) methods, commands, configuration, the [wallet database](../glossary.md#wallet-database), release artefacts | People who run Zallet and integrate against it |
| `zallet-core/CHANGELOG.md` | The public Rust API of `zallet-core`: the `Chain` and `ChainView` traits, the types they exchange, and dependencies whose types appear there | Implementors of a chain backend |
| `backends/zebra/CHANGELOG.md` | What `zallet-zebra` requires of its chain source: [zebrad](../glossary.md#zebrad) versions, on-disk formats, backend configuration | Operators of the [Zebra](../glossary.md#zebra) backend |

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

Positive:

- A backend implementor reads only the seam changes, for example that a
  dependency bump forces the backend to move in [lockstep](../glossary.md#lockstep)
  ([ADR 0011](0011-librustzcash-lockstep.md)).
- An operator of the Zebra backend finds the zebrad and on-disk format
  requirements in one place.

Negative:

- A contributor must classify every change by audience; most user-visible
  behaviour is implemented in `zallet-core` but belongs in the root file.
- Each component's changelog gets a heading for every release in its
  lifetime ([ADR 0012](0012-single-release-version.md)). A release section may
  therefore be empty when its audience has no changes; at the baseline every
  released section of the two narrower files has entries, and their
  `## [Unreleased]` sections are empty.

Neutral:

- The changelog of the removed `zallet-zaino` binary is kept at its last
  release tag ([ADR 0009](0009-remove-embedded-indexer.md)).
- A released section is a historical record; `AGENTS.md` forbids relocating a
  published entry that was placed in the wrong file.

## Alternatives visible in the record

- **One changelog for the whole project.** The root changelog was the only one
  until `0.1.0-beta.2`; the narrower files state that "earlier history for the
  whole project is in the root changelog". The reason for the change is the
  one quoted from `CONTRIBUTING.md`.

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
