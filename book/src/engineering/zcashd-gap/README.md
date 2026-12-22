# Method and summary

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Scope and baselines

The comparison covers the zcashd wallet: its JSON-RPC
methods, the node methods that read or change wallet state, the stores and
[record types](../glossary.md#record-type) of
`wallet.dat`, the options that affect the wallet,
and the wallet behaviour that has no method, option or record of its own.

| Side | Revision | Build and configuration compared |
|---|---|---|
| zcashd | `558f686599586f55def3db86955d74d3be44605e`, the end-of-life merge (version 6.20.0) | Built with `ENABLE_WALLET`, wallet enabled, default options unless a row says otherwise |
| Zallet | `60175376b95cbab0cb833b6d3258b236aba390c8`, four commits after release `v0.1.0-beta.5` | The [wallet build](../glossary.md#wallet-build) with default features, the Zebra backend, Mainnet, unless a row names the [merchant terminal build](../glossary.md#merchant-terminal-build), a feature or another network |
| Dependencies | The versions in the Zallet lockfiles, for example `zebra-rpc 25.0.0`, `zcash_client_sqlite 0.24.0`, `zewif-zcashd 0.1.0-rc.9` | As pinned |
| Issue tracker | `zcash/zallet`, read with `gh` on 2026-12-17; the issues that the changes since `v0.1.0-beta.5` concern, and those that the [blocking rows](#what-blocks-a-migration) cite, again on 2026-12-21 | State on those dates |

On Mainnet, zcashd at the baseline shuts itself down when its chain reaches
height 3,417,100, and again whenever it starts at or above that height
([`zcashd` `src/deprecation.h` § `DEPRECATION_HEIGHT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/deprecation.h#L22);
[`zcashd` `src/deprecation.cpp` § `EnforceNodeDeprecation`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/deprecation.cpp#L42)).

The classifications are derived from source at the two pinned revisions
([Conventions](../conventions.md); [stack-level tests](../architecture/crosscutting.md#testing-strategy)
are in another repository).

Out of scope:

- node behaviour that does not reach the wallet: consensus, block validation,
  peer-to-peer networking, mempool policy, block and chain methods with no
  wallet branch (the node side is described on the
  [chain interface page](../architecture/chain-interface.md));
- performance, resource use and scaling;
- the source of the `zebrad` binary crate, which is not among the pinned
  sources: a node-owned row that says "provider not established" may or may
  not have a provider there.

## Method

### Independent inventories joined on stable keys

Each detailed page builds two inventories independently, one from the zcashd
source and one from the Zallet source, and joins them on a stable key. One
zcashd item can map to several Zallet items, and several zcashd items to one.

| Inventory | Stable key | zcashd starting point | Zallet starting point | Page |
|---|---|---|---|---|
| RPC methods | `rpc/<name>`, `rpc/<name>/param/<p>`, `rpc/<name>/field/<f>` | `RegisterWalletRPCCommands` (68 table entries) and wallet-dependent methods of `RegisterAllCoreRPCCommands` | The 45 methods of the generated [RPC reference](../../rpc/methods.md) | [JSON-RPC methods](rpc.md#method-and-scope) |
| Wallet records | `record/<type>` | The `ReadKeyValue` dispatch and every write path of `walletdb.cpp` | The importer, the [keystore](../glossary.md#keystore) tables and the wallet database | [Storage and keys](storage-and-keys.md#method) |
| Behaviours | `behaviour/<area>/<name>` | Every [validation interface](../glossary.md#validation-interface) override, wallet thread, initialization step and use of `pwalletMain`, followed to an observable consequence | The same scenario in the [sync engine](../glossary.md#sync-engine), the send path and the keystore | [Behaviour](behaviour.md#method) |
| Options | `option/<name>` | Every option declaration and argument read in the whole tree, filtered to those that affect the wallet | `migrate-zcash-conf`, `ZalletConfig` and the run-time reader of each key | [Configuration options](config-options.md#method) |

The [zcashd wallet page](wallet-architecture.md) carries no classification. It
describes the zcashd side that the other pages refer to, and compares nine
responsibilities structurally.

### Behaviour classes

Classification is made at the leaf (a parameter, a result field, an error
condition, an option, a record) and rolled up to the item. An item is
Equivalent only if every leaf is. Altered and Partial are flags and can both
apply; the counts below file such a row under its first class.

| Class | Definition |
|---|---|
| Equivalent | Zallet provides the item and no leaf differs within the stated scope. |
| Altered | Zallet provides the item and at least one leaf is changed, missing or added. |
| Partial | Zallet provides the item and at least one leaf is a placeholder, an ignored parameter or an option accepted with no effect. |
| Replaced | Zallet provides the capability through another method, command, key or mechanism. |
| Absent | The zcashd wallet provided the capability, or the zcashd node provided it to serve wallet users about their own transactions (for example `txexpirynotify`), and neither Zallet, a `zallet` command, nor a named node provider supplies it; the search terms are recorded. |
| Zallet-only | Zallet provides an item with no zcashd counterpart. |
| Node-owned | A node capability, never the wallet's, with a named provider in the pinned Zebra crates or with "provider not established". An option that served wallet users about their own transactions, such as `txexpirynotify`, is Absent instead. |
| Unverified | A leaf could not be established; the row states what is missing. No row at the baseline has this class. |

### Intent classes

Every intent cell holds exactly one of the four classes, optionally followed by
its evidence.

| Class | Definition |
|---|---|
| Planned | An open issue asks for the missing item or leaves, and a maintainer has accepted it: filed it as work, put it in a milestone or a release label, assigned it, or accepted it in a comment. An issue closed as completed also gives Planned: "Planned (delivered: #N closed as completed)" when the delivered capability exists at the baseline in a form that differs from zcashd and no further work is tracked, and "Planned (delivered after the baseline: #N)" when it shipped later. |
| Deliberately dropped | An issue closed as not planned, a maintainer comment that decides against the zcashd form (including the comment that closes an issue as completed), a source comment, a warning text, or an operator page ("Not planned", "Omitted") states that the zcashd form is not kept, and no open issue contradicts the statement. |
| Undecided | An open issue that no maintainer has decided, an open issue that itself leaves the outcome open, or an operator-page statement contradicted by an open issue; the row cites both sources. |
| Unknown | Nothing was found in the tracker, the operator pages or the source comments. |

Intent uses the [operator pages](../../zcashd/README.md), source comments,
warnings and issue records at the dates in the
[baseline table](#scope-and-baselines).

### Integrator severity

Severity is a property of the capability for a zcashd user who moves to
Zallet, so the same capability carries the same severity on every page.

| Severity | Definition |
|---|---|
| Blocks migration | An existing zcashd deployment that depends on the capability cannot move to Zallet at the baseline without losing access to funds, losing keys, or losing a function that has no replacement inside or outside Zallet. |
| Needs a client change | A replacement exists (another method, the node, a `zallet` command, a configuration key), and the client or the operator has to change to use it. |
| Informational | No action follows for a typical integrator. |

A row may be less severe than its capability only when it covers a narrower
leaf, for example an option that tunes a capability classified elsewhere; the
row then says "capability: see" and links the row that carries the
capability. A correctable configuration refusal is classified as needing an
operator change.

### Migration outcome columns

The [storage and keys page](storage-and-keys.md#method) splits the outcome of
the [zcashd wallet migration](../glossary.md#zcashd-wallet-migration) for each
record into six columns, so that a record can be preserved and still be
unusable.

## Summary matrix

Every count below was recomputed from the tables of the detailed pages. A row
is counted once, by the first class in its Behaviour cell.

### Behaviour

| Inventory | Rows | Equivalent | Altered | Partial | Replaced | Absent | Zallet-only | Node-owned | Unverified |
|---|---|---|---|---|---|---|---|---|---|
| [RPC methods](rpc.md#method-table) | 84 | 0 | 31 | 0 | 23 | 24 | 14 (not in the 84) | 6 | 0 |
| [Wallet records](storage-and-keys.md#record-types) | 39 | 0 | 6 | 9 | 12 | 12 | 0 | 0 | 0 |
| [Behaviours](behaviour.md) | 60 | 2 | 29 | 3 | 13 | 10 | 1 | 2 | 0 |
| [Options](config-options.md#option-table) | 131 | 0 | 11 | 4 | 19 | 39 | 0 | 58 | 0 |

To interpret the counts:

- Three of the 31 Altered methods also carry the Partial flag:
  `getwalletinfo`, `z_listunspent` and `z_getnotescount`. The 14 Zallet-only
  methods are outside the 84.
- The 55 options of the
  [compact table](config-options.md#options-outside-the-wallet) are outside the
  131; all are Node-owned, of Unknown intent and Informational.
- Seven stores and fourteen key types are classified separately, under
  [Stores](storage-and-keys.md#stores) and
  [Key types](storage-and-keys.md#key-types).

### Intent

| Inventory | Planned | Deliberately dropped | Undecided | Unknown |
|---|---|---|---|---|
| [RPC methods](rpc.md#method-table) | 20 | 36 | 3 | 25 |
| [Wallet records](storage-and-keys.md#record-types) | 10 | 8 | 3 | 18 |
| [Behaviours](behaviour.md) | 15 | 4 | 2 | 39 |
| [Options](config-options.md#option-table) | 6 | 28 | 12 | 85 |

Planned includes the rows whose issue was closed as completed and whose
capability Zallet provides in another form at the baseline.

### Severity

| Inventory | Blocks migration | Needs a client change | Informational |
|---|---|---|---|
| [RPC methods](rpc.md#method-table) | 11 | 58 | 15 |
| [Wallet records](storage-and-keys.md#record-types) | 9 | 8 | 22 |
| [Behaviours](behaviour.md) | 1 | 29 | 30 |
| [Options](config-options.md#option-table) | 0 | 38 | 93 |

Across the four inventories, 21 rows block a migration.

## What blocks a migration

The rows follow the order of the detailed pages. Issue states are those of
2026-12-21.

| Key | Statement | Tracking |
|---|---|---|
| [`rpc/listaddressgroupings`](rpc.md#rpc-listaddressgroupings) | No method or command reports address groupings inferred from co-spent inputs and change. | [zcash/zallet#59](https://github.com/zcash/zallet/issues/59) (closed as not planned) |
| [`rpc/listlockunspent`](rpc.md#rpc-listlockunspent) | No method lists locked outputs. | [zcash/zallet#60](https://github.com/zcash/zallet/issues/60) (open) |
| [`rpc/lockunspent`](rpc.md#rpc-lockunspent) | No method locks or unlocks an output. | [zcash/zallet#65](https://github.com/zcash/zallet/issues/65) (open) |
| [`rpc/dumpprivkey`](rpc.md#rpc-dumpprivkey) | No method exports a standalone transparent private key; `z_exportkey` exports standalone Sapling keys only, and mnemonic-derived keys can be re-derived from the phrase that `zallet export-mnemonic` writes. | [zcash/zallet#50](https://github.com/zcash/zallet/issues/50) (open; the status page says "Not planned") |
| [`rpc/importprivkey`](rpc.md#rpc-importprivkey) | No method imports a transparent private key; only `zallet migrate-zcashd-wallet` imports such keys from a `wallet.dat`. | [zcash/zallet#57](https://github.com/zcash/zallet/issues/57) (open) |
| [`rpc/z_importkey`](rpc.md#rpc-z_importkey) | The key is stored. If it matches no existing account, its funds cannot be spent through Zallet, because the account created for it has no seed derivation; an existing account keeps its derivation and purpose (derived from source). Sprout keys are refused. | [zcash/zallet#582](https://github.com/zcash/zallet/issues/582) (open) |
| [`rpc/importwallet`](rpc.md#rpc-importwallet) | No replacement reads a text dump; with the original `wallet.dat`, `zallet migrate-zcashd-wallet` is the route, and its skipped-key report has to be checked. | [zcash/zallet#81](https://github.com/zcash/zallet/issues/81) (closed as completed; a maintainer comment decides for a command) |
| [`rpc/z_importwallet`](rpc.md#rpc-z_importwallet) | As `rpc/importwallet`; `z_importkey` per Sapling key stores the key, but no Zallet method spends from an account that it creates, and transparent and Sprout keys of the dump have no RPC import. | [zcash/zallet#81](https://github.com/zcash/zallet/issues/81) (closed as completed; a maintainer comment decides for a command) |
| [`rpc/createmultisig`](rpc.md#rpc-createmultisig) | Neither Zallet nor the pinned Zebra crates create a multisignature address. | [zcash/zallet#91](https://github.com/zcash/zallet/issues/91) (open) |
| [`rpc/z_setmigration`](rpc.md#rpc-z_setmigration) | Zallet holds no Sprout notes; a wallet with Sprout funds moves them out of Sprout with zcashd before switching. | None; the status page says "Omitted" |
| [`rpc/z_getmigrationstatus`](rpc.md#rpc-z_getmigrationstatus) | The unmigrated Sprout value and the migration transactions are not reported; see `rpc/z_setmigration`. | None; the status page says "Omitted" |
| [`record/key`](storage-and-keys.md#record-key) | A transparent key with an uncompressed public key is stored but its address is not registered; the import reports `PartialImport` after committing, unless `--allow-partial-import` is given. A plaintext key without its checksum fails the migration. A plaintext key whose secret the converter cannot extract is dropped with a warning that `PartialImport` does not report. | [zcash/zallet#862](https://github.com/zcash/zallet/issues/862) (open, no maintainer response) |
| [`record/ckey`](storage-and-keys.md#record-ckey) | As `record/key`, for an encrypted key. | [zcash/zallet#862](https://github.com/zcash/zallet/issues/862) (open, no maintainer response) |
| [`record/wkey`](storage-and-keys.md#record-wkey) | As `record/key`, without the checksum condition; the comment and the timestamps are dropped. zcashd at the baseline reads the record and creates none; wallet recovery (`-salvagewallet`) copies existing ones. | [zcash/zallet#862](https://github.com/zcash/zallet/issues/862) (open, no maintainer response) |
| [`record/cscript`](storage-and-keys.md#record-cscript) | Redeem scripts other than standard multisignature scripts, including ones zcashd could sign for, are counted and dropped; their P2SH funds are not reachable from Zallet. An imported multisignature script cannot be spent from if the builder reaches an uncompressed member key before the threshold. | None; the operator book drops non-multisignature scripts deliberately |
| [`record/zkey`](storage-and-keys.md#record-zkey) | A Sprout spending key is counted and not imported; its funds are unreachable from Zallet. | None; Sprout is deliberately unsupported |
| [`record/czkey`](storage-and-keys.md#record-czkey) | An encrypted Sprout key makes the parser refuse the wallet, so the migration fails. | None; Sprout is deliberately unsupported |
| [`record/vkey`](storage-and-keys.md#record-vkey) | A Sprout viewing key is discarded without a message; `z_importviewingkey` accepts Sapling viewing keys only. | None; Sprout is deliberately unsupported |
| [`record/sapzkey`](storage-and-keys.md#record-sapzkey) | Each [uncovered](../glossary.md#uncovered-sapling-key) Sapling spending key becomes a separate account; its funds are detected, but Zallet can spend them only if a stored mnemonic derives the key at an account-level path (derived from source). | [zcash/zallet#582](https://github.com/zcash/zallet/issues/582) (open) |
| [`record/csapzkey`](storage-and-keys.md#record-csapzkey) | As `record/sapzkey`, for an encrypted key. | [zcash/zallet#582](https://github.com/zcash/zallet/issues/582) (open) |
| [`behaviour/lock/in-memory`](behaviour.md#output-locking) | No method sets or releases a lock, and the send path requests no lock for its proposal. | [zcash/zallet#65](https://github.com/zcash/zallet/issues/65) (open) |

Of the 21 blockers, 12 cite open issues, three cite closed issues, and six cite
no issue. No option blocks a migration.

## What an integrator must change

The conditions and the evidence are in the linked rows.

| Category | Change | Detail |
|---|---|---|
| Account identification | Identify accounts by `account_uuid` instead of by number, and pass `account_name` to `z_getnewaccount`. In a migrated wallet each [uncovered Sapling key](../glossary.md#uncovered-sapling-key) has an account of its own. | [`z_getnewaccount`](rpc.md#z_getnewaccount), [`z_listaccounts`](rpc.md#z_listaccounts), [`z_getaddressforaccount`](rpc.md#z_getaddressforaccount), [`z_listunspent`](rpc.md#z_listunspent), [migrated Sapling keys](storage-and-keys.md#sapling) |
| Addresses | Replace `getnewaddress` and `z_getnewaddress` with an account and `z_getaddressforaccount`, which can require a [backup confirmation](../glossary.md#backup-confirmation). | [`getnewaddress`](rpc.md#rpc-getnewaddress), [`listaddresses`](rpc.md#listaddresses), [`validateaddress`](rpc.md#validateaddress), [address generation](behaviour.md#address-generation-and-change), [backup requirement](behaviour.md#backup-requirement) |
| Sending and operations | Replace `sendtoaddress` and `sendmany` with `z_sendmany`, whose result comes from `z_getoperationstatus` or `z_getoperationresult`, or with the synchronous `z_sendfromaccount`. `z_mergetoaddress` has no counterpart. | [`sendtoaddress`](rpc.md#rpc-sendtoaddress), [`z_sendmany`](rpc.md#z_sendmany), [`z_getoperationstatus`](rpc.md#z_getoperationstatus), [send path](behaviour.md#the-send-path-compared), [asynchronous operations](behaviour.md#asynchronous-operations), [`z_mergetoaddress`](rpc.md#rpc-z_mergetoaddress) |
| Gating and availability | Wait for the wallet instead of the node: the [sync gate](../glossary.md#sync-gate) replaces initial block download and [safe mode](../glossary.md#safe-mode) as the condition for nine methods. | [gating](rpc.md#gating), [gating behaviour](behaviour.md#gating-during-initial-block-download-warm-up-and-safe-mode), [`getwalletstatus`](rpc.md#methods-zallet-adds) |
| Balances and confirmations | Read balances per account: replace `getbalance` and the balance fields of `getwalletinfo` with `z_getbalanceforaccount` and `z_getbalances`. | [`getbalance`](rpc.md#rpc-getbalance), [`getwalletinfo`](rpc.md#getwalletinfo), [`z_getbalanceforaccount`](rpc.md#z_getbalanceforaccount), [confirmations](behaviour.md#confirmations-and-anchor-depth), [conflicts](behaviour.md#conflicts-and-replaced-transactions) |
| Transaction history | Replace `listtransactions` and `listsinceblock` with the experimental `z_listtransactions`, and `gettransaction` with `z_viewtransaction`. | [`listtransactions`](rpc.md#rpc-listtransactions), [`listsinceblock`](rpc.md#rpc-listsinceblock), [`gettransaction`](rpc.md#rpc-gettransaction), [`z_viewtransaction`](rpc.md#z_viewtransaction), [ordering and timestamps](behaviour.md#ordering-and-timestamps) |
| Stuck and rejected transactions | Resubmit through the node: Zallet neither rebroadcasts nor abandons a rejected transaction, which holds its inputs until it expires. | [spent outputs](behaviour.md#conflicts-and-replaced-transactions), [rebroadcast](behaviour.md#rebroadcast), [expiry](behaviour.md#expiry-and-abandonment), [`resendwallettransactions`](rpc.md#rpc-resendwallettransactions) |
| Key import and export | Import a whole wallet with `zallet migrate-zcashd-wallet`; transparent key import and export over JSON-RPC are absent. Replace `addmultisigaddress` with `z_importaddress` and a client-built redeem script. | [keys import and export](rpc.md#keys-import-and-export), [`addmultisigaddress`](rpc.md#rpc-addmultisigaddress), [migrated Sapling keys](storage-and-keys.md#sapling), [rescan](behaviour.md#rescan), [key types](storage-and-keys.md#key-types) |
| Backup | Replace `backupwallet` with `zallet backup`, copy the [encryption identity file](../glossary.md#encryption-identity-file) separately, and confirm the phrase with `zallet confirm-backup`. | [`backupwallet`](rpc.md#rpc-backupwallet), [backup](storage-and-keys.md#backup) |
| Raw transactions | Replace `createrawtransaction`, `fundrawtransaction` and `signrawtransaction` with the `pczt_*` methods, and send `sendrawtransaction` to the node. | [raw transactions](rpc.md#raw-transactions-and-scripts) |
| Notifications | Poll wallet state: `walletnotify`, `blocknotify`, `txexpirynotify` and the ZeroMQ endpoints have no provider. | [notifications](behaviour.md#notifications), [notification options](config-options.md#notifications), [indexer streams](config-options.md#summary) |
| Configuration and endpoint | Write a `zallet.toml`, set `rpc.bind` to start the RPC server, and use the converted port. | [summary](config-options.md#summary), [`rpcbind`](config-options.md#option/rpcbind), [`rpcport`](config-options.md#option/rpcport), [`rescan`](config-options.md#option/rescan) |

## What Zallet adds

| Addition | Detail |
|---|---|
| Fourteen methods | [Methods Zallet adds](rpc.md#methods-zallet-adds) |
| Payments to TEX addresses | [TEX and unified address payments](behaviour.md#tex-and-unified-address-payments) |
| Encryption identity | [Stores](storage-and-keys.md#stores), [Encryption](storage-and-keys.md#encryption) |
| Several seeds per wallet | [Seeds and mnemonics](storage-and-keys.md#seeds-and-mnemonics) |
| Seventeen rows of configuration keys | [Zallet keys with no zcashd counterpart](config-options.md#zallet-keys-with-no-zcashd-counterpart) |
| Automatic recovery from a [tree divergence](../glossary.md#tree-divergence) | [Chain following](behaviour.md#chain-following-witnesses-and-reorganization-limits) |

## Reconciliation with the operator documentation

Each row is a proposal for maintainers. Line numbers identify operator text at
the baseline, and each correction links to its detailed evidence.

| # | Page and line | Current statement | What the source shows | Proposed text |
|---|---|---|---|---|
| 1 | [`zcashd/rpc_status.md`](../../zcashd/rpc_status.md) line 3 | "lists every wallet JSON-RPC method that `zcashd` provided" | Seven entries of the zcashd wallet table have no row: `fundrawtransaction`, `resendwallettransactions`, `walletpassphrase`, `walletlock`, `walletpassphrasechange`, `z_getpaymentdisclosure`, `z_validatepaymentdisclosure` ([method table](rpc.md#method-table)). | Add the seven rows. |
| 2 | `zcashd/rpc_status.md` lines 105–109 | `walletlock` and `walletpassphrase` "lived outside `zcashd`'s wallet category" | Both are in category `wallet` of the zcashd table ([`zcashd` `src/wallet/rpcwallet.cpp` § `walletlock`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L6019)). | Move both to the main table: `walletlock` "Implemented", `walletpassphrase` "Implemented (altered)". |
| 3 | `zcashd/rpc_status.md` lines 21–83 | No rows for node methods that read wallet state | `getinfo`, `z_validateaddress`, `createmultisig`, `signrawtransaction`, `sendrawtransaction`, `createrawtransaction`, `generate`, `setgenerate` and `getblocktemplate` read wallet state in zcashd or are replaced ([wallet-relevant methods](rpc.md#what-counts-as-wallet-relevant), [method table](rpc.md#method-table)). | Add a section "Node methods with wallet fields" that names the Zebra method or the Zallet replacement of each. |
| 4 | `zcashd/rpc_status.md` line 74 | `z_listreceivedbyaddress`: "Not yet implemented" | [zcash/zallet#84](https://github.com/zcash/zallet/issues/84) is closed as not planned (read 2026-12-17) ([row](rpc.md#rpc-z_listreceivedbyaddress)). | "Not planned". |
| 5 | `zcashd/rpc_status.md` line 25, line 28, line 48 | `dumpprivkey`, `getbalance`, `sendmany`: "Not planned" | The issues that ask for them, #50, #51 and #66, are open (read 2026-12-17) ([`dumpprivkey`](rpc.md#rpc-dumpprivkey), [`getbalance`](rpc.md#rpc-getbalance), [`sendmany`](rpc.md#rpc-sendmany)). | Close the issues, or change the status to "Not yet implemented". |
| 6 | `zcashd/rpc_status.md` line 8, with lines 51, 53, 54, 59, 64–66, 73, 75 and 80 | "Implemented" means "`zcashd`-compatible semantics"; given for ten methods | Each of `signmessage`, `z_converttex`, `z_exportkey`, `z_getbalanceforaccount`, `z_getnotescount`, `z_getoperationresult`, `z_getoperationstatus`, `z_listoperationids`, `z_listunifiedreceivers` and `z_shieldcoinbase` has at least one altered leaf; no shared method is Equivalent: [`walletlock`](rpc.md#walletlock) also differs, because Zallet cancels the pending [relock](../glossary.md#relock). | "Implemented (altered)", with a section per method on the altered-semantics page. |
| 7 | `zcashd/rpc_status.md` lines 105–109 | `validateaddress`, `verifymessage`, `help`, `stop`, `decoderawtransaction`, `decodescript` listed without changes | Each differs ([`validateaddress`](rpc.md#validateaddress), [`verifymessage`](rpc.md#verifymessage), [`help`](rpc.md#help), [`stop`](rpc.md#stop), [`decoderawtransaction`](rpc.md#decoderawtransaction), [`decodescript`](rpc.md#decodescript)); `help` is registered only in the wallet build. | List the differences, and the build condition of `help`. |
| 8 | `zcashd/rpc_status.md` line 35 | `importaddress`: "Use the `zallet import-address` CLI command" | The command exists only in the wallet build with the non-default feature `transparent-key-import` ([row](rpc.md#rpc-importaddress)). | Add "(requires the `transparent-key-import` feature)". |
| 9 | [`zcashd/json_rpc.md`](../../zcashd/json_rpc.md) lines 236–237 | `encryptwallet`: "wallet encryption was disabled …, so this method always failed" | The method works with `-experimentalfeatures` and `-developerencryptwallet` ([row](rpc.md#rpc-encryptwallet)). | "wallet encryption was disabled by default, behind experimental flags". |
| 10 | `zcashd/json_rpc.md` line 199, line 201 | `z_sendmany`: "New `txids` array field in response", and `broadcast` | The response is the operation ID; `txids` and `broadcast` belong to the operation's `result`. The page omits the rejected `LegacyCompat`, the unselected coinbase outputs, the errors at submission and the sync gate ([`z_sendmany`](rpc.md#z_sendmany)). | "Changes to the operation result", and list the omitted changes. |
| 11 | `zcashd/json_rpc.md` lines 125–126 | `getrawtransaction`: "`blockhash` must be `null` if set; single-block lookups are not currently supported" | The handler looks the transaction up by txid and returns `-5` unless the copy it found is in the named block; it does not search that block. The spent-index fields are absent and `ironwood` and `coinbase` are added ([`getrawtransaction`](rpc.md#getrawtransaction)). | "`blockhash` restricts the result to a transaction found in that block; the block itself is not searched"; list the field changes. |
| 12 | `zcashd/json_rpc.md` lines 39–44 | `z_getnewaccount`: parameter changes only | The response never has `account` and adds `account_uuid` ([`z_getnewaccount`](rpc.md#z_getnewaccount)). | Add "Changes to response: `account_uuid` added; `account` removed". |
| 13 | `zcashd/json_rpc.md` lines 46–76 | `z_getaddressforaccount` and `listaddresses` changes | Omitted: two of five `listaddresses` sources are produced, no `sprout`, empty `unified` groups; `z_getaddressforaccount` echoes `receiver_types` in request order, has no unlock check and returns other error codes ([`listaddresses`](rpc.md#listaddresses), [`z_getaddressforaccount`](rpc.md#z_getaddressforaccount)). | Add the omitted changes. |
| 14 | `zcashd/json_rpc.md` lines 88–90 | `z_exportviewingkey` and [legacy Sapling child accounts](../glossary.md#legacy-sapling-child-account): export of the extended full viewing key "is rejected for imported view-only accounts and legacy Sapling child accounts" | For a Sapling address with `ivk` false, every other account without a seed derivation, such as one created by `z_importkey`, is refused with `-4` too; a migrated account whose derivation names a [legacy seed](../glossary.md#legacy-seed) gives `-20`; a transparent address gives `-5` ([`z_exportviewingkey`](rpc.md#z_exportviewingkey)). | "is rejected for every account without an account-level derivation from a mnemonic phrase: imported viewing keys, `z_importkey` accounts, and accounts of migrated Sapling keys". |
| 15 | `zcashd/json_rpc.md` line 216, line 218, line 225, lines 247–250 | "To-be-implemented methods for working with PCZTs" | The six `pczt_*` methods are registered, and #99 is closed as completed (read 2026-12-17) ([methods Zallet adds](rpc.md#methods-zallet-adds)). | Name `pczt_create`, `pczt_sign` and `pczt_extract` as the replacements. |
| 16 | `zcashd/json_rpc.md` line 9 | No section for `z_shieldcoinbase`, `z_importkey`, `z_importviewingkey`, `z_getoperationstatus`, `z_getoperationresult` | Each is Altered ([`z_shieldcoinbase`](rpc.md#z_shieldcoinbase), [`z_importkey`](rpc.md#z_importkey)). | Add a section for each. |
| 17 | [`rpc/methods.md`](../../rpc/methods.md) line 440, line 456 | `operationid` "(array, optional) … If not provided, …" | The parameter is a non-optional vector; a positional call without it fails with `-32602`, and a named-parameter object without it with `-8` after the middleware rewrite (derived from the decoding; not run) ([`z_getoperationstatus`](rpc.md#z_getoperationstatus)). | Mark the parameter required, or make it optional in the handler. |
| 18 | `rpc/methods.md` lines 691–692 | `z_sendmany`: "When spending coinbase UTXOs, only shielded recipients are permitted" | `z_sendmany` never selects coinbase outputs ([`z_sendmany`](rpc.md#z_sendmany)). | "Coinbase outputs are never selected; use `z_shieldcoinbase`." |
| 19 | `rpc/methods.md` line 532 | `z_listaccounts`: "Returns the list of accounts created with `z_getnewaccount` or `z_recoveraccounts`." | Every account is listed, including those of imported keys ([`z_listaccounts`](rpc.md#z_listaccounts)). | "Returns every account in the wallet." |
| 20 | `rpc/methods.md` lines 59–64 | `listaddresses`: five sources | Two are produced: `imported_watchonly` and `mnemonic_seed` ([`listaddresses`](rpc.md#listaddresses)). | Document the two sources and `derived_transparent`. |
| 21 | `rpc/methods.md` line 508, line 528 | `startHeight`: "Only used when rescan is "yes" or "whenkeyisnew"" | A supplied height is range-checked whatever `rescan` is, and becomes the wallet birthday with `rescan="no"` ([`z_importviewingkey`](rpc.md#z_importviewingkey)). | "With `rescan="no"` the height becomes the account birthday." |
| 22 | `zcashd/rpc_status.md` line 34; `zcashd/json_rpc.md` lines 102–104 | `getwalletinfo` balance fields "are not populated" | The five balance fields are always emitted as `0` or `"0.00"`; `asOfHeight`, `paytxfee` and `legacy_seedfp` are absent ([`getwalletinfo`](rpc.md#getwalletinfo)). | "are always zero"; list the absent leaves. |
| 23 | `zcashd/rpc_status.md` line 67; `rpc/methods.md` lines 471–472 | `z_gettotalbalance`: "`include_watchonly = false` is not yet honored"; default false | An omitted or `false` `include_watchonly` is rejected with `-1` ([`z_gettotalbalance`](rpc.md#z_gettotalbalance)). | "`include_watchonly` must be `true`; any other value is rejected." |
| 24 | `zcashd/json_rpc.md` lines 157–161 | `outgoing` "is omitted" for outputs neither for nor funded by the wallet | The field is serialized as `null` ([`z_viewtransaction`](rpc.md#z_viewtransaction)). | "is `null`". |
| 25 | `zcashd/json_rpc.md` line 188 | `z_listunspent`: `memo` "is now omitted for transparent outputs" | Also omitted when the transaction is not fetched or the memo is unreadable; the page omits the ignored `include_watchonly`, the `addresses` rules, the `ironwood` pool and the removed `jsindex`, `jsoutindex` and `type` ([`z_listunspent`](rpc.md#z_listunspent)). | Add the omitted changes. |
| 26 | `rpc/methods.md` lines 599–603 | notes of a unified account are returned "irrespective of whether the provided address's diversifier corresponds" | The filter matches the exact receiver ([`z_listunspent`](rpc.md#z_listunspent)). | "Only notes received by exactly the given receiver are returned." |
| 27 | `rpc/methods.md` lines 424–425, lines 608–609 | "A 'future' height will fall back to the current height." | Neither handler nor the SQLite backend clamps the height: the target is the given height plus one, and a future height gives larger confirmation counts in `z_listunspent` (derived from source) ([`z_listunspent`](rpc.md#z_listunspent), [`z_getnotescount`](rpc.md#z_getnotescount)). | Remove the sentence, or clamp in the handlers. |
| 28 | `rpc/methods.md` line 826 | "Use the provided `accounts` … fields" | `accounts` is absent in the merchant terminal build ([`z_viewtransaction`](rpc.md#z_viewtransaction)). | Add "(`accounts` only in the wallet build)". |
| 29 | [`zcashd/README.md`](../../zcashd/README.md) lines 127–129; [`cli/migrate-zcashd-wallet.md`](../../cli/migrate-zcashd-wallet.md) lines 100–101 | "the migration imports every transaction from `wallet.dat` directly" | A transaction is stored if it is relevant to an imported account; comments, order position, receive time and note data are dropped ([`record/tx`](storage-and-keys.md#record-tx)). | "imports every transaction relevant to an imported account; comments and receive times are not kept". |
| 30 | `zcashd/README.md` lines 161–166; `cli/migrate-zcashd-wallet.md` lines 182–183 | Sprout spending keys are "logged with a count" | An encrypted Sprout key (`czkey`) makes the parser refuse the wallet, so the migration fails ([`record/czkey`](storage-and-keys.md#record-czkey)). | Add "A wallet with encrypted Sprout keys cannot be migrated." |
| 31 | `zcashd/README.md` lines 205–219 | A [minted mnemonic](../glossary.md#minted-mnemonic) arises "[i]f the wallet had no HD seed at all"; for a wallet with a legacy seed, the migration derives the mnemonic "exactly as `zcashd` did" | The [reconstructed mnemonic](../glossary.md#reconstructed-mnemonic) is always English and equals that of zcashd when zcashd is set to English and accepts its first valid candidate. If `mnemonichdchain` names another seed, the reconstruction is withheld and the [legacy account](../glossary.md#legacy-account) gets a minted mnemonic (derived from source; not exercised) ([seeds](storage-and-keys.md#seeds-and-mnemonics)). | State that the reconstruction assumes English, and add the withheld case to the minted mnemonic. |
| 32 | `zcashd/README.md` lines 159–179 | "What is not migrated" | Also lost: the diversifier index of each generated unified address, the unified address a sent output paid, and transaction comments ([`record/unifiedaddrmeta`](storage-and-keys.md#record-unifiedaddrmeta), [`record/recipientmapping`](storage-and-keys.md#record-recipientmapping), [`record/tx`](storage-and-keys.md#record-tx)). | Add the three items. |
| 33 | `zcashd/README.md` lines 141–150 | "What is migrated: Mnemonic seeds and the keys derived from them" | A non-English mnemonic phrase fails the import ([seeds](storage-and-keys.md#seeds-and-mnemonics)). | Add "English mnemonic phrases only". |
| 34 | [`cli/migrate-zcash-conf.md`](../../cli/migrate-zcash-conf.md) line 34 | "Parses `zcash.conf` line by line, as `zcashd` does." | The grammar is narrower: `noX=` is an unknown option, mapped booleans accept `0` or `1` only, and `testnet` or `regtest` with a value other than `1` leaves the network Mainnet ([grammar](config-options.md#how-each-system-is-configured)). | "Parses `zcash.conf` line by line, with a narrower grammar than `zcashd`:" followed by the three cases. |
| 35 | `cli/migrate-zcash-conf.md` line 57 | "Every option `zcashd` accepts falls into one of three groups." | Thirteen options that zcashd reads or documents are not in the converter's table and stop the conversion ([summary](config-options.md#summary)). | List the thirteen options as a fourth group, "Rejected". |
| 36 | `cli/migrate-zcash-conf.md` line 73, lines 193–196 | `rpcbind` "May be repeated"; the example output has two `bind` entries | `zallet start` refuses more than one entry, or a non-loopback entry without `rpc.allow_insecure_remote_bind` (derived from source) ([`rpcbind`](config-options.md#option/rpcbind)). | Add "`zallet start` accepts at most one `rpc.bind` address, loopback unless `rpc.allow_insecure_remote_bind` is set; an empty list starts no server", and note that the example output does not start as is. |
| 37 | `cli/migrate-zcash-conf.md` lines 107–110 | `anchorconfirmations` and `wallet` are "Wallet options with no Zallet equivalent" | `builder.trusted_confirmations` covers the anchor depth and `database.wallet` names the wallet database; neither value is converted ([`anchorconfirmations`](config-options.md#option/anchorconfirmations), [`wallet`](config-options.md#option/wallet)). | "not converted; the nearest keys are `builder.trusted_confirmations` and `database.wallet`". |
| 38 | `cli/migrate-zcash-conf.md` lines 118–119; `zcashd/README.md` lines 38–39 | Node-only options "only ever affected the `zcashd` node, so they have no meaning for a wallet" | 67 options of the node-only list affect the wallet, its methods or its process, for example `blocknotify`, `txexpirynotify`, `minrelaytxfee` and `mocktime` ([node-only list](config-options.md#options-outside-the-wallet), [option table](config-options.md#option-table)). | "These options are not converted. Some of them changed wallet behaviour in `zcashd`; see the engineering gap page." |
| 39 | `cli/migrate-zcash-conf.md` line 66 | `walletbroadcast` maps to `external.broadcast` | The key gates submission at send time only; Zallet has no startup reacceptance and no rebroadcast ([`walletbroadcast`](config-options.md#option/walletbroadcast)). | Add "Zallet never rebroadcasts; the key only controls submission at send time." |
| 40 | `zcashd/rpc_status.md`, `importwallet` and `z_importwallet` | "Use `z_importkey` per key, or `zallet migrate-zcashd-wallet`" | `importwallet` reads the transparent keys of a text dump, which `z_importkey` does not accept; `zallet migrate-zcashd-wallet` reads a `wallet.dat`, not a dump, and skips uncompressed transparent keys and keys without an owning account; funds of a Sapling key for which `z_importkey` creates an account cannot be spent through Zallet ([`importwallet`](rpc.md#rpc-importwallet), [`z_importwallet`](rpc.md#rpc-z_importwallet)). | "No replacement for a text dump; with the original `wallet.dat`, use `zallet migrate-zcashd-wallet` and check its skipped-key report". |
| 41 | `zcashd/rpc_status.md`, `z_importkey` | "Implemented (altered)", "Sapling extended spending keys only" | A key that matches no existing account is given an account without a seed derivation, which neither `z_sendmany` nor `z_sendfromaccount` spends from, and `pczt_sign` does not sign with it. The migration guide states this for migrated keys only, citing [zcash/zallet#582](https://github.com/zcash/zallet/issues/582) ([`z_importkey`](rpc.md#z_importkey)). | Add that funds of an imported key that matches no existing account cannot be spent through Zallet at this release, and link the issue. |
| 42 | `zcashd/rpc_status.md`, `getwalletstatus` | "wallet and [sync status](../glossary.md#sync-status)" | Its `locked` field reports the sync gate, not the [keystore lock](../glossary.md#keystore-lock) ([methods Zallet adds](rpc.md#methods-zallet-adds)). | State that `locked` means "not fully synced". |
| 43 | [`concepts/accounts.md`](../../concepts/accounts.md) lines 21–22 | "the portable identity of an account is `(seedfp, account index)`" | This holds for account-level derivations. A legacy Sapling child account also needs its legacy address index, and an account without a derivation has no portable identity ([migrated Sapling keys](storage-and-keys.md#sapling)). | "the portable identity of an account derived from a seed at an account-level path is `(seedfp, account index)`; other accounts have none that recovery can use." |

## Limits and open questions

- The behaviour inventory is enumerated from zcashd entry points, so Zallet
  behaviour with no zcashd counterpart appears only where it changes a zcashd
  scenario.

Open questions are recorded on the detailed pages:
[zcashd wallet](wallet-architecture.md#open-questions),
[JSON-RPC methods](rpc.md#open-questions),
[storage and keys](storage-and-keys.md#open-questions),
[behaviour](behaviour.md#open-questions) and
[configuration options](config-options.md#open-questions).

## References

- [zcashd](../references.md#zcashd)
- [Zebra](../references.md#zebra)
- [`zebra-rpc`](../references.md#zebra-rpc)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zewif-zcashd`](../references.md#zewif-zcashd)
- [Integration tests](../references.md#integration-tests)
