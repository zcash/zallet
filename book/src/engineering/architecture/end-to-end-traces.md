# End-to-end traces

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

Every consequence is derived from the source at the baseline; nothing was
executed.

The traces assume the [wallet build](../glossary.md#wallet-build) with the Zebra backend.

| # | Trace | Starts from | Diagram |
|---|---|---|---|
| 1 | receive | a new block with a note for the wallet | Figure A4-1 |
| 2 | reorganization then restart | a fork below the wallet tip | Figure A4-2 |
| 3 | mempool | a transaction to the wallet in the node's mempool | Figure A4-3 |
| 4 | account creation | `z_getnewaccount` | [Figure A8-4](keystore.md#z_getnewaccount) |
| 5 | payment by `z_sendmany` | `z_sendmany` | [Figure A10-1](transaction-construction.md#entry-points) |
| 6 | payment by `z_sendfromaccount` | `z_sendfromaccount` | [Figure A10-2](transaction-construction.md#entry-points) |
| 7 | PCZT round trip | `pczt_create` | Figure A4-5 |
| 8 | key import | `z_importkey` | Figure A4-6 |
| 9 | unlock and [relock](../glossary.md#relock) | `walletpassphrase` | Figure A4-7 |

## 1. Receive: block to balance

State before: the wallet is synced at height H−1, and the [sync status](../glossary.md#sync-status) is `Synced`. The node accepts block H, which contains an Orchard output worth more than the marginal fee to an address of a wallet account, in a transaction the wallet has not seen before.

1. `steady_state_iteration` takes a [chain snapshot](../glossary.md#chain-view) with `Chain::snapshot` and reads the view's tip, H. Because the tip changed, it raises the [sync boundary](../glossary.md#sync-boundary) and calls `SyncStatusWriter::set_tip(H)` ([`zallet-core/src/components/sync.rs` § `steady_state_iteration`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L956)).
2. [`locate_fork_point`](sync-engine.md#fork-location) returns the previous tip, so no rewind follows.
3. `steps::scan_block` queues block H on the [batch decryptor](sync-engine.md#batch-decryption-and-scanning-keys), scans it, and commits the mined note with `put_blocks` in one database transaction ([Data model](data-model.md#receive-path); [`zallet-core/src/components/sync/steps.rs` § `scan_block`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/steps.rs#L238)).
4. After the block loop, the iteration wakes the `data_requests` task, publishes its status and opens the mempool stream (trace 3) ([Sync engine](sync-engine.md#one-steady-state-iteration)).
5. On a later wake, `data_requests` fetches the whole transaction and commits its memo and outgoing data in a separate transaction ([Status and enhancement requests](data-model.md#status-and-enhancement-requests); [`zallet-core/src/components/sync.rs` § `data_requests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1347)).
6. A client calls `z_getbalances`. Once the [sync gate](../glossary.md#sync-gate) admits it, the response includes the note, in the field that [the balance buckets](data-model.md#get_wallet_summary-and-the-balance-buckets) decide ([`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156)).

The balance can include the note as soon as step 3 commits. A request that passes the gate while block H is being scanned can report the balance before H, because the handler does not wait for the scan. Step 5 runs on its own schedule: until it succeeds, the note has no memo unless an earlier mempool observation supplied one.

![Sequence of the receive trace from the chain snapshot to z_getbalances, with enhancement as a later, independent step.](../diagrams/a4-receive.svg)

*Figure A4-1. Receive: a block with a note for the wallet, through to the balance. Omits: the boundary update, the [shutdown-height](../glossary.md#shutdown-height) check, transparent outputs, the error outcomes of enhancement, and the `GetStatus` requests.*

## 2. Reorganization, then restart

State before: the wallet tip is H; transaction T, which pays the wallet, is mined at H; an [asynchronous operation](../glossary.md#asynchronous-operation) O has finished with `success` and is still in the queue. The node switches to a chain that forks below H.

1. `steady_state_iteration` sees a new tip and calls `set_tip`. [`locate_fork_point`](sync-engine.md#fork-location) returns F, which differs from the previous tip; F can be below the last block the two chains share.
2. `truncate_to_wallet_checkpoint(F)` commits the [rewind](data-model.md#truncate_to_height) at an achieved height c, which [can differ from F](sync-engine.md#fork-location). `begin_recovery(c)` then sets the status to `Recovering`, and the loop streams blocks from c+1, each committed in its own transaction ([`zallet-core/src/components/sync.rs` § `truncate_to_wallet_checkpoint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L702); [`zallet-core/src/components/sync/status.rs` § `begin_recovery`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L103)).
3. The operator restarts Zallet before the first replayed block commits. The recovery state, the previous tip held by the loop and the `OperationQueue` are lost ([Volatile state](sync-engine.md#volatile-state); [State inventory](data-model.md#state-inventory)).
4. On start, [`initialize`](sync-engine.md#initialization) resumes scanning from the durable state at c. `steady_state` then takes over, and the status becomes `Synced` under the [usual conditions](sync-engine.md#sync-status-and-the-sync-gate).

![Sequence of a reorganization, truncation, process restart and rescan.](../diagrams/a4-reorg-restart.svg)

*Figure A4-2. Reorganization, then a restart before the rescan finishes. Omits: the locator's fallback search, [tree divergence](../glossary.md#tree-divergence) recovery, the [history recovery](../glossary.md#history-recovery) task, the per-pool tree action, and transparent output handling in truncation.*

### State at each moment

The table assumes that the rewind lands at c < H, the restart happens before the first replayed block commits, and O was neither collected by `z_getoperationresult` nor evicted before the restart. Otherwise a restart sees the last committed progress, which can include T mined again and stored blocks above c.

| Item | Before the fork | After the truncation (step 2) | After the restart, before the rescan reaches the tip (step 4) | Owning symbol |
|---|---|---|---|---|
| `transactions` row of T, `mined_height` | H | row kept, `mined_height` `NULL` | `NULL` until a rescanned block contains T or a status response reports it mined; stays `NULL` if the new chain omits T | [`truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804), [`put_tx_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5746) |
| scan queue above c | scanned ranges up to H | removed | a range from c+1 to the new tip, with a priority that upstream chooses; `initialize` scans the part it selects | [`trim_scan_queue_to`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L5514), [`update_chain_tip`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L2266) |
| tree checkpoint | in every tree, at the heights that [the retention policy](data-model.md#commitment-tree-storage) keeps | each pool follows [the truncation rule](data-model.md#truncate_to_height), so a checkpoint at c can be absent | as after the truncation: the restart alone adds none | [`truncate_to_height_internal`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L4804), [`keeps_checkpoint`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api/ll/wallet.rs#L2237) |
| sync status reported by gated methods | `Synced` | `Recovering`, error -2 | `CatchingUp`, error -10, not `Recovering`: the recovery flag is not persisted | [`SyncSignals::status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59) |
| `z_getoperationstatus([O])` | O with status `success` | unchanged | `[]`, with no error: unknown IDs are filtered out | [`get_operation.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L23) |

If T is a transaction the wallet sent and the new chain omits it, its row stays unmined and its inputs remain excluded from note selection while it is unexpired ([Output locks](data-model.md#output-locks)).

## 3. A transaction seen in the mempool

State before: the wallet is at the tip; the node's mempool receives a transaction with a shielded note for the wallet.

1. After its block loop, and below the shutdown height, `steady_state_iteration` opens the [mempool stream](sync-engine.md#mempool) ([`backends/zebra/src/chain.rs` § `get_mempool_stream`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L437)).
2. The loop passes each transaction to `decrypt_and_store_transaction` with no mined height. One that involves the wallet gets a `transactions` row with `mined_height` `NULL`; balance queries report its note under `pending`, not `spendable`, or under `dust` ([Status and enhancement requests](data-model.md#status-and-enhancement-requests)).
3. When the block containing the transaction arrives, trace 1 runs, and `put_tx_meta` fills in the mined height of the same row.

The stream reports no removal: a transaction that leaves the node's mempool keeps its unmined row, and its note keeps its balance bucket.

![Sequence of the mempool stream from getrawmempool to the stored unmined transaction.](../diagrams/a4-mempool.svg)

*Figure A4-3. A transaction seen in the mempool, then mined. Omits: the branch ID lookup, error logging, and the shutdown check.*

## 4. Account creation

State before: the [keystore](../glossary.md#keystore) is unlocked and holds one mnemonic phrase; the wallet has scanned to height W.

`z_getnewaccount` commits the account before it requests the key reload, and does not wait for the reload. A caller that loses the response after the commit and retries creates another account. [Keystore](keystore.md#z_getnewaccount) gives the steps, the error codes and the sequence diagram.

## 5. Payment by `z_sendmany`

State before: the wallet is synced and unlocked, and the source account was derived from a mnemonic the keystore holds.

After its preflight checks, `z_sendmany` spawns an operation before it returns the operation ID. The operation can therefore have stored, verified and broadcast the transactions when the caller receives the ID, with which it polls `z_getoperationstatus` and collects the result with `z_getoperationresult` ([`zallet-core/src/components/json_rpc/asyncop.rs` § `insert`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L276)).

The store commits before verification and broadcast. [Transaction construction](transaction-construction.md#z_sendmany-and-z_shieldcoinbase) gives the state left by a failure at each step.

## 6. Payment by `z_sendfromaccount`

State before: as for trace 5, and the proposal selects no Sapling note; one that does [fails at proving](transaction-construction.md#z_sendfromaccount).

`z_sendfromaccount` runs the PCZT pipeline inside the request, with no sync gate and no operation. A relock between its two seed decryptions leaves the inputs unsigned, and strict signing returns -25. A successful caller receives `SendResult` only after the store, the verification and any enabled broadcast.

[Transaction construction](transaction-construction.md#z_sendfromaccount) gives the state left by a failure at each step.

## 7. PCZT round trip

State before: the wallet is synced and unlocked.

The client passes the PCZT through `pczt_create`, `pczt_prove`, `pczt_sign` and `pczt_extract`. `pczt_extract` stores the transaction only if the PCZT carries the `zcash_client_backend:proposal_info` field. No Zallet method broadcasts the returned hex: the client submits it by other means, and the wallet learns the mined height from a block scan (trace 1) or from a status or enhancement response. [Transaction construction](transaction-construction.md#the-pczt_-methods) lists what each method reads, writes and checks.

![Sequence of pczt_create, pczt_prove, pczt_sign and pczt_extract.](../diagrams/a4-pczt-round-trip.svg)

*Figure A4-5. PCZT round trip. Omits: `pczt_combine` and `pczt_inspect`, base64 decoding, and the per-input hint handling.*

## 8. Key import

State before: the wallet is synced; the keystore may be locked.

`z_importkey` encrypts the key, commits its account and ciphertext in one transaction, and then queues a decryptor reload, which affects only the blocks queued after it. A reload replays no block already processed ([Keystore](keystore.md#z_importkey); [Batch decryption and scanning keys](sync-engine.md#batch-decryption-and-scanning-keys); [`zallet-core/src/components/json_rpc/methods/import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88)). `z_importviewingkey` [requests no reload](sync-engine.md#batch-decryption-and-scanning-keys).

![Sequence of z_importkey through the atomic import and the decryptor reload.](../diagrams/a4-key-import.svg)

*Figure A4-6. Key import. Omits: the choice of birthday height from `rescan`, and error text.*

## 9. Unlock and relock

State before: the identity file is passphrase-encrypted, and `walletpassphrase` has unlocked the keystore for a timeout.

A `z_sendmany` operation that holds its spending key continues after the timeout or `walletlock` clears the identities. A later request that reaches seed decryption [fails with -20](keystore.md#behaviour-while-locked). [Lock state](keystore.md#lock-state) gives every transition and error ([`zallet-core/src/components/keystore.rs` § `unlock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L354)).

![Sequence of walletpassphrase, a spend, the relock and a refused spend.](../diagrams/a4-unlock-relock.svg)

*Figure A4-7. Unlock, spend, then relock. Omits: `unlock_on_terminal`, and the checks that the second spend passes before seed decryption.*

## Open questions

- Whether the recovery state should survive a restart, so that gated methods report -2 rather than -10 during the rescan, is not recorded in the source.

## References

- [`zcash_client_backend`](../references.md#zcash_client_backend), [`zcash_client_sqlite`](../references.md#zcash_client_sqlite), [`pczt`](../references.md#pczt).
- [Zebra](../references.md#zebra).
- [ZIP 374](../references.md#zip-374).
