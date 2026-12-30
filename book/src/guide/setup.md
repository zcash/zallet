# Setting up a Zallet wallet

> WARNING: This process is currently unstable, very manual, and subject to change as we
> make Zallet easier to use.

> **Migrating from `zcashd`?** Follow [Migrating from `zcashd`](../zcashd/README.md)
> instead of this page. It covers the same setup in the right order for an existing
> wallet; in particular, do **not** generate a new mnemonic (below) for a wallet you
> intend to import.

## Create a config file

Zallet by default uses `$HOME/.zallet` as its data directory. You can override
this with the `-d/--datadir` flag.

Once you have picked a datadir for Zallet, create a `zallet.toml` file in it.
You currently need at least the following:

```toml
[builder.limits]

[consensus]
network = "main"

[database]

[external]

[features]
as_of_version = "0.0.0"

[features.deprecated]

[features.experimental]

[indexer]
validator_user = ".."
validator_password = ".."

# Required by the default backend; see "Reading chain state from a local zebrad".
[indexer.read_state_service]
grpc_address = "127.0.0.1:8230"
zebra_state_path = "/path/to/zebrad/state/cache"

[keystore]

[note_management]

[rpc]
bind = ["127.0.0.1:SOMEPORT"]
```

> **Security note:** Zallet's own JSON-RPC interface is served over plaintext
> HTTP. The HTTP Basic authentication it uses does not encrypt anything: an
> observer on the network path can read the RPC credentials, as well as any
> wallet passphrase sent to `walletpassphrase`, and replay them — including
> against fund-moving methods such as `z_sendmany`. Always keep `rpc.bind` on a
> loopback address (as in the example above). For remote access, use an
> authenticated, encrypted tunnel to the wallet host, such as SSH port
> forwarding (`ssh -L 28232:127.0.0.1:28232 wallet-host`) or a VPN. Zallet
> refuses to start with a non-loopback `rpc.bind` unless you explicitly opt in
> with `rpc.allow_insecure_remote_bind = true`, which is unsafe on any network
> path you do not fully trust.

In particular, you currently need to configure the `[indexer]` section to point
at your full node's JSON-RPC endpoint. The relevant config options in that
section are:
- `validator_address` (required)
- `validator_cookie_path` (if using cookie authentication): set it to your
  full node's cookie file. Setting this path is what enables cookie auth;
  there is no separate on/off flag.
- `validator_user` and `validator_password` (if using basic auth)

The `zebra` backend uses these `[indexer]` settings to reach the full node over
JSON-RPC. It reads chain state directly from a co-located `zebrad` (see below) —
including non-best-chain (side-chain) blocks and transactions, which `zebrad`'s local
state tracks — so it uses JSON-RPC only for the mempool and transaction submission.

### Reading chain state from a local zebrad

The chain backend is selected at runtime by the config file's top-level `backend` key,
which the `zallet` launcher uses to dispatch to the matching backend binary; see
[Choosing a chain backend](installation/README.md#choosing-a-chain-backend).

The `zebra` backend reads finalized chain state directly from a co-located `zebrad`'s
state database (opened read-only). This is configured by the
`[indexer.read_state_service]` section, which the `zebra` backend **requires**;
without one, `zallet start` fails with:

```
the zebra-state backend requires an [indexer.read_state_service] config section
```

This relies on zebrad's indexer gRPC interface, which is **not** available
in a default `zebrad` build. You must compile `zebrad` with the `indexer` feature
flag and set an `indexer_listen_addr` in its `[rpc]` config section:

```toml
# zebrad config (e.g. ~/.config/zebra/zebrad.toml)
[rpc]
# Any free address/port; must match Zallet's grpc_address below.
indexer_listen_addr = '127.0.0.1:8230'
```

Then configure the matching `[indexer.read_state_service]` section in Zallet's
config:

```toml
[indexer.read_state_service]
# Must match zebrad's [rpc] indexer_listen_addr.
grpc_address = "127.0.0.1:8230"
# zebrad's existing state cache directory (the directory containing its on-disk
# state database). Relative paths are resolved against Zallet's datadir.
zebra_state_path = "/home/<username>/.cache/zebra"
```

Notes:
- The JSON-RPC `[indexer]` settings above are still required: they are used for the
  mempool and transaction submission.
- `zebrad` must be running on the **same machine** (Zallet reads its state files
  directly), built with the `indexer` feature, and configured with an
  `indexer_listen_addr`.
- zebrad's on-disk state format must match Zallet's `zebra-state` version; a
  mismatch fails fast with a "no zebra-state v… database found" error rather than
  silently creating an empty database.
- Zallet reads the state format written by Zebra 8.0.0 and later (v30). It follows
  the NU7 network upgrade on Mainnet (height 3,543,405) and Testnet (height
  4,465,026), and the NU8 network upgrade on Mainnet (height 3,685,000) and Testnet
  (height 4,726,000). Upgrade Zallet and `zebrad` to releases that follow a network
  upgrade before the network you run on reaches its activation height. Do not use
  the Zebra 8.0.0 release candidates, which do not activate NU8 on Mainnet.
- Regtest is supported: the backend builds a Zebra Regtest network from the wallet's
  configured `regtest_nuparams`, so it interprets zebrad's state under matching
  consensus rules.

If you have an existing `zcash.conf`, you can use it as a starting point:
```
$ zallet migrate-zcash-conf --zcashd-datadir /path/to/zcashd/datadir \
    -o /path/to/zallet/datadir/zallet.toml \
    --this-is-beta-code-and-you-will-need-to-redo-the-migration-later
```

> [Reference](../cli/migrate-zcash-conf.md)

## Initialize the wallet encryption

Zallet uses [age encryption](https://age-encryption.org/) to encrypt all key
material internally. Currently you can use two kinds of age identities, which you
can generate with `zallet generate-encryption-identity` (no external tooling
required):

- A plain identity file directly on disk:
  ```
  $ zallet -d /path/to/zallet/datadir generate-encryption-identity
  Public key: age1...
  ```

- A passphrase-encrypted identity file:
  ```
  $ zallet -d /path/to/zallet/datadir generate-encryption-identity -p
  Enter passphrase to encrypt the identity:
  Confirm passphrase:
  Public key: age1...
  ```
  In non-interactive contexts, pass `--passphrase-file` to read the
  passphrase from a pipe, file descriptor, or standard input (`-`) instead
  of prompting.

> [Reference](../cli/generate-encryption-identity.md)

(age plugins will also be supported but currently are tricky to set up, and
require the external `age` or `rage` CLI to create the identity.)

Once you have created your identity file, initialize your Zallet wallet:
```
$ zallet -d /path/to/zallet/datadir init-wallet-encryption
```

> [Reference](../cli/init-wallet-encryption.md)

## Generate a mnemonic phrase

Skip this step if you are importing a `zcashd` wallet:
[`zallet migrate-zcashd-wallet`](../cli/migrate-zcashd-wallet.md) brings the wallet's
own mnemonic across, and generating one here would add an unrelated second root of
spend authority.

```
$ zallet -d /path/to/zallet/datadir generate-mnemonic
```

> [Reference](../cli/generate-mnemonic.md)

Each time you run this, a new [BIP 39](https://github.com/bitcoin/bips/blob/master/bip-0039.mediawiki)
mnemonic will be added to the wallet. Be careful to only run it multiple times
if you want multiple independent roots of spend authority!

## Start Zallet

```
$ zallet -d /path/to/zallet/datadir start
```

> [Reference](../cli/start.md)
