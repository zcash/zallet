# Migrating from `zcashd`

`zcashd` was a single process that acted as both a Zcash full node and a wallet. Its
replacement is a stack of separate components: [`zebrad`] provides the full node, and
Zallet provides the wallet. Migrating therefore has two halves: replacing the node, and
migrating the wallet. This page covers the wallet half, and links out to the node parts
you need.

[`zebrad`]: https://zebra.zfnd.org/

> **⚠️ Keep your `zcashd` data.** Do not delete `wallet.dat` (or the `zcashd` datadir)
> after migrating. The migration reports anything it cannot represent in a Zallet wallet
> rather than migrating it, and that key material then exists only in `wallet.dat`.

## Migration steps

In beta releases, the final flag in steps 3 and 5 is required. It confirms that you
understand you'll need to migrate again once Zallet is stable.

1. **Run a `zebrad` node, and let it sync to the chain tip.** Zallet reads chain data
   from `zebrad` via one of its two
   [chain backends](../guide/installation/README.md#choosing-a-chain-backend); the
   backend you choose determines how `zebrad` needs to be built and configured.

   Do not run the wallet migration (step 5) until `zebrad` has caught up: the migration
   sets each account's birthday from the earliest activity it can place on the chain,
   and for transactions with no expiry height (pre-NU5 coinbase, or anything from
   before Overwinter) it can only do that through blocks the node has already synced. An
   unsynced node can therefore silently produce a birthday later than your wallet's
   history, and the scan then never finds the earlier funds. See
   [How the wallet birthday is chosen](../cli/migrate-zcashd-wallet.md#how-the-wallet-birthday-is-chosen).

2. **Install Zallet.** See [Installation](../guide/installation/README.md).

3. **Create a Zallet config from your `zcash.conf`:**

   ```
   $ zallet migrate-zcash-conf --zcashd-datadir /path/to/zcashd/datadir \
       -o /path/to/zallet/datadir/zallet.toml \
       --this-is-beta-code-and-you-will-need-to-redo-the-migration-later
   ```

   Wallet-relevant options are translated to their `zallet.toml` equivalents; options
   that only affect the node are ignored, and wallet options that cannot be migrated
   produce warnings. `rpcuser` / `rpcpassword` are migrated to an `[[rpc.auth]]` entry
   that stores a hash of the password. Without a password credential, Zallet's
   JSON-RPC interface uses [cookie authentication](../cli/rpc.md#authentication), and
   you can add password credentials with [`zallet add-rpc-user`](../cli/add-rpc-user.md).

   > [Reference](../cli/migrate-zcash-conf.md)

4. **Initialize wallet encryption.** Zallet encrypts key material with an
   [age](https://age-encryption.org/) identity that you create before importing any
   keys; see [Wallet setup](../guide/setup.md#initialize-the-wallet-encryption).

5. **Migrate your `wallet.dat`:**

   ```
   $ zallet migrate-zcashd-wallet --zcashd-datadir /path/to/zcashd/datadir \
       --this-is-beta-code-and-you-will-need-to-redo-the-migration-later
   ```

   This imports the wallet's key material and creates corresponding Zallet accounts. If
   you have several `wallet.dat` files, run it once per file (subsequent runs need
   `--allow-multiple-wallet-imports`); each wallet becomes a distinct set of accounts.
   If the wallet's key material is encrypted, the command prompts for the `zcashd`
   wallet passphrase; see
   [Encrypted wallets](../cli/migrate-zcashd-wallet.md#encrypted-wallets).

   **Decide before the first run whether to pass `--allow-partial-import`.** Without it,
   the migration fails if any account or transparent spending key could not be imported,
   listing what was left behind. That failure happens *after* the importable accounts
   have been written, so a second run against the same wallet database is refused
   because the database already holds an imported `zcashd` wallet. **Do not get past
   that refusal with `--allow-multiple-wallet-imports`**, even though its message
   suggests the flag: that flag is for importing a *different* `wallet.dat`. Its
   duplicate check compares only mnemonic fingerprints, and a wallet with no HD seed
   gets a freshly generated mnemonic on every run, so re-running such a wallet would
   import it a second time on top of the first. Recovering from a partial-import
   failure means starting over instead: delete `wallet.db`, re-run
   `zallet init-wallet-encryption` (the identity file can stay), and migrate again with
   the flag. Anything the flag lets the migration skip remains accessible only through
   the original `wallet.dat`.

   > [Reference](../cli/migrate-zcashd-wallet.md)

6. **Confirm the backup of each migrated mnemonic.** Zallet will not derive new
   accounts or addresses from a mnemonic until you have confirmed that you hold a copy
   of it: while `keystore.require_backup` is in effect (the default on mainnet and
   testnet), `z_getnewaccount`, `z_getaddressforaccount` and `z_recoveraccounts` return
   error `-18` for an unconfirmed mnemonic. A mnemonic brought in by the migration
   always starts out unconfirmed, whatever `zcashd` had recorded, so a migrated wallet
   cannot hand out new deposit addresses until this step is done. For each mnemonic
   (the migration printed its fingerprint):

   ```
   $ zallet export-mnemonic --seedfp <fingerprint> >mnemonic.age
   $ zallet confirm-backup --seedfp <fingerprint>
   ```

   Decrypt the export with your age identity, write the phrase down, and answer the
   three words `confirm-backup` asks for from that written copy. If you deliberately do
   not want this gate, set `keystore.require_backup = false` in `zallet.toml` instead.

   > [Reference](../cli/confirm-backup.md)

7. **Decide whether to enable the legacy transparent pool.** The migration printed the
   seed fingerprint of the account holding your `zcashd` wallet's legacy material (the
   account at the special ZIP 32 index `zcashd` used for `getnewaddress` and
   `z_getnewaddress`). If your tooling relied on `zcashd`'s single-pool transparent
   spending (`z_sendmany` from `ANY_TADDR`), or if you will use
   [`zallet import-address`](../cli/import-address.md) without naming an account, set
   that fingerprint in `zallet.toml` before starting. (Wallet-wide legacy transparent
   balances are not reported yet, whether or not the option is set; see
   [#384](https://github.com/zcash/zallet/issues/384).)

   ```toml
   [features]
   legacy_pool_seed_fingerprint = "<fingerprint>"
   ```

   Only one migrated wallet can be the legacy pool, and what it re-enables is a
   migration bridge rather than a destination; see
   [The legacy transparent pool](../concepts/legacy-pool.md) for what changes and why
   to move off it. Leave the option unset otherwise.

8. **Start Zallet and let it sync:**

   ```
   $ zallet start
   ```

   Your transaction history is already present: the migration imports every transaction
   from `wallet.dat` directly, including sends that were never mined and transactions
   that ended up on a non-main-chain block, which a chain scan alone could not recover.
   What the scan adds is the note commitment tree positions of your notes (and the
   mined heights of any transactions the migration could not place), and balances are
   not spendable until it has done so. Use `zallet rpc getwalletstatus` to observe sync
   progress, then verify your balances against `zcashd` before decommissioning it.

9. **Update your RPC clients.** Zallet implements a subset of the `zcashd` wallet
   JSON-RPC methods, some with [altered semantics](json_rpc.md), and some `zcashd`
   methods are [intentionally omitted](json_rpc.md#omitted-rpc-methods). Check
   every method you use against the [method status matrix](rpc_status.md). The
   [`zallet rpc`](../cli/rpc.md) command replaces `zcash-cli`.

## Moving the funds of old Sapling addresses

Each Sapling address that `zcashd` held outside a unified account (from
`z_getnewaddress` or `z_importkey`) is now an account of its own. Its funds stay in the
Sapling pool until you send them, and each address needs its own send. Zallet can send
them straight to an address of yours that receives in the Ironwood pool. (A wallet
migrated with 0.1.0-beta.5 or earlier has no such accounts; see
[Wallets migrated with 0.1.0-beta.5 or earlier](#wallets-migrated-with-010-beta5-or-earlier).)
For one old address:

1. **See its funds.** List the accounts:

   ```
   $ zallet rpc z_listaccounts
   ```

   Each old address's account is named `zcashd legacy sapling` and a number.
   (`listaddresses` lists these accounts under `imported_watchonly`, but you can send
   from them.) Pick one, note its `account_uuid`, and list the notes:

   ```
   $ zallet rpc z_listunspent 1
   ```

   The account's Sapling funds are the entries with its `account_uuid` and
   `"pool": "sapling"`; only these count in the steps below. Their `address` is the old
   address; an entry without one holds change. Wait until `zallet rpc z_getbalances 1`
   shows their total as `spendable` under the account's `sapling`: until then, a send is
   refused.

2. **Get an address that receives in Ironwood** from one of the wallet's own accounts:
   in a migrated wallet, one named `Account #` and a number, or `Legacy`. An old
   address's account cannot receive in Ironwood.

   ```
   $ zallet rpc z_getaddressforaccount '"<own account_uuid>"' '["orchard"]'
   ```

   The `address` in the answer is your Ironwood address.

3. **Work out the amount:** the total, less the [ZIP 317] fee. The fee is 1,000
   zatoshis for each note, but at least 2,000, plus 2,000 for the payment. For example,
   one note of `"valueZat": 10020000` pays 2,000 + 2,000 = 4,000 zatoshis, so the amount
   is 10,016,000 zatoshis: `0.10016`.

4. **Send it** from the old address, with the same `1` as in step 1. If the wallet is
   locked, unlock it first with `zallet rpc walletpassphrase @- 600`, which asks for the
   passphrase and unlocks the wallet for 600 seconds.

   ```
   $ zallet rpc z_sendmany "<old address>" '[{"address": "<Ironwood address>", "amount": 0.10016}]' 1 null AllowRevealedAmounts
   ```

   The answer is an operation ID, `opid-…`.

5. **Check the send:**

   ```
   $ zallet rpc z_getoperationstatus '["<operation ID>"]'
   ```

   `"status": "success"` comes with the transaction's `txid`; `"failed"` with the
   reason. A successful send must also say `"broadcast": true`. If it says `false`,
   Zallet kept the transaction and did not send it, because `external.broadcast` is
   `false` in `zallet.toml`: set it to `true`, restart Zallet, and go on as after a
   failed send (below).

6. **Check that nothing is left.** Once the transaction is mined,
   `zallet rpc z_getbalances 1` shows the amount as `spendable` under `ironwood` in the
   account you sent to, and `zallet rpc z_listunspent 1` lists no `sapling` entry with
   the old account's `account_uuid`.

Repeat these steps for every old address.

- **More than 50 notes:** one send spends at most 50 notes
  (`builder.limits.orchard_actions`), the oldest first. Pick the 50 entries with the most
  `confirmations`; of those with the same number, the smallest first. Send their total,
  less their fee, and start again at step 1. If that amount is zero or less, raise the
  limit above the number of notes (at most about 300), restart Zallet, and send
  everything at once.
- **A failed send, or one that was not broadcast:** if `z_listunspent` then lists none of
  the account's notes, its transaction holds them until it expires, about 50 minutes
  (120 blocks) later; then start again at step 1.
- **A `tex1…` address** cannot be paid from an old address. Send the funds to your
  Ironwood address first, then pay from there with the privacy policy
  `AllowFullyTransparent`.
- **A transparent address** is paid with the privacy policy `AllowRevealedRecipients`,
  and its payment counts 1,000 zatoshis instead of 2,000.
- **A `zs…` address, or a unified address without an Orchard receiver,** receives in
  Sapling, so the funds stay in Sapling.
- **Notes of 1,000 zatoshis or less** are not listed and cannot be spent;
  `z_getbalances` reports them as `dust`.
- **A key imported with `z_importkey`** gets an account too, named
  `Imported Sapling key` and the start of its address. Leave the start height out of the
  import, then restart Zallet and follow the same steps. If the wallet has no account of
  its own yet, make one with `z_getnewaccount`.

## What is migrated

- Mnemonic seeds and the keys derived from them. Accounts are re-created following the
  structure of the `zcashd` wallet.
- Standalone (imported) transparent keys.
- Sapling keys held outside a unified account. Each key from `z_getnewaddress` or
  `z_importkey` becomes its own spending account, and each key from `z_importviewingkey`
  becomes its own view-only account, so funds sent to these addresses are detected.
- Transparent watch-only entries that include their public key or redeem script.
- Account birthdays, so that chain scanning starts from the right height.

> **Funds in the per-key Sapling spending accounts can be sent only with `z_sendmany`**,
> from one of the account's addresses; see
> [Moving the funds of old Sapling addresses](#moving-the-funds-of-old-sapling-addresses).
> `z_sendfromaccount` and the `pczt_*` methods cannot spend them yet ([#582]).

[#582]: https://github.com/zcash/zallet/issues/582
[ZIP 317]: https://zips.z.cash/zip-0317

## Wallets migrated with 0.1.0-beta.5 or earlier

Up to 0.1.0-beta.5, the migration created no account for a Sapling key that `zcashd`
held outside a unified account. A wallet migrated by one of those releases does not
detect funds sent to those addresses: they appear in no balance or listing, and cannot be
sent. Upgrading Zallet does not add the accounts, and no command repairs such a wallet.

If your `zcashd` wallet had Sapling addresses from `z_getnewaddress` or `z_importkey`, or
viewing keys from `z_importviewingkey`, migrate it again from the original `wallet.dat`:

1. With the release you run now, and Zallet running, save what only the existing wallet
   holds. Do this before upgrading: a newer release can change `wallet.db` when it opens
   it, so that the release you run now can no longer read it.
   - Back up `wallet.db` with [`zallet backup`](../cli/backup.md). (Releases before
     0.1.0-beta.4 have no `backup` command: copy `wallet.db` in step 2 instead, once
     Zallet is stopped.)
   - Export each key you imported with `z_importkey` since the first migration, with
     `z_exportkey`. These keys are in neither `wallet.dat` nor any mnemonic: the
     existing wallet is the only place that holds them.
   - Save the output of `zallet rpc z_listaccounts`. For each account you created in
     Zallet since the first migration, it gives the `name`, `seedfp` and
     `zip32_account_index` that `z_recoveraccounts` asks for. It does not give the
     birthday height `z_recoveraccounts` also asks for: note a height at or before the
     account's first transaction.
2. Stop Zallet. Then export each mnemonic with
   [`zallet export-mnemonic`](../cli/export-mnemonic.md), which cannot run while Zallet
   is running, and keep a copy of the age encryption identity file, which
   `zallet backup` does not include.
3. Upgrade to a release later than 0.1.0-beta.5.
4. Delete `wallet.db`, re-run `zallet init-wallet-encryption` (the identity file can
   stay), and repeat the migration from step 5 above. A `wallet.dat` that was backed up
   before its addresses received anything still finds their funds: the migration then
   scans the whole chain (see
   [How the wallet birthday is chosen](../cli/migrate-zcashd-wallet.md#how-the-wallet-birthday-is-chosen)).
5. Restore what you saved. While Zallet is stopped, bring in any mnemonic the new wallet
   lacks with [`zallet import-mnemonic`](../cli/import-mnemonic.md). Then start Zallet,
   restore the accounts with `z_recoveraccounts`, import the keys with `z_importkey`,
   restart Zallet, and let the wallet sync. The funds at the old Sapling addresses are
   then detected, each under its own account.
6. Check the new wallet before you discard anything. `zallet rpc z_getbalances` must
   show every balance you expect, and `zallet rpc z_listunspent` must show
   `"is_watch_only": false` for every Sapling note you expect to send. A note can be
   counted in a balance and still be view-only: if `wallet.dat` held only the viewing
   key of an address (from `z_importviewingkey`) and you imported its spending key into
   Zallet later, the new migration makes a view-only account for it, and importing the
   spending key again does not change that. Such funds can be sent only from a wallet
   that got the spending key first: the old wallet, restored from its backup, or a new
   one. Keep the backup, the identity file and `wallet.dat` until both checks pass.

## What is not migrated

The migration logs each of these with a count instead of importing it, except the last,
which is dropped silently:

- **Sprout spending keys and funds.** Zallet does not support the Sprout pool. Move any
  Sprout funds (e.g. to Sapling, using `zcashd`'s migration or a Sprout-capable tool)
  *before* retiring `zcashd`.
- **Address book entries.** Zallet has no store for them yet ([#774] tracks preserving
  them); the labels exist only in `wallet.dat`.
- **Watch-only entries recorded without their public key or redeem script**, and
  watch-only public keys that are uncompressed or malformed.
- **Watch-only redeem scripts the wallet cannot represent.** Only multisig scripts
  within the P2SH size limit are imported; any other watched script is dropped.
- **Standalone copies of unified spending keys.** The unified accounts themselves are
  re-derived from the mnemonic, so this loses nothing.
- **Transactions that carry no raw transaction data.** If such a transaction was mined,
  the post-migration scan recovers it.
- **Records of a kind the wallet parser does not recognise.** These are discarded with
  no warning at all, so a `wallet.dat` written by an unusual `zcashd` build may lose
  data without any sign of it in the log.

[#774]: https://github.com/zcash/zallet/issues/774

Not every skip is merely reported. A transparent *spending* key that cannot be imported
(one whose public key is uncompressed, or whose address appears under none of the
imported accounts) fails the migration unless `--allow-partial-import` is passed; see
step 5 above for why that decision has to be made before the first run.

## Back up the migrated wallet

After migration, a mnemonic backup alone is **not** sufficient: imported keys exist only
in the wallet database. Back up the wallet database (`wallet.db`) with
[`zallet backup`](../cli/backup.md), and keep secure copies of the age encryption identity
file, which `zallet backup` does not include, *and* of your mnemonic phrase(s). See
[Backup and restore](../guide/backup.md) for the full procedure, and the warning in the
[`migrate-zcashd-wallet` reference](../cli/migrate-zcashd-wallet.md) for details.

**Keep a secure copy of the original `wallet.dat` as well.** A `zallet backup` snapshot
does not replace it: the snapshot contains only what the migration imported, and anything
the migration could not represent exists only in `wallet.dat`.

Two kinds of `wallet.dat` also leave you holding a mnemonic phrase you have never seen.
Only the first is announced in the migration's output; recognise the second by the
`zcashd` version that last used the wallet:

- **A minted mnemonic.** If the wallet had no HD seed at all (one created before
  `zcashd` had HD key derivation, holding only standalone keys and watch-only
  addresses), the migration generates a fresh 24-word BIP 39 mnemonic and makes it the
  derivation root of the account that holds those keys. It prints a warning saying so,
  with the mnemonic's fingerprint. **This phrase never existed in `zcashd`: no backup of
  `wallet.dat` covers it, nor any address Zallet later derives from it.** Export it
  (`zallet export-mnemonic --seedfp <fingerprint>`), decrypt the export with your age
  identity, and record the phrase as you would any other.
- **A reconstructed mnemonic.** If the wallet was last used with a `zcashd` older than
  4.7.0, it has a legacy HD seed but no mnemonic. The migration derives the mnemonic
  that `zcashd` itself would have created on upgrading, exactly as `zcashd` did, so this
  one *is* recoverable from `wallet.dat`. The migration prints only the usual seed
  fingerprint line for it, the same as for a wallet that already had a mnemonic. You
  have still never held the phrase, though, so export and record it now rather than
  relying on the `zcashd` file.

In both cases the phrase must also be confirmed with `zallet confirm-backup` (step 6)
before Zallet will derive new accounts or addresses from it.
