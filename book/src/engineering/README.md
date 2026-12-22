# Zallet engineering guide

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

This guide describes how Zallet is built, how it behaves, and how it differs
from the zcashd wallet that it replaces. It is written for an experienced
engineer who knows the Zcash protocol, cryptography, wallets and Rust, and who
knows nothing about Zallet.

The guide is based on source inspection at the
[pinned revisions](references.md#revisions); a behaviour is described as
observed only under the [evidence convention](conventions.md#style).

Installation and operation are covered by the [user guide](../guide/setup.md)
and [Operating Zallet](../operations/README.md). Zallet is in beta; the
[introduction to this book](../README.md) states what that means for its
interfaces and its database.

## A full-node wallet

zcashd combined the node and the wallet in one process. Zallet is the wallet
only. It reads chain data from a zebrad on the same host, through a
[chain backend](glossary.md#chain-backend), and accepts the chain that zebrad
reports.

[Context and deployment](architecture/context.md#external-actors-and-interfaces)
shows the actors and systems around it.

## Where to start

| Task | Pages |
|---|---|
| Learn the structure | [Context and deployment](architecture/context.md), [Building blocks](architecture/building-blocks.md), [Startup and supervision](architecture/startup-and-supervision.md) |
| Follow a note, a payment, a reorganization or a restart through the code | [End-to-end traces](architecture/end-to-end-traces.md) |
| Change scanning or chain access | [The chain interface](architecture/chain-interface.md), [The sync engine](architecture/sync-engine.md), [Data model](architecture/data-model.md) |
| Change a method or a spend path | [The JSON-RPC interface](architecture/json-rpc.md), [Transaction construction](architecture/transaction-construction.md), [The keystore](architecture/keystore.md) |
| Find what replaces a zcashd method, option, record or behaviour | [Comparison with the zcashd wallet](zcashd-gap/README.md) |
| Find the Zallet code that implements a protocol rule | [Protocol references](protocol-references.md) |
| Diagnose a running wallet | [Operations and diagnosis](architecture/operations-and-diagnosis.md) |
| Build, test and submit a change | [Working on Zallet](working-on-zallet.md) |

## Pages

The identifiers are the prefixes of the figure numbers.
[Conventions](conventions.md#page-template) defines the values of a page's
status line, and the [record index](adr/README.md#status-values) those of a
decision record. A page that the table above introduces has no description here.

### Architecture

- `A1` [Context and deployment](architecture/context.md)
- `A2` [Building blocks](architecture/building-blocks.md)
- `A3` [Startup and supervision](architecture/startup-and-supervision.md)
- `A4` [End-to-end traces](architecture/end-to-end-traces.md)
- `A5` [The chain interface](architecture/chain-interface.md)
- `A6` [The sync engine](architecture/sync-engine.md)
- `A7` [Data model](architecture/data-model.md)
- `A8` [The keystore](architecture/keystore.md)
- `A9` [The JSON-RPC interface](architecture/json-rpc.md)
- `A10` [Transaction construction](architecture/transaction-construction.md)
- `A11` [Commands and configuration](architecture/cli-and-config.md): every
  command, every configuration section, the data directory, localization.
- `A12` [Importing from zcashd](architecture/zcashd-migration.md): the
  configuration and wallet importers, stage by stage.
- `A13` [Cross-cutting concerns](architecture/crosscutting.md): errors,
  logging, secrets, concurrency rules, testing, trust boundaries.
- `A14` [Operations and diagnosis](architecture/operations-and-diagnosis.md)
- `A15` [Dependencies](architecture/dependencies.md): each ecosystem crate with
  its pinned version and users; the [lockstep](glossary.md#lockstep) rule.

### Comparison with the zcashd wallet

- `G1` [Comparison with the zcashd wallet](zcashd-gap/README.md)
- `G2` [The zcashd wallet](zcashd-gap/wallet-architecture.md): its structure, as
  the baseline.
- `G3` [JSON-RPC methods](zcashd-gap/rpc.md): every wallet-relevant zcashd
  method, to parameter and field level.
- `G4` [Storage and keys](zcashd-gap/storage-and-keys.md): every zcashd wallet
  store, record and key type.
- `G5` [Behaviour](zcashd-gap/behaviour.md): change, confirmations, selection,
  fees, rescan, reorganization, notifications.
- `G6` [Configuration options](zcashd-gap/config-options.md): each zcashd wallet
  option, with its Zallet key and runtime consumer.

### Decisions, practice and lookup

- [Architecture decision records](adr/README.md): records `0001` to `0013`, the
  reconstructed reasons for the principal design choices.
- [Working on Zallet](working-on-zallet.md)
- [Protocol references](protocol-references.md)
- [Glossary](glossary.md): terms that Zallet or the zcashd wallet coins or uses
  in a sense of its own.
- [Conventions](conventions.md): page template, style, citation formats,
  diagram notations.
- [References](references.md): specifications, crates and software, with pinned
  revisions.
