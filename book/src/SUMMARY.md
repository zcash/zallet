# Summary

[Introduction](README.md)

# User guide

- [Platform support](guide/platform-support.md)
- [Installation](guide/installation/README.md)
  - [Debian packages](guide/installation/debian.md)
  - [Docker](guide/installation/docker.md)
- [Wallet setup](guide/setup.md)
- [Sending your first transaction](guide/first-wallet.md)
- [Backup and restore](guide/backup.md)

# Concepts

- [Accounts and keys](concepts/accounts.md)
- [Wallet encryption](concepts/encryption.md)
- [Notes, confirmations, and fees](concepts/notes.md)
- [Asynchronous operations](concepts/async-operations.md)
- [The legacy transparent pool](concepts/legacy-pool.md)

# Reference guide

- [Configuration](config/README.md)
- [Command-line tool](cli/README.md)
  - [start](cli/start.md)
  - [example-config](cli/example-config.md)
  - [migrate-zcash-conf](cli/migrate-zcash-conf.md)
  - [migrate-zcashd-wallet](cli/migrate-zcashd-wallet.md)
  - [generate-encryption-identity](cli/generate-encryption-identity.md)
  - [init-wallet-encryption](cli/init-wallet-encryption.md)
  - [generate-mnemonic](cli/generate-mnemonic.md)
  - [import-mnemonic](cli/import-mnemonic.md)
  - [export-mnemonic](cli/export-mnemonic.md)
  - [confirm-backup](cli/confirm-backup.md)
  - [backup](cli/backup.md)
  - [import-address](cli/import-address.md)
  - [add-rpc-user](cli/add-rpc-user.md)
  - [rpc](cli/rpc.md)
  - [repair](cli/repair/README.md)
    - [truncate-wallet](cli/repair/truncate-wallet.md)
    - [check-witnesses](cli/repair/check-witnesses.md)
- [JSON-RPC methods](rpc/README.md)
- [Migrating from `zcashd`](zcashd/README.md)
  - [JSON-RPC method status](zcashd/rpc_status.md)
  - [JSON-RPC altered semantics](zcashd/json_rpc.md)

# Troubleshooting

- [Troubleshooting](troubleshooting.md)

# Operations

- [Operating Zallet](operations/README.md)

# Security

- [Threat model](security/threat-model.md)
- [Supply Chain Security (SLSA)](slsa/slsa.md)

# Engineering guide

- [Introduction](engineering/README.md)
- [Protocol](engineering/protocol/overview.md)
  - [Keys and addresses](engineering/protocol/keys-and-addresses.md)
  - [Notes, nullifiers and commitment trees](engineering/protocol/notes-and-trees.md)
  - [Transactions](engineering/protocol/transactions.md)
  - [Fees and wallet policy](engineering/protocol/fees-and-policy.md)
  - [Network upgrades](engineering/protocol/network-upgrades.md)
  - [The transparent pool](engineering/protocol/transparent.md)
- [Architecture](engineering/architecture/context.md)
  - [Building blocks](engineering/architecture/building-blocks.md)
  - [Startup and supervision](engineering/architecture/startup-and-supervision.md)
  - [End-to-end traces](engineering/architecture/end-to-end-traces.md)
  - [The chain interface](engineering/architecture/chain-interface.md)
  - [The sync engine](engineering/architecture/sync-engine.md)
  - [Data model](engineering/architecture/data-model.md)
  - [The keystore](engineering/architecture/keystore.md)
  - [The JSON-RPC interface](engineering/architecture/json-rpc.md)
  - [Transaction construction](engineering/architecture/transaction-construction.md)
  - [Commands and configuration](engineering/architecture/cli-and-config.md)
  - [Importing from zcashd](engineering/architecture/zcashd-migration.md)
  - [Cross-cutting concerns](engineering/architecture/crosscutting.md)
  - [Operations and diagnosis](engineering/architecture/operations-and-diagnosis.md)
  - [Dependencies](engineering/architecture/dependencies.md)
- [Comparison with the zcashd wallet](engineering/zcashd-gap/README.md)
  - [The zcashd wallet](engineering/zcashd-gap/wallet-architecture.md)
  - [JSON-RPC methods](engineering/zcashd-gap/rpc.md)
  - [Storage and keys](engineering/zcashd-gap/storage-and-keys.md)
  - [Behaviour](engineering/zcashd-gap/behaviour.md)
  - [Configuration options](engineering/zcashd-gap/config-options.md)
- [Architecture decision records](engineering/adr/README.md)
  - [ADR 0001. One workspace per chain backend](engineering/adr/0001-backend-per-workspace.md)
  - [ADR 0002. The chain snapshot seam](engineering/adr/0002-chain-snapshot-seam.md)
  - [ADR 0003. Keys in the wallet database under age](engineering/adr/0003-age-encrypted-keys-in-wallet-database.md)
  - [ADR 0004. Two-region sync and the sync gate](engineering/adr/0004-two-region-sync-and-sync-gate.md)
  - [ADR 0005. Rustdoc as the RPC reference source](engineering/adr/0005-rustdoc-single-source-rpc-reference.md)
  - [ADR 0006. Accounts identified by UUID](engineering/adr/0006-accounts-by-uuid.md)
  - [ADR 0007. PCZT methods instead of raw transactions](engineering/adr/0007-pczt-instead-of-raw-transactions.md)
  - [ADR 0008. No Sprout support](engineering/adr/0008-no-sprout.md)
  - [ADR 0009. Removal of the embedded indexer](engineering/adr/0009-remove-embedded-indexer.md)
  - [ADR 0010. Stack tests in integration-tests](engineering/adr/0010-stack-tests-in-integration-tests.md)
  - [ADR 0011. Wallet crate lockstep](engineering/adr/0011-librustzcash-lockstep.md)
  - [ADR 0012. One release version](engineering/adr/0012-single-release-version.md)
  - [ADR 0013. Changelogs by audience](engineering/adr/0013-changelogs-by-audience.md)
- [Working on Zallet](engineering/working-on-zallet.md)
- [Glossary](engineering/glossary.md)
- [Conventions](engineering/conventions.md)
- [References](engineering/references.md)
