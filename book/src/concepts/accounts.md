# Accounts and keys

## Seeds

A Zallet wallet can hold multiple mnemonic seed phrases, created with
[`zallet generate-mnemonic`](../cli/generate-mnemonic.md) or imported with
[`zallet import-mnemonic`](../cli/import-mnemonic.md). Each phrase is an
independent root of spend authority, identified by its **seed fingerprint**
(`seedfp`), and must be [backed up](../guide/backup.md) independently.

## Accounts

Accounts are derived from a seed following [ZIP 32] hierarchical deterministic
derivation: an account is identified by its seed fingerprint plus a ZIP 32
account index, numbered from zero per seed. Each account is a separate group
of funds, and every account adds scanning cost, so create them deliberately —
they are not intended as address labels.

Within a Zallet instance, every account also has a **UUID**, which is how RPC
methods identify accounts (`account_uuid` fields, and account parameters).
UUIDs are local to the instance; the portable identity of an account is
`(seedfp, account index)`, which is what
[recovery](../guide/backup.md#from-a-mnemonic) uses.

This differs from `zcashd`, where the legacy wallet largely operated as a
single implicit account. Zallet still accepts plain account numbers in some
methods, but only for wallets with a single seed.

Wallets can also track things that are not derived from a seed: spending keys
imported with `z_importkey`, and watch-only transparent addresses imported
with `z_importaddress`. These become accounts with UUIDs too, but no mnemonic
covers them.

## Addresses

Addresses are obtained per account with the `z_getaddressforaccount` RPC
method, which derives [ZIP 316] **Unified Addresses**: a single encoding
bundling receivers for one or more pools (Orchard, Sapling, transparent). Many
addresses can be derived for the same account at different diversifier
indices; they all receive into the same account, and payments to their
shielded receivers are not linkable on-chain (transparent receivers, when
included, do not have this property).

## Post-quantum transparent keys and the key mode

An account can have post-quantum transparent keys ([ZIP 333]). Each key has a
**key mode** ([ZIP 274]): `regular` or `high_volume`. A key in the `regular`
mode can make 2^21 (2,097,152) signatures. A key in the `high_volume` mode can
make 2^28 (268,435,456) signatures.

The key mode is an input to key derivation. For each mode, a different key
and a different address are derived from one seed and one account index. All
keys of an account have the same mode, and the mode of an account cannot
change.

Zallet supports the `regular` mode only, and it has no option for the key
mode. Zallet does not make post-quantum transparent keys yet ([#1040]).

The `z_listaccounts` and `z_getaccount` RPC methods report the key mode of an
account in the `pq_key_mode` field. The value is the mode that the wallet
database records for the keys of the account. The field is omitted when the
account has no post-quantum transparent key. The key mode is part of the
[recovery metadata](../guide/backup.md#recovery-metadata) of an account.

[ZIP 32]: https://zips.z.cash/zip-0032
[ZIP 274]: https://zips.z.cash/zip-0274
[ZIP 316]: https://zips.z.cash/zip-0316
[ZIP 333]: https://zips.z.cash/zip-0333
[#1040]: https://github.com/zcash/zallet/issues/1040
