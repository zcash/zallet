# Architecture decision records

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

One record per design decision that shapes the code. The date of an
independent evidence review appears under a record's status line, separately
from maintainer acceptance, which the status records.

## Index

| Number | Title | Status | Explains |
|---|---|---|---|
| [0001](0001-backend-per-workspace.md) | One Cargo workspace per [chain backend](../glossary.md#chain-backend), behind a [launcher](../glossary.md#launcher) | Reconstructed | [Building blocks](../architecture/building-blocks.md), [Startup and supervision](../architecture/startup-and-supervision.md), [Dependencies](../architecture/dependencies.md) |
| [0002](0002-chain-snapshot-seam.md) | The `Chain` and `ChainView` traits are the only seam to the node | Reconstructed | [The chain interface](../architecture/chain-interface.md), [Building blocks](../architecture/building-blocks.md) |
| [0003](0003-age-encrypted-keys-in-wallet-database.md) | Key material in the wallet database under age encryption | Reconstructed | [The keystore](../architecture/keystore.md), [Data model](../architecture/data-model.md), [Context and deployment](../architecture/context.md) |
| [0004](0004-two-region-sync-and-sync-gate.md) | Two-region sync and the [sync gate](../glossary.md#sync-gate) | Reconstructed | [The sync engine](../architecture/sync-engine.md), [The JSON-RPC interface](../architecture/json-rpc.md), [Operations and diagnosis](../architecture/operations-and-diagnosis.md) |
| [0005](0005-rustdoc-single-source-rpc-reference.md) | Rustdoc is the single source of the JSON-RPC reference | Reconstructed | [The JSON-RPC interface](../architecture/json-rpc.md), [Building blocks](../architecture/building-blocks.md) |
| [0006](0006-accounts-by-uuid.md) | Accounts are identified by UUID | Reconstructed | [Data model](../architecture/data-model.md), [The JSON-RPC interface](../architecture/json-rpc.md), [The keystore](../architecture/keystore.md) |
| [0007](0007-pczt-instead-of-raw-transactions.md) | Partially created transactions in place of raw-transaction methods | Reconstructed | [Transaction construction](../architecture/transaction-construction.md), [The JSON-RPC interface](../architecture/json-rpc.md), [End-to-end traces](../architecture/end-to-end-traces.md) |
| [0008](0008-no-sprout.md) | No Sprout support | Reconstructed | [Context and deployment](../architecture/context.md), [Importing from zcashd](../architecture/zcashd-migration.md) |
| [0009](0009-remove-embedded-indexer.md) | The embedded indexer is removed; the Zebra backend reads the node's state | Reconstructed | [The chain interface](../architecture/chain-interface.md), [Context and deployment](../architecture/context.md), [Building blocks](../architecture/building-blocks.md) |
| [0010](0010-stack-tests-in-integration-tests.md) | Stack-level tests live in the integration-tests repository | Reconstructed | [Cross-cutting concerns](../architecture/crosscutting.md), [Working on Zallet](../working-on-zallet.md) |
| [0011](0011-librustzcash-lockstep.md) | The wallet crates resolve identically in every lockfile | Reconstructed | [Dependencies](../architecture/dependencies.md), [Building blocks](../architecture/building-blocks.md), [Working on Zallet](../working-on-zallet.md) |
| [0012](0012-single-release-version.md) | All shipped packages carry one version | Reconstructed | [Dependencies](../architecture/dependencies.md), [Building blocks](../architecture/building-blocks.md) |
| [0013](0013-changelogs-by-audience.md) | Three changelogs, one per audience | Reconstructed | [Dependencies](../architecture/dependencies.md), [The chain interface](../architecture/chain-interface.md), [Working on Zallet](../working-on-zallet.md) |

## Format

Each record follows the format of
[Nygard](../references.md#architecture-decision-records). Each consequence is
derived from the source and cited. Three sections are added:

- alternatives visible in the record: only alternatives that a code comment, a
  changelog, an issue, a pull request or the book mentions;
- evidence: the code, changelogs, commits, issues and pull requests behind the
  record;
- open questions for maintainers.

An unrecorded rationale becomes an open question for maintainers.
[Conventions](../conventions.md) gives the rules for sources of intent, test
evidence and issue citations.

## Status values

| Status | Meaning |
|---|---|
| Reconstructed | Derived from code, comments, changelogs and the public tracker after the fact, and not yet confirmed by a maintainer. |
| Accepted | Confirmed by a maintainer as the decision in force. |
| Superseded | Replaced by a later record, which it names. |

## References

- [Architecture decision records](../references.md#architecture-decision-records)
- [Conventions](../conventions.md)
