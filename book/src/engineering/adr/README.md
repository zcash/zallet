# Architecture decision records

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page lists the
[architecture decision records](../glossary.md#architecture-decision-record) of
Zallet: one record per
design decision that shapes the code, with the context, the consequences and
the evidence for it. Every record is reconstructed from the repository and the
public tracker and awaits review by the maintainers. After reading a
record, an engineer can tell what was decided, which sources state why, and
what remains unknown.

## Terminology

This page relies on these glossary entries:
[chain backend](../glossary.md#chain-backend),
[launcher](../glossary.md#launcher),
[chain view](../glossary.md#chain-view),
[keystore](../glossary.md#keystore),
[age encryption](../glossary.md#age-encryption),
[sync gate](../glossary.md#sync-gate),
[OpenRPC](../glossary.md#openrpc),
[wallet account](../glossary.md#wallet-account),
[partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction),
[Sprout pool](../glossary.md#sprout-pool),
[lockstep](../glossary.md#lockstep).

## Index

| Number | Title | Status | Explains |
|---|---|---|---|
| [0001](0001-backend-per-workspace.md) | One Cargo workspace per chain backend, behind a launcher | Reconstructed | [Building blocks](../architecture/building-blocks.md), [Startup and supervision](../architecture/startup-and-supervision.md), [Dependencies](../architecture/dependencies.md) |
| [0002](0002-chain-snapshot-seam.md) | The `Chain` and `ChainView` traits are the only seam to the node | Reconstructed | [The chain interface](../architecture/chain-interface.md), [Building blocks](../architecture/building-blocks.md) |
| [0003](0003-age-encrypted-keys-in-wallet-database.md) | Key material in the [wallet database](../glossary.md#wallet-database) under age encryption | Reconstructed | [The keystore](../architecture/keystore.md), [Data model](../architecture/data-model.md), [Context and deployment](../architecture/context.md) |
| [0004](0004-two-region-sync-and-sync-gate.md) | Two-region sync and the sync gate | Reconstructed | [The sync engine](../architecture/sync-engine.md), [The JSON-RPC interface](../architecture/json-rpc.md), [Operations and diagnosis](../architecture/operations-and-diagnosis.md) |
| [0005](0005-rustdoc-single-source-rpc-reference.md) | Rustdoc is the single source of the JSON-RPC reference | Reconstructed | [The JSON-RPC interface](../architecture/json-rpc.md), [Building blocks](../architecture/building-blocks.md) |
| [0006](0006-accounts-by-uuid.md) | Accounts are identified by UUID | Reconstructed | [Data model](../architecture/data-model.md), [The JSON-RPC interface](../architecture/json-rpc.md), [The keystore](../architecture/keystore.md) |
| [0007](0007-pczt-instead-of-raw-transactions.md) | Partially created transactions in place of raw-transaction methods | Reconstructed | [Transaction construction](../architecture/transaction-construction.md), [The JSON-RPC interface](../architecture/json-rpc.md), [End-to-end traces](../architecture/end-to-end-traces.md) |
| [0008](0008-no-sprout.md) | No Sprout support | Reconstructed | [Protocol overview](../protocol/overview.md), [Context and deployment](../architecture/context.md), [Importing from zcashd](../architecture/zcashd-migration.md) |
| [0009](0009-remove-embedded-indexer.md) | The embedded indexer is removed; the [Zebra](../glossary.md#zebra) backend reads the node's state | Reconstructed | [The chain interface](../architecture/chain-interface.md), [Context and deployment](../architecture/context.md), [Building blocks](../architecture/building-blocks.md) |
| [0010](0010-stack-tests-in-integration-tests.md) | Stack-level tests live in the integration-tests repository | Reconstructed | [Cross-cutting concerns](../architecture/crosscutting.md), [Working on Zallet](../working-on-zallet.md) |
| [0011](0011-librustzcash-lockstep.md) | The wallet crates resolve identically in every lockfile | Reconstructed | [Dependencies](../architecture/dependencies.md), [Building blocks](../architecture/building-blocks.md), [Working on Zallet](../working-on-zallet.md) |
| [0012](0012-single-release-version.md) | All shipped packages carry one version | Reconstructed | [Dependencies](../architecture/dependencies.md), [Building blocks](../architecture/building-blocks.md) |
| [0013](0013-changelogs-by-audience.md) | Three changelogs, one per audience | Reconstructed | [Dependencies](../architecture/dependencies.md), [The chain interface](../architecture/chain-interface.md), [Working on Zallet](../working-on-zallet.md) |

## Format

Each record follows the format of
[Nygard](../references.md#architecture-decision-records), with three added
sections: alternatives visible in the record, evidence, and open questions
for maintainers.

| Section | Content |
|---|---|
| Title | The decision, stated as a fact. |
| Status | The status and the baseline commit. |
| Context | The situation and the forces, as the sources state them. |
| Decision | What the code and the project rules do at the baseline. |
| Consequences | Positive, negative and neutral effects, each derived from the source and cited. They describe; they do not argue for the decision. |
| Alternatives visible in the record | Only alternatives that a code comment, a changelog, an issue, a pull request or the book mentions. |
| Evidence | The citations behind the record: code, changelogs, commits, issues and pull requests. |
| Open questions for maintainers | What the sources do not settle, including every rationale that is not recorded. |

The rules every record follows, and against which it is reviewed:

1. A motive is stated only when a source states it, and the record quotes or
   cites that source. Where no source states one, the record says "The
   rationale is not recorded" and lists the question for the maintainers.
2. A documented motive is kept distinct from an observed consequence and from
   an inference. A consequence that follows from the code but that no test
   asserts is marked as derived from the source.
3. Issues and pull requests are cited with their state on the date they were
   read.

## Status values

| Status | Meaning |
|---|---|
| Reconstructed | Derived from code, comments, changelogs and the public tracker after the fact, and not yet confirmed by a maintainer. |
| Accepted | Confirmed by a maintainer as the decision in force. |
| Superseded | Replaced by a later record, which it names. |

Every record at the baseline is Reconstructed. A record whose evidence has
been re-derived from the source by an independent review says so under its
status line, with the date; that review does not change the status, which
records whether a maintainer has accepted the record.

## References

- [Architecture decision records](../references.md#architecture-decision-records)
- [arc42](../references.md#arc42), section 9
- [Conventions](../conventions.md)
