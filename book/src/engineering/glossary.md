# Glossary

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

This glossary lists Zallet and zcashd-wallet terminology.
[Protocol references](protocol-references.md) gives the first-hand sources of
other terms. The entry format is in [Conventions](conventions.md#glossary).

## Terms

### Asynchronous operation

Aliases: async operation.

A process-local wallet request, identified by an ID of the form `opid-<UUID>`,
that clients use to query its state or collect its result
([JSON-RPC](architecture/json-rpc.md#asynchronous-operations)).

Source: [`zcashd` `src/asyncrpcoperation.h` § `AsyncRPCOperation`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/asyncrpcoperation.h#L40).

In Zallet: [`zallet-core/src/components/json_rpc/asyncop.rs` § `AsyncOperation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L106);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationId`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L24);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationQueue`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L259).

### Backend binary

An executable named `zallet-<backend>` that contains the whole wallet, compiled
together with the code for one [chain backend](#chain-backend). The only one
that Zallet ships is `zallet-zebra`. The [launcher](#launcher) selects one and
executes it.

In Zallet: [`zallet/src/main.rs` § `backend_binary_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L61);
[`zallet-core/src/config.rs` § `BackendName`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L36).

### Backup confirmation

The state, per mnemonic phrase, that `zallet confirm-backup` records and the
[backup confirmation gate](architecture/keystore.md#backup-confirmation-gate) consults.

In Zallet: [`zallet-core/src/components/keystore.rs` § `BackupStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L159);
[`zallet-core/src/components/keystore.rs` § `KeyStore::confirm_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L755);
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82).

### Batch decryptor

The task of the [sync engine](#sync-engine) that trial-decrypts queued blocks
and transactions with the account scanning keys it currently holds
([Batch decryption](architecture/sync-engine.md#batch-decryption-and-scanning-keys)).

Source: [`zcash_client_backend 0.26.0` `src/sync/decryptor.rs` § `Engine`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/sync/decryptor.rs#L327).

In Zallet: [`zallet-core/src/components/sync.rs` § `batch_decryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1467).

### Beta acknowledgement flag

A command-line flag with a name beginning
`--this-is-beta-code-and-you-will-need-to-`, which some commands require while
Zallet is in beta. The operator passes it to acknowledge that the result of the
command, such as an example configuration or a migrated wallet, will have to be
created again with a later release.

In Zallet: [`zallet-core/src/cli.rs` § `this_is_beta_code_and_you_will_need_to_recreate_the_example_later`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L141).

### Bind policy

The rule that decides whether the JSON-RPC server will listen on a configured
address. A loopback address is accepted. Any other address is refused at
startup unless the operator has explicitly accepted that the interface is
served without transport encryption.

In Zallet: [`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45).

### Chain backend

Aliases: chain source.

The implementation, for one full node, of the traits in `zallet-core` that
supply [chain views](#chain-view), the mempool and transaction submission. The
Zebra backend, in its own crate, is the only one.

In Zallet: [`zallet-core/src/components/chain.rs` § `Chain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L141);
[`backends/zebra/src/chain.rs` § `ZebraChain`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L59).

### Chain view

Aliases: chain snapshot.

The handle that `Chain::snapshot` returns for a captured chain tip. Not every
query through it is pinned to that tip
([Snapshot consistency](architecture/chain-interface.md#snapshot-consistency)).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L622);
[`zallet-core/src/components/chain.rs` § `Chain::snapshot`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L189).

### Consensus compatibility check

The comparison, made at startup, between the network upgrades and activation
heights that the node reports and those that this build of Zallet schedules.
Zallet refuses to start if a disagreement has already taken effect on the
node's chain, and sets a [shutdown height](#shutdown-height) if the first
disagreement is still ahead.

In Zallet: [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517).

### Emergency recovery phrase

The name that zcashd gives to the mnemonic phrase of its wallet, which exists
from version 4.7.0 ([Seeds and mnemonics](zcashd-gap/storage-and-keys.md#seeds-and-mnemonics)).
Zallet's counterpart of its confirmation is the
[backup confirmation](#backup-confirmation).

Source: [`zcashd` `src/wallet/rpcwallet.cpp` § `walletconfirmbackup`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L2210).

### Encryption identity file

The file, selected by `keystore.encryption_identity`, from which Zallet loads
the age identities of the [keystore](#keystore)
([Lock state](architecture/keystore.md#lock-state)).

In Zallet: [`zallet-core/src/config.rs` § `KeyStoreSection::encryption_identity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L180).

### Extension tables

The tables, with names beginning `ext_zallet_`, that Zallet adds to the wallet
database beside the tables of the upstream schema. They hold the ciphertexts
and age recipients of the [keystore](#keystore) and Zallet's own metadata.

Source: [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `ExtensionTransaction`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L509).

In Zallet: [`zallet-core/src/components/database/ext.rs` § `TABLE_WALLET_METADATA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/ext.rs#L25);
[`zallet-core/src/components/keystore/db.rs` § `TABLE_MNEMONICS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L60).

### Finalized floor

The lookup cutoff of the Zebra [chain backend](#chain-backend): the captured tip
minus `MAX_REORG_DEPTH`, saturating at zero. It is not the boundary of Zebra's
finalized state
([Snapshots and height resolution](architecture/chain-interface.md#snapshots-and-height-resolution)).

In Zallet: [`backends/zebra/src/chain.rs` § `ZebraChainView`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L239);
[`backends/zebra/src/chain.rs` § `resolve`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L250).

### Fork point

In Zallet, the common block that the block locator or the fallback search finds,
which can be below the last block that the two chains share
([Fork location](architecture/sync-engine.md#fork-location)).

In Zallet: [`zallet-core/src/components/chain.rs` § `ChainView::find_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L629);
[`zallet-core/src/components/sync.rs` § `locate_fork_point`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L510).

### Fund source

The parsed `fund_source` parameter, from which `pczt_create` and
`z_sendfromaccount` derive the spend policy of an account
([Fund source and spend policy](architecture/transaction-construction.md#fund-source-and-spend-policy)).

In Zallet: [`zallet-core/src/components/json_rpc/fund_source.rs` § `FundSource`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/fund_source.rs#L24).

### History recovery

The task of the [sync engine](#sync-engine) that scans the ranges of the scan
queue below the [sync boundary](#sync-boundary), in batches and in priority
order, until the history is complete back to the wallet birthday. It does not
handle reorganizations.

In Zallet: [`zallet-core/src/components/sync.rs` § `recover_history`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L1126).

### Keypool

Aliases: key pool.

The set of transparent keys that zcashd generates and stores ahead of use. Zallet
has none ([Address generation and change](zcashd-gap/behaviour.md#address-generation-and-change)).

Source: [`zcashd` `src/wallet/wallet.h` § `CKeyPool`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L107).

### Keystore

The component of Zallet that stores secret key material, encrypted with age, in
[extension tables](#extension-tables), and that decrypts it when a transaction
is to be signed. It stores mnemonic phrases, [legacy seeds](#legacy-seed) and
[standalone keys](#standalone-key).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L191).

### Keystore lock

Aliases: locked keystore.

The state of the [keystore](#keystore) in which it holds no age identity in
memory ([Behaviour while locked](architecture/keystore.md#behaviour-while-locked)).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::is_locked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L309);
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64).

### Launcher

The executable `zallet`, which selects the configured
[backend binary](#backend-binary) and runs it
([Launcher dispatch](architecture/startup-and-supervision.md#launcher-dispatch)).

In Zallet: [`zallet/src/main.rs` § `dispatch`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L220);
[`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181).

### Legacy account

Aliases: zcashd legacy account.

The account at ZIP 32 account index `0x7FFFFFFF`, which zcashd uses for the
funds outside its numbered accounts
([Legacy account handling](architecture/zcashd-migration.md#legacy-account-handling)).

Source: [`zcashd` `src/zcash/address/zip32.h` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/zcash/address/zip32.h#L76).

In Zallet: [`zallet-core/src/components/json_rpc/utils.rs` § `ZCASH_LEGACY_ACCOUNT`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L49).

### Legacy error code

Aliases: legacy code.

A numeric JSON-RPC error code of zcashd, which Zallet represents as `LegacyCode`
([Error codes](architecture/json-rpc.md#error-codes)).

Source: [`zcashd` `src/rpc/protocol.h` § `RPCErrorCode`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.h#L33).

In Zallet: [`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13).

### Legacy pool account

Aliases: legacy pool.

The [legacy account](#legacy-account) of the seed that
`features.legacy_pool_seed_fingerprint` selects, without the
[legacy Sapling child accounts](#legacy-sapling-child-account) of that seed
([The legacy pool account](architecture/transaction-construction.md#the-legacy-pool-account)).
`z_gettotalbalance` does not use it: it sums all accounts.

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1372);
[`zallet-core/src/components/json_rpc/payments.rs` § `is_legacy_pool_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1332).

### Legacy Sapling child account

Aliases: legacy Sapling child.

An account that represents one Sapling key derived by zcashd as a hardened child
of the [legacy account](#legacy-account), from which `legacy_address_index`
distinguishes it
([Accounts of migrated Sapling keys](architecture/keystore.md#accounts-of-migrated-sapling-keys)).

Source: [`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `Post470LegacySapling`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L81).

In Zallet: [`zallet-core/src/components/json_rpc/methods/list_accounts.rs` § `legacy_address_index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_accounts.rs#L136).

### Legacy seed

Aliases: legacy HD seed.

The 32-byte HD seed, generated directly as random bytes, of a zcashd HD wallet
from before version 4.7.0. It has no mnemonic phrase of its own
([Seeds and mnemonics](zcashd-gap/storage-and-keys.md#seeds-and-mnemonics)).

Source: [`zcashd` `src/wallet/wallet.cpp` § `GenerateNewSeed`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4204).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_legacy_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L783).

### Lock threshold

The largest number of blocks by which the fully scanned height can trail the
node's tip while the [sync status](#sync-status) still counts as synced. It is
the configuration option `sync.lock_threshold`, with default 100.

In Zallet: [`zallet-core/src/config.rs` § `SyncSection::lock_threshold`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L921).

### Lockstep

The requirement that selected wallet crates resolve identically in the lockfiles
of all workspaces, and that the shipped packages carry one version
([The lockstep rule](architecture/dependencies.md#the-lockstep-rule)).

In Zallet: [`utils/check-lockstep.sh` § `WALLET_CRATES`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/utils/check-lockstep.sh#L35).

### Master key

In an encrypted zcashd wallet, the random key (`CMasterKey`) that encrypts the
wallet's secret keys and that is itself stored encrypted under a key derived
from the wallet passphrase.

Source: [`zcashd` `src/wallet/crypter.h` § `CMasterKey`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/crypter.h#L39).

### Merchant terminal build

The build of Zallet, selected by the compile-time setting `zallet_build =
"merchant_terminal"`, that omits everything that handles spending keys: it can
watch for payments and cannot spend. The alternative is the [wallet
build](#wallet-build).

In Zallet: [`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L45).

### Minted mnemonic

A fresh 24-word mnemonic phrase that the
[zcashd wallet migration](#zcashd-wallet-migration) generates for the
[legacy account](#legacy-account) when the export supplies no usable phrase
([Stages](architecture/zcashd-migration.md#stages), stage 7).

In Zallet: [`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `mint_legacy_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1174);
[`zallet-core/src/commands/migrate_zcashd_wallet.rs` § `has_seedless_legacy_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/migrate_zcashd_wallet.rs#L1149).

### Opportunistic shielding

zcashd's selection of all available transparent outputs, not only as many as the
amount needs, when a send that can draw on several pools must spend transparent
funds ([Coin and note selection](zcashd-gap/behaviour.md#coin-and-note-selection)).

Source: [`zcashd` `src/wallet/wallet.cpp` § `SpendableInputs::LimitToAmount`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L7901);
[`zcashd` `src/wallet/wallet.cpp` § `opportunisticShielding`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L8076).

### Payment disclosure

An experimental feature of zcashd by which the sender of a Sprout payment could
prove to a third party that the payment was made, using data kept in a separate
database. Zallet has no counterpart.

Source: [`zcashd` `src/wallet/paymentdisclosure.h` § `PaymentDisclosure`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/paymentdisclosure.h#L121).

### Privacy policy

The parameter of the send methods that bounds what a transaction proposal may
reveal
([Privacy policy enforcement](architecture/transaction-construction.md#privacy-policy-enforcement)).

Source: [`zcashd` `src/wallet/wallet.h` § `PrivacyPolicy`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L783).

In Zallet: [`zallet-core/src/components/json_rpc/payments.rs` § `PrivacyPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L479).

### Proving slots

The two process-wide permits of the semaphore `PROVING_SLOTS`, shared by proving,
the finalization step of `pczt_extract` and the warm-up of the proving caches
([Building and proving](architecture/transaction-construction.md#building-and-proving)).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L165).

### Reconstructed mnemonic

The mnemonic phrase that the [zcashd wallet migration](#zcashd-wallet-migration)
derives from the [legacy seed](#legacy-seed) of a wallet with no recorded phrase
([Seeds and mnemonics](zcashd-gap/storage-and-keys.md#seeds-and-mnemonics)).

Source: [`zcash_keys 0.18.1` `src/keys/zcashd.rs` § `derive_mnemonic`](https://docs.rs/crate/zcash_keys/0.18.1/source/src/keys/zcashd.rs#L15);
[`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `derive_legacy_mnemonic_seed`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L26).

### Record type

The string at the start of the key of each Berkeley DB entry in `wallet.dat`,
such as `hdseed`, `chdseed` or `mnemonicphrase`, which says what the entry
holds.

Source: [`zcashd` `src/wallet/walletdb.cpp` § `ReadKeyValue`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/walletdb.cpp#L365).

### Relock

The automatic return of the [keystore](#keystore) to the locked state when the
timeout given to `walletpassphrase` expires
([Lock state](architecture/keystore.md#lock-state)).

In Zallet: [`zallet-core/src/components/keystore.rs` § `RelockTask`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L150).

### RPC warm-up

The startup state of zcashd that its JSON-RPC server reports as −28. Zallet
reuses the code for wallet state that is not available yet
([Gating](zcashd-gap/behaviour.md#gating-during-initial-block-download-warm-up-and-safe-mode)).

Source: [`zcashd` `src/rpc/server.cpp` § `fRPCInWarmup`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/server.cpp#L474);
[`zcashd` `src/rpc/protocol.h` § `RPC_IN_WARMUP`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.h#L54).

In Zallet: [`zallet-core/src/components/json_rpc/server/error.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L39);
[`zallet-core/src/components/json_rpc/methods/get_balances.rs` § `InWarmup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L173).

### Safe mode

zcashd's restriction of JSON-RPC methods while a chain warning is active, reported
as −2. Zallet reuses the code while its [sync status](#sync-status) is
recovering ([Gating](zcashd-gap/behaviour.md#gating-during-initial-block-download-warm-up-and-safe-mode)).

Source: [`zcashd` `src/init.cpp` § `OnRPCPreCommand`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/init.cpp#L306).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131).

### Shutdown height

The block height at which the [sync engine](#sync-engine) stops Zallet
deliberately, because the [consensus compatibility
check](#consensus-compatibility-check) found that the node and this build
disagree about the rules from that height.

In Zallet: [`zallet-core/src/components/sync.rs` § `shutdown_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L164).

### Signing hints

The global and per-input proprietary PCZT fields from which Zallet finds the
signing keys. Another producer can write the same fields
([The `pczt_*` methods](architecture/transaction-construction.md#the-pczt_-methods)).

In Zallet: [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `SigningHints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L91);
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `read_signing_hints`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L110).

### Smart time

The time that zcashd records for a wallet transaction when it first adds it, and
reports as `time`: the time of receipt or, for a transaction in a block, the
block time, capped at the time of receipt and raised to the time of the latest
earlier wallet entry. Entries dated more than 300 seconds after the receipt are
ignored.

Source: [`zcashd` `src/wallet/wallet.cpp` § `nTimeSmart`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L3424);
[`zcashd` `src/wallet/wallet.cpp` § `CWalletTx::GetTxTime`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L4504).

### Standalone key

A transparent private key or Sapling extended spending key that the
[keystore](#keystore) stores individually
([Key material paths](architecture/keystore.md#key-material-paths)). A key that
the [zcashd wallet migration](#zcashd-wallet-migration) stores this way can be
derived from a seed ([Key types](zcashd-gap/storage-and-keys.md#key-types)).

Source: [`zewif-zcashd 0.1.0-rc.9` `src/migrate/secrets.rs` § `build_secret_store`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/secrets.rs#L82).

In Zallet: [`zallet-core/src/components/keystore.rs` § `KeyStore::encrypt_and_store_standalone_transparent_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L866);
[`zallet-core/src/components/keystore.rs` § `KeyStore::decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L1047).

### Steady-state sync

The task of the [sync engine](#sync-engine) that applies each new block above
the wallet's tip in order, detects and resolves reorganizations and [tree
divergence](#tree-divergence), and follows the mempool.

In Zallet: [`zallet-core/src/components/sync.rs` § `steady_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L824).

### Sync boundary

The height that divides [steady-state sync](#steady-state-sync), above it, from
[history recovery](#history-recovery), below it. It never decreases while the
process runs
([The sync boundary and history recovery](architecture/sync-engine.md#the-sync-boundary-and-history-recovery)).

In Zallet: [`zallet-core/src/components/sync.rs` § `update_boundary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L282).

### Sync engine

The component of Zallet that keeps the wallet database consistent with the
chain. It runs four long-lived tasks: [steady-state sync](#steady-state-sync),
[history recovery](#history-recovery), the [batch decryptor](#batch-decryptor)
and the task that answers the transaction data requests of the wallet database.

In Zallet: [`zallet-core/src/components/sync.rs` § `WalletSync::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L160).

### Sync gate

The check `ensure_synced`, which admits certain wallet methods only while the
[sync status](#sync-status) is `Synced`
([The sync gate](architecture/json-rpc.md#the-sync-gate)).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131);
[`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047).

### Sync status

The process-local `SyncStatus` that the [sync engine](#sync-engine) publishes and
the [sync gate](#sync-gate) reads
([Sync status and the sync gate](architecture/sync-engine.md#sync-status-and-the-sync-gate)).

In Zallet: [`zallet-core/src/components/sync/status.rs` § `SyncStatus`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L28);
[`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59).

### Tree divergence

The condition in which the wallet's copy of a note commitment tree contradicts
the tree state that the chain reports, so that a scan or a tree update fails.
It can occur with the wallet on the best chain, so the search for a [fork
point](#fork-point) does not resolve it.

In Zallet: [`zallet-core/src/components/sync.rs` § `is_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L586).

### Tree recovery ladder

The sequence of progressively deeper rewinds that Zallet attempts after a
[tree divergence](#tree-divergence)
([Tree divergence and the recovery ladder](architecture/sync-engine.md#tree-divergence-and-the-recovery-ladder)).

In Zallet: [`zallet-core/src/components/sync.rs` § `TREE_RECOVERY_LADDER`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L557);
[`zallet-core/src/components/sync.rs` § `recover_from_tree_divergence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync.rs#L741).

### Uncovered Sapling key

Aliases: uncovered key.

A Sapling key of `wallet.dat` whose external incoming viewing key matches neither
scope of an account already exported, so that the
[zcashd wallet migration](#zcashd-wallet-migration) gives it an account of its
own
([Accounts of migrated Sapling keys](architecture/keystore.md#accounts-of-migrated-sapling-keys)).

Source: [`zewif-zcashd 0.1.0-rc.9` `src/migrate/accounts.rs` § `uncovered_sapling_keys`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9/source/src/migrate/accounts.rs#L419).

### Validation interface

The set of callbacks (`CValidationInterface`) through which the node part of
zcashd notifies its wallet, in the same process, of connected and disconnected
blocks and of mempool transactions. It takes the place that the [chain
backend](#chain-backend) and the [sync engine](#sync-engine) have in Zallet.

Source: [`zcashd` `src/validationinterface.h` § `CValidationInterface`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/validationinterface.h#L85).

### Wallet build

The default build of Zallet, selected by the compile-time setting `zallet_build
= "wallet"`, which includes the [keystore](#keystore) and every method that
creates or signs transactions. The alternative is the [merchant terminal
build](#merchant-terminal-build).

In Zallet: [`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L45).

### Wallet conflict

In zcashd, a wallet transaction that spends a transparent output, or reveals a
nullifier, that another wallet transaction also spends or reveals. zcashd lists
the conflicting transactions of each wallet transaction in the field
`walletconflicts` of its transaction responses, without regard to expiry
height.

Source: [`zcashd` `src/wallet/wallet.cpp` § `CWallet::GetConflicts`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.cpp#L1693);
[`zcashd` `src/wallet/rpcwallet.cpp` § `walletconflicts`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/rpcwallet.cpp#L159).

### Witness cache

The store of recent witnesses that zcashd keeps for each Sprout and Sapling note
([Chain following, witnesses and reorganization limits](zcashd-gap/behaviour.md#chain-following-witnesses-and-reorganization-limits)).

Source: [`zcashd` `src/wallet/wallet.h` § `WITNESS_CACHE_SIZE`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/wallet/wallet.h#L73).

### zcashd wallet migration

Aliases: zcashd import.

The command `zallet migrate-zcashd-wallet`, which reads `wallet.dat` and imports
its supported material into Zallet
([Durable boundaries](architecture/zcashd-migration.md#durable-boundaries),
[Re-import guard](architecture/zcashd-migration.md#re-import-guard)). It is unrelated to
schema migrations and to the Orchard-to-Ironwood migration of ZIP 318.

In Zallet: [`zallet-core/src/commands.rs` § `zcashd-import`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L44).

### ZIT-Revision

The line `ZIT-Revision: <revision>` in the description of a pull request from a
branch of the Zallet repository, which selects the revision of
`zcash/integration-tests` to run
([ADR 0010](adr/0010-stack-tests-in-integration-tests.md)).

Source: [`AGENTS.md` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L237).

In Zallet: [`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140).
