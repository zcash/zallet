# The zcashd wallet

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes the wallet of [zcashd](../glossary.md#zcashd) as the
baseline against which the other gap pages compare Zallet: its classes, its
coupling to the node inside one process, how it learns about blocks, its
threads, its initialization and its persistence. It ends with a structural
comparison, one row per responsibility, between the zcashd mechanism and the
Zallet mechanism. A reader who never worked on zcashd can afterwards locate
the zcashd code behind any wallet behaviour and name the Zallet component that
took over the responsibility. Every statement is derived from the source at
the pinned commits; nothing on this page was executed.

## Terminology

This page relies on these glossary entries:
[full node](../glossary.md#full-node),
[Berkeley DB](../glossary.md#berkeley-db),
[`wallet.dat`](../glossary.md#walletdat),
[validation interface](../glossary.md#validation-interface),
[keypool](../glossary.md#keypool),
[master key](../glossary.md#master-key),
[witness cache](../glossary.md#witness-cache),
[witness](../glossary.md#witness),
[note commitment tree](../glossary.md#note-commitment-tree),
[frontier](../glossary.md#frontier),
[tree anchor](../glossary.md#tree-anchor),
[tree checkpoint](../glossary.md#tree-checkpoint),
[trial decryption](../glossary.md#trial-decryption),
[nullifier](../glossary.md#nullifier),
[mempool](../glossary.md#mempool),
[chain tip](../glossary.md#chain-tip),
[reorganization](../glossary.md#reorganization),
[initial block download](../glossary.md#initial-block-download),
[asynchronous operation](../glossary.md#asynchronous-operation),
[JSON-RPC](../glossary.md#json-rpc),
[Sprout](../glossary.md#sprout-pool),
[Sapling](../glossary.md#sapling-pool),
[Orchard](../glossary.md#orchard-pool),
[network upgrade](../glossary.md#network-upgrade),
[Zcash network](../glossary.md#zcash-network),
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[spending key](../glossary.md#spending-key),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[transparent output](../glossary.md#unspent-transaction-output),
[coinbase](../glossary.md#coinbase-transaction),
[Sprout-to-Sapling migration](../glossary.md#sprout-to-sapling-migration),
[safe mode](../glossary.md#safe-mode),
[Zebra](../glossary.md#zebra),
[zebrad](../glossary.md#zebrad),
[chain view](../glossary.md#chain-view),
[read-state service](../glossary.md#read-state-service),
[non-finalized state](../glossary.md#non-finalized-state),
[sync engine](../glossary.md#sync-engine),
[batch decryptor](../glossary.md#batch-decryptor),
[shard](../glossary.md#shard),
[subtree root](../glossary.md#subtree-root),
[keystore](../glossary.md#keystore),
[age](../glossary.md#age-encryption),
[wallet database](../glossary.md#wallet-database),
[connection pool](../glossary.md#connection-pool),
[transaction proposal](../glossary.md#transaction-proposal),
[launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[data directory](../glossary.md#data-directory),
[datadir lock](../glossary.md#datadir-lock),
[wallet build](../glossary.md#wallet-build).

## Scope and build condition

Everything on this page about zcashd describes commit `558f686` (the
end-of-life merge, version 6.20.0). The wallet code under `src/wallet/` is
compiled only when `ENABLE_WALLET` is defined, and it is inactive at run time
when `-disablewallet` is set: `AppInit2` then leaves `pwalletMain` null and
loads nothing
([`zcashd` `src/init.cpp` § `InitLoadWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L1950)).
One process holds at most one wallet: there is a single global `pwalletMain`
and `-wallet` names one file
([`zcashd` `src/wallet/wallet.h` § `pwalletMain`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L49)).
The operator-facing account of the transition is in
[the zcashd section of the book](../../zcashd/README.md); this page is its
engineering counterpart, and [the gap analysis overview](README.md) explains
the classification used by the other gap pages.

## The wallet inside the node process

zcashd is a [full node](../glossary.md#full-node) with the wallet linked into
the same executable. Lock ownership depends on the path:

- Wallet code that reads node state directly commonly takes the node's lock
  `cs_main` and then its own lock `cs_wallet` (`LOCK2(cs_main, cs_wallet)`),
  for example a rescan
  ([`zcashd` `src/wallet/wallet.cpp` § `ScanForWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4693)).
- Live notifications pass through the validation interface. The notification
  thread snapshots selected node state under `cs_main`, releases it, and only
  then reads block files and calls the wallet; the scanner takes `cs_wallet`
  alone
  ([`zcashd` `src/validationinterface.cpp` § `ThreadNotifyWallets`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L113);
  [`zcashd` `src/wallet/wallet.cpp` § `WalletBatchScanner::SyncTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3718)).

Outside the notification path no interface separates wallet and node: the
wallet calls global objects of the node.

| Node state or function | What the wallet uses it for | Source |
|---|---|---|
| `chainActive`, `mapBlockIndex` | Depth of a wallet transaction, [block locators](../glossary.md#block-locator), rescan iteration, [smart time](../glossary.md#smart-time) | [`zcashd` `src/wallet/wallet.cpp` § `GetDepthInMainChainINTERNAL`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6966) |
| `mempool.exists` | For a query at the current tip, whether an unmined wallet transaction has depth 0 (in the mempool) or −1. A query with `asOfHeight` does not consult the mempool and returns −1 | [`zcashd` `src/wallet/wallet.cpp` § `CMerkleTx::GetDepthInMainChain`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6988) |
| `pcoinsTip` | Sprout, Sapling and Orchard tree [frontiers](../glossary.md#frontier) at a block, during rescan and notification | [`zcashd` `src/wallet/wallet.cpp` § `GetSproutAnchorAt`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4799) |
| `ReadBlockFromDisk` | Block contents during rescan and witness updates | [`zcashd` `src/wallet/wallet.cpp` § `ScanForWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4693) |
| `AcceptToMemoryPool` | Submitting a wallet transaction to the node's own [mempool](../glossary.md#mempool), through `CMerkleTx::AcceptToMemoryPool` | [`zcashd` `src/wallet/wallet.cpp` § `CommitTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5889) |
| `RelayTransaction` | Announcing a wallet transaction to peers, through `CWalletTx::RelayWalletTransaction` | [`zcashd` `src/wallet/wallet.cpp` § `CWalletTx::RelayWalletTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4874) |
| `uiInterface`, `StartShutdown` | Fatal errors raised by the wallet, such as an Orchard [tree divergence](../glossary.md#tree-divergence) | [`zcashd` `src/wallet/wallet.cpp` § `OrchardNoteCommitmentTreeDiverged`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L2782) |

The coupling also runs the other way. Node code outside `src/wallet/` reads
`pwalletMain` in `getinfo`, `validateaddress`, `z_validateaddress`,
`createmultisig`, `signrawtransaction` and `getblocktemplate`, and the miner
reaches the wallet through the `AddressForMining` signal. The full list, with
evidence, is in the I11b fact sheet (entry points, table 4); the
[RPC gap page](rpc.md) treats the methods.

![Component diagram: inside one zcashd process, ThreadNotifyWallets passes transactions to WalletBatchScanner, which calls CWallet, and delivers ChainTip to CWallet through CMainSignals; the net subsystem calls ResendWalletTransactions; the wallet RPC table queues work on AsyncRPCQueue in the RPC server, whose send operation calls WalletTxBuilder and TransactionEffects, both of which call CWallet; CWallet rescans chainActive, reads pcoinsTip and the block files, and owns CWalletTx records that compute depth, enter the mempool and relay to net; CWallet writes wallet.dat through CWalletDB.](../diagrams/g2-zcashd-embedded.svg)

*Figure G2-1. The zcashd wallet embedded in the node process, with the node
functions it calls directly. Omits: the RPC methods outside `src/wallet/` that
read `pwalletMain`, the miner's `AddressForMining` signal, the operations other
than `z_sendmany`, the Rust Orchard wallet and the locks.*

## Principal classes

| Class | Role | Source |
|---|---|---|
| `CWallet` | The wallet. Inherits the key stores and the validation interface. Owns the transaction map `mapWallet`, the address book, spend maps, in-memory [output locks](../glossary.md#locked-output), the keypool indices, the master keys, the [HD](../glossary.md#hierarchical-derivation) chain state, the Orchard wallet and the current `WalletBatchScanner`. Guarded by `cs_wallet`. | [`zcashd` `src/wallet/wallet.h` § `CWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L1219) |
| `CWalletTx` | One wallet transaction: the transaction, its block hash and index (from `CMerkleTx`), metadata such as `mapValue`, `nTimeReceived`, `fFromMe`, and per-note data for Sprout and Sapling (nullifier, witness list) and Orchard (`orchardTxMeta`). The witness lists are serialized with the record. | [`zcashd` `src/wallet/wallet.h` § `CWalletTx`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L464) |
| `CWalletDB` | Short-lived accessor for `wallet.dat`, and the loader `LoadWallet`. Each `Write*` or `Erase*` method is an operation that may touch several [record types](../glossary.md#record-type); `WriteKey`, for example, writes `keymeta` and `key`. Subclass of `CDB`; flushes on close unless constructed otherwise. | [`zcashd` `src/wallet/walletdb.h` § `CWalletDB`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.h#L400); [`zcashd` `src/wallet/walletdb.cpp` § `CWalletDB::WriteKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L76) |
| `CDB`, `CDBEnv` | The [Berkeley DB](../glossary.md#berkeley-db) handle and the process-wide environment `bitdb` (transaction log, checkpoints, recovery). | [`zcashd` `src/wallet/db.h` § `CDBEnv`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.h#L28) |
| `CKeyStore`, `CBasicKeyStore` | `CKeyStore` is the key-store interface; `CBasicKeyStore` is its in-memory implementation, with maps of keys, scripts, [watch-only](../glossary.md#view-only-account) entries, Sprout and Sapling keys, the [mnemonic phrase](../glossary.md#mnemonic-phrase) seed and the [legacy seed](../glossary.md#legacy-seed). | [`zcashd` `src/keystore.h` § `CKeyStore`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/keystore.h#L37); [`zcashd` `src/keystore.h` § `CBasicKeyStore`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/keystore.h#L184) |
| `CCryptoKeyStore` | Adds encrypted storage for the seeds and the supported private keys (transparent, Sprout and Sapling spending keys), and the lock state (`vMasterKey`). Scripts, watch-only entries and viewing keys stay in the basic maps. | [`zcashd` `src/wallet/crypter.h` § `CCryptoKeyStore`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/crypter.h#L132) |
| `CMasterKey` | The [master key](../glossary.md#master-key) wrapped by the passphrase, with its salt and derivation parameters. | [`zcashd` `src/wallet/crypter.h` § `CMasterKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/crypter.h#L39) |
| `CHDChain` | [Seed fingerprint](../glossary.md#seed-fingerprint), creation time, account and legacy key counters, and the backup-confirmed flag. | [`zcashd` `src/wallet/walletdb.h` § `CHDChain`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.h#L47) |
| `CKeyPool`, `CReserveKey` | One pre-generated transparent key of the [keypool](../glossary.md#keypool) (time and public key), and the reservation handle used by change and mining. | [`zcashd` `src/wallet/wallet.h` § `CKeyPool`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L107) |
| `OrchardWallet` | C++ wrapper over a Rust `Wallet` behind the `orchard_wallet_*` foreign functions. The Rust side holds Orchard keys, decrypted notes, nullifiers and the Orchard [note commitment tree](../glossary.md#note-commitment-tree) with at most `MAX_CHECKPOINTS = 100` [tree checkpoints](../glossary.md#tree-checkpoint). | [`zcashd` `src/wallet/orchard.h` § `OrchardWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/orchard.h#L191); [`zcashd` `src/rust/src/wallet.rs` § `Wallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rust/src/wallet.rs#L139) |
| `WalletBatchScanner` | Object owned by `CWallet` and replaced at every notification cycle. It decrypts Sprout outputs as each transaction is added, queues Sapling outputs for parallel [trial decryption](../glossary.md#trial-decryption) in Rust, and hands each transaction with its decrypted notes to `CWallet`. | [`zcashd` `src/wallet/wallet.h` § `WalletBatchScanner`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L1169) |
| `WalletTxBuilder`, `TransactionEffects` | The shielded send path: [input selection](../glossary.md#input-selection), fee computation, [change address](../glossary.md#change-output), privacy check, anchors and witnesses, and the call into the transaction builder. | [`zcashd` `src/wallet/wallet_tx_builder.h` § `WalletTxBuilder`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet_tx_builder.h#L374) |
| `AsyncRPCQueue`, `AsyncRPCOperation` and subclasses | The [asynchronous operation](../glossary.md#asynchronous-operation) queue, built into the RPC server, and the wallet's operations: `z_sendmany`, `z_shieldcoinbase`, `z_mergetoaddress` and the Sprout-to-Sapling migration. | [`zcashd` `src/asyncrpcqueue.h` § `AsyncRPCQueue`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/asyncrpcqueue.h#L25); [`zcashd` `src/wallet/asyncrpcoperation_sendmany.h` § `AsyncRPCOperation_sendmany`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/asyncrpcoperation_sendmany.h#L27) |

Orchard spending keys have no record in `wallet.dat`: the standalone Orchard
key writers persist nothing
([`zcashd` `src/wallet/wallet.cpp` § `CWallet::AddOrchardZKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L243)).
An account's Orchard [full viewing key](../glossary.md#full-viewing-key) is persisted inside its
[unified full viewing key](../glossary.md#unified-full-viewing-key), which
`WriteUnifiedFullViewingKey` stores as a `unifiedfvk` record
([`zcashd` `src/zcash/address/unified.cpp` § `ZcashdUnifiedSpendingKey::ToFullViewingKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/unified.cpp#L90);
[`zcashd` `src/wallet/walletdb.cpp` § `CWalletDB::WriteUnifiedFullViewingKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L241)).
At every load `LoadCaches` re-derives each account's Orchard spending key from
the mnemonic seed and the account identifier, and restores previously
decrypted Orchard notes from the stored transactions using their saved
[Orchard action](../glossary.md#orchard-action) metadata. A wallet with a unified account whose mnemonic seed is not
available at that point fails to load
([`zcashd` `src/wallet/wallet.cpp` § `CWallet::LoadCaches`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1038)).
[Storage and keys](storage-and-keys.md) lists every record and key type.

![Class diagram: CWallet inherits CCryptoKeyStore (itself derived from CBasicKeyStore and the CKeyStore interface) and the CValidationInterface interface; it composes CMasterKey, CHDChain, CWalletTx (a CMerkleTx), OrchardWallet, which owns the Rust Wallet, and exactly one WalletBatchScanner that it replaces each notification cycle; it writes through CWalletDB, a CDB that uses the global CDBEnv and reads and writes CKeyPool records.](../diagrams/g2-zcashd-classes.svg)

*Figure G2-2. Principal classes of the zcashd wallet. Omits: the address book,
spend maps and lock sets of `CWallet`; the key maps of the key stores;
`WalletTxBuilder` and the asynchronous operation classes; the note data types
inside `CWalletTx`.*

## How the wallet learns about blocks and transactions

### Validation interface

`CWallet` implements the [validation interface](../glossary.md#validation-interface)
`CValidationInterface`. Of its nine hooks, `CWallet` overrides six
([`zcashd` `src/validationinterface.h` § `CValidationInterface`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.h#L85);
[`zcashd` `src/validationinterface.cpp` § `RegisterValidationInterface`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L33)).

| Hook | Emitter | Effect in `CWallet` | Source |
|---|---|---|---|
| `GetBatchScanner` | `ThreadNotifyWallets`, once per cycle | Deletes and replaces the wallet-owned `WalletBatchScanner`, so that Sapling keys added since the last cycle are scanned, and lends the notifier a pointer to it | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::GetBatchScanner`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3732) |
| `SyncTransaction` | `SyncWithWallets` | Not overridden by `CWallet`. `SyncWithWallets` first calls `WalletBatchScanner::SyncTransaction` directly on each scanner, which calls `AddToWalletIfInvolvingMe` and, if that returns true, `MarkAffectedTransactionsDirty`; it then emits the separate `SyncTransaction` signal, for which `CWallet` keeps the empty default | [`zcashd` `src/validationinterface.cpp` § `SyncWithWallets`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L89); [`zcashd` `src/wallet/wallet.cpp` § `WalletBatchScanner::SyncTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3718) |
| `ChainTip` | `ThreadNotifyWallets`, per connected or disconnected block | Returns at once if a shutdown was requested. Otherwise increments or decrements Sprout and Sapling witnesses, checkpoints or rewinds the Orchard tree and checks its root, updates the Sapling nullifier map, attempts a periodic checkpoint, and runs the Sprout-to-Sapling migration on a recent connected block | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ChainTip`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1429) |
| `UpdatedTransaction` | `ThreadNotifyWallets`, after each connected block, with the coinbase hash of the previously notified connected block (initially zero) | Change notification for the user interface, sent only if that transaction is in the wallet | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::UpdatedTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6370); [`zcashd` `src/validationinterface.cpp` § `hashPrevBestCoinBase`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L517) |
| `ResendWalletTransactions` (signal `Broadcast`) | `SendMessages` on the message handler thread, outside reindex, import and [initial block download](../glossary.md#initial-block-download) | Randomised [rebroadcast](../glossary.md#rebroadcast) to peers of wallet transactions in the mempool (see the thread table) | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ResendWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5124) |
| `GetAddressForMining` (signal `AddressForMining`) | The internal miner, `generate`, `getblocktemplate` | Unless `-mineraddress` is set, attempts to reserve a keypool key for the [coinbase](../glossary.md#coinbase-transaction) output; an empty keypool yields a null reservation | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::GetAddressForMining`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6381) |
| `EraseFromWallet` (signal `EraseTransaction`) | None: no code emits the signal | Would erase a transaction; unreachable | [`zcashd` `src/validationinterface.h` § `EraseTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.h#L150) |

`UpdatedBlockTip` and `BlockChecked` have no `CWallet` override.

An Orchard root mismatch, detected on a connected block against the block's
final Orchard root or on a disconnected block against the parent's, calls
`OrchardNoteCommitmentTreeDiverged`, which shows an error asking for a restart
with `-rescan` and requests an asynchronous shutdown. Later `ChainTip` calls
return immediately. On the connected block that detected the mismatch,
`IncrementNoteWitnesses` returns without an error, so `ChainTipAdded` still
updates the Sapling nullifier map and reaches that block's checkpoint test
([`zcashd` `src/wallet/wallet.cpp` § `OrchardNoteCommitmentTreeDiverged`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L2782);
[`zcashd` `src/wallet/wallet.cpp` § `CWallet::ChainTipAdded`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1391)).

### The notification thread

Live chain and mempool input reaches the wallet on one thread,
`ThreadNotifyWallets`, named `zc-txnotify`. Startup and RPC rescans do not use
it: they build their own `WalletBatchScanner` and run on the calling thread
([`zcashd` `src/wallet/wallet.cpp` § `ScanForWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4693)).
Each cycle of the thread proceeds as follows
([`zcashd` `src/validationinterface.cpp` § `ThreadNotifyWallets`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L113);
[`zcashd` `src/validationinterface.h` § `WALLET_NOTIFY_MAX_BLOCKS`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.h#L22)):

1. Sleep to the next whole-second boundary of the steady clock.
2. Under `cs_main`: find the [fork point](../glossary.md#fork-point) between
   the last tip notified and the node's [chain tip](../glossary.md#chain-tip);
   collect at most `WALLET_NOTIFY_MAX_BLOCKS = 1000` connected blocks, each
   with the tree frontiers at its start (from `pcoinsTip`) and the transactions
   it made conflicted; drain the transactions recently added to the mempool,
   only when a chain notification sequence is available
   ([`zcashd` `src/validationinterface.cpp` § `DrainRecentlyAdded`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L232)).
3. Release `cs_main`, obtain fresh scanners with `GetBatchScanner`, and queue
   transactions for batch decryption.
4. Deliver disconnected blocks, tip first, each followed by `ChainTip`.
5. Deliver connected blocks, oldest first. For each block, the transactions it
   made conflicted come first (without a block), then the block's own
   transactions, then `ChainTip` and `UpdatedTransaction`.
6. Deliver the drained mempool transactions.

The thread runs asynchronously to block connection, so the wallet's view can
lag the node's tip; the lag is visible only as the metric
`zcashd.wallet.synced.block.height`, which the thread updates after each
delivered block
([`zcashd` `src/validationinterface.cpp` § `METRIC_WALLET_SYNCED_HEIGHT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L26)).
A `-blocknotify` command, which runs on the node's best-tip notification, can
therefore run before the wallet has processed that block (derived from source;
I11b `behaviour/notify/blocknotify-race`). There is no general wallet callback
for a transaction leaving the mempool. Transactions that a connected block
made conflicted are delivered explicitly, as above, and mined transactions
arrive with their block; for any other transaction a current-tip depth query
consults `mempool.exists`. The [behaviour gap page](behaviour.md) follows
these consequences.

Trial decryption happens per pool:

| Pool | When and where | Source |
|---|---|---|
| Sprout | Synchronously, as `WalletBatchScanner::AddTransaction` adds the transaction (`TryDecryptShieldedOutputs`) | [`zcashd` `src/wallet/wallet.cpp` § `WalletBatchScanner::AddTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3700) |
| Sapling | Queued by `AddTransaction` and decrypted in batches on the global rayon thread pool; the Rust accumulator can start a batch when it reaches its threshold, before the explicit flush. Results are collected when the transaction is handed to `CWallet` | [`zcashd` `src/rust/src/wallet_scanner.rs` § `BATCH_SIZE_THRESHOLD`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rust/src/wallet_scanner.rs#L500) |
| Orchard | Synchronously inside `CWallet::AddToWalletIfInvolvingMe`, through `OrchardWallet::AddNotesIfInvolvingMe`, when [NU5](../glossary.md#network-upgrade) is active at the supplied height | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::AddToWalletIfInvolvingMe`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3568) |

![Sequence diagram: in a shared notification cycle, ThreadNotifyWallets collects the blocks under cs_main, draining recent mempool additions only when a chain notification sequence is available, gets a new WalletBatchScanner from CWallet, adds and flushes the transactions; then for each transaction of the block SyncWithWallets calls the scanner's SyncTransaction, which collects the Sapling results and calls CWallet AddToWalletIfInvolvingMe with the decrypted notes; CWallet calls OrchardWallet AddNotesIfInvolvingMe when NU5 is active and, for relevant transactions, AddToWallet, which writes the record if new or changed; the scanner marks affected transactions dirty only if the call returned true; then ChainTip increments witnesses and checkpoints the Orchard tree, and when the update count, elapsed time or regtest option triggers it, writes the transactions with Sprout or Sapling note data, the Orchard witnesses, the witness cache size and the best block in one Berkeley DB transaction that aborts on a failed write; finally UpdatedTransaction with the last notified coinbase hash.](../diagrams/g2-zcashd-block-connect.svg)

*Figure G2-3. Delivery of one connected block to the wallet. Omits:
disconnected blocks, conflicted and mempool transactions, Sprout decryption,
the Orchard root check, the Sapling nullifier map update, the
Sprout-to-Sapling migration and the `-walletnotify` command run by
`AddToWallet`.*

## Threads and scheduled tasks

| Thread or task | Started by | Trigger | Wallet work | Source |
|---|---|---|---|---|
| `zc-txnotify` (`ThreadStartWalletNotifier`, then `ThreadNotifyWallets`) | `AppInit2` step 8 | Every second | Live chain and mempool delivery | [`zcashd` `src/init.cpp` § `ThreadStartWalletNotifier`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L635) |
| rayon pool `zc-rayon-N` | `init::rayon_threadpool` at step 1 | Batches of Sapling outputs | Sapling trial decryption | [`zcashd` `src/init.cpp` § `rayon_threadpool`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L1064) |
| `zc-asyncrpc-1` | `StartRPC` | Queue | Runs asynchronous operations; exactly one worker, because `-rpcasyncthreads` is commented out | [`zcashd` `src/rpc/server.cpp` § `StartRPC`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/server.cpp#L340) |
| `zc-wallet-flush` (`ThreadFlushWalletDB`) | `AppInit2` step 12; returns at once unless `-flushwallet` (default `DEFAULT_FLUSHWALLET = true`) | Polls every 500 ms. Acts when there is an unflushed change, 2 s have passed since the last change, the environment lock is free and no database file is in use | Closes and checkpoints `wallet.dat` | [`zcashd` `src/wallet/walletdb.cpp` § `ThreadFlushWalletDB`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L1137) |
| Rebroadcast | `SendMessages`, per peer, on the message handler thread | With broadcasting enabled: never on the first call; afterwards once the random delay of up to 30 minutes set by the previous call has passed, and only if the best block is not older than the last resend | Relays, oldest first, non-coinbase wallet transactions that are in the mempool (current depth 0) and were received at least five minutes before the last block's time | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ResendWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5124); [`zcashd` `src/wallet/wallet.cpp` § `CWalletTx::RelayWalletTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4874) |
| `-walletnotify` | `AddToWallet` | Every `AddToWallet` call that does not fail on its required write, including one for a known, unchanged transaction | Runs the command on a detached thread | [`zcashd` `src/wallet/wallet.cpp` § `walletnotify`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3473) |
| [Sprout-to-Sapling migration](../glossary.md#sprout-to-sapling-migration) | `ChainTip` through `RunSaplingMigration` | With `-migration` (default off), Sapling active, and a connected block less than `min(nMaxTipAge, 3 h)` old: height ≡ 95 (mod 100) queues preparation for height + 5; height ≡ 99 (mod 100) cancels unfinished preparation and attempts to commit the transactions already prepared. Either height can pass with no transaction built or committed | Queues an asynchronous operation; commits through `CommitTransaction` | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::RunSaplingMigration`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1481) |
| Timed [relock](../glossary.md#relock) | `walletpassphrase`, through `RPCRunLater` | The timeout given at unlocking | `LockWallet`; the RPC timer interface (`HTTPRPCTimer`) executes it | [`zcashd` `src/wallet/rpcwallet.cpp` § `walletpassphrase`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L2101); [`zcashd` `src/rpc/server.cpp` § `RPCRunLater`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/server.cpp#L642) |
| `ReacceptWalletTransactions` | `AppInit2` step 12, once | Startup, with broadcasting enabled | Offers local mempool admission, in wallet insertion order, to non-coinbase transactions of depth below zero (neither mined nor in the mempool); no peer relay | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ReacceptWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4844) |

The node's `CScheduler` runs no wallet task (I11b `entry/task/scheduler`).

## Initialization

The wallet's initialization is interleaved with the node's. Parameter
interaction runs first, in `InitParameterInteraction`, called before
`AppInit2`
([`zcashd` `src/bitcoind.cpp` § `InitParameterInteraction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/bitcoind.cpp#L224);
[`zcashd` `src/init.cpp` § `AppInit2`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L1010)).

| Order | Step | Action | Source |
|---|---|---|---|
| 1 | before `AppInit2` | `-salvagewallet` and `-zapwallettxes` default `-rescan` to on; `-blocksonly` defaults `-walletbroadcast` to off. These use `SoftSetBoolArg`, so an explicit setting takes precedence | [`zcashd` `src/init.cpp` § `InitParameterInteraction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L892) |
| 2 | `AppInit2` step 2 | A wallet build rejects `-prune` combined with an enabled `-rescan` | [`zcashd` `src/init.cpp` § `AppInit2`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L1010) |
| 3 | step 3 | Registers the wallet RPC table unless `-disablewallet`; checks the wallet options in `CWallet::ParameterInteraction` | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ParameterInteraction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6842) |
| 4 | step 5 | `CWallet::Verify`: opens the Berkeley DB environment; only if that fails, tries to move `database/` aside (a failed rename is tolerated) and opens again; salvages if `-salvagewallet`; verifies the wallet file if it exists, continuing with a warning after a successful salvage | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::Verify`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1779) |
| 5 | step 8 | `CWallet::InitLoadWallet`, detailed below | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::InitLoadWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6655) |
| 6 | step 8 | Starts `zc-txnotify`, detailed below | [`zcashd` `src/init.cpp` § `ThreadStartWalletNotifier`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L635) |
| 7 | step 12 | `SetRPCWarmupFinished`; `ReacceptWalletTransactions`; starts `zc-wallet-flush` | [`zcashd` `src/init.cpp` § `ReacceptWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L2112) |

`InitLoadWallet` branches as follows
([`zcashd` `src/wallet/wallet.cpp` § `CWallet::InitLoadWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6655);
[`zcashd` `src/wallet/walletdb.cpp` § `CWalletDB::LoadWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L922)):

- With `-zapwallettxes`, the transactions are removed first, keeping their
  metadata for restoration after the rescan (unless the mode is 2).
- `LoadWallet` reads every record, then `LoadCaches`. An unreadable key record
  or a failed `LoadCaches` is fatal (`DB_CORRUPT`); a wrong `networkinfo` is
  fatal; any other unreadable record lets the wallet open with a warning, and
  a malformed `tx` record also defaults `-rescan` to on.
- `-upgradewallet` defaults to on for a new wallet.
- If no mnemonic seed exists and the wallet is not encrypted, a new seed is
  generated.
- On first run, an unencrypted wallet gets a default key, and the wallet calls
  `SetBestChain` at the current tip.
- `RegisterValidationInterface`, then the Orchard spendability check, which
  defaults `-rescan` to on if unspent Orchard notes are not spendable.
- Rescan start: from genesis, after clearing the witness caches, with
  `-rescan`, with `-reindex`, or after a startup rewind of the block index
  longer than `MAX_REORG_LENGTH` that clears the witness caches; otherwise
  from the fork of the active chain with the persisted
  [block locator](../glossary.md#block-locator)
  ([`zcashd` `src/main.cpp` § `clearWitnessCaches`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L7116)).
  If that point is not the tip: a pruned node fails if the blocks are missing;
  a start at or below NU5 activation resets the Orchard wallet; the scan
  then skips blocks older than the
  [wallet birthday](../glossary.md#wallet-birthday), but not past the last
  Orchard checkpoint
  ([`zcashd` `src/wallet/wallet.cpp` § `TIMESTAMP_WINDOW`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4716)).
  After a completed rescan the wallet calls `SetBestChain` again.
- The broadcast flag is set from `-walletbroadcast`, and `pwalletMain` is
  assigned.

`ThreadStartWalletNotifier` then decides where notification starts. During
reindex, or with no persisted best block, it starts from genesis. Otherwise it
waits until the persisted best block is in the block index, has a block-file
position, and lies fewer than 100 blocks above its fork with the active chain.
If either wait exceeds `WALLET_INITIAL_SYNC_TIMEOUT` (2 hours, counted outside
initial block download), it asks for `-rescan` and shuts the node down
([`zcashd` `src/init.cpp` § `WALLET_INITIAL_SYNC_TIMEOUT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L88)).

Loading neither checks seed backup acknowledgment nor tops up the keypool.
`EnsureWalletIsBackedUp` enforces the backup requirement, when
`-walletrequirebackup` or the network default asks for it, in the RPC methods
that call it
([`zcashd` `src/wallet/rpcwallet.cpp` § `EnsureWalletIsBackedUp`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L105)).
The keypool is topped up on reservation, after a successful
`walletpassphrase`, and by `keypoolrefill`
([`zcashd` `src/wallet/wallet.cpp` § `CWallet::TopUpKeyPool`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6094);
[`zcashd` `src/wallet/rpcwallet.cpp` § `keypoolrefill`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L2051)).

## Persistence and flush behaviour

`wallet.dat` is the primary wallet database: a Berkeley DB B-tree in an
environment rooted at the network's data directory, with transaction logs in
`database/`. The environment is opened with `DB_AUTO_COMMIT` and
`DB_TXN_WRITE_NOSYNC`, so a committed transaction is not forced to disk at
commit
([`zcashd` `src/wallet/db.cpp` § `CDBEnv::Open`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.cpp#L72)).
Three levels apply: a database write, a transaction commit, and a log
checkpoint that brings the file up to date.

| Mechanism | What it writes | When | Source |
|---|---|---|---|
| Per-change writes | A new or changed `tx` record, keys, metadata, address book entries. Scanning writes a transaction through a non-flushing `CWalletDB`; most other accessors flush on close | At the change, for example `AddToWallet` writes the transaction only if it is new or changed. A rescan rewrites the found transactions that carry Sapling or Orchard note data | [`zcashd` `src/wallet/wallet.cpp` § `CWallet::AddToWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3375); [`zcashd` `src/wallet/walletdb.h` § `fFlushOnClose`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.h#L403) |
| `SetBestChain` | One explicit transaction, on its success path: every `tx` with Sprout or Sapling note data (and so its witnesses), the Orchard tree after garbage collection, `witnesscachesize`, and the best block. `WriteBestBlock` writes the real locator to `bestblock_nomerkle` and an empty compatibility locator to `bestblock`, whose result it ignores. A failed begin or write abandons the checkpoint; a failed commit is logged only | Attempted from `ChainTipAdded` on a block update once `WITNESS_WRITE_UPDATES = 10000` updates have accumulated or more than `WITNESS_WRITE_INTERVAL = 600` seconds have passed since the last attempt, or on every block on regtest with `-regtestwalletsetbestchaineveryblock`; the counters reset before the write. Also on first run and after a startup rescan | [`zcashd` `src/wallet/wallet.h` § `SetBestChainINTERNAL`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L1314); [`zcashd` `src/wallet/wallet.cpp` § `CWallet::ChainTipAdded`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1391); [`zcashd` `src/main.h` § `WITNESS_WRITE_UPDATES`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.h#L126); [`zcashd` `src/wallet/walletdb.cpp` § `CWalletDB::WriteBestBlock`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L276) |
| Flush and checkpoint | Checkpoints the log and closes the file | `zc-wallet-flush` under the conditions in the thread table; when a flushing `CDB` handle closes; at shutdown `CWallet::Flush(false)` after the RPC server stops and `Flush(true)` after the chain state flush. `Flush(true)` removes `database/` only when no file is still in use | [`zcashd` `src/wallet/db.cpp` § `CDBEnv::Flush`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.cpp#L422); [`zcashd` `src/wallet/db.cpp` § `CDB::Close`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.cpp#L297); [`zcashd` `src/init.cpp` § `Shutdown`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L185) |

The checkpoint thresholds are tested only when a connected block is
processed. A quiet chain, an interval with only disconnections, or a failed
write can therefore leave the last successful checkpoint older than ten
minutes or 10 000 blocks; the thresholds do not bound the lag. Sprout and
Sapling witnesses also reach disk whenever their whole transaction record is
written, for example by `AddToWallet`. After an unclean stop the wallet
rescans from the persisted locator, as described under Initialization. When a
replayed block reaches a note whose newest witness is older than that block
but whose witness list is not empty, `WitnessMyNoteIfNecessary` logs the
inconsistency and replaces the list; other paths assert height invariants or
skip notes ahead of the scan, and no general repair of witness lists runs at
startup
([`zcashd` `src/wallet/wallet.cpp` § `WitnessMyNoteIfNecessary`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L2683)).

The witness cache holds at most `WITNESS_CACHE_SIZE = 100` entries per note
([`zcashd` `src/wallet/wallet.h` § `WITNESS_CACHE_SIZE`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L73)).
The node checks the depth of a [reorganization](../glossary.md#reorganization)
before disconnecting anything: one that would disconnect more than
`MAX_REORG_LENGTH` = `COINBASE_MATURITY` − 1 = 99 blocks, that is 100 or more,
shuts the node down before the wallet sees it
([`zcashd` `src/main.h` § `MAX_REORG_LENGTH`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.h#L64);
[`zcashd` `src/main.cpp` § `reorgLength`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/main.cpp#L4726)).
Separately, during a permitted disconnection, `DecrementNoteWitnesses` asserts
that the remaining witness cache size is positive when the wallet holds Sprout
or Sapling note data
([`zcashd` `src/wallet/wallet.cpp` § `CWallet::DecrementNoteWitnesses`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3024)).

Locks set by `lockunspent` (transparent outputs) and by the send path
(transparent outputs, Sprout notes and Sapling notes; Orchard note locking is
not implemented) live in memory only
([`zcashd` `src/wallet/wallet_tx_builder.cpp` § `TransactionEffects::LockSpendable`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet_tx_builder.cpp#L1150);
[`zcashd` `src/wallet/wallet.h` § `setLockedCoins`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L1541)),
and asynchronous operations live in an in-memory map with one worker, so
both are lost on restart. The experimental `z_getpaymentdisclosure` method,
when its feature is enabled, also uses a separate LevelDB store under
`paymentdisclosure/` for [payment disclosure](../glossary.md#payment-disclosure)
data
([`zcashd` `src/wallet/paymentdisclosuredb.cpp` § `PaymentDisclosureDB`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/paymentdisclosuredb.cpp#L28)).

## Structural comparison with Zallet

Zallet is not a component of a node. The [launcher](../glossary.md#launcher)
`zallet` hands over to a [backend binary](../glossary.md#backend-binary),
`zallet-zebra`, which reads chain data from a separate [zebrad](../glossary.md#zebrad)
process. On Unix the launcher replaces itself with the backend binary; on
other platforms it runs the backend as a child and forwards its exit status
([`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220);
[building blocks](../architecture/building-blocks.md),
[deployment](../architecture/context.md)). The table compares the two
designs for the [wallet build](../glossary.md#wallet-build) of Zallet with the
Zebra backend.

| Responsibility | zcashd mechanism | Zallet mechanism |
|---|---|---|
| Process model | The wallet is linked into the node and shares its globals, its locks and its lifetime; one wallet per process. [`zcashd` `src/wallet/wallet.h` § `pwalletMain`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L49) | A separate process run by `zallet start`: it takes the [datadir lock](../glossary.md#datadir-lock), checks consensus compatibility, opens the database and keystore, then supervises six handles: the RPC server, four wallet-sync tasks and a backend lifecycle handle. Completion of any supervised handle ends the run. The Zebra backend's lifecycle handle never completes, and the read-state syncer it stands for runs unsupervised, so a failure of that syncer does not end the run. [`zallet-core/src/commands/start.rs` § `run_with_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L136); [`zallet-core/src/commands/start.rs` § `supervise_zallet_tasks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L50); [`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73). See [startup and supervision](../architecture/startup-and-supervision.md). |
| Chain access | Direct reads of `chainActive`, `mapBlockIndex`, `pcoinsTip`, block files and `mempool`, under `cs_main` or from a snapshot the notifier took under it. [`zcashd` `src/wallet/wallet.cpp` § `GetDepthInMainChainINTERNAL`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L6966) | Through the [chain backend](../glossary.md#chain-backend) traits. Tip-relative reads go through a [chain view](../glossary.md#chain-view) snapshot; upgrade reporting, submission and the Sapling, Orchard and [Ironwood](../glossary.md#ironwood-pool) subtree-root reads are methods of `Chain` itself. The Zebra backend reads zebrad's state as a read-only secondary through a [read-state service](../glossary.md#read-state-service), follows the [non-finalized state](../glossary.md#non-finalized-state) over zebrad's indexer gRPC interface, takes mined transactions from state, and uses zebrad's JSON-RPC for mempool lookups, chain information and submission. [`zallet-core/src/components/chain.rs` § `reported_upgrades`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L153); [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622); [`backends/zebra/src/chain.rs` § `get_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L522); [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L44). See [chain interface](../architecture/chain-interface.md). |
| Block scanning | Pushed by the node: `zc-txnotify` delivers each block and mempool transaction to the wallet's scanner; Sprout outputs are decrypted as transactions are added, Sapling outputs in batches, Orchard synchronously. [`zcashd` `src/validationinterface.cpp` § `ThreadNotifyWallets`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.cpp#L113) | Pulled by the wallet: the [sync engine](../glossary.md#sync-engine) runs four tasks (batch decryptor, steady state, recover history, data requests), each holding one pooled connection; blocks are scanned with the [batch decryptor](../glossary.md#batch-decryptor), mempool transactions through `decrypt_and_store_transaction`. [`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160); [`zallet-core/src/components/sync/steps.rs` § `scan_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L134). See [sync engine](../architecture/sync-engine.md). |
| Tree and witness maintenance | A per-note witness list for Sprout and Sapling, at most 100 deep, advanced on every `ChainTip` and serialized with the transaction record; an Orchard bridge tree in Rust with 100 checkpoints. `SetBestChain` checkpoints the witness-bearing transactions, the Orchard tree, the cache size and the locator together; other whole-transaction writes can also persist Sprout or Sapling witnesses. [`zcashd` `src/wallet/wallet.cpp` § `CWallet::IncrementNoteWitnesses`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L2797) | Sharded note commitment trees for Sapling, Orchard and Ironwood in the wallet database, owned by `zcash_client_sqlite`; [subtree roots](../glossary.md#subtree-root) are fetched from the chain and each scanned batch updates the [shards](../glossary.md#shard) inside the `put_blocks` transaction. [`zallet-core/src/components/sync/steps.rs` § `update_subtree_roots`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L30); [`zallet-core/src/components/database/connection.rs` § `put_blocks`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L862). See [data model](../architecture/data-model.md). |
| Key storage and encryption | Keys in `wallet.dat` records; optional passphrase encryption of the seeds and the supported private keys, gated behind experimental flags. [`zcashd` `src/wallet/wallet.cpp` § `CWallet::EncryptWallet`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3072) | The [keystore](../glossary.md#keystore): secret material always [age](../glossary.md#age-encryption)-encrypted to recipients stored in the wallet database, decrypted with identities from a file outside it. [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191). See [keystore](../architecture/keystore.md) and [storage and keys](storage-and-keys.md). |
| Transaction construction | Shielded sends use `WalletTxBuilder` and `TransactionEffects`: greedy pool-ordered selection; an iterative fee computation unless an explicit fee is given; change; privacy check; the Orchard anchor from the block index at the [anchor height](../glossary.md#anchor-height), Sprout and Sapling witnesses and anchors from the wallet's witness cache; then the C++ transaction builder. Legacy transparent sends use `CWallet::CreateTransaction`. `CommitTransaction` then attempts to record the transaction in the wallet without checking the write result; with broadcasting enabled it attempts local mempool admission and relay, and a rejection does not undo the wallet record. [`zcashd` `src/wallet/wallet_tx_builder.cpp` § `TransactionEffects::ApproveAndBuild`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet_tx_builder.cpp#L910); [`zcashd` `src/wallet/wallet.cpp` § `CWallet::CreateTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5597); [`zcashd` `src/wallet/wallet.cpp` § `CWallet::CommitTransaction`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L5889) | `zcash_client_backend` builds a [transaction proposal](../glossary.md#transaction-proposal), which Zallet checks against its policies; the backend creates the transactions and stores them together; Zallet verifies them, then submits them one by one only when `external.broadcast` is true, stopping at the first error. With `external.broadcast = false` the operation succeeds with `broadcast: false` and the inputs stay pending-spent; a failed submission can leave earlier transactions submitted and every created transaction recorded. [`zallet-core/src/components/json_rpc/payments.rs` § `propose_and_check`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L284); [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `create_proposed_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L290); [`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661). See [transaction construction](../architecture/transaction-construction.md). |
| Asynchronous operations | One shared queue with exactly one worker thread; operations kept in memory until `z_getoperationresult`. [`zcashd` `src/asyncrpcqueue.cpp` § `sharedInstance`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/asyncrpcqueue.cpp#L13) | A bounded in-memory `OperationQueue` (default limit 1000); each operation runs as its own task. Inserting into a full queue evicts the earliest-inserted finished operations; if every slot holds an unfinished operation, the request is rejected with `OutOfMemory` before the operation is launched. [`zallet-core/src/components/json_rpc/asyncop.rs` § `insert`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L276); [`zallet-core/src/components/json_rpc/asyncop.rs` § `AsyncOperation::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L113). See [JSON-RPC](../architecture/json-rpc.md). |
| Persistence | `wallet.dat`, one Berkeley DB file, plus the experimental payment-disclosure LevelDB; per-change writes, non-flushing on the scan path; witnesses, Orchard tree and best block checkpointed by `SetBestChain`; a flush thread. [`zcashd` `src/wallet/db.cpp` § `CDBEnv::Open`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/db.cpp#L72) | One SQLite file, the [wallet database](../glossary.md#wallet-database), with the upstream schema and the `ext_zallet_*` tables. Every connection of the [connection pool](../glossary.md#connection-pool) shares one write lock, so writes made through the pool are serialized. Atomicity depends on each operation's transaction boundary: `put_blocks` commits a scanned batch with its tree updates in one transaction, while a higher-level operation can span several commits. [`zallet-core/src/components/database.rs` § `Database::open`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L66); [`zallet-core/src/components/database/connection.rs` § `with_mut`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L210); [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `put_blocks`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2290). See [data model](../architecture/data-model.md#atomicity). |
| Notifications | `-walletnotify` on every `AddToWallet` call that does not fail on its required write, on a detached thread; `-blocknotify` and `-txexpirynotify` are node options. [`zcashd` `src/wallet/wallet.cpp` § `walletnotify`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3473) | None. `external.notify` is accepted in the configuration and `zallet start` warns that it is unused. [`zallet-core/src/commands/start.rs` § `warn_unused`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L157) |

![Component diagram: inside the zallet-zebra process, WalletRpcImpl inserts into OperationQueue, calls KeyStore decrypt_seed and the Database handle, and, from a queued send operation after verification and only if external.broadcast, calls ZebraChain broadcast_transaction; WalletSync takes ZebraChain snapshots, writes scanned batches through put_blocks and stores decrypted mempool transactions through a backend helper; KeyStore writes ext_zallet_keystore tables and reads the encryption identity file, whose path, like that of wallet.db, is a configurable default; Database writes wallet.db; ZebraChain reads zebrad's RocksDB state through ReadStateService, follows the indexer gRPC with TrustedChainSync, and calls zebrad's JSON-RPC.](../diagrams/g2-zallet-separate.svg)

*Figure G2-4. Zallet as a separate process beside zebrad, drawn to match
Figure G2-1. Omits: the launcher, the base `RpcImpl` methods, the four sync
tasks individually, the status channel and the [relock task](../glossary.md#relock).*

The principal structural differences follow from this table. Zallet reads the
chain at its own pace through snapshots rather than receiving callbacks. The
lag between wallet and node is exposed through the RPC-visible
[sync status](../architecture/sync-engine.md), derived from the observed tip
and the scanned heights, where zcashd publishes only the notifier-height metric
([`zallet-core/src/components/sync/status.rs` § `SyncSignals`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L42)).
Spending keys are never stored in plaintext, and the lock state belongs to the
decryption identities rather than to a master key. Chain state, notes and
tree data commit together in each `put_blocks` transaction rather than in a
periodic checkpoint, so nothing like the deferred zcashd checkpoint exists,
although other higher-level operations can span several commits. The
behavioural consequences are treated in [behaviour](behaviour.md).

## Open questions

1. The comment in `ChainTip` says it avoids `IsInitialBlockDownload` because
   that takes `cs_main`, yet `RunSaplingMigration` and `ChainTipAdded` take
   `cs_main` on the same thread
   ([`zcashd` `src/wallet/wallet.cpp` § `CWallet::RunSaplingMigration`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1481)).
   Whether this is intentional is not recorded.
2. RPC rescans call `ScanForWalletTransactions` with `isInitScan = false`, and
   both paths that enable Orchard tree updates require `isInitScan`. An RPC
   rescan therefore never rewinds, checkpoints or appends to the Orchard tree,
   whether or not a checkpoint exists; it still processes Orchard transaction
   metadata, and a periodic `SetBestChain` during it can persist the existing
   tree. This follows from the call path; it was not exercised, and whether
   Orchard witnesses for notes found by such a rescan are usable is not
   established here
   ([`zcashd` `src/wallet/rpcdump.cpp` § `ScanForWalletTransactions`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcdump.cpp#L151);
   [`zcashd` `src/wallet/wallet.cpp` § `isInitScan`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4735)).

## References

- [zcashd](../references.md#zcashd)
- [Zebra](../references.md#zebra)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zebra-rpc`](../references.md#zebra-rpc)
- [`age`](../references.md#age-crate)
- [UML](../references.md#uml)
