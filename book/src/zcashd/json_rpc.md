# JSON-RPC altered semantics

Zallet implements a subset of the `zcashd` JSON-RPC wallet methods. While we
have endeavoured to preserve semantics where possible, for some methods it was
necessary to make changes in order for the methods to be usable with Zallet's
wallet architecture. This page documents the semantic differences between the
`zcashd` and Zallet wallet methods.

## Changed RPC methods

### `z_listaccounts`

Changes to parameters:
- New `include_addresses` optional parameter.

Changes to response:
- New `account_uuid` field.
- New `name` field.
- New `seedfp` field, if the account has a known derivation.
- New `zip32_account_index` field, if the account has a known account-level
  derivation.
- The `account` field is now only present if the account has a known
  account-level derivation.
- Legacy Sapling child accounts report `legacy_address_index` instead of
  `zip32_account_index` and `account`. This is the index of the hardened
  child key under the reserved legacy account. These accounts retain
  their `seedfp` and are identified by `account_uuid`, not by account
  number.
- `z_getaccount` likewise reports `legacy_address_index` instead of
  `zip32_account_index` for these accounts.
- New `pq_key_mode` field, if the account has a post-quantum transparent key.
  Its value is `regular` or `high_volume`. `z_getaccount` reports the same
  field.
- Changes to the struct within the `addresses` field:
  - All addresses known to the wallet within the account are now included.
  - The `diversifier_index` field is now only present if the address has known
    derivation information.
  - The `ua` field is now only present for Unified Addresses.
  - New `sapling` field if the address is a Sapling address.
  - New `transparent` field if the address is a transparent address.

### `z_getnewaccount`

Changes to parameters:
- New `account_name` required parameter.
- New `seedfp` optional parameter.
  - This is required if the wallet has more than one seed.

### `z_getaddressforaccount`

Changes to parameters:
- `account` parameter can be a UUID.

Changes to response:
- New `account_uuid` field.
- `account` field in response is not present if the `account` parameter is a UUID.
- The returned address is now time-based if no transparent receiver is present
  and no explicit index is requested.
- Returns an error if an empty list of receiver types is provided along with a
  previously-generated diversifier index, and the previously-generated address
  did not use the default set of receiver types.

### `listaddresses`

Changes to response:
- `imported_watchonly` includes addresses derived from imported Unified Viewing
  Keys.
- Transparent addresses for which we have BIP 44 derivation information are now
  listed in a new `derived_transparent` field (an array of objects) instead of
  the `transparent` field.
- The `seedfp` field of each `unified` group is the ZIP 32 seed fingerprint in
  its bech32m encoding (`zip32seedfp1…`), whereas `zcashd` reported the
  `uint256` hex form. Zallet accepts both encodings wherever a fingerprint is
  given as a parameter, so this affects readers only. The `seedfp` field of each
  `derived_transparent` group uses the same encoding.
- In each `unified` group, `account` is omitted for legacy Sapling child
  accounts. These accounts report `legacy_address_index` instead.
- For a legacy Sapling child key, the Sapling `zip32KeyPath` includes
  the additional hardened child index.

### `z_exportviewingkey`

Changes to parameters:
- Sprout addresses are rejected; Zallet does not support Sprout.
- Unified Addresses are now accepted in addition to Sapling addresses.
- New `ivk` optional boolean parameter (default `false`).

Changes to response:
- If `ivk` is `false` or omitted, a bare Sapling payment address returns the
  account's Sapling extended full viewing key (`zxviews…`), as in `zcashd`.
  Extended full viewing-key export is rejected for imported view-only accounts
  and legacy Sapling child accounts, as the wallet cannot currently reconstruct
  this key for these accounts.
- If `ivk` is `false` or omitted, a Unified Address returns the account's
  unified full viewing key (`uview…`).
- If `ivk` is `true`, the account's unified incoming viewing key (`uivk…`) is
  returned instead of the full viewing key. This also works for imported
  view-only accounts and remains supported for bare legacy Sapling child
  addresses. Note that a UIVK grants incoming viewing capability for every
  pool in the account, even when the queried address is a Sapling address.

### `getwalletinfo`

Changes to response:
- The balance fields (`balance`, `unconfirmed_balance`, `immature_balance`,
  `shielded_balance`, `shielded_unconfirmed_balance`) are not populated — use
  the dedicated balance methods ([#55]).
- `mnemonic_seedfp` is the ZIP 32 seed fingerprint in its bech32m encoding
  (`zip32seedfp1…`), as `z_listaccounts` reports it, whereas `zcashd` reported
  the `uint256` hex form. Zallet accepts both encodings wherever a fingerprint
  is given as a parameter, so this affects readers only.
- `mnemonic_seedfp` is present only when the wallet holds exactly one mnemonic
  phrase. A `zcashd` wallet had at most one, and omitted the field when it had
  none; a Zallet wallet may hold any number, and there is no one fingerprint to
  report when it holds several. Its absence therefore no longer implies that the
  wallet has no mnemonic — read `mnemonic_seedfps` to tell the cases apart.
- New `mnemonic_seedfps` field, listing every ZIP 32 seed fingerprint the wallet
  holds in lexicographic order. It is empty if the wallet holds no mnemonic
  phrases, and is omitted — along with `mnemonic_seedfp` — only if the key store
  could not be queried, so that a wallet with no phrases is distinguishable from
  a failed lookup.
- The remaining fields (`walletversion`, `txcount`, `keypoololdest`,
  `keypoolsize`) are still placeholders ([#620]).

### `getrawtransaction`

Changes to parameters:
- `blockhash` must be `null` if set; single-block lookups are not currently
  supported.

Changes to response:
- `vjoinsplit`, `joinSplitPubKey`, and `joinSplitSig` fields are always omitted.

### `z_viewtransaction`

Changes to response:
- Some top-level fields from `gettransaction` have been added:
  - `status`
  - `confirmations`
  - `blockhash`, `blockindex`, `blocktime`
  - `version`
  - `expiryheight`, which is now always included (instead of only when a
    transaction has been mined).
  - `fee`, which is now included even if the transaction does not spend any
    value from any account in the wallet, but can also be omitted if the
    transparent inputs for a transaction cannot be found.
  - `generated`
- New `account_uuid` field on inputs and outputs (if relevant).
- New `accounts` top-level field, containing a map from UUIDs of involved
  accounts to the effect the transaction has on them.
- Information about all transparent inputs and outputs (which are always visible
  to the wallet) are now included. This causes the following semantic changes:
  - `pool` field on both inputs and outputs can be `"transparent"`.
  - New fields `tIn` and `tOutPrev` on inputs.
  - New field `tOut` on outputs.
  - `address` field on outputs: in `zcashd`, this was omitted only if the output
    was received on an account-internal address; it is now also omitted if it is
    a transparent output to a script that doesn't have an address encoding. Use
    `walletInternal` if you need to identify change outputs.
  - `outgoing` field on outputs: in `zcashd`, this was always set because every
    decryptable shielded output is either for the wallet (`outgoing = false`),
    or in a transaction funded by the wallet (`outgoing = true`). Now that
    transparent outputs are included, this field is omitted for outputs that are
    not for the wallet in transactions not funded by the wallet.
  - `memo` field on outputs is omitted if `pool = "transparent"`.
  - `memoStr` field on outputs is no longer only omitted if `memo` does not
    contain valid UTF-8.

### `z_listunspent`

Changes to response:
- For each output in the response array:
  - The `amount` field has been renamed to `value` for consistency with
    `z_viewtransaction`. The `amount` field may be reintroduced under a deprecation
    flag in the future if there is user demand.
  - A `valueZat` field has been added for consistency with `z_viewtransaction`
  - An `account_uuid` field identifying the account that received the output
    has been added.
  - The `account` field has been removed and there is no plan to reintroduce it;
    use the `account_uuid` field instead.
  - An `is_watch_only` field has been added.
  - The `spendable` field has been removed; use `is_watch_only` instead. The
    `spendable` field may be reintroduced under a deprecation flag in the
    future if there is user demand.
  - The `change` field has been removed, as determining whether an output
    qualifies as change involves a bunch of annoying subtleties and the
    meaning of this field has varied between Sapling and Orchard.
  - A `walletInternal` field has been added.
  - Transparent outputs are now included in the response array. The `pool`
    field for such outputs is set to the string `"transparent"`.
  - The `memo` field is now omitted for transparent outputs.

### `z_sendmany`

Changes to parameters:
- `fee` must be `null` if set; ZIP 317 fees are always used.
- If the `minconf` field is omitted, the default ZIP 315 confirmation policy
  (3 confirmations for trusted notes, 10 confirmations for untrusted notes)
  is used. The `builder.trusted_confirmations` and
  `builder.untrusted_confirmations` config options change these defaults.
- If `privacy_policy` is omitted, the default is `"FullPrivacy"`. The `zcashd`
  default, `"LegacyCompat"`, is rejected. Transfers with a transparent sender or
  recipient must therefore name a policy that permits them.
- `"ANY_TADDR"` requires the `features.legacy_pool_seed_fingerprint` config
  option; see [The legacy transparent pool](../concepts/legacy-pool.md).

Changes to which funds are spent:
- Coinbase UTXOs are not selected. `zcashd` could spend them from a named
  transparent address, if all recipients were shielded, the privacy policy
  allowed revealed senders, and there was no change. Use `z_shieldcoinbase` to
  shield them first, then send from the shielded address.
- A unified address spends shielded funds only. `zcashd` could also spend from
  its transparent receiver if the privacy policy allowed it. To spend those
  funds, pass the transparent address itself.
- Outside the legacy pool, transparent funds held at several addresses of one
  account cannot be combined in a single call ([#644]). Use `z_sendfromaccount`
  with the `"any_transparent"` fund source instead.

Changes to change outputs:
- Change from a legacy Sapling address goes to an internal address of its
  account; `zcashd` returned it to the sending address.

Known gaps:
- Funds selected by one operation are not locked against others, as they were in
  `zcashd`. Concurrent calls from one account can select the same funds, in
  which case the node rejects all but one of the transactions ([#958]). Wait for
  each operation to finish before starting the next.

Changes to response:
- New `txids` array field in response.
- `txid` field is omitted if `txids` has length greater than 1.
- New `broadcast` boolean field, reporting whether the transactions were
  submitted to the network. It is `false` when the `external.broadcast` config
  option is disabled, in which case the transactions were built and recorded in
  the wallet but never sent. `zcashd` had no equivalent setting, so a client
  that treats a successful operation as "the payment is on its way" should check
  this field.

## Omitted RPC methods

The following RPC methods from `zcashd` have intentionally not been implemented
in Zallet, either due to being long-deprecated in `zcashd`, or because other RPC
methods have been updated to replace them.

| Omitted RPC method     | Use this instead |
|------------------------|------------------|
| `createrawtransaction` | [To-be-implemented methods for working with PCZTs][pczts] |
| `encryptwallet`        | Nothing; see [note](#encryptwallet) |
| `fundrawtransaction`   | [To-be-implemented methods for working with PCZTs][pczts] |
| `getnewaddress`        | `z_getnewaccount`, `z_getaddressforaccount` |
| `getrawchangeaddress`  | Nothing; see [note](#getrawchangeaddress) |
| `keypoolrefill`        | Nothing; see [note](#keypoolrefill) |
| `importpubkey`         | `z_importaddress` |
| `importwallet`         | `z_importkey` per key, or the [`zallet migrate-zcashd-wallet`](../cli/migrate-zcashd-wallet.md) command for a whole `zcashd` wallet |
| `settxfee`             | Nothing; [ZIP 317] fees are always used |
| `signrawtransaction`   | [To-be-implemented methods for working with PCZTs][pczts] |
| `z_importwallet`       | `z_importkey` per key, or the [`zallet migrate-zcashd-wallet`](../cli/migrate-zcashd-wallet.md) command for a whole `zcashd` wallet |
| `z_getbalance`         | `z_getbalanceforaccount` |
| `z_getmigrationstatus` | Nothing; see [note](#z_getmigrationstatus-and-z_setmigration) |
| `z_getnewaddress`      | `z_getnewaccount`, `z_getaddressforaccount` |
| `z_listaddresses`      | `listaddresses` |
| `z_setmigration`       | Nothing; see [note](#z_getmigrationstatus-and-z_setmigration) |
| `zcbenchmark`          | Nothing; see [note](#zcbenchmark) |

### `encryptwallet`

In `zcashd`, wallet encryption was disabled (running with an encrypted wallet
was never fully supported), so this method always failed. In Zallet, key
material is always encrypted: an [age](https://age-encryption.org/) encryption
identity is created when the wallet is [set up](../guide/setup.md#initialize-the-wallet-encryption),
before any keys exist. To require a passphrase at runtime, use a
passphrase-encrypted identity; the `walletpassphrase` and `walletlock` methods
then unlock and re-lock the key store.

### `getrawchangeaddress`

Zallet derives change addresses internally when it builds a transaction, and
never exposes them for external use. Workflows that used
`getrawchangeaddress` together with the raw-transaction methods will be served
by the [to-be-implemented PCZT methods][pczts], which handle change as part of
transaction proposal.

### `keypoolrefill`

The `zcashd` key pool was a reserve of pre-generated keys that had to be
topped up so that backups stayed complete. Zallet has no key pool: all
addresses are derived on demand from a seed via [ZIP 32], so there is nothing
to refill. Note that a mnemonic backup covers derived keys but not standalone
imported keys; see the
[`migrate-zcashd-wallet` reference](../cli/migrate-zcashd-wallet.md) for
what a complete backup requires.

### `z_getmigrationstatus` and `z_setmigration`

These methods configured and reported on the automatic Sprout-to-Sapling fund
migration. Zallet does not support Sprout, so there is nothing to migrate and
no equivalent method is provided. If you still hold Sprout funds, migrate them
out of the Sprout pool before transitioning your wallet to Zallet.

### `zcbenchmark`

`zcbenchmark` ran micro-benchmarks of `zcashd`'s own internals (such as proof
creation and validation). It measured `zcashd` code that Zallet does not
contain, so there is nothing equivalent for Zallet to measure and no
replacement is planned.

[#55]: https://github.com/zcash/zallet/issues/55
[#620]: https://github.com/zcash/zallet/issues/620
[#644]: https://github.com/zcash/zallet/issues/644
[#958]: https://github.com/zcash/zallet/issues/958
[pczts]: https://github.com/zcash/zallet/issues/99
[ZIP 32]: https://zips.z.cash/zip-0032
[ZIP 317]: https://zips.z.cash/zip-0317
