# ADR 0010. Stack-level tests live in the integration-tests repository

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Cross-cutting concerns](../architecture/crosscutting.md#testing-strategy),
[Working on Zallet](../working-on-zallet.md#where-a-regression-test-belongs).

## Context

Zallet's continuous integration dispatches
[`zcash/integration-tests`](../references.md#integration-tests)
([zcash/zallet#379 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/379))
for changes that match the path filter of the trigger workflow; a change to that
workflow itself always matches
([`.github/workflows/integration.yml` § `paths`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L21)).
A pull request can name the revision of that repository to test against
([zcash/zallet#389 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/389)).

## Decision

Zallet keeps unit tests locally and pairs changes that need stack coverage with
a pull request in `zcash/integration-tests`
([testing policy](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#testing-scope-unit-tests-only);
[Working on Zallet](../working-on-zallet.md#where-a-regression-test-belongs)).
A [ZIT-Revision](../glossary.md#zit-revision) line in the description selects
the revision for a pull request from this repository
([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them)).
The workflow ignores the line of a fork's pull request, because the author could
change the description after the commit was approved
([`.github/workflows/integration.yml` § `Get requested test branch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L131)).

The rationale for placing the stack tests in a separate repository, rather than
in this one, is not recorded.

## Consequences

Positive:

- One suite exercises a Zallet commit together with the node it runs
  against.

Negative:

- The result of the stack suite is reported by the other repository, not by a
  job of this one ([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them)).
- The dispatched revision and the approval depend on the event
  ([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them);
  [`.github/workflows/integration.yml` § `SHA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L143)).
  Each commit pushed to a fork's pull request needs a new approval. The workflow
  refuses to dispatch when the `integration-tests-fork-prs` environment has no
  required reviewer, and a fork's pull request against a base branch other than
  `main` fails instead of waiting
  ([zcash/zallet#992 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/992);
  [`.github/workflows/integration.yml` § `environment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L100)).

Neutral:

- Tests that run the built binary without a chain (`trycmd` goldens of
  command output and subprocess acceptance tests in `backends/zebra/tests`)
  remain in this repository.

## Alternatives visible in the record

No alternative is recorded. An earlier issue asked for an integration test of
the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration) and
placed its implementation in the integration-tests repository from the start
([zcash/zallet#405 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/405)).

## Evidence

- [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203):
  the rule.
- [Commit `fd3a8f5`](https://github.com/zcash/zallet/commit/fd3a8f53677d81ee903a72502b9764a6c5c482b3):
  `AGENTS: this repository hosts unit tests, not integration tests`.
- [`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140),
  [`.github/workflows/integration.yml` § `zallet-interop-request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L157).
- [zcash/zallet#379](https://github.com/zcash/zallet/pull/379),
  [zcash/zallet#389](https://github.com/zcash/zallet/pull/389),
  [zcash/zallet#405](https://github.com/zcash/zallet/issues/405),
  [zcash/zallet#992](https://github.com/zcash/zallet/pull/992).

## Open questions for maintainers

1. Why are stack tests kept in a separate repository: because they cover
   several projects of the stack, or for another reason?
2. `AGENTS.md` describes the stack as "`zebrad` + `zainod` + `zallet`". Does
   the integration suite still run `zainod` since the Zaino backend was
   removed ([ADR 0009](0009-remove-embedded-indexer.md))?
