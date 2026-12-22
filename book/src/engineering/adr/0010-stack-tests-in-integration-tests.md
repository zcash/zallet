# ADR 0010. Stack-level tests live in the integration-tests repository

Status: Reconstructed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Evidence reviewed against source on 2026-12-17.

Explains: [Cross-cutting concerns](../architecture/crosscutting.md#testing-strategy),
[Working on Zallet](../working-on-zallet.md#exercise-5-where-a-regression-test-belongs).

## Context

Some wallet behaviour can be observed only with a running node, a
[regtest](../glossary.md#zcash-network) chain and real [JSON-RPC](../glossary.md#json-rpc) calls: mining,
receiving, sending, reorganizing. The repository
[`zcash/integration-tests`](../references.md#integration-tests) drives the
whole stack, including [zebrad](../glossary.md#zebrad) and Zallet, in that way. Zallet's continuous
integration dispatches it
([zcash/zallet#379 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/379)),
and a pull request from a branch of this repository can name the revision of
that repository to test against
([zcash/zallet#389 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/389)).
The dispatch is path-filtered: a change only to the book, to Markdown files,
to other workflows or to supply-chain metadata dispatches no run, while a
change to the trigger workflow itself always does
([`.github/workflows/integration.yml` § `paths`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L21)).

## Decision

`AGENTS.md` states the rule: "This repository does NOT host integration tests
or scenario tests." A test that "stands up a chain, mines blocks, sends a
transaction end to end, or otherwise asserts on the behaviour of the stack as
a whole" belongs in `zcash/integration-tests`. This repository holds unit
tests: "fast, in-process, no chain, no network, no fixture wallet seeded by
mining". A change that needs stack-level coverage is paired with a pull request
to that repository and references it in the description. A
[ZIT-Revision](../glossary.md#zit-revision) line selects the test branch or
revision, which the workflow passes in a `zallet-interop-request` dispatch.
The workflow reads that line only for a `pull_request` event from a branch of
this repository. A pull request from a fork runs as `pull_request_target`, and
the workflow ignores its `ZIT-Revision` line, even after approval, because the
author could change the description after the commit was approved
([`.github/workflows/integration.yml` § `Get requested test branch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L131)).

The rule adds a design preference: logic that can be tested only by building a
chain is "usually a sign it should be extracted into a pure function" that unit
tests can cover. The rationale for placing the stack tests
in a separate repository, rather than in this one, is not recorded.

## Consequences

Positive:

- The tests of this repository need no node, and run in each workspace with
  `cargo test`.
- One suite exercises a Zallet commit together with the node it runs
  against. The commit sent depends on the event: the approved head commit for
  a fork's pull request, and `github.sha` otherwise, which for a pull request
  from this repository is the test merge commit and for a push is the pushed
  commit ([`.github/workflows/integration.yml` § `SHA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L143)).

Negative:

- A behaviour change and its stack-level test land in two repositories and
  two pull requests, linked by a reference in the description and, for a
  pull request from this repository, by the `ZIT-Revision:` line.
- The result of the stack suite is reported by the other repository, not by a
  job of this one ([Cross-cutting concerns](../architecture/crosscutting.md#how-ci-runs-them)).
- Each commit pushed to a fork's pull request needs a new approval in the
  `integration-tests-fork-prs` environment before it is dispatched. The
  workflow refuses to dispatch when that environment has no required
  reviewer, and the environment deploys only from `main`, so a fork's pull
  request against another base branch fails instead of waiting
  ([zcash/zallet#992 (merged, read 2026-12-17)](https://github.com/zcash/zallet/pull/992);
  [`.github/workflows/integration.yml` § `environment`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L100)).

Neutral:

- Tests that run the built binary without a chain (`trycmd` goldens of
  command output and subprocess acceptance tests in `backends/zebra/tests`)
  remain in this repository.
- The rule is phrased as an instruction to contributors and agents in
  `AGENTS.md`.

## Alternatives visible in the record

No alternative is recorded. An earlier issue asked for an integration test of
the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration) and
placed its implementation in the integration-tests repository from the start
([zcash/zallet#405 (closed, read 2026-12-17)](https://github.com/zcash/zallet/issues/405)).

## Evidence

- [`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203):
  the rule and the quotations above.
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
