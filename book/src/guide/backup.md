# Backup and restore

> [`zallet backup`](../cli/backup.md) takes a consistent snapshot of the wallet
> database, but no single command produces a *complete* wallet backup: the age
> encryption identity file and your mnemonic phrases are backed up separately,
> as described here. ([#195] tracks scheduled backups from inside the running
> wallet.)

[#195]: https://github.com/zcash/zallet/issues/195

## What needs backing up

A Zallet datadir contains two files that matter for recovery:

| Artifact | Default location | What it protects |
|---|---|---|
| Wallet database | `{datadir}/wallet.db` | Everything: accounts, transaction history, viewing keys, and *all* key material (including the key store) |
| age encryption identity | `{datadir}/encryption-identity.txt` (the `keystore.encryption_identity` config option) | The ability to decrypt any key material in `wallet.db` |

Additionally, each **mnemonic phrase** the wallet holds (created with
[`zallet generate-mnemonic`](../cli/generate-mnemonic.md) or imported with
[`zallet import-mnemonic`](../cli/import-mnemonic.md)) is an independent root
of spend authority that can be backed up on its own.

Two facts drive everything below:

- **`wallet.db` as a whole is not encrypted.** Spending key material inside it
  is encrypted to the age identity, but transaction history and viewing keys
  are stored in the clear — treat any copy of `wallet.db` as
  privacy-sensitive.
- **A mnemonic is not a complete backup.** It covers only the accounts derived
  from that seed. Spending keys imported with `z_importkey`, and watch-only
  material imported with `z_importaddress` or from a `zcashd` migration, exist
  only in `wallet.db`. If the wallet holds multiple mnemonics, each one must
  be backed up.

## Taking a backup

1. **Back up `wallet.db` with [`zallet backup`](../cli/backup.md):**

   ```
   $ zallet backup /path/to/backup/directory
   ```

   This works whether or not Zallet is running, and writes a verified,
   self-contained snapshot named `zallet-wallet-backup-<datetime>.db`. Do not
   copy `wallet.db` by hand instead: `wallet.db` is a SQLite database, and a
   plain copy can capture a torn, unrestorable state. `wallet.db` changes
   continuously, so back it up on a schedule.
2. **Copy the identity file** to secure storage, once. `zallet backup` does
   not include it, and it only changes if you regenerate it.
3. **Record your recovery metadata** (see below).

If the wallet was [migrated from `zcashd`](../zcashd/README.md), also keep a
secure copy of the original `wallet.dat`. A `zallet backup` snapshot does not
replace it: anything the migration could not import exists only in that file.

If you lose the identity file — or forget its passphrase, if it is
passphrase-encrypted — the key material in every copy of `wallet.db` becomes
permanently undecryptable. Store the identity file separately from `wallet.db`
where practical, since together they grant full spending access.

## Encrypting backups before upload

`wallet.db` as a whole is not encrypted (see [Wallet encryption]). Transaction
history and viewing keys are stored in the clear, so any copy of the file,
even one held by a backup service you do not fully control, exposes your full
transaction history. A snapshot written by `zallet backup` is a copy of that
database and is no different. Encrypt the snapshot before uploading it to any
third-party storage:

```bash
age -r <recipient> zallet-wallet-backup-<datetime>.db > zallet-wallet-backup-<datetime>.db.age
```

[`rage`] works the same way
(`rage -r <recipient> zallet-wallet-backup-<datetime>.db > zallet-wallet-backup-<datetime>.db.age`).
The recipient is the age public key from your wallet's
[encryption identity](../concepts/encryption.md), or any other age recipient
you control.

Do not bundle the identity file in the same encrypted archive as the snapshot.
Together they grant full spending access; encrypting them together means
whoever decrypts the archive can spend. Back them up to separate locations.

[Wallet encryption]: ../concepts/encryption.md
[`rage`]: https://github.com/str4d/rage

### Backing up a mnemonic

A phrase that Zallet generated for you exists nowhere else until you write it
down, so Zallet asks you to confirm that you have: until you do, it will not
derive new accounts or addresses from that phrase (see `keystore.require_backup`
in the
[configuration reference](../config/README.md)). Export and decrypt the phrase
as described below, write it down, and then run
[`zallet confirm-backup`](../cli/confirm-backup.md), which asks you to read
three of its words back. A phrase you imported with `zallet import-mnemonic`
needs no confirmation, since you already had it.

[`zallet export-mnemonic`](../cli/export-mnemonic.md) exports the mnemonic for
a given account. The output is **not plain text**: it is encrypted to the
wallet's age identity, so decrypting it later requires the identity file (and
its passphrase, if set). If you want a plaintext copy — for example, to write
on paper — decrypt the export with the [age] or [rage] CLI using your identity
file.

[age]: https://age-encryption.org/
[rage]: https://github.com/str4d/rage

### Recovery metadata

Restoring accounts from a mnemonic requires more than the phrase itself.
Record, at backup time, for each account (all visible in the output of the
`z_listaccounts` and `listaddresses` RPC methods):

- the **seed fingerprint** (`seedfp`) identifying which mnemonic it derives
  from,
- the **ZIP 32 account index**,
- the account **name**,
- the **birthday height** (recovery scans the chain from this height; an
  earlier guess works but slows recovery down), and
- the **key mode** (`pq_key_mode`), if `z_listaccounts` reports one for the
  account (see [the key mode rule](#the-key-mode-rule)).

## Restoring

### From a full backup (`wallet.db` + identity file)

1. Stop Zallet (if running).
2. Place the backed-up database and identity file at their configured
   locations in the datadir. A file written by `zallet backup` must be renamed
   to `wallet.db`.
3. Start Zallet. The wallet resumes from the state captured in the backup and
   syncs forward; transactions received after the backup was taken are picked
   up by chain scanning.

This is the only restore path that recovers imported keys and watch-only
material.

### From a mnemonic

1. Set up a fresh wallet: create a config, then run
   [`zallet generate-encryption-identity`](../cli/generate-encryption-identity.md)
   and [`zallet init-wallet-encryption`](../cli/init-wallet-encryption.md)
   (see [Wallet setup](setup.md)).
2. Import the phrase with [`zallet import-mnemonic`](../cli/import-mnemonic.md).
   It prints the seed fingerprint; check it against your recovery metadata.
3. Start Zallet, then re-create each account with the `z_recoveraccounts` RPC
   method, passing the recorded `name`, `seedfp`, `zip32_account_index`, and
   `birthday_height` for each. The wallet then scans the chain from the
   birthday heights to recover funds and history.

Anything a mnemonic does not cover — imported spending keys, imported
addresses and viewing keys — is **not** recovered by this path, and must be
re-imported from its original source if you still have it.

#### The key mode rule

A restore of the
[post-quantum transparent keys](../concepts/accounts.md#post-quantum-transparent-keys-and-the-key-mode)
of an account needs three values: the mnemonic phrase, the ZIP 32 account
index and the key mode. For each key mode, a different key and a different
address are derived from the phrase and the account index. After a restore in
the wrong key mode, the wallet watches a different address and finds no funds.

`z_recoveraccounts` has no parameter for the key mode, because Zallet supports
the `regular` mode only. Zallet cannot restore keys of the `high_volume` mode
from a mnemonic. `z_recoveraccounts` does not restore post-quantum transparent
keys yet ([#1040]).

[#1040]: https://github.com/zcash/zallet/issues/1040
