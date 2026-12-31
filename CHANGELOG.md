# Zallet Changelog

All notable changes to the **`zallet` user interface** are documented in this
file: the JSON-RPC methods, the command-line interface, the configuration file,
the wallet database and which releases can open it, and the published release
artifacts. It is written for the people who run Zallet and integrate against it,
and it covers that surface no matter which crate implements it.

Changes with a narrower audience are documented alongside the component they
affect:

- [`zallet-core/CHANGELOG.md`](zallet-core/CHANGELOG.md) — the Rust API shared by
  the backend binaries, for anyone implementing a chain backend against it.
- [`backends/zebra/CHANGELOG.md`](backends/zebra/CHANGELOG.md) — the
  `zallet-zebra` binary, for operators running the Zebra read-state backend.

The removed `zallet-zaino` binary's changelog, as of its last release, is at
[`v0.1.0-beta.3`](https://github.com/zcash/zallet/blob/v0.1.0-beta.3/backends/zaino/CHANGELOG.md).

All packages move in release lockstep and share one version number, so the
same release heading appears in each file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Prior to the 1.0.0 release, no Semantic Versioning is followed; all releases should
be considered breaking changes.

## [Unreleased]

### Changed

- The first sync of a wallet, and the recovery of its history, take less time.
- History recovery now holds up to three batches of blocks in memory at the same
  time. It held one before. To use less memory, decrease `recover_batch_size` in
  the `[sync]` section.
- The wallet gets the details of its transactions in batches, which takes less
  time.
- Sync takes less time for a wallet that has many transactions. Zallet adds an
  index to the wallet database when it opens it.
- `z_listunspent` takes less time for a wallet that has many unspent notes.
- From NU8, `z_sendmany`, `z_sendfromaccount` and `pczt_create` can pay the
  post-quantum P2SH receiver of a unified address (ZIP 273); previously they
  rejected such a payment. It reveals its recipient and amount like any other
  transparent payment, so it needs a privacy policy of
  `AllowRevealedRecipients` or weaker. Before broadcasting, Zallet checks that
  the post-quantum outputs of the transaction are exactly the requested
  payments. `z_viewtransaction` reports each post-quantum output as the unified
  address holding only that receiver, with a `tOut` that follows the P2PKH and
  P2SH outputs. `pczt_inspect` reports each post-quantum output in
  `transparent.outputs`, after the P2PKH and P2SH outputs, with the same form
  of address, and counts it in `fee_zat`. Before NU8, an address whose only
  receiver is post-quantum is refused with an invalid-parameter error saying
  so. Spending funds received at a post-quantum receiver, and shielding
  coinbase to one, are not supported.
- When `zebrad` refuses a transaction because it is non-standard or uses a
  frozen shielded pool, the error of the send operation now says "transaction
  rejected by the node" instead of "chain backend error". The inputs of the
  transaction still stay locked until it expires (#942).
- The encryption identity file can now contain a post-quantum `age` identity
  (`AGE-SECRET-KEY-PQ-1...`). Zallet 0.1.0-beta.6 and earlier cannot open a wallet
  that uses one. `init-wallet-encryption` rejects a file that contains both this
  type and an X25519 identity. `generate-encryption-identity` still makes an X25519
  identity, and existing wallets need no change.
- Zallet now rejects an `age` identity that has incorrect padding bits or a prefix in
  lowercase letters. `generate-encryption-identity` never wrote such an identity.

### Fixed

- The wallet now gets the details of each send that it finds during the recovery
  of its history. Before, a send without change could stay in the history without
  a recipient and an amount. Wallets with such sends get the missing details
  after the upgrade.
- Official Linux release archives, Debian packages and release images now
  include the `db_dump` utility needed by `migrate-zcashd-wallet`, along with
  its source archive, build instructions and notices (#1059).
  The `db_dump` utility is Berkeley DB 6.2.23. Its license is AGPL-3.0.
  If you use the release archive, keep the extracted directory intact,
  including `libexec/`.
  The command uses the bundled utility unless you specify `--zcashd-install-dir`.
  A failed dump no longer reports a missing utility just because `db_dump`
  is absent from `PATH`.
  When the bundled utility is absent on Linux, the command now prints a warning
  with the expected path before it uses the build-time copy or `PATH`.
  Errors from the lookup of the utility now contain the path.
- The JSON-RPC server now closes an HTTP/2 connection that sends too many small
  data frames (RUSTSEC-2026-0258). Before, it accepted them without a limit.
- A JSON-RPC client that has the RPC credentials can no longer stop Zallet with a
  crafted request. A deeply nested value in a request, such as the `amount` of a
  `z_sendmany` recipient, could overflow the stack (RUSTSEC-2026-0650). Such a
  request now gets an error.

## [0.1.0-beta.6] - 2026-12-30

### Changed

- `migrate-zcashd-wallet` now creates an account for each Sapling key that
  `zcashd` held outside a unified account: a spending account for each key from
  `z_getnewaddress` or `z_importkey`, and a view-only account for each key from
  `z_importviewingkey`. Funds received by these addresses are now detected and
  attributed to their account. Previously no account held a viewing key for
  them, so the funds appeared in no balance. `z_sendmany` can send the funds of
  the spending accounts; `z_sendfromaccount` and the PCZT methods cannot yet.
  Upgrading does not add these accounts to a wallet that 0.1.0-beta.5 or earlier
  migrated: migrate it again from the original `wallet.dat`, following "Wallets
  migrated with 0.1.0-beta.5 or earlier" in the book. The release packages do
  not include the `db_dump` tool that the migration needs (#1059); install it
  separately.
- `migrate-zcashd-wallet` now reads the legacy HD seed of a wallet that `zcashd`
  v4.6.0 or earlier last wrote, and gives the migrated wallet the mnemonic that
  `zcashd` would have derived from that seed on upgrade. Previously it did not
  read the seed and generated a new, unrelated mnemonic.
- `migrate-zcashd-wallet` now rejects a `wallet.dat` whose seed, mnemonic or
  unified full viewing key records are inconsistent: a record stored under a
  fingerprint other than its own, a mnemonic that is invalid in its recorded
  language, plaintext and encrypted seed records that name different seeds, or
  a unified full viewing key for another network.

### Fixed

- `z_sendmany` can now send from the address of a key imported with
  `z_importkey` (#582). Previously it refused with "Invalid from address, no
  payment source found for address." (-5). It needs no mnemonic in the wallet,
  returns change to the key's internal address, and answers -13 while the wallet
  is locked. `z_sendfromaccount` and the PCZT methods still cannot spend these
  funds.
- `z_sendmany` now answers -13 instead of -20 when the wallet is locked, for
  accounts with a mnemonic too.
- Debian packages now install the dependency license notices in
  `/usr/share/doc/zallet/copyright`. In beta.5 a duplicate archive entry
  overwrote those notices during extraction (#1084).
- Accounts representing legacy Sapling child keys are no longer mistaken for
  their parent ZIP 32 account (#1014). They are excluded from legacy-pool
  resolution and numeric account selection; numeric selection with no eligible
  seeds reports that the account has not been generated. `z_sendmany` spends
  from them with their own stored key; the other send methods, PCZT creation
  and bare Sapling extended full viewing-key export refuse unsupported
  account-level derivation instead of deriving the parent key. For these
  accounts, `z_listaccounts`, `z_getaccount` and `listaddresses` now return a
  new `legacy_address_index` field and omit the account index (`account`,
  `zip32_account_index`). Sapling derivation paths include the hardened child
  index.
- `migrate-zcashd-wallet` now scans from genesis when nothing in the
  `wallet.dat` shows when the wallet was first used, for example because it was
  backed up before its addresses received anything (#1082). Previously it
  scanned from the chain tip, so funds received before the migration did not
  appear in any balance, unless `--no-scan` was given.
- The `.provenance.json` files for Linux archives and Debian packages now
  identify the image for the matching architecture (#1068). In beta.5 the
  image name was missing and arm64 packages referenced the amd64 image.
- Zallet no longer shuts down when it cannot store the data it fetched for one
  transaction (#568). Previously the failed request stayed queued, so Zallet
  could exit again on every start. It now logs a warning, continues with the
  other requests, and retries the failed one later.

## [0.1.0-beta.5] - 2026-12-17

### Added

- Support for NU8. Zallet follows NU8 on Mainnet from height 3,685,000 and on
  Testnet from height 4,726,000, and `regtest_nuparams` accepts the NU8
  consensus branch ID, so a regtest chain can schedule NU8.
- `getrawtransaction` and `decoderawtransaction` report the coinbase bundle of
  a v7 coinbase transaction as a `coinbase` object, with the fields
  `blockHeight`, `blockSubsidy`, `blockSubsidyZat`, `lockboxDeposits`,
  `coinbaseData` and, if the miner answered a poll, `minerPoll`. A v7 coinbase
  transaction has no transparent input, so its `vin` is empty and has no
  `coinbase` entry: detect it by the `coinbase` object instead.

- A `database.max_connections` configuration option overrides the wallet
  database connection pool size. When unset (the default), Zallet sizes the
  pool automatically from the CPU count, floored so that foreground JSON-RPC
  and CLI work is never starved by the connections the sync engine retains.
  Setting it at or below that number starves wallet operations, so it is
  intended mainly for regression testing, not production use.

### Changed

- The release signing key is no longer available to the release job that
  builds the standalone archives and `.deb` packages from repository-controlled
  packaging inputs. The artifacts are now signed in a separate job that runs no
  repository code and signs only files matching the digests recorded at build
  time. The published artifacts, their names and the signing key are unchanged.
- `z_sendmany`, `z_sendfromaccount`, `pczt_create` and `z_shieldcoinbase` now
  select inputs so that the transaction is at most 320,000 bytes, the default
  relay limit of ZIP 273, and reject a request that cannot fit. Previously the
  bound was the 2,000,000-byte block size, so a larger transaction could be
  created that nodes following ZIP 273 refuse to relay.
- From NU8 activation, `z_sendmany`, `z_sendfromaccount`, `pczt_create` and
  `z_shieldcoinbase` reject a transaction that has a Sapling output together
  with transparent inputs or notes from another shielded pool, which ZIP 219
  forbids wallets from creating, with an `InvalidParameter` (`-8`) error.
  Previously `z_sendmany` and `z_shieldcoinbase` accepted the request and the
  operation failed later with a transaction-building error. Sending to a Sapling
  address still works when the transaction is funded solely from Sapling notes;
  it is rejected when it would also spend transparent or Orchard funds, even if
  the Sapling notes spent would have covered the Sapling outputs.
- Opening the wallet database now applies the schema migrations of the NU8
  wallet crates. Zallet 0.1.0-beta.4 and earlier cannot open it afterwards, so
  back it up before upgrading if you may need to roll back.
- Zallet refuses to start when `consensus.regtest_nuparams` activates a network
  upgrade below the height of an earlier one. It previously accepted such a
  schedule.
- Sapling, TEX and unified addresses whose Bech32 or Bech32m encoding has
  invalid padding are rejected, as ZIP 173, ZIP 316 and ZIP 320 require.
- `z_sendmany`, `z_sendfromaccount` and `pczt_create` reject, with an
  invalid-parameter error naming the recipient, a payment that would go to the
  post-quantum P2SH receiver of a unified address. Zallet cannot pay such a
  receiver. A unified address whose only payable receiver is one is rejected
  before the privacy policy is checked.
- The `pczt_*` methods reject a PCZT that spends the same transparent outpoint
  twice or sets invalid transaction-modification flags, with the "Invalid PCZT"
  error.
- From NU8, the fee of a transaction counts one logical action per 160 bytes of
  P2PKH and P2SH inputs, up from 150 (ZIP 317 Revision 3).
- A payment to one of the wallet's transparent addresses extends the range of
  addresses the wallet issues only once it has 100 confirmations. Until then, a
  request for an address past the gap limit still fails.
- `z_listunifiedreceivers` reports a unified address's transparent receiver only
  when it is a P2PKH or P2SH receiver; a post-quantum P2SH receiver is omitted.
- `getrawtransaction` and `decoderawtransaction` return an error, rather than
  panicking, when a transaction's authorizing data commitment cannot be computed.
- The wallet database file is now created with a protected owner-only ACL on
  Windows, matching the owner-only mode `0600` it already used on Unix
  (previously it inherited the data directory's access control there). An
  existing database file is still tightened on Unix only.
- `zallet rpc` now accepts bare values for known string parameters, preserves
  JSON-quoted strings, and validates known methods' positional argument counts
  locally. Methods unknown to this Zallet binary retain JSON-only parameter
  parsing without a local count check.
- `zallet migrate-zcash-conf` now migrates the `rpcuser` / `rpcpassword`
  credential of a `zcash.conf` to an `[[rpc.auth]]` entry holding a salted hash
  of the password (#306). Both options were previously dropped without a
  warning, so the migrated wallet did not accept that credential. The command
  now warns, and migrates no credential, when `rpcuser` contains `:`, is the
  reserved `__cookie__`, or repeats the username of an `rpcauth` entry. An
  `rpcpassword` with a missing or empty `rpcuser` is migrated with an empty
  username, with a warning. The command also warns about, and no longer
  migrates, an `rpcauth` entry for `__cookie__`, which produced a
  configuration that Zallet refused to start with.

### Fixed

- `zallet migrate-zcashd-wallet` no longer mistakes unrelated imported
  accounts for the synthesized seedless legacy account, which could cause
  unnecessary mnemonic generation or duplicate legacy account derivations
  during migration (#1013).

- `z_listtransactions` no longer fails with `Data DB is corrupted: Invalid memo
  data` for an account whose history contains an output with a memo that is
  not valid UTF-8 text (#794). Any sender can attach such a memo, and it made
  the whole history of both the receiving and the sending account unreadable,
  including after a restart. Such an output is now listed with its `memo` as
  the hex of the full 512-byte memo, as `z_viewtransaction` reports it.
  Arbitrary (`0xff`-type) memos are now rendered the same way; they were
  previously rendered as 511 bytes of hex without the leading type byte.
- `z_getnewaccount` on a synced wallet no longer makes `getwalletstatus` lose
  its `wallet_tip` and `fully_synced_height`, hide every shielded balance, and
  fail spends with an insufficient-balance error until the next block arrives
  (#941). The new account's birthday is now the block after the wallet's tip
  rather than the tip itself, so creating it no longer rewinds the wallet's
  already-scanned tip block. If wallet sync scans that block before the account
  is created, the birthday is chosen again; if the node's chain view stays
  behind the wallet, the call fails with the in-warmup error instead of
  rewinding the wallet to the view's tip.
- `z_sendmany`, `z_sendfromaccount` and `pczt_create` now reject a payment of
  less than 54 zatoshis to a transparent address (P2PKH, P2SH or TEX) as an
  invalid parameter, instead of building, signing and recording a transaction
  that the node then refuses as non-standard (#942). The rejected transaction
  was kept in the wallet as pending, so the account's balance was reduced and
  the notes it spent stayed unavailable until it expired, about 40 blocks
  later. The threshold is the dust rule zcashd and zebra apply when relaying.
- Wallet JSON-RPC methods no longer risk waiting forever for a database
  connection while wallet sync is running (#708). Methods that use both the
  database and stored key material (`z_getnewaccount`, `z_recoveraccounts`,
  `z_getaddressforaccount`, `z_getbalanceforaccount`, `z_viewtransaction`,
  `z_importkey`, `z_exportkey`, `z_exportviewingkey`, `z_sendmany`,
  `z_sendfromaccount`, `z_shieldcoinbase`, `pczt_sign`, `pczt_extract`,
  `signmessage`) previously held one pooled connection while acquiring
  another, which could deadlock them (and starve every other wallet RPC,
  including `z_listaccounts` and `getwalletinfo`) once sync's long-lived
  connections had consumed the rest of the pool. On small machines this was
  reachable from a fresh wallet: `z_getnewaccount` could hang before any
  account existed. The pool's CPU-derived default sizing honours container
  CPU quotas, so a container limited to one or two CPUs was the most common
  way to hit this. The connection pool is now also always sized with headroom
  above the connections sync retains.
- `migrate-zcash-conf` now parses `zcash.conf` lines as `zcashd` does (#981): a
  `#` comment is removed from the whole line, a line left empty is skipped, and
  spaces, tabs, carriage returns and line feeds around the option name and the
  value are trimmed. `testnet= 1` previously migrated to `network = "main"`
  without an error, `testnet = 1` failed with `Unknown zcashd option`, and an
  indented comment or a line of only spaces failed with `Invalid line`. Other
  whitespace, such as a no-break space, is no longer removed from the end of a
  value.
- `z_sendmany` and `z_shieldcoinbase` can spend transparent outputs held by a
  P2SH address imported from a multisig redeem script when the wallet holds
  enough member keys to meet its signature threshold (#797). These spends
  previously failed with "Error: Query returned no rows". If too few keys are
  available, transaction construction reports "Missing signing key" instead.
- `z_sendmany` and `z_shieldcoinbase` report "Missing signing key" when spending
  from a transparent pubkey imported without its private key, instead of
  "Error: Query returned no rows".
- `signmessage` reports "Private key not available" for a transparent pubkey
  or address imported without its private key, instead of
  "Error: Query returned no rows". P2SH addresses remain unsupported.
- `migrate-zcashd-wallet` now aborts when the `wallet.dat` contains a database
  key it cannot parse, unless `--allow-warnings` is passed (#444). The flag was
  applied backwards to this first parsing step: by default such a record was
  reported on standard error and left out of the migration, while
  `--allow-warnings` made it fatal.
- `migrate-zcash-conf` now prints its warnings to standard error instead of
  standard output (#982). With `-o -` and `--allow-warnings`, the warnings were
  written ahead of the config, so redirecting standard output to a file
  produced a `zallet.toml` that did not parse.

## [0.1.0-beta.4] - 2026-11-01

### Added

- The `zallet backup` command writes a consistent, integrity-checked snapshot
  of the wallet database to a backup file using SQLite's Online Backup API
  (the manual backup command contemplated by #49 and #195). It works whether
  or not the wallet is running: a backup of a running wallet is a
  transaction-consistent snapshot taken without blocking it, and the command
  fails loudly rather than running forever if sustained wallet writes keep
  the copy from completing. Scheduled periodic backups from inside the
  running process remain tracked in #195.
- NU7 support in ordinary builds. Zallet follows the NU7 network upgrade on
  Mainnet (height 3,543,405) and Testnet (height 4,465,026), and
  `regtest_nuparams` accepts the NU7 consensus branch ID without building with
  `--cfg zcash_unstable="nu7"`. Upgrade before the network you run on reaches
  its activation height, together with a `zebrad` that also follows NU7.

### Changed

- JSON-RPC responses still give unified addresses and viewing keys in their
  ZIP 316 Revision 0 form (`u1…`, `uview1…`, `uivk1…`). A unified address or
  viewing key that Revision 0 cannot represent — one with no shielded
  component, one carrying metadata such as an expiry, or a viewing key with a
  P2SH item — is given in its Revision 2 form (`zu…`/`tu…`, `uvf…`, `uvi…`)
  instead. Both revisions are accepted as input.
- `z_sendmany` rejects a Sprout recipient address with
  `RPC_INVALID_PARAMETER` ("Sending funds into the Sprout pool is no longer
  supported."), as `zcashd` did, when it builds the payment request.
- `z_sendmany` fails for a recipient unified address that has expired, or whose
  ZIP 316 Revision 2 expiry height is earlier than the expiry height of the
  transaction that would pay it.
- `zallet generate-encryption-identity` now creates the identity file with a
  protected owner-only ACL on Windows, matching the owner-only permissions it
  already used on Unix (previously the file inherited the destination
  directory's access control there), and publishes it with a write-through
  rename on Windows, so the identity is durable before the command reports
  success.

### Deprecated

- `indexer.db_path`. It has no effect, and Zallet logs a warning when it is set.

### Removed

- The `zaino` chain backend and its `zallet-zaino` binary. The release
  tarballs, Debian packages, and Docker images no longer contain it. A config
  file with `backend = "zaino"` must change to `backend = "zebra"`. The `zebra`
  backend requires a `zebrad` built with the `indexer` feature, an
  `[indexer.read_state_service]` config section, and `zebrad`'s state directory
  on the same host. The wallet database needs no migration. The `zaino`
  directory in the data directory is no longer used, and you can delete it.
- No chain backend currently runs on macOS or Windows, because the `zebra`
  backend is Linux-only.


### Fixed

- `z_viewtransaction` no longer panics when it cannot find the output
  that a transparent input spends: the previous transaction is unknown to the
  node, or has no output at that index. That input is left out of `spends`,
  and `fee` is omitted. A failed lookup of the previous transaction now returns
  an RPC error.
- `migrate-zcashd-wallet` now includes un-mined transactions when estimating
  the wallet birthday. An expired or conflicted transaction still shows that
  the wallet's addresses were in use around its expiry height, so history near
  such a transaction is no longer at risk of being skipped by the post-import
  scan.
- `migrate-zcashd-wallet` no longer raises the wallet birthday to the Sapling
  activation height. A zcashd wallet may predate Sapling, so evidence of
  earlier activity now sets the birthday directly, and a wallet with no usable
  evidence at all falls back to the genesis height instead of Sapling
  activation.
- `migrate-zcashd-wallet --help` no longer says that a local `zcashd`
  installation is required. The `--zcashd-install-dir` flag is optional: by
  default Zallet uses the Berkeley DB 6.2 `db_dump` it vendors, falling back to
  one on the `PATH`.
- Fixed a race that could leave wallet data requests unprocessed. The sync task
  now signals data-request processing after new blocks are stored. It also
  signals after each mempool transaction is stored.
- `z_listunspent` no longer fails the entire request when a note's memo cannot
  be read — because the stored memo cannot be decoded (for example a text memo
  containing invalid UTF-8), or because the database layer does not support
  memo lookups for the note's pool. The note is reported with its `memo` and
  `memoStr` fields omitted, and a warning identifying the note is logged. A
  note whose memo the wallet has not yet fetched likewise omits the memo
  fields, instead of reporting the placeholder text `TODO: Always enhance
  every note` in the `memo` field (which is documented as hexadecimal).
- `migrate-zcashd-wallet` now records the P2SH addresses of the redeem scripts it
  imports (from zcashd's `importaddress <redeemscript>` and
  `addmultisigaddress`) as exposed. Such an address was in use outside the wallet
  before it was imported, but it has no derivation, so it was reached by neither
  the exposures recorded in the migrated wallet nor the gap-limit inference that
  covers derived receivers; one that had never appeared in a wallet transaction
  was left with no exposure height at all. One consequence is that
  `listaddresses`, which reports only exposed addresses, did not surface it where
  `zcashd` did.
- `migrate-zcashd-wallet` no longer aborts when a `zcashd` wallet's watch-only
  pubkeys (from `importpubkey`) include one whose address the Zallet wallet already
  tracks. Every such pubkey was registered regardless, and the wallet rejects an
  import of key material another account holds, so migrating a second `zcashd`
  wallet that shared a watched key failed with a database error *after* the import
  had committed. A pubkey whose address *another* account already holds is now
  left alone. One the importing account itself holds is still registered, which
  upgrades a row imported by address alone -- as `zallet import-address` creates
  -- with its public key, and exposes it.

## [0.1.0-beta.3] - 2026-08-24

### Added

- `z_listunspent` transparent coinbase outputs now include a `blockstomaturity`
  field reporting the number of blocks remaining until the output reaches
  maturity and becomes spendable.
- `zallet import-address` CLI command for importing a transparent address as
  watch-only, given the bare address string, its hex-encoded public key
  (P2PKH), or its redeem script (P2SH). A bare-address import stores no key
  material; importing the corresponding public key or redeem script later
  upgrades it in place. The address is imported into the legacy `zcashd`
  account (per `features.legacy_pool_seed_fingerprint`) unless `--account`
  names another account. By default the command queues a rescan from the
  account's birthday so the next `zallet start` discovers the address's
  history; `--no-rescan` skips this and does not require the chain backend to
  be reachable. This encompasses the behavior of `zcashd`'s `importaddress`
  and of the `z_importaddress` JSON-RPC method. Funds received by an address
  imported without key material contribute to account balances but are never
  selected for spending.
- `signmessage` RPC method: signs a message with the private key of a
  transparent P2PKH address, producing a signature that `verifymessage` (and
  `zcashd`) accepts. The wallet must be unlocked. The address's key may be
  HD-derived from the wallet seed or a standalone imported key; signing with
  an ephemeral (ZIP 320) address is refused, as those addresses are internal
  to transaction construction.
- A global sync lock that blocks wallet usage while Zallet’s view of the chain
  is not trustworthy. The balance and spend RPC methods (`z_getbalances`,
  `z_getbalanceforaccount`, `z_gettotalbalance`, `z_listunspent`,
  `z_getnotescount`, `z_sendmany`, `z_shieldcoinbase`, `pczt_create`,
  `pczt_extract`) return an error both while the wallet is still catching up to
  the chain tip (analogous to `zcashd`’s initial block download) and while it is
  recovering from a chain reorganization (analogous to safe mode).
- The `sync.lock_threshold` config option, controlling how far the wallet may
  lag the chain tip before it is considered to be catching up rather than synced
  (default 100).
- `getwalletstatus` now reports a `locked` field indicating whether the wallet
  is currently usable.
- The `rpc.allow_insecure_remote_bind` config option (default `false`),
  explicitly opting in to serving plaintext JSON-RPC on a non-loopback
  `rpc.bind` address.

- The `zallet repair check-witnesses` command, which reports the block ranges
  that must be rescanned to rebuild missing witness data for the wallet's
  spendable notes, and can queue them for rescanning with `--queue-rescan`.
  Note it only examines notes the wallet holds, so a clean result does not prove
  the wallet's note commitment trees agree with the chain's.
- `migrate-zcashd-wallet --allow-partial-import` flag, permitting a migration
  to complete even when some accounts or transparent spending keys in the
  `zcashd` wallet could not be imported. The skipped items are reported as
  warnings; they remain accessible only via the original `wallet.dat` file.
- The `confirm-backup` command, which records that a mnemonic seed phrase
  generated by Zallet has been backed up. It asks the operator to read three
  randomly chosen words back from their own copy of the phrase, obtained with
  `export-mnemonic`; Zallet never displays a recovery phrase itself. This
  replaces `zcashd`'s `zcashd-wallet-tool`, which had to export every wallet
  secret to a plaintext file in order to show the phrase.
- `migrate-zcashd-wallet` now supports migrating regtest wallets. A regtest
  chain's activation schedule lives in node configuration rather than in
  `wallet.dat`, so the migration derives it from the wallet database's own
  configured network parameters; the two therefore always agree.
- `migrate-zcashd-wallet` now mints a fresh BIP 39 mnemonic when migrating a
  pre-Sapling wallet that has no HD seed. The minted seed never existed in
  zcashd, so backups of `wallet.dat` do not cover it; the migration prints a
  warning to that effect.

### Changed

- `zallet start` now completes chain-backend construction and consensus checks
  before opening or migrating the wallet database. If startup exits or is
  cancelled, tasks started by the backend, RPC server, or wallet sync engine
  are cancelled instead of detached.
- The `z_sendmany`, `z_shieldcoinbase` and `z_sendfromaccount` operation results
  now include a `broadcast` field reporting whether the transactions were
  submitted to the network. It is `false` when `external.broadcast` is disabled:
  the transactions are still built and recorded in the wallet (marking their
  inputs pending-spent), but nothing else in the response distinguished that
  from a completed send.
- `zallet start` now warns that `external.export_dir` and `external.notify` are
  set but not yet implemented, alongside the other not-yet-implemented options
  it already reports. Both are accepted, documented, and migrated from `zcashd`
  configuration, so a migrated wallet previously lost the behaviour silently.
- The `keystore.require_backup` config option is now implemented; previously it
  was accepted and ignored. While it is in effect, `z_getnewaccount`,
  `z_recoveraccounts`, and `z_getaddressforaccount` refuse to derive from a
  mnemonic seed phrase whose backup has not been confirmed with
  `confirm-backup`, returning error code `-18`. Spending is unaffected, as is
  receiving to addresses the wallet has already derived, and accounts that no
  mnemonic covers (those from an imported viewing key) are never gated.

  A phrase imported with `import-mnemonic` needs no confirmation, since the
  operator necessarily had it in order to type it in. One generated by
  `generate-mnemonic`, or imported from a `zcashd` wallet by
  `migrate-zcashd-wallet` (ZeWIF does not carry `zcashd`’s own record of
  whether a backup was confirmed), does.

  The default is now network-dependent, matching `zcashd`: `false` on regtest,
  `true` elsewhere. The wallet database records confirmation per phrase, and
  existing databases are migrated automatically when opened — **they carry no
  record of any prior confirmation, so an existing wallet whose phrase Zallet
  generated will refuse to derive further accounts or addresses until
  `confirm-backup` is run against it** (or `keystore.require_backup` is set to
  `false`).
- `export-mnemonic` can now name the mnemonic to export by its ZIP 32 seed
  fingerprint (`--seedfp`), and falls back on the wallet’s only mnemonic if
  neither that nor an account UUID is given. Previously an account UUID was
  required, so a freshly generated mnemonic — one with no accounts derived from
  it yet — could not be exported at all.
- `zallet start` now refuses to open the JSON-RPC endpoint on a non-loopback
  `rpc.bind` address unless `rpc.allow_insecure_remote_bind` is enabled, and
  logs a prominent security warning when it is. The RPC interface is served
  over plaintext HTTP, so a non-loopback bind exposes RPC credentials and
  wallet passphrases to the network path; remote access should instead go
  through an authenticated, encrypted tunnel such as SSH port forwarding or a
  VPN. Previously any bind address was accepted without a warning.
- The `help` JSON-RPC method (and `zallet rpc help`) now omits regtest-only
  methods (currently just `stop`) unless the node is running on the regtest
  network, matching the "method not found" error those methods return on other
  networks.

- `getwalletinfo`’s `mnemonic_seedfp` field now reports the wallet’s ZIP 32 seed
  fingerprint, instead of the placeholder string `"TODO"`. It is present only
  when the wallet holds exactly one mnemonic phrase: `zcashd` had at most one per
  wallet and omitted the field when it had none, while a Zallet wallet may hold
  any number, and there is no one fingerprint to report when it holds several.

  A new `mnemonic_seedfps` field lists every ZIP 32 seed fingerprint the wallet
  holds, in lexicographic order, so a wallet with several phrases is no longer
  unreportable. It is empty when the wallet holds no mnemonic phrases, and is
  omitted — along with `mnemonic_seedfp` — only when the key store could not be
  queried, which is what distinguishes a wallet with no phrases from a failed
  lookup. Use `z_listaccounts` to learn which phrase an individual account
  derives from.

  Note that Zallet reports the fingerprint in its ZIP 32 bech32m encoding
  (`zip32seedfp1…`), as `z_listaccounts` already does, whereas `zcashd` reported
  the `uint256` hex form.

### Fixed

- `migrate-zcashd-wallet` now marks the addresses of imported standalone
  transparent spending keys (from zcashd's `importprivkey`) as exposed, so
  `listaddresses` surfaces them even if they were never funded, as `zcashd`
  did. Addresses that are also seed-derived receivers of an imported account
  are excluded — both here and in the watch-only pubkey registration — so
  they keep the gap-limit-inferred exposure that seed recovery depends on.
- `migrate-zcashd-wallet` prints the backup reminder before reporting an
  error from the post-import registration and verification steps.
- The `__cookie__` JSON-RPC username is now actually reserved. It is documented
  as belonging to the cookie credential that Zallet generates at startup, but a
  `[[rpc.auth]]` entry could claim it: Zallet warned, skipped cookie generation,
  and served that name with the configured password, so a configured credential
  gained access under the username clients treat as the short-lived,
  filesystem-permission-protected cookie. Zallet now refuses to start if a
  `[[rpc.auth]]` user is named `__cookie__`, and always generates its cookie.
  `zallet add-rpc-user __cookie__` is rejected for the same reason, instead of
  printing a config block that would not start.

  Anyone who relied on configuring `__cookie__` as an ordinary RPC user must
  rename that `[[rpc.auth]]` entry before upgrading, and update the clients
  using it.
- `migrate-zcashd-wallet` now passes a fallback network to the wallet parser
  for regtest wallets. A pre-Sapling wallet (zcashd < 5.0.0) has no
  `networkinfo` record; without a fallback, parsing failed with "wallet has no
  networkinfo record". The fallback is derived from the wallet database's
  configured network type.
- A regtest wallet's transactions mined under NU6.3 (Ironwood) no longer fail
  to import with "Consensus branch ID not known". Bumped `zewif-zcashd` to
  0.1.0-rc.5, which includes NU6.3 in the regtest activation schedule.
- `migrate-zcashd-wallet` no longer aborts with "Consensus branch ID not known"
  when the `zcashd` wallet contains an unmined transaction with a zero expiry
  height, such as an imported coinbase transaction. The importer stores such a
  transaction with neither a mined height nor a usable expiry height, and the
  read-back it performs to tally the import then had no epoch from which to
  select a consensus branch ID. Fixed upstream by bumping the librustzcash
  wallet crates, which now fall back to the wallet's view of the chain tip
  (zcash/librustzcash#2975).
- Updated transitive dependencies flagged by `cargo audit`: `crossbeam-epoch`
  0.9.18 → 0.9.20 (RUSTSEC-2026-0204, invalid pointer dereference in
  `fmt::Pointer`), the yanked `num-bigint` 0.4.7 and `spin` 0.9.8 to their
  current releases, and `i18n-embed-fl` 0.10.0 → 0.10.1, which replaces the
  unmaintained `proc-macro-error2` (RUSTSEC-2026-0173) with its maintained
  successor.
- `z_sendmany` and `pczt_create` now select inputs only from the value pools
  named by the `fromaddress`'s receivers, as the `z_sendmany` documentation
  already promised: a bare Sapling address or Sapling-only unified address no
  longer draws on the account's Orchard notes, and an Orchard-only unified
  address no longer draws on its Sapling notes. (An Orchard receiver permits
  both the Orchard and Ironwood pools, since payments to Orchard receivers are
  accounted to the Ironwood pool once it is active.) Previously any shielded
  `fromaddress` permitted selection from all of the account's shielded pools.
- The JSON-RPC server now rejects HTTP request bodies larger than 10 MiB (the
  request-size limit the RPC server already enforced after parsing) with
  `413 Payload Too Large` before buffering them (GHSA-m539-482m-q66j).
  Previously the version-compatibility middleware buffered the complete
  request body into memory without a size limit, allowing an authenticated
  caller to exhaust wallet memory with a single oversized request. A request
  body that cannot be read now yields `400 Bad Request` instead of killing the
  connection task.
- `migrate-zcashd-wallet` now records the mined height of every migrated
  transaction whose block is in the main chain, rather than only those `zcashd`
  itself tracked a height for (which is just the transactions that added notes
  to the Orchard note commitment tree). A transaction imported with neither a
  mined height nor a non-zero expiry height gives the wallet no height from
  which to determine its consensus branch ID, so migrating a wallet holding one
  — a coinbase transaction, or any transaction whose sender disabled expiry —
  previously failed outright with "Consensus branch ID not known, cannot parse
  this transaction until it is mined".
- `example-config` and `migrate-zcash-conf` no longer panic when `-o/--output`
  is omitted. As their documentation already stated, they now write to the
  default Zallet config file path (`zallet.toml` in the datadir), matching the
  path `zallet` loads its configuration from at startup. `--force` overwrites
  an existing file only when the output is named explicitly with `-o`; the
  inferred default path — the wallet's live configuration — is never
  overwritten.
- On Windows, the RPC authentication cookie is now created with an explicit
  owner-only access policy (a protected DACL granting access solely to the
  user Zallet runs as), instead of inheriting the ACL of the data directory
  (GHSA-ph6w-39hf-qr6j). Previously, a data directory readable by other local
  users left the cookie — a bearer credential for the RPC interface — readable
  by them as well. Unix platforms already created the cookie with mode `0600`
  and are unaffected.

- A note commitment tree conflict during sync no longer shuts the wallet down
  permanently. Zallet now rolls the wallet back to a progressively older point
  and rescans, up to a bounded number of attempts and never below the wallet's
  birthday. If that does not resolve it, Zallet still exits, but now says so
  explicitly and suggests the `zallet repair truncate-wallet` height range to
  try — rather than repeating the same conflict on every start with no
  indication of what to do about it.

  While recovering, the wallet is in its recovering state and balance and spend
  methods are unavailable, as during a reorganization.

- After a chain reorganization, the wallet now resumes scanning from the height
  it actually rewound to, rather than from the fork point it asked for. Rewinding
  the wallet can only stop at a height that is a checkpoint in every shielded
  pool's note commitment tree, and older checkpoints are pruned, so a rollback
  deeper than a hundred or so blocks could land well below the fork point.
  Zallet then resumed just above the fork point regardless, skipping the blocks
  in between and applying the rest onto a stale tree state — silently diverging
  the wallet's note commitment tree from the chain's, which surfaced later as an
  unrecoverable conflict. Deep reorganizations will now rescan somewhat more
  than before, and the wallet stays in its recovering state (during which
  balance and spend methods are unavailable) for correspondingly longer.

- Fixed a wallet corruption that made sync fail permanently with a note
  commitment tree conflict, reported as
  `PutBlocksCommitmentTree { .. Insert(Conflict(..)) }`. Once a wallet reached
  this state it exited on every start and could only be recovered by rewinding
  it manually with `zallet repair truncate-wallet`.

  The cause was a chain backend reporting no note commitment tree for a block at
  or after a shielded pool's activation height, which Zallet accepted as an
  empty tree and stored. Nothing detected the bad data at the time it was
  written, so the wallet's tree silently diverged from the chain's and only
  failed later, when a correct tree state disagreed with what had been stored —
  potentially thousands of blocks after the damage was done. Backends now report
  such reads as a temporary failure and sync retries, rather than storing a
  placeholder. This was most likely to affect `zallet-zebra` users whose wallets
  crossed the NU6.3 activation height, where the Ironwood pool's tree is new.

  Wallets already in this state still need `zallet repair truncate-wallet` to
  recover; this release prevents the corruption from occurring, and does not
  repair a wallet that has already diverged.

- `init-wallet-encryption` now canonicalizes the age recipients derived from
  the identity file before storing them, and validates that the resulting set
  is non-empty and parseable. Previously every line of the internally generated
  recipients file was stored verbatim as a recipient; the format permits
  comments and blank lines, and a stray entry would only surface as an error
  the first time the wallet tried to encrypt key material (e.g. during
  `generate-mnemonic`) rather than failing initialization. `@`-prefixed
  recipient entries are rejected, as indirection through external sources
  cannot be part of the wallet's stored recipient set.
- `migrate-zcashd-wallet` now acquires the data directory lock for the duration
  of the migration. It writes accounts and transparent key material into the
  same wallet database `zallet start` uses, so running the two concurrently
  could interleave writes; the command now reports that Zallet is already
  running instead.

- The queue of asynchronous RPC operations (`z_sendmany`, `z_shieldcoinbase`)
  is now bounded (GHSA-3wr9-v982-59fj). Finished operations are still retained
  until collected with `z_getoperationresult`, but once the queue reaches its
  limit (configurable via `rpc.async_operation_limit`, default 1000), the
  oldest finished operations are evicted to make room, and new operations are
  rejected while the queue is full of unfinished operations. Previously the
  queue was unbounded, allowing an authenticated caller to exhaust wallet
  memory by starting operations without collecting their results.
- `migrate-zcashd-wallet` now fails instead of exiting successfully when the
  import leaves wallet material behind. A migration that imports no accounts at
  all from a wallet that contains some is always an error; a migration that
  skips some accounts or transparent spending keys is an error unless the new
  `--allow-partial-import` flag is passed. The partial-import error enumerates
  what was left behind; both errors note that the skipped material exists only
  in the original `wallet.dat` file. Previously these outcomes were logged as
  warnings and the command exited 0, so a wallet that migrated nothing looked
  like a success.
- `zallet start` now returns a failure when a supervised runtime task returns
  an error. Previously the first task exit was converted to a successful
  process result, so a sync-engine or RPC crash could exit `zallet` with a zero
  status and silently stop serving. Operators monitoring the process exit code
  will now see the real failure.
- The steady-state sync loop now yields to the runtime before re-iterating
  when the chain backend reports an unchanged tip with no mempool stream.
  Previously, a backend whose `snapshot`, `tip`, and `get_mempool_stream` all
  return `Poll::Ready` from cached state could let an aborted `steady_state`
  task complete a full iteration without ever polling its abort status, leaving
  `zallet` spinning at full CPU after a sibling task failure. A backend whose
  every view operation awaits real I/O is unaffected.
- `export-mnemonic` now prompts for the passphrase of a passphrase-encrypted
  encryption identity instead of failing with “Wallet is locked”. Such wallets
  could not export a mnemonic at all: there is no unlock command, and
  `walletpassphrase` unlocks a running server’s identities rather than this
  process’s, which cannot run concurrently with it in any case. The regtest
  account command is fixed the same way.

- Wallet sync now loads a complete block range from one fixed-history view
  before queueing decryption or database work. If the view expires partway
  through the range, the partial batch is discarded and the entire range is
  retried against a fresh view, including during history recovery.

## [0.1.0-beta.2] - 2026-07-28

### Added

- RPC methods:
  - `z_exportviewingkey`. In addition to the `zcashd` behaviour (exporting the
    Sapling extended full viewing key for a Sapling address), it accepts
    unified addresses (returning the account's unified full viewing key), and
    an optional `ivk` argument that exports the account's unified incoming
    viewing key instead. The `ivk` form is account-scoped even when `zaddr` is
    a Sapling address: the returned UIVK grants incoming viewing capability for
    every pool of the account holding that address, not just for Sapling, so it
    discloses more than the Sapling address it was asked about.
  - `z_importviewingkey`. Imports a Sapling extended full viewing key into the
    wallet as a view-only account, enabling the wallet to track incoming and
    outgoing transactions for addresses derived from the key without holding
    spending authority. Supports `whenkeyisnew`, `yes`, and `no` rescan
    options with a configurable start height.
- `z_listunspent` transparent outputs now include a `generated` field
  indicating coinbase origin (mirroring `zcashd`'s `listunspent`), so
  integrators no longer need a `getrawtransaction` round-trip per UTXO to
  distinguish coinbase from spendable-to-transparent funds.
- JSON-RPC methods for working with PCZTs (Partially Created Zcash
  Transactions), the robust replacements for `createrawtransaction`,
  `fundrawtransaction`, and `signrawtransaction`. A transaction is assembled by
  threading a PCZT through these roles:
  - `pczt_create` — build a PCZT from a payment request (select inputs and
    compute change), drawing on an address's funds or on the funds of an
    account named by an isolating `fund_source`; the replacement for
    `createrawtransaction` + `fundrawtransaction`. Reports (and records in the
    PCZT) the minimum privacy policy the transaction requires. A ZIP 320 (TEX)
    recipient is rejected: paying one takes two transactions, and a PCZT holds
    only one, so use `z_sendmany` for those.
  - `pczt_combine` — merge the contributions of several parties into one PCZT.
  - `pczt_inspect` — decode a PCZT and describe what it commits to (inputs,
    outputs, fee, recorded privacy policy, proof/signature status), for
    reviewing a PCZT before signing it.
  - `pczt_prove` — add the Sapling, Orchard, and/or Ironwood zero-knowledge
    proofs. The proving keys for the current consensus branch are warmed in
    the background when the RPC server starts.
  - `pczt_sign` — add signatures using the wallet's keys, once the caller
    acknowledges the privacy policy recorded in the PCZT.
  - `pczt_extract` — verify the PCZT and extract the final, network-ready
    transaction, additionally recording it in the wallet (marking its inputs
    pending-spent) when the PCZT was created by this wallet.
- `z_sendfromaccount` RPC method: send funds from an account UUID in one shot,
  drawing only on the funds named by an isolating `fund_source` (`"orchard"`,
  `"sapling"`, `"any_transparent"`, or an array of transparent addresses). The
  transaction is assembled through the same PCZT pipeline as the `pczt_*`
  methods, and the required `privacy_policy` argument acknowledges its
  information leakage up front. For a review-first flow, use `pczt_create`
  (which reports the policy a transaction would require) and the other
  `pczt_*` methods instead.

### Changed

- MSRV updated to 1.95.
- Opening the wallet database now applies a schema migration adding support
  for watch-only transparent addresses imported without key material.
  Downgrading to an earlier Zallet release afterwards is not supported.
- `zallet rpc help` is now answered locally instead of being sent to the
  wallet's JSON-RPC server, so it no longer requires a config file, an
  initialized wallet, or a running `zallet start`. The command argument may
  now be passed bare (`zallet rpc help getwalletinfo`) in addition to the
  JSON-quoted form.
- The `FullPrivacy` policy (and every stricter-than-`AllowRevealedAmounts`
  policy) now rejects value crossing between any pair of shielded pools,
  including crossings into or out of the Ironwood pool, instead of only
  Sapling/Orchard crossings.
- `generate-encryption-identity --passphrase` now rejects an empty passphrase,
  which would have produced an effectively unencrypted identity file.
- The data directory is now restricted to mode 0700 and the wallet database
  file to 0600 on Unix.
- JSON-RPC calls are now logged by method name only; call parameters and
  responses (which can carry secrets) are no longer written to logs.
- The `builder.limits.orchard_actions` transaction-size limit now applies to
  each shielded pool's spends and outputs, not only Orchard's.
- Empty JSON-RPC passwords are now rejected, both by `add-rpc-user` and when
  loading a bare `rpc.auth` password from the config. This includes a
  configured `pwhash` that was generated from an empty password, which
  authenticates the secretless credential `<username>:`.
- `zallet rpc` accepts a parameter written `@PATH`, read from the first line of
  `PATH` and sent as a JSON string. Use it for secrets such as the spending key
  given to `z_importkey`: command-line arguments are visible to other local
  users and are recorded in shell history. `@-` reads standard input, prompting
  without echo when it is a terminal.
- `generate-encryption-identity` now creates missing parent directories with
  mode 0700 on Unix, rather than at the process umask.
- `z_sendmany` now rejects a recipient count that exceeds the
  `builder.limits.orchard_actions` limit before selecting inputs, rather than
  after building a proposal.
- `z_shieldcoinbase` now applies the `builder.limits.orchard_actions` limit to
  its proposal; previously it had no action limit, so shielding a large
  coinbase UTXO set without the `limit` parameter was bounded only at
  broadcast time.
- The standalone release binaries are now published as one signed archive per
  platform, `zallet-<version>-<arch>.tar.gz`, containing all three binaries
  (`zallet`, `zallet-zebra`, `zallet-zaino`). Previously each binary was a
  separate download with its own signature; verifying the archive now covers
  all three.

### Removed

- The `ZALLET_IDENTITY_PASSPHRASE` environment variable is no longer read by
  `generate-encryption-identity`; environment variables are visible to other
  processes on many platforms. Use the new `--passphrase-file` option (`-` for
  standard input, or a file descriptor such as `/dev/fd/3`) instead.
- The `migrate-zcashd-wallet --buffer-wallet-transactions` flag has been removed.
  All wallet transactions are now always imported directly, so the flag no longer
  has any effect.

### Fixed

- `migrate-zcashd-wallet` no longer exhausts the transparent change gap limit.
  Every key in the `zcashd` keypool, including pre-generated reserve keys that
  were never handed out, was imported as an address exposed at the account
  birthday height. The gap-limit window only advances past addresses that have a
  mined first use, so on a wallet with meaningful transparent history the
  internal (change) window stayed pinned near index 0 and every `z_sendmany`
  needing transparent change failed permanently with `The address at index N
  could not be safely reserved`. Addresses with no recorded exposure height are
  now imported unexposed. A wallet already migrated with 0.1.0-beta.1 still
  carries the records that caused this, and must be re-migrated from the
  `zcashd` wallet.
- `migrate-zcashd-wallet` now imports all of the wallet's transactions directly,
  instead of relying on the post-import chain scan to recover them. The scan can
  only re-derive transactions from the main-chain blocks it scans, so any
  transaction that was never mined (for example a send that had not yet been
  mined) or was recorded only against a non-main-chain block (a conflicted or
  reorged transaction) was previously lost. These are now preserved.
- `z_listunspent` now applies both confirmation bounds to every pool. Shielded
  notes whose transaction is not mined in the main chain (which can occur when a
  reorg un-mines a previously scanned transaction) were reported at every
  `minconf`, and `maxconf` was never applied to transparent outputs at all. An
  output of an unmined transaction is now reported only for `minconf = 0`, and
  both bounds remain inclusive.
- The amounts/recipients objects of `z_sendmany`, `z_sendfromaccount`, and
  `pczt_create` now reject unknown keys, as `zcashd` does. Previously a stray
  key was silently ignored, so a misspelled `memo` field sent the payment
  without its memo.
- Async RPC operations whose task panics are now marked as failed, with the
  panic message reported via `z_getoperationstatus` and `z_getoperationresult`.
  Previously such operations remained in the `executing` state forever and
  could not be pruned.
- `z_getbalances` now reports the documented transparent balance split:
  `regular` contains only non-coinbase funds and `coinbase` is populated with
  coinbase funds (immature coinbase is reported as `pending` rather than
  spendable). Previously `regular` silently included coinbase value and
  `coinbase` was never present. The account `total` now also includes
  transparent value in its `spendable` and `pending` buckets; previously only
  the shielded pools contributed, so a wallet holding only transparent funds
  reported a zero spendable total.
- Async RPC operations whose task panics are now marked as failed, with the
  panic message reported via `z_getoperationstatus` and `z_getoperationresult`.
  Previously such operations remained in the `executing` state forever and
  could not be pruned. An operation whose result cannot be serialized to JSON
  now fails in the same way, reporting a serialization error, rather than
  panicking the task.
- `walletpassphrase` now rejects an unlock `timeout` large enough to overflow
  the absolute re-lock deadline, returning an invalid-parameter error instead of
  failing with an internal error. Timeouts that do not overflow are still
  honoured exactly and remain uncapped.
- `z_sendmany` and `z_shieldcoinbase` now verify, after building a transaction
  and before broadcasting it, that every transparent output either exactly
  matches a requested payment or has an address that re-derives from the
  wallet-seed-derived account key at the derivation path the wallet database
  records for it. Shielded outputs are constructed in-process from the spending
  key material, but transparent change and ephemeral (ZIP 320) output addresses
  are read from database records that are not integrity-protected, so a
  modified record could previously redirect change to an arbitrary address
  while the requested payments (and thus the operation) still succeeded. A
  transaction that fails this check is reported as wallet database corruption
  or tampering and is never handed to the broadcast step.
- The keystore now verifies decrypted key material against the database row it
  was looked up by: seeds and mnemonics must reproduce the seed fingerprint
  their row is keyed by, and standalone transparent keys must reproduce the
  stored public key. Previously the ciphertexts were not bound to their row
  keys, so anyone with write access to `wallet.db` could substitute their own
  encrypted seed under an existing fingerprint (age recipients are public) and
  subsequent account derivation would silently use the substituted material.
  Such a mismatch is now reported as wallet database corruption or tampering.
- Native age identity secret keys are now overwritten in memory when the cached
  identities are dropped, so `walletlock` and the automatic re-lock no longer
  leave the identity secrets recoverable from process memory.
- `z_importkey` now writes the imported account and its encrypted spending key
  in a single database transaction. A failure partway through the import can no
  longer leave the spending key stored (and exportable via `z_exportkey`) while
  the wallet has no account to scan for it.
- Wallet encryption initialization now writes the age recipient set in a single
  database transaction. A failure partway through (disk full, I/O error, crash)
  could previously commit a partial recipient set, after which the one-shot
  emptiness guard refused every retry, leaving initialization permanently
  wedged with key material encrypted to an incomplete set of recipients.
- A failure to service a single transaction data request (for example when the
  requested transaction was reorged away and the validator answers
  `RPC -5: No such mempool or main chain transaction`) no longer shuts the
  wallet down. The request is logged and retried on a later sync iteration,
  unless the chain source reported invalid data, which still aborts (it
  indicates a bug, corruption, or a version mismatch that retrying cannot
  resolve). Previously the failing request was regenerated from the wallet
  database on every startup, so one stale request could put the wallet into a
  permanent crash-loop.
- The sync initialization loop no longer busy-loops (pinning a core and
  logging tens of lines per second) when the wallet database has recorded a
  higher chain tip than the current chain view serves, e.g. when Zebra's
  read-only state lags what the wallet observed before a restart. Suggested
  scan ranges are now clamped to the current chain tip; a range with nothing
  scannable defers to the steady-state sync task, which waits for chain tip
  changes.
- The published `linux/arm64` container image now contains the `zallet-zebra`
  and `zallet-zaino` backend binaries. The 0.1.0-beta.1 arm64 image shipped
  only the launcher, so every command failed with `failed to run the backend
  binary`. The `linux/amd64` image was unaffected.

## [0.1.0-beta.1] - 2026-07-12

### Added

- `migrate-zcashd-wallet` now supports passphrase-encrypted zcashd wallets:
  when the wallet's key material is encrypted, the command interactively
  requests the wallet passphrase and decrypts the key material during the
  migration.
- `z_sendmany` can now spend transparent funds, making transparent-to-transparent
  transfers possible. Previously it passed a shielded-only spend policy to the
  proposal builder, so no transparent input could ever be selected, and the
  `AllowFullyTransparent` privacy policy was unreachable.
  - Transparent funds are spendable only when `fromaddress` names a transparent
    address, or is `ANY_TADDR` (see below). A named transparent address draws on
    that address's UTXOs alone, so a shielded send can never silently reach into
    transparent funds, and the named address is not linked to the account's other
    transparent receivers. Every other source remains shielded-only, unchanged.
  - `ANY_TADDR` is now supported as a `fromaddress`, spending non-coinbase UTXOs
    from any transparent address in the legacy `zcashd` pool of funds, as it did
    in `zcashd`. The pool is the account that `migrate-zcashd-wallet` creates for
    the migrated wallet's mnemonic, so it must be named:
    `features.legacy_pool_seed_fingerprint` must be set to that wallet's seed
    fingerprint (the value the migration prints), otherwise the wallet has no
    legacy pool and the call is rejected. Setting the option no longer logs an
    "unused config option" warning at startup. Covering the payment from more
    than one of the pool's addresses links them on-chain, so it requires the
    `AllowLinkingAccountAddresses` privacy policy (or `NoPrivacy`, when the
    transaction also has a transparent recipient or transparent change).
  - Coinbase outputs are not spendable this way: consensus requires them to be
    spent to a single shielded output, which remains `z_shieldcoinbase`'s job. A
    transparent spend therefore requires a non-coinbase UTXO.
  - A transaction that both spends transparent funds and has transparent
    recipients or change requires the `AllowFullyTransparent` privacy policy. A
    transparent source paying a shielded recipient still only needs
    `AllowRevealedSenders`.
  - Change on a fully transparent send stays in the transparent pool, at an
    internal-scope (BIP 44) change address, and a fresh one is reserved per
    transaction so that consecutive sends cannot be linked through a reused
    change address. Transparent change is emitted only when the transaction has
    no shielded input or output at all; any send with a shielded component
    continues to shield its change exactly as before.
- The `zebra` chain backend (and the `zaino` backend's read-state-service mode)
  now support regtest. The read-state service builds a Zebra Regtest network
  whose network-upgrade activation heights mirror the wallet's configured
  `regtest_nuparams`, so it interprets the co-located zebrad's on-disk state
  under matching consensus rules. Previously these backends rejected regtest at
  startup with an "does not support regtest" error.
- `z_viewtransaction` now reports Ironwood spends and outputs. Ironwood notes are
  Orchard-shaped and are trial-decrypted with the account's Orchard viewing keys
  under the Ironwood note-encryption domain, and Ironwood spends are resolved
  against the `ironwood_received_notes` table. Previously the method elided
  Ironwood actions entirely (they were reported for neither spends, outputs, nor
  sent-to addresses).
- `z_getnotescount` now reports Ironwood notes under a new `ironwood` field,
  alongside `sapling` and `orchard`. Previously Ironwood notes were counted in no
  field at all. (This required advancing the librustzcash pin, whose
  `WalletRead::get_account_metadata` gained Ironwood note-count support.)
- `getrawtransaction` and `decoderawtransaction` now surface the Ironwood bundle
  of a v6 transaction under a new `ironwood` key. Ironwood actions are
  Orchard-shaped, so the object has the same shape as the existing `orchard` one.
  Previously the Ironwood bundle was omitted from the decoded output.

### Changed

- Advanced the librustzcash pin (to `29c7fb2`) and, in lockstep, moved the
  `shardtree` dependency to the published `0.7` release, dropping the temporary
  `shardtree`/`incrementalmerkletree` git `[patch.crates-io]` (now unnecessary).

### Fixed

- `get_account_for_address` now resolves a bare transparent address to the account
  that owns it. It previously compared the address against the account's listed
  addresses, which are unified addresses; a transparent receiver never compares
  equal to the unified address it belongs to, so passing a `taddr` as a payment
  source failed with "Invalid from address, no payment source found for address."
- The wallet database connection now implements
  `InputSource::select_spendable_transparent_outputs` and
  `WalletWrite::reserve_next_n_internal_addresses`. Both are defaulted in their
  traits to an `unimplemented!()`, so omitting them compiled cleanly and instead
  panicked the wallet process at run time: the first on selecting any transparent
  input, the second on producing transparent change. Nothing reached either while
  transparent spending was impossible; both are on the path of any transparent
  spend, and of the forthcoming `z_sendfromaccount` and `z_proposetransaction`.
- `steady_state` sync no longer crashes the whole wallet when the backend's best
  chain reorgs away a block the wallet had already stored (`BlockConflict`).
  Previously this error wasn't recognized as retryable, so it propagated as a
  fatal error and required a full restart to recover. It's now handled the same
  way as other reorgs: the wallet's last known-good position is run through the
  existing fork-point search (which walks back as far as it actually needs to,
  rather than assuming the reorg is exactly one block deep), then rewinds and
  resumes syncing automatically.
- `initialize()`'s startup catch-up scan could also crash the wallet on a
  transient stale-view error (e.g. a reorg in progress right as the wallet
  started) that `steady_state`'s main loop already tolerates. It now retries the
  same way.
- The `zebra` chain backend's `tree_state_as_of` always reported the Ironwood
  note commitment tree as empty, regardless of the queried height. This was
  correct before NU6.3 activated on any chain the backend could reach, but once
  a chain crossed activation, every sync batch boundary re-derived the Ironwood
  frontier as empty instead of reading the real (non-empty) tree, corrupting
  the wallet's local shardtree state on the very next batch (surfacing as a
  checkpoint or root conflict in `zcash_client_sqlite`, or an `Inserted root
conflicts with existing root` error from `shardtree`). The tree is now read
  from the backend the same way as Sapling and Orchard, via
  `ReadRequest::IronwoodTree`.

## [0.1.0-alpha.4] - 2026-06-25

### Added

- `zallet generate-encryption-identity` command, which generates the wallet's age
  encryption identity using the `age` library that Zallet already embeds. This
  removes the need for the external `rage` / `rage-keygen` tool when setting up a
  wallet. It supports both plain and passphrase-encrypted identities; in
  non-interactive contexts the passphrase is read from the
  `ZALLET_IDENTITY_PASSPHRASE` environment variable.
- Cookie file authentication for the JSON-RPC interface. A random credential
  is generated on startup and written to `{datadir}/.cookie`, enabling
  `zallet rpc` to authenticate automatically without manual password setup.
  Cookie auth coexists with configured `[[rpc.auth]]` users.
- RPC methods:
  - `decoderawtransaction`
  - `decodescript`
  - `getwalletstatus`
  - `verifymessage`
  - `z_converttex`
  - `z_exportkey` (Sapling extended spending keys only)
  - `z_importaddress`
  - `z_importkey` (Sapling extended spending keys only)
  - `z_shieldcoinbase`

### Changed

- **This release is not compatible with wallets created by earlier alpha
  releases.** The embedded Zaino chain indexer made a backwards-incompatible
  change to its database format (zingolabs/zaino#914), which this release pulls
  in. Zallet now refuses to open wallet databases last used by `0.1.0-alpha.3`
  or earlier; start again with a fresh Zallet wallet or a new data directory.
- MSRV updated to 1.88
- Updated the Zaino chain indexer to a pre-release `rc-0.4.0` build
  (zingolabs/zaino#1238) that retains NU 6.2 support and adds optional
  ("ephemeral") finalised state. The embedded indexer now runs in ephemeral
  mode, serving finalised chain data directly from the validator instead of
  maintaining a persistent finalised-state database.
- The wallet sync engine has been migrated to Zaino's `ChainIndex` interface,
  and now scans full blocks instead of compact blocks:
  - Shielded outputs are trial-decrypted by a batched decryption engine.
  - Transparent outputs are detected directly while scanning blocks, instead
    of by polling the backing node's address index on every chain tip change.
  - Chain queries made by RPC methods now operate against a stable snapshot of
    the chain state.
- `getrawtransaction` now correctly reports the fields `asm`, `reqSigs`, `kind`,
  and `addresses` for transparent outputs.
- `z_viewtransaction`: The `outgoing` field is now omitted on outputs that
  `zcashd` didn't include in its response.
- `z_viewtransaction` now detects funds shielded straight from a transparent
  address by very old `zcashd` wallets, by re-deriving the legacy
  `ovkForShieldingFromTaddr` outgoing viewing key from each of the wallet's HD
  seeds (requires the wallet to be unlocked).
- Significant performance improvements to `zallet migrate-zcashd-wallet`.
- `zallet migrate-zcashd-wallet` now accepts `--no-scan` to skip chain scanning
  during migration.
- `zallet rpc` now sends credentials via the `Authorization` header instead of
  embedding them in the HTTP URL.

### Fixed

- `walletlock` now awaits aborted relock tasks before returning, preventing a race
  where a rapid `walletpassphrase` after `walletlock` could leave the wallet locked
  despite reporting success.
- `listaddresses` no longer returns an internal error when the wallet contains
  standalone imported transparent keys (e.g. from a `zcashd` migration).
- No longer crashes in regtest mode when a Sapling or NU5 activation height is
  not defined.
- Zallet now refuses to open wallet databases from incompatible earlier alpha
  releases instead of attempting to migrate them.
- The network-mismatch startup error now reports the path of the wallet database
  and explains that a database is permanently tied to one network, so the cause
  and the available remedies are clear.
- `z_sendmany` no longer drop standalone transparent signing keys when the same
  address backs multiple proposal inputs. Keys are now accumulated per address
  rather than overwritten.
- Transparent UTXO ingestion now records `tx_index` for coinbase transactions
  by routing each observed transaction through `decrypt_and_store_transaction`
  in addition to `put_received_transparent_utxo`. This enables
  `z_shieldcoinbase` (and any other consumer of
  `TransparentOutputFilter::CoinbaseOnly`) to correctly identify coinbase
  outputs.
- `z_sendmany` no longer fails with `Query returned no rows` when a proposal
  includes inputs at HD-derived transparent addresses.
  The keystore's standalone-key decryption is now invoked only for addresses
  that were imported standalone; HD-derived addresses are signed for using
  the account's unified spending key.
- `zallet migrate-zcashd-wallet` now migrates transparent addresses that were
  added to the `zcashd` wallet via `importpubkey` or `importaddress <redeemScript>`.
- `zallet migrate-zcashd-wallet` now migrates view-only Sapling keys that were
  added to the `zcashd` wallet via `z_importviewingkey`. Each imported viewing
  key becomes its own view-only account.

## [0.1.0-alpha.3] - 2025-12-15

### Changed

- Finished implementing the following stubbed-out JSON-RPC methods:
  - `z_listaccounts`

### Fixed

- `zallet rpc` can communicate with Zallet again, by using a username and
  password from `zallet.toml` if any are present.

## [0.1.0-alpha.2] - 2025-10-31

### Added

- JSON-RPC authorization mechanisms, matching zcashd:
  - Multi-user (supporting both bare and hashed passwords in `zallet.toml`).

### Fixed

- Several balance calculation bugs have been fixed.
- Bugs related to detection and selection of unspent outputs have been fixed.
- JSON-RPC 1.x responses now use the expected HTTP error codes.
- JSON-RPC error codes now match zcashd more often.

## [0.1.0-alpha.1] - 2025-09-18

Inital alpha release.
