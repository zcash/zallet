# Cross-cutting concerns

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Error model

### Types

`zallet_core::Error` is the common application error that commands return,
and several component error enums convert into it. It is not the only error
path: the [launcher](../glossary.md#launcher) reports `String` errors, Abscissa configuration loading
reports `FrameworkError`, and JSON-RPC handlers map component errors directly
to JSON-RPC error objects
([`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181);
[`zallet-core/src/components/json_rpc/methods/unlock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/unlock_wallet.rs#L24)).

| Type | Defined in | Variants | Visibility, build |
|---|---|---|---|
| `Error` | [`zallet-core/src/error.rs` § `Error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L74) | newtype over `Box<abscissa_core::error::Context<ErrorKind>>` | public, all builds |
| `ErrorKind` | [`zallet-core/src/error.rs` § `ErrorKind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L36) | `Generic`, `Init`, `Chain`, `Sync`, `RpcCli(RpcCliError)` | public; `RpcCli` only with feature `rpc-cli` |
| `ChainError` | [`zallet-core/src/components/chain/error.rs` § `ChainError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L13) | `Unavailable`, `ViewExpired`, `InvalidData`, `Backend` | public, `#[non_exhaustive]` |
| `SyncError` | [`zallet-core/src/components/sync/error.rs` § `SyncError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L11) | `BatchDecryptorUnavailable`, `Chain`, `Scan`, `Tree`, `Other`, `WalletDivergedBelowBirthday`, `WalletTreeDiverged` | crate-private |
| `KeystoreError` | [`zallet-core/src/components/keystore/error.rs` § `KeystoreError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/error.rs#L29) | `MissingRecipients`, `EmptyRecipients`, `RecipientIndirection`, `IncorrectPassphrase`, `TimeoutTooLarge` | crate-private, [wallet build](../glossary.md#wallet-build) |
| `RpcCliError` | [`zallet-core/src/commands/rpc_cli.rs` § `RpcCliError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L264) | `FailedToConnect`, `RequestFailed` and others | feature `rpc-cli` |
| `LegacyCode` | [`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13) | the zcashd numeric codes from `Misc = -1` to `ClientInvalidIpOrSubnet = -30`, with gaps (no `-19` or `-21`) | crate-internal (re-exported `pub(crate)` by `server`), all builds |

`ChainError` carries the retry contract of the chain seam; see
[Value and error types](chain-interface.md#value-and-error-types) and the
[handling of each variant](sync-engine.md#errors).

### Conversions

![Class diagram of Error, Context of ErrorKind and ErrorKind, with ChainError, SyncError, RpcCliError and KeystoreError converting into them, Context and ErrorKind converting into Error, SqliteClientError and PutBlocksError converting into SyncError, KeystoreError mapped to LegacyCode, and LegacyCode producing a jsonrpsee ErrorObjectOwned; the Fluent-formatted Display implementations point to the language loader.](../diagrams/a13-errors.svg)

*Figure A13-1. Error types and the conversions between them. A dashed edge is
either a conversion (a `From` implementation or an explicit mapping call) or a
formatting dependency ("Display via fl!"), as its label says. Omits: most
variant payloads, the `ScanError` source of `SyncError`, the backend's
`ReadStateError`, and the per-method error enums of the JSON-RPC handlers (for
example the [privacy policy](../glossary.md#privacy-policy) errors).*

| From | To | Mechanism | Source |
|---|---|---|---|
| `ErrorKind` | `Error` | `Context::new(kind, None)` | [`zallet-core/src/error.rs` § `From<ErrorKind>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L104) |
| `Context<ErrorKind>` | `Error` | boxes the context | [`zallet-core/src/error.rs` § `From<Context<ErrorKind>>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L110) |
| any `Into<BoxError>` | `Context<ErrorKind>` | `ErrorKind::context(source)` | [`zallet-core/src/error.rs` § `ErrorKind::context`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L67) |
| `SyncError` | `Error` | `ErrorKind::Sync.context(e)` | [`zallet-core/src/error.rs` § `From<SyncError>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L116) |
| `RpcCliError` | `Error` | `ErrorKind::RpcCli(e)`, feature `rpc-cli` | [`zallet-core/src/error.rs` § `From<RpcCliError>`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L123) |
| `ChainError` | `Error` | `ErrorKind::Chain.context(e)` | [`zallet-core/src/components/chain/error.rs` § `ChainError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L76) |
| `SqliteClientError`, `ShardTreeError` | `SyncError` | `Other`, `Tree` | [`zallet-core/src/components/sync/error.rs` § `SqliteClientError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L70) |
| `PutBlocksError` | `SyncError` | a block hash mismatch becomes `SqliteClientError::BlockConflict`; a tree conflict stays a `Scan` error | [`zallet-core/src/components/sync/error.rs` § `PutBlocksError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L87) |
| `KeystoreError` | `Error` | `ErrorKind::Generic.context(e)` at the call site | [`zallet-core/src/components/keystore.rs` § `initialize_recipients`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L482) |
| `KeystoreError` | `LegacyCode` | `match` in the `walletpassphrase` handler | [`zallet-core/src/components/json_rpc/methods/unlock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/unlock_wallet.rs#L24) |
| `LegacyCode` | `ErrorObjectOwned` | `with_message`, `with_static` | [`zallet-core/src/components/json_rpc/server/error.rs` § `with_message`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L80) |

The coding rules for new error types are in
[`AGENTS.md` § `Error Handling`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L462). `ErrorKind` is public and not marked
`#[non_exhaustive]`.

### From an error to a message

| Route | Path in code | What the caller sees |
|---|---|---|
| Command failure | The command future returns `Err`; `run_on_runtime` prints it with `eprintln!` and exits with code 1 ([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)). | The `Display` of `Error`: the error kind, the `Display` of its immediate source if any, a blank line, and a two-line footer from the messages `err-ux-A`, `err-ux-B` and `err-ux-C` ([`zallet-core/src/error.rs` § `Display`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L84); [`abscissa_core 0.9.0` `src/error/context.rs` § `fmt`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/error/context.rs#L63)). |
| JSON-RPC response | A handler returns `RpcResult<T>`, whose error is a `jsonrpsee` `ErrorObjectOwned`, usually built from a `LegacyCode`. The compatibility layer can [rewrite the code](json-rpc.md#5-error-code-rewriting). | A JSON-RPC error object; see [Error codes](json-rpc.md#error-codes). |
| [Asynchronous operation](json-rpc.md#asynchronous-operations) failure | The operation's error is stored in memory with the operation ([`zallet-core/src/components/json_rpc/asyncop.rs` § `to_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L201)). | A failed entry with a nested error object, inside a successful `z_getoperationstatus` or `z_getoperationresult` response. |
| Log line | `tracing` macros at the failure site. | A line on standard error (see [Logging and tracing](#logging-and-tracing)). |

The code that a [locked keystore](../glossary.md#keystore-lock) produces depends on the method; see
[Behaviour while locked](keystore.md#behaviour-while-locked).

The error kinds, the footer, `KeystoreError` and `RpcCliError` are formatted
through Fluent. The `Display` of `ChainError` is English literals; that of
`SyncError` is English literals for three variants, the `Debug` form of the
`ChainError` for `Chain`, and the source's own `Display` for `Scan`, `Tree` and
`Other`
([`zallet-core/src/components/chain/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L55);
[`zallet-core/src/components/sync/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L40)).
[Localization of messages](cli-and-config.md#localization-of-messages) lists
the other untranslated messages.

## Logging and tracing

| Aspect | At the baseline | Source |
|---|---|---|
| Subscriber | A `tracing-subscriber` registry with one `fmt` layer, installed as the global default by the `Tracing` component. | [`zallet-core/src/components/tracing.rs` § `Tracing::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L15) |
| Destination | Standard error. There is no log file and no rotation. | same |
| Filter | Built from `RUST_LOG` with [`from_env_lossy`](https://docs.rs/crate/tracing-subscriber/0.3.23/source/src/filter/env/builder.rs#L188) and default level `INFO`. `-v/--verbose` has no effect. | same; [`tracing-subscriber 0.3.23` `src/filter/env/mod.rs` § `DEFAULT_ENV`](https://docs.rs/crate/tracing-subscriber/0.3.23/source/src/filter/env/mod.rs#L249) |
| `log` crate | Bridged into `tracing` by `LogTracer::init`. | [`zallet-core/src/components/tracing.rs` § `LogTracer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L23) |
| Colour | Escape codes unless the colour choice is `Never`. The application always passes `Auto`, which the component maps to colour on, so stderr carries escape codes even when it is not a terminal (derived from the source). | same; [`abscissa_core 0.9.0` `src/application.rs` § `term_colors`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/application.rs#L151) |
| Task console | Only with feature `tokio-console` and `RUSTFLAGS="--cfg tokio_unstable"`: `console_subscriber::spawn()` adds a layer and starts a telemetry service on its own runtime, which records to `TOKIO_CONSOLE_RECORD_PATH` if set. | [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39); [`console-subscriber 0.5.0` `src/builder.rs` § `spawn`](https://docs.rs/crate/console-subscriber/0.5.0/source/src/builder.rs#L775) |
| Task names | `spawn!` and `spawn_blocking!` take a name, which reaches Tokio only under `cfg(tokio_unstable)`. | [`zallet-core/src/task.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/task.rs#L6) |
| RPC calls | Zallet's method logger records the method name and an `is_error` flag, at `debug`. `jsonrpsee`'s `rpc_logger` is deliberately not installed ([`zallet-core/src/components/json_rpc/server.rs` § `rpc_logger`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L95)). | [Method logging](json-rpc.md#4-method-logging) |

[Operations and diagnosis](operations-and-diagnosis.md#logs) lists the start
and shutdown lines; the operator view is in
[Operating Zallet](../../operations/README.md#logging).

## Secrets

### Types and zeroization

| Mechanism | Used for | Source |
|---|---|---|
| `SecretString`, `SecretVec` of `secrecy 0.8` | mnemonic phrases, seeds, decrypted [standalone keys](../glossary.md#standalone-key), `rpc.auth` passwords | [`zallet-core/src/components/keystore.rs` § `SecretVec`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L120); [`zallet-core/src/config.rs` § `password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L867) |
| `age::secrecy::SecretString` (the `secrecy 0.10` copy re-exported by `age`) | the `walletpassphrase` parameter and the passphrase handed to `age` | [`zallet-core/src/components/json_rpc/methods.rs` § `passphrase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L438) |
| explicit `zeroize()` of intermediate buffers | the probe buffer of identity file bytes when they are not passphrase-encrypted (a failed read returns before the wipe; `age::IdentityFile::from_file` then reopens the path and parses it with its own buffers); the seed bytes after copying into a `SecretVec` | [`zallet-core/src/components/keystore.rs` § `zeroize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L257); [`zallet-core/src/components/keystore.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960) |
| `Zeroizing<Vec<u8>>` | the scratch buffer into which `zallet rpc` reads the first line of an `@PATH` file or of a piped `@-`; the line is then copied into an ordinary `String` and a JSON `Value::String`, which are not zeroized. An interactive `@-` prompts without echo through `rpassword`. | [`zallet-core/src/commands/rpc_cli.rs` § `read_indirect_param`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L218) |
| `x25519-dalek` feature `zeroize` | the native age identity secret keys while they are loaded in memory | [`Cargo.toml` § `x25519-dalek`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L53) |

The 64-byte seed that `encrypt_and_store_mnemonic` derives is copied into a
`SecretVec`; the source array is not explicitly zeroized, in contrast with
`decrypt_seed` (derived from the source;
[`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638)).

### Where secrets live

| Subject | Page |
|---|---|
| Key material at rest, and which columns are ciphertext | [What is stored where](keystore.md#what-is-stored-where); [Zallet extension tables](data-model.md#zallet-extension-tables) |
| What the database file and process memory expose | [Exposure](keystore.md#exposure) |
| Derivation of spending keys at signing time | [Obtaining a spending key](keystore.md#obtaining-a-spending-key-at-signing-time) |
| Effect of a [relock](../glossary.md#relock) on running operations | [Lock state](keystore.md#lock-state) |
| Refusal to use a seed that is not backed up | [Backup confirmation gate](keystore.md#backup-confirmation-gate) |
| Check of transparent outputs against the seed | [Spending trust boundary](transaction-construction.md#spending-trust-boundary) |

Configuration and command output also carry secrets. A `[[rpc.auth]]`
`password` serializes as its plaintext value, `indexer.validator_password` is
an ordinary string, and config-writing commands create their output at the
process umask. `generate-encryption-identity -o -` writes the identity,
plaintext unless a passphrase was chosen, to standard output
([`zallet-core/src/config.rs` § `serialize_rpc_password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L875);
[`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159);
[`zallet-core/src/commands/generate_encryption_identity.rs` § `stdout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L85)).

### What must not be written out

| Channel | Rule at the baseline | Source |
|---|---|---|
| Logs | See [Method logging](json-rpc.md#4-method-logging). | same |
| Command line | The [`rpc` client](json-rpc.md#the-rpc-client-command) accepts secret parameters indirectly, as `@PATH` or `@-`. | [`zallet-core/src/cli.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L398) |
| Files | Secret-bearing files that Zallet creates are owner-only. An operator-supplied identity file is read without checking its permissions. | [Data directory layout](cli-and-config.md#layout); [`zallet-core/src/fs.rs` § `write_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L469) |
| RPC responses | `z_exportkey` and `z_exportviewingkey` return key material by design, after the keystore lock check. | [`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64) |

## Concurrency

| Rule or mechanism | At the baseline | Source |
|---|---|---|
| Runtime | One multi-threaded Tokio runtime for the application, with a bounded wait at [shutdown](startup-and-supervision.md#shutdown-order-and-timeouts). | [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128) |
| Database calls | Every `DbConnection::with*` closure runs inside [`block_in_place`](https://docs.rs/tokio/1.52.3/tokio/task/fn.block_in_place.html); outside any runtime it runs directly. | [`zallet-core/src/components/database/connection.rs` § `with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L195) |
| Write lock | One read/write lock shared by the pool. | [The write lock](data-model.md#dbconnection-and-the-write-lock) |
| Pool deadlock rule | A nested checkout can deadlock even a one-shot command, such as `export-mnemonic`, when the configured pool has no spare connection. [`Database` and `DbHandle`](data-model.md#database-and-dbhandle) gives the rule and its lint. | [`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224) |
| Its enforcement | `clippy::await_holding_invalid_type`, which CI runs with `-D warnings`. | [`clippy.toml` § `await-holding-invalid-types`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/clippy.toml#L7); [`zallet-core/Cargo.toml` § `await_holding_invalid_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L230) |
| Its tests | Handler tests on a [saturated pool](json-rpc.md#method-inventory) fail after `SATURATED_CALL_DEADLINE` (60 s). `z_sendmany`, `z_shieldcoinbase`, the PCZT flow and the legacy outgoing viewing key path of `z_viewtransaction` are not covered. | [`zallet-core/src/components/json_rpc/methods/tests.rs` § `Saturated-pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L1); [`zallet-core/src/components/json_rpc/methods/tests.rs` § `SATURATED_CALL_DEADLINE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L75) |
| Transactions | See [Zallet's transaction primitives](data-model.md#primitives). | [`AGENTS.md` § `Hoist async`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L323) |
| CPU-heavy work | The transaction builders of `z_sendmany` and `z_shieldcoinbase`, and `pczt_extract`, use the [blocking pool](https://docs.rs/tokio/1.52.3/tokio/task/fn.spawn_blocking.html) through `spawn_blocking!`. `pczt_create` calls the synchronous `build_pczt` directly from its handler. | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `spawn_blocking`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L288); [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L154) |
| Proving capacity | Send, shield and extract acquire a `PROVING_SLOTS` permit before their pooled connection, so a wait for a slot does not occupy a connection. | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L282); [Timeout](json-rpc.md#3-timeout) |
| Cancellation | There is no cancellation token. [Asynchronous operations](json-rpc.md#asynchronous-operations) run outside the startup supervisor. | [`zallet-core/src/components/json_rpc/asyncop.rs` § `AsyncOperation::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L115); [Task ownership](startup-and-supervision.md#task-ownership) |

## Unsafe code

`zallet-core` forbids `unsafe` on every platform except Windows, where it is
denied and allowed only in two production operations in `fs`: owner-only file
creation, whose unsafe calls convert a security descriptor, call `CreateFileW`,
free the descriptor and adopt the raw handle, and rename without replacement
through `MoveFileExW`
([`zallet-core/src/lib.rs` § `unsafe_code`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L48);
[`zallet-core/src/fs.rs` § `create_owner_only_file_windows`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L221);
[`zallet-core/src/fs.rs` § `rename_no_replace`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L321)).
One Windows-only access control test in `cookie.rs` also allows it
([`zallet-core/src/components/json_rpc/server/cookie.rs` § `allow(unsafe_code)`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L192)). The launcher and the
Zebra [backend binary](../glossary.md#backend-binary) have `#![forbid(unsafe_code)]`
([`backends/zebra/src/main.rs` § `forbid`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L9)).

## Testing strategy

### Kinds of test

| Kind | Where | May assert | Condition | Example |
|---|---|---|---|---|
| Unit | `#[cfg(test)] mod tests` in the module, or a sibling `tests.rs` (`components/database/tests.rs`, `components/json_rpc/methods/tests.rs`) | pure logic, parsing, error mapping, response shapes, database effects on an in-memory or temporary wallet database; no chain, no network | root workspace only for `zallet-core` | [`zallet-core/src/components/database/tests.rs` § `verify_schema`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/tests.rs#L18) |
| Property | `proptest!` blocks beside the unit tests | as unit; preferred to a fixed fixture | as unit | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `transparent_source_spends_only_that_address_and_no_shielded_pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L408) |
| Book golden | `zallet-core/tests/book_rpc_reference.rs`, `book_rpc_status.rs` | the generated method reference equals `book/src/rpc/methods.md`; the headings of the zcashd status page agree with the method names that the build script extracts from the RPC trait declarations (the server is not started) | wallet build | [`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16) |
| Command-line golden | `backends/zebra/tests/cli_tests.rs` over `tests/cmd/*.toml` (`trycmd`) | the standard output, standard error, output files and exit status that each case specifies for `example-config` and `migrate-zcash-conf`, with wildcards for variable output | wallet build; target requires feature `zcashd-import` | [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3) |
| Subprocess acceptance | `backends/zebra/tests/acceptance.rs` | exit codes, output and files of the built binary; for example `start` with no configuration must exit with code 1 | partly wallet build | [`backends/zebra/tests/acceptance.rs` § `start_no_args`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/acceptance.rs#L37) |
| Stack | the separate repository [`zcash/integration-tests`](../references.md#integration-tests) | behaviour of Zallet with a node over real RPC on a regtest chain | dispatched by CI | [`.github/workflows/integration.yml` § `zallet-interop-request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L157) |

No test in this repository runs a node. Stack tests use the separate
repository, paired through a [`ZIT-Revision:` line](../glossary.md#zit-revision)
([ADR 0010](../adr/0010-stack-tests-in-integration-tests.md)).
Multi-statement wallet writes require a rollback unit test
([Where a regression test belongs](../working-on-zallet.md#where-a-regression-test-belongs));
existing writes have not all been checked against this rule
([`AGENTS.md` § `Test evidence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L342)).

### How CI runs them

[CI checks per workspace](../working-on-zallet.md#ci-checks-per-workspace) lists
the jobs, and [Which builds exist](building-blocks.md#which-builds-exist) their
configurations.

`zallet-core`'s unit tests compile only in the root workspace, so they run
against `Cargo.lock`, not against `backends/zebra/Cargo.lock`, which ships, and
without [feature `spend-index`](building-blocks.md#which-builds-exist)
(derived from the configuration).

The job `trigger-integration` dispatches `zallet-interop-request`, except for
changes that touch only the excluded paths (book, Markdown, other workflows,
licence and supply-chain files); the other repository reports the result. The
revision that it sends depends on the event
([`.github/workflows/integration.yml` § `SHA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L149)):

| Event | Zallet revision | `ZIT-Revision` |
|---|---|---|
| Pull request from this repository | `github.sha`, the merge commit of the pull request | from the description |
| Pull request from a fork | the head commit approved in the `integration-tests-fork-prs` environment | not sent |
| Push to `main` | the pushed commit | not applicable |

## Trust boundaries

### The running system

![Data-flow diagram of the trust boundaries: the operator and an optional remote RPC client outside the host; inside the host a local RPC client, the launcher, the zallet-zebra process, the data directory with zallet.toml, wallet.db, .cookie and .lock, and the encryption identity file; a co-located zebrad with its state database, indexer gRPC, JSON-RPC and cookie file; and an optional age plugin executable. Arrows point from the party that initiates an access; labels name the control where one exists.](../diagrams/a13-trust-boundaries.svg)

*Figure A13-2. Trust boundaries of a running `zallet start` with the Zebra
backend in the wallet build. Dashed rectangles are trust zones; the zebrad
zone on the same host is the deployment assumption of the Zebra backend, not an
enforced boundary. An arrow points from the party that initiates the access,
so data read by Zallet flows against the arrow; labels name the controlling
function where one exists. The figure uses the default
[file layout](cli-and-config.md#layout); the identity file is drawn apart
because its path is configurable. Omits: the one-shot
commands, which unlock on the terminal in their own process, the temporary
RocksDB secondary directory, and backups.*

| Boundary | What crosses it | Control at the baseline | Source |
|---|---|---|---|
| RPC client to Zallet | JSON-RPC over plaintext HTTP | Listener admission and HTTP Basic authentication. | [The server](json-rpc.md#the-server); [Authentication](json-rpc.md#1-authentication) |
| Operator to launcher to backend | argv, the config file's `backend` key | The configuration selects the executable: `backend` accepts any valid name, with no fixed list. | [Launcher dispatch](startup-and-supervision.md#launcher-dispatch); [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151) |
| OS user to data directory | every file Zallet owns | File modes on Unix, access control lists on Windows. | [Data directory layout](cli-and-config.md#layout) |
| Database content to spending | ciphertexts, recipients, cached addresses | Spending rechecks decrypted keys and transparent outputs. Recipient rows are trusted as stored. | [Spending trust boundary](transaction-construction.md#spending-trust-boundary); [`zallet-core/src/components/keystore.rs` § `maybe_encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L566) |
| Identity file to [keystore](../glossary.md#keystore) | age identities | The file's permissions are not checked. With feature `plugin` of `age` (enabled), an identity can invoke a plugin executable, which is then trusted as well. | [`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216); [Lock state](keystore.md#lock-state) |
| zebrad to Zallet | blocks, trees, transactions, mempool, chain tip | Zallet trusts its node. Beyond the [consensus compatibility check](chain-interface.md#consensus-compatibility), chain data is not validated; the gRPC and JSON-RPC channels are plaintext. | [The Zebra backend](chain-interface.md#the-zebra-backend) |

### Reconciliation with the threat model

The table compares the operator-facing
[threat model](../../security/threat-model.md) with the code at the baseline.
The comparison is source-derived.

| Threat model statement | Code at the baseline | Result |
|---|---|---|
| RPC logging records only the method name and an `is_error` flag. | `MethodLoggerMiddleware` does this ([Method logging](json-rpc.md#4-method-logging)). | consistent for Zallet's middleware; handlers and transport dependencies, which log more, are not covered |
| The data directory is set to 0700 on lock and `wallet.db` is created 0600. | `lock_datadir` and `Database::open` do this on Unix ([Layout](cli-and-config.md#layout)). | consistent on Unix; differs on Windows, where existing directories and files keep their access control lists |
| Non-loopback binding is "discouraged". | A non-loopback `rpc.bind` is refused at start unless `rpc.allow_insecure_remote_bind` is set ([`zallet-core/src/components/json_rpc.rs` § `allow_insecure_remote_bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L90)). | differs: stricter |
| Spending keys are stored as age ciphertexts. | [What is stored where](keystore.md#what-is-stored-where) | consistent for imported keys; for accounts, the mnemonic phrase is stored and the spending key is derived |
| A swapped transparent change address is caught because outputs are re-derived before broadcast. | `check_transparent_outputs` ([Spending trust boundary](transaction-construction.md#spending-trust-boundary)) | consistent |
| A UFVK signature produced at import time prevents a swapped UFVK. | No signature over a unified full viewing key was found in `zallet-core/src` (search for UFVK signatures). | not found in code |
| An appended age recipient silently receives future ciphertexts. | `maybe_encryptor` builds each encryptor from the recipient rows stored at that time ([Exposure](keystore.md#with-write-access-to-the-database)). | consistent |
| (no statement) | Chain data from zebrad is trusted, and both channels to it are plaintext. | not covered |
| Transaction history, addresses and viewing keys in `wallet.db` are stored in the clear. | Only the keystore columns are ciphertexts ([Exposure](keystore.md#with-the-database-file-only)). | consistent |
| (no statement) | Relocking does not revoke key material an operation has already decrypted. | not covered |
| (no statement) | The launcher executes the backend binary named by the config file, from its own directory or `PATH`. | not covered |

## Open questions

- Whether the absence of a unified full viewing key signature mechanism is a
  gap in the code or an error in the threat model page is not recorded.
- Does the integration suite build and exercise `zallet-zebra`, given that the
  inspected revision `91b3dca` of `zcash/integration-tests` (2026-04-14, older
  than the baseline) builds `--bin zallet` for a `zallet-interop-request`?
- Whether `zallet-core`'s unit tests are meant to run with `spend-index`, the
  configuration that ships, is not recorded.

## References

- [Integration tests](../references.md#integration-tests)
- [`abscissa_core`](../references.md#abscissa_core),
  [`jsonrpsee`](../references.md#jsonrpsee),
  [`age`](../references.md#age-crate),
  [`tokio`](../references.md#tokio)
- [Threat model](../../security/threat-model.md)
