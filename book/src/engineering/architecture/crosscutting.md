# Cross-cutting concerns

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page states the rules and mechanisms that apply to every component of
Zallet: errors and their localized messages, logging, secrets, concurrency,
conditional compilation, unsafe code, the testing strategy, and the trust
boundaries of the running process. After reading it, an engineer can place a
new error, log line, secret, blocking call or test where the code base expects
it, and can state which inputs the running system trusts and why.

## Terminology

This page relies on these glossary entries:
[JSON-RPC](../glossary.md#json-rpc),
[launcher](../glossary.md#launcher),
[backend binary](../glossary.md#backend-binary),
[chain backend](../glossary.md#chain-backend),
[zebrad](../glossary.md#zebrad),
[Zebra](../glossary.md#zebra),
[full node](../glossary.md#full-node),
[read-state service](../glossary.md#read-state-service),
[non-finalized state](../glossary.md#non-finalized-state),
[chain view](../glossary.md#chain-view),
[wallet build](../glossary.md#wallet-build),
[merchant terminal build](../glossary.md#merchant-terminal-build),
[spend index](../glossary.md#spend-index),
[wallet database](../glossary.md#wallet-database),
[extension tables](../glossary.md#extension-tables),
[connection pool](../glossary.md#connection-pool),
[data directory](../glossary.md#data-directory),
[datadir lock](../glossary.md#datadir-lock),
[keystore](../glossary.md#keystore),
[keystore lock](../glossary.md#keystore-lock),
[relock](../glossary.md#relock),
[age encryption](../glossary.md#age-encryption),
[age identity](../glossary.md#age-identity),
[age recipient](../glossary.md#age-recipient),
[encryption identity file](../glossary.md#encryption-identity-file),
[mnemonic phrase](../glossary.md#mnemonic-phrase),
[wallet seed](../glossary.md#wallet-seed),
[seed fingerprint](../glossary.md#seed-fingerprint),
[standalone key](../glossary.md#standalone-key),
[legacy seed](../glossary.md#legacy-seed),
[spending key](../glossary.md#spending-key),
[unified full viewing key](../glossary.md#unified-full-viewing-key),
[change output](../glossary.md#change-output),
[cookie authentication](../glossary.md#cookie-authentication),
[bind policy](../glossary.md#bind-policy),
[legacy error code](../glossary.md#legacy-error-code),
[sync gate](../glossary.md#sync-gate),
[consensus compatibility check](../glossary.md#consensus-compatibility-check),
[lockstep](../glossary.md#lockstep),
[spend policy](../glossary.md#spend-policy),
[Zcash network](../glossary.md#zcash-network),
[zcashd](../glossary.md#zcashd),
[OpenRPC](../glossary.md#openrpc),
[tree divergence](../glossary.md#tree-divergence),
[wallet birthday](../glossary.md#wallet-birthday).

## Error model

### Types

`zallet_core::Error` is the common application error that commands return,
and several component error enums convert into it. It is not the only error
path: the launcher reports `String` errors, Abscissa configuration loading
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
| `KeystoreError` | [`zallet-core/src/components/keystore/error.rs` § `KeystoreError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/error.rs#L29) | `MissingRecipients`, `EmptyRecipients`, `RecipientIndirection`, `IncorrectPassphrase`, `TimeoutTooLarge` | crate-private, wallet build |
| `RpcCliError` | [`zallet-core/src/commands/rpc_cli.rs` § `RpcCliError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L264) | `FailedToConnect`, `RequestFailed` and others | feature `rpc-cli` |
| `LegacyCode` | [`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13) | the zcashd numeric codes from `Misc = -1` to `ClientInvalidIpOrSubnet = -30`, with gaps (no `-19` or `-21`) | crate-internal (re-exported `pub(crate)` by `server`), all builds |

`ChainError` carries the retry contract of the chain seam: `Unavailable` is
transient, `ViewExpired` requires a fresh chain view before the retry, and
`InvalidData` is not retryable. An optional lookup returns `Ok(None)` for a
legitimate miss. Missing data that a pinned view or a chain invariant needs is
an error: the Zebra backend reports a state with no tip as `Unavailable`, and a
pinned block that is no longer found as `ViewExpired`
([`zallet-core/src/components/chain/error.rs` § `ChainError`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L8);
[`backends/zebra/src/chain.rs` § `unavailable`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L209);
[`backends/zebra/src/chain.rs` § `view_expired`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L277)).
The [chain interface page](chain-interface.md) and the
[sync engine page](sync-engine.md) describe how each variant is handled.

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

The repository's coding rules ask for custom error enums, `std::error::Error`
on public error types, `#[non_exhaustive]` normally on publicly accessible
error enums (`ErrorKind` is not marked), and `From`
implementations only where they simplify error handling
([`AGENTS.md` § `Error Handling`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L462)).

### From an error to a message

An error reaches a person by one of four routes.

| Route | Path in code | What the person sees |
|---|---|---|
| Command failure | The command future returns `Err`; `run_on_runtime` prints it with `eprintln!` and exits with code 1 ([`zallet-core/src/commands.rs` § `run_on_runtime`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L268)). | The `Display` of `Error`: the error kind, the `Display` of its immediate source if any (Abscissa's `Context` does not walk the `source()` chain), a blank line, and a two-line footer from the messages `err-ux-A`, `err-ux-B` and `err-ux-C` ([`zallet-core/src/error.rs` § `Display`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/error.rs#L84); [`abscissa_core 0.9.0` `src/error/context.rs` § `fmt`](https://docs.rs/crate/abscissa_core/0.9.0/source/src/error/context.rs#L63)). |
| JSON-RPC response | A handler returns `RpcResult<T>`, whose error is a `jsonrpsee` `ErrorObjectOwned`, usually built from a `LegacyCode`. The compatibility middleware can rewrite the code before it reaches the caller: an `InvalidParams` error other than "No more params" becomes `-8` ([`zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs` § `InvalidParameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs#L80)). | A JSON-RPC error object with the numeric code and the message. See [the JSON-RPC page](json-rpc.md). |
| [Asynchronous operation](../glossary.md#asynchronous-operation) failure | The initiating call has already returned an operation identifier. The operation's error is stored in memory with the operation ([`zallet-core/src/components/json_rpc/asyncop.rs` § `to_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L201)). | A successful `z_getoperationstatus` or `z_getoperationresult` response whose entry has status `failed` and a nested error object. |
| Log line | `tracing` macros at the failure site. | A line on standard error (see [Logging and tracing](#logging-and-tracing)). |

The code a locked keystore produces depends on the method. Methods that call
`ensure_wallet_is_unlocked` return `-13` when the keystore is locked at that
check; the check returns no guard, so a relock before the later decryption
yields a different code. The send methods and `signmessage` do not check
first; their decryption failure is mapped by comparing the error text with
"Wallet is locked", which never matches the `Display` of `Error`, so they
return `-20`. The [keystore page](keystore.md) lists the codes per method
([`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64);
[`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L205)).

Localization uses Fluent through `i18n-embed`. The `fl!` macro wraps
`i18n_embed_fl::fl!` with the crate's `LANGUAGE_LOADER` and checks the message
identifier and its arguments at compile time
([`zallet-core/src/lib.rs` § `fl!`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L91)).
The catalog lives in `zallet-core/i18n/` and is loaded through `rust-embed`,
which embeds it in release builds and reads it from that source directory in
ordinary debug builds (feature `debug-embed` is not enabled)
([`zallet-core/src/i18n.rs` § `Localizations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L11);
[`rust-embed 8.11.0` `src/lib.rs` § `debug-embed`](https://docs.rs/crate/rust-embed/8.11.0/source/src/lib.rs#L33)).
The only message file at the baseline is
`zallet-core/i18n/en-US/zallet_core.ftl`, and `en-US` is the fallback language
([`zallet-core/i18n/en-US/zallet_core.ftl` § `err-kind-generic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n/en-US/zallet_core.ftl#L214);
[`zallet-core/i18n.toml` § `fallback_language`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/i18n.toml#L1)).
`load_languages` selects the language once per process and disables Unicode
directionality isolation marks
([`zallet-core/src/i18n.rs` § `load_languages`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/i18n.rs#L28)).
The backend binary passes the desktop's requested languages to
`application::boot`
([`backends/zebra/src/main.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L17)).

To add a localized message, an engineer adds the identifier to the message file
and refers to it with `fl!`; a missing identifier fails the build. The error
kinds, the footer, `KeystoreError` and `RpcCliError` are formatted through
Fluent. Not every user-visible string is localized at the baseline:

- the `Display` of `ChainError` is English literals; that of `SyncError` is
  English literals for three variants, the `Debug` form of the `ChainError`
  for `Chain`, and the source's own `Display` for `Scan`, `Tree` and `Other`
  ([`zallet-core/src/components/chain/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain/error.rs#L55);
  [`zallet-core/src/components/sync/error.rs` § `fmt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/error.rs#L40));
- the sync gate messages are English `format!` strings
  ([`zallet-core/src/components/sync/status.rs` § `ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L130));
- the Zebra backend contains no `fl!` call; its initialization errors are
  English literals or wrapped external errors in `ErrorKind::Init` or
  `ErrorKind::Generic`, and its
  chain-seam failures are typed `ChainError`s
  ([`backends/zebra/src/chain.rs` § `ZebraChain::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L73)).

## Logging and tracing

| Aspect | At the baseline | Source |
|---|---|---|
| Subscriber | A `tracing-subscriber` registry with one `fmt` layer, installed as the global default by the `Tracing` component. | [`zallet-core/src/components/tracing.rs` § `Tracing::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L15) |
| Destination | Application log lines go to standard error; there is no log file. | same |
| Filter | `EnvFilter` with default level `INFO`, read from `RUST_LOG`. | same; [`tracing-subscriber 0.3.23` `src/filter/env/mod.rs` § `DEFAULT_ENV`](https://docs.rs/crate/tracing-subscriber/0.3.23/source/src/filter/env/mod.rs#L249) |
| `log` crate | Bridged into `tracing` by `LogTracer::init`. | [`zallet-core/src/components/tracing.rs` § `LogTracer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L23) |
| Colour | Terminal colour escape codes unless the colour choice is `Never`. | same |
| Task console | A `console_subscriber` layer only with feature `tokio-console` and `RUSTFLAGS="--cfg tokio_unstable"`. `console_subscriber::spawn()` also starts a telemetry server on its own runtime, which can record telemetry to a file if configured. | [`zallet-core/src/components/tracing.rs` § `console_subscriber`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L39) |
| Task names | `spawn!` and `spawn_blocking!` take a name, which reaches Tokio only under `cfg(tokio_unstable)`. | [`zallet-core/src/task.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/task.rs#L6) |
| RPC calls | `MethodLoggerMiddleware` emits one `debug` event for each completed call that reaches it, with the method name and an `is_error` flag. | [`zallet-core/src/components/json_rpc/server/method_logger.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/method_logger.rs#L31) |

The JSON-RPC server deliberately does not install `jsonrpsee`'s `rpc_logger`,
because it logs full parameters and responses
([`zallet-core/src/components/json_rpc/server.rs` § `rpc_logger`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L95)).
The method logger is not the only source of RPC-related log output. Handlers
log selected input-derived values, for example an invalid address index of a
[PCZT](../glossary.md#partially-created-zcash-transaction) input at `debug`
level. The transport dependencies log at `trace` level, which the default
filter does not enable: the server's HTTP service logs the `Debug` form of each
request, headers included, and the `zallet rpc` client's HTTP transport logs
each serialized request and response, truncated to 4096 bytes
([`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `debug`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L191);
[`jsonrpsee-server 0.24.11` `src/server.rs` § `trace`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L1038);
[`jsonrpsee-http-client 0.24.11` `src/transport.rs` § `send_and_read_body`](https://docs.rs/crate/jsonrpsee-http-client/0.24.11/source/src/transport.rs#L342)).
The operator view of logging is in
[Operating Zallet](../../operations/README.md#logging) and
[Operations and diagnosis](operations-and-diagnosis.md).

## Secrets

### Types and zeroization

| Mechanism | Used for | Source |
|---|---|---|
| `secrecy 0.8` `SecretString`, `SecretVec` (both zeroized on drop; `SecretString` has a redacted `Debug`, and `SecretVec<u8>` has no `Debug` because `u8` does not implement `DebugSecret`) | mnemonic phrases, seeds, decrypted standalone keys, `rpc.auth` passwords | [`secrecy 0.8.0` `src/lib.rs` § `Drop`](https://docs.rs/crate/secrecy/0.8.0/source/src/lib.rs#L174); [`zallet-core/src/components/keystore.rs` § `SecretVec`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L120); [`zallet-core/src/config.rs` § `password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L867) |
| `age::secrecy::SecretString` (the `secrecy 0.10` copy re-exported by `age`) | the `walletpassphrase` parameter and the passphrase handed to `age` | [`zallet-core/src/components/json_rpc/methods.rs` § `passphrase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L438) |
| explicit `zeroize()` of intermediate buffers | the probe buffer of identity file bytes when they are not passphrase-encrypted (a failed read returns before the wipe; `age::IdentityFile::from_file` then reopens the path and parses it with its own buffers); the seed bytes after copying into a `SecretVec` | [`zallet-core/src/components/keystore.rs` § `zeroize`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L257); [`zallet-core/src/components/keystore.rs` § `decrypt_seed`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L960) |
| `Zeroizing<Vec<u8>>` | the scratch buffer into which `zallet rpc` reads the first line of an `@PATH` file or of a piped `@-`; the line is then copied into an ordinary `String` and a JSON `Value::String`, which are not zeroized. An interactive `@-` prompts without echo through `rpassword`. | [`zallet-core/src/commands/rpc_cli.rs` § `read_indirect_param`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L218) |
| `x25519-dalek` feature `zeroize` | the native age identity secret keys while they are loaded in memory | [`Cargo.toml` § `x25519-dalek`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/Cargo.toml#L53) |

The 64-byte seed that `encrypt_and_store_mnemonic` derives is copied into a
`SecretVec`; the source array is not explicitly zeroized, in contrast with
`decrypt_seed`. This is derived from the source at the baseline
([`zallet-core/src/components/keystore.rs` § `encrypt_and_store_mnemonic`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L638)).

### Where secrets live

- At rest, mnemonic phrases, legacy seeds and standalone keys are age
  ciphertexts in the keystore's extension tables of the wallet database. The
  age recipients are stored in plaintext in the same database. The decrypting
  age identities are in the encryption identity file, which the database never
  contains. The [keystore page](keystore.md) gives the details.
- Age protects only those keystore columns. The rest of the wallet database is
  plaintext SQLite: a reader of `wallet.db` learns the accounts' encoded
  unified full viewing keys, their addresses and the transaction history,
  whether or not the keystore is locked
  ([`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `ufvk_encoded`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L549);
  [threat model](../../security/threat-model.md#plaintext-transaction-history-and-viewing-keys)).
- After a decryption, the keystore recomputes the seed fingerprint or public
  key and refuses material that does not match the row that selected it, for
  example with `err-keystore-key-material-mismatch`
  ([`zallet-core/src/components/keystore.rs` § `mnemonic_matches_fingerprint`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L948)).
- An account's [unified spending key](../glossary.md#unified-spending-key) is
  derived from the decrypted seed when a transaction is built and is not
  stored. Imported key material is stored: standalone [Sapling](../glossary.md#sapling-pool) spending keys and,
  with feature `transparent-key-import`, imported transparent private keys are
  age ciphertexts in their own tables. `z_sendmany` decrypts the imported
  transparent keys its proposal spends and passes them to the transaction
  builder together with the account key; `z_exportkey` decrypts a stored
  Sapling spending key
  ([`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L222);
  [`zallet-core/src/components/json_rpc/methods/export_key.rs` § `decrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L41);
  [`zallet-core/src/components/keystore/db.rs` § `TABLE_STANDALONE_TRANSPARENT_KEYS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore/db.rs#L116)).
- Each ordinary [transparent output](../glossary.md#unspent-transaction-output)
  of a built transaction must either consume an exactly matching requested
  payment (address and value) or re-derive from the account's seed-derived
  transparent key at the derivation path stored for its address. Every
  requested payment must be consumed. An output with an unrecognized script, an
  unknown address, or an address not derived from the account key
  ([multisig](../glossary.md#redeem-script),
  [post-quantum](../glossary.md#post-quantum-receiver), imported) fails the check
  ([`zallet-core/src/components/json_rpc/payments.rs` § `check_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1440)).
- In memory, plaintext identities stay loaded for the keystore's lifetime;
  `KeyStore::lock` does nothing for them and `walletlock` rejects the call. For
  a passphrase-encrypted identity file, the relock task or `walletlock` clears
  the cached identities and later decryptions need a new unlock. Neither
  revokes key material already decrypted: `ensure_wallet_is_unlocked` returns a
  point-in-time result with no guard, and an operation that has obtained its
  keys, such as a `z_sendmany` operation, continues
  ([`zallet-core/src/components/keystore.rs` § `lock`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L446);
  [`zallet-core/src/components/json_rpc/methods/lock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/lock_wallet.rs#L16)).
  See [the keystore page](keystore.md).
- Unlocking is not the only gate. With
  [backup confirmation](../glossary.md#backup-confirmation) required (the
  default except on regtest), `z_getnewaccount`, `z_recoveraccounts` and
  `z_getaddressforaccount` refuse with `-18` to create accounts or addresses
  from a seed that is not recorded as backed up. For a mnemonic, generated or
  migrated, the operator clears this with `confirm-backup`. For an account
  whose derivation names a [legacy seed](../glossary.md#legacy-seed), which
  has no mnemonic to confirm, `z_getaddressforaccount` refuses while the
  option is on. An account with no recorded derivation is not checked
  ([`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82);
  [`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192)).
- Configuration and command output also carry secrets. A `[[rpc.auth]]`
  `password` serializes as its plaintext value, `indexer.validator_password` is
  an ordinary string, and config-writing commands create their output at the
  process umask. `generate-encryption-identity -o -` writes the identity,
  plaintext unless a passphrase was chosen, to standard output, whose
  destination the caller controls
  ([`zallet-core/src/config.rs` § `serialize_rpc_password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L875);
  [`zallet-core/src/commands.rs` § `write_config_output`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L159);
  [`zallet-core/src/commands/generate_encryption_identity.rs` § `stdout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/generate_encryption_identity.rs#L85)).

### What must not be written out

| Channel | Rule at the baseline | Source |
|---|---|---|
| Logs | Zallet's own RPC middleware logs the method name and `is_error` only, and `rpc_logger` is not installed. At `trace` level the transport dependencies can log request headers (server) and full requests and responses (`zallet rpc` client); see [Logging and tracing](#logging-and-tracing). | [`zallet-core/src/components/json_rpc/server/method_logger.rs` § `MethodLoggerMiddleware`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/method_logger.rs#L8) |
| Command line | `zallet rpc` reads a parameter written `@PATH` from a file, `@-` from standard input (prompting without echo on a terminal); secrets are not meant to appear in argv or shell history. | [`zallet-core/src/cli.rs` § `params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/cli.rs#L398) |
| Files | Secret-bearing files that Zallet creates are owner-only: the wallet database, the cookie, and the identity file that `generate-encryption-identity` writes to a path (mode 0600 on Unix, an owner-only access control list at creation on Windows). An existing wallet database is tightened to 0600 on Unix only; on Windows an existing file or directory keeps its access control list. An operator-supplied identity file is read without checking its permissions. | [`zallet-core/src/fs.rs` § `restrict_existing_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L96); [`zallet-core/src/fs.rs` § `create_or_restrict_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L123); [`zallet-core/src/fs.rs` § `write_private_file`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L469) |
| RPC responses | `z_exportkey` and `z_exportviewingkey` return key material by design, after the keystore lock check. | [`zallet-core/src/components/json_rpc/utils.rs` § `ensure_wallet_is_unlocked`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L64) |

## Concurrency

| Rule or mechanism | At the baseline | Source |
|---|---|---|
| Runtime | One multi-threaded Tokio runtime for the application, built when the Abscissa components are registered. After `block_on` returns, `runtime.shutdown_timeout` waits at most `TOKIO_SHUTDOWN_TIMEOUT` (20 s) for remaining tasks and blocking work; a supervisor panic unwinds out of `block_on` and skips this wait. A `tokio-console` build also runs the console's telemetry server on a separate runtime. | [`zallet-core/src/application.rs` § `register_components`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L128); [`abscissa_tokio 0.9.0` `src/lib.rs` § `run`](https://docs.rs/crate/abscissa_tokio/0.9.0/source/src/lib.rs#L115) |
| Database calls | Every `DbConnection::with*` closure runs inside `tokio::task::block_in_place`. Inside Tokio this requires a multi-threaded runtime (it panics in a current-thread runtime); outside any runtime the closure runs directly. A started closure cannot be cancelled. | [`zallet-core/src/components/database/connection.rs` § `with`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L195) |
| Write lock | Each `WalletManager` allocates one `Arc<RwLock<()>>`, which every connection of its pool shares: `with` and `with_raw` take it shared, `with_mut` and `with_raw_mut` exclusively. It is taken only inside the synchronous closures, after pool checkout, and never held across a pool acquisition. | [`zallet-core/src/components/database/connection.rs` § `WalletManager`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L118); [`zallet-core/src/components/database/connection.rs` § `from_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/connection.rs#L138) |
| Pool deadlock rule | A task that holds a pooled `DbHandle` must not await another pooled acquisition, including a keystore method that touches key material. `handle()` waits without a timeout. One-shot commands are exempt on the assumption of an idle pool whose automatic sizing leaves spare connections; a small `database.max_connections` override removes that margin, and a one-shot command that nests acquisitions (such as `export-mnemonic`) can then deadlock. | [`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224) |
| Its enforcement | `clippy::await_holding_invalid_type` flags a `deadpool::managed::Object` held across an await; CI runs clippy with `-D warnings`, and each permitted hold carries `#[expect]` with a reason. | [`clippy.toml` § `await-holding-invalid-types`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/clippy.toml#L7); [`zallet-core/Cargo.toml` § `await_holding_invalid_type`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L230) |
| Its tests | The handlers whose keystore and database interleaving is reachable without a chain run against a pool of one connection, so a hold-while-acquire fails the test after `SATURATED_CALL_DEADLINE` (60 s). `z_sendmany`, `z_shieldcoinbase`, the PCZT flow and the legacy [outgoing viewing key](../glossary.md#outgoing-viewing-key) path of `z_viewtransaction` are not covered, because they need a funded chain. | [`zallet-core/src/components/json_rpc/methods/tests.rs` § `Saturated-pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L1); [`zallet-core/src/components/json_rpc/methods/tests.rs` § `SATURATED_CALL_DEADLINE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L75) |
| Transactions | `WalletDb::transactionally` and `transactionally_with_extension` take synchronous closures, so a transaction cannot span an `.await`. They run the closure and commit only if it returns `Ok`; an error propagated out of the closure drops the uncommitted transaction, which rolls back. An error swallowed inside the closure lets the earlier writes commit. The repository rules require asynchronous work to be hoisted before the transaction and a check moved out of it to be repeated inside. | [`zcash_client_sqlite 0.24.0` `src/lib.rs` § `transactionally`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/lib.rs#L773); [`AGENTS.md` § `Hoist async`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L323) |
| CPU-heavy work | The transaction builders of `z_sendmany` and `z_shieldcoinbase`, and `pczt_extract`, run on the blocking pool through `spawn_blocking!`. `pczt_create` calls the synchronous `build_pczt` directly from its handler. A started blocking closure cannot be aborted. | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `spawn_blocking`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L288); [`zallet-core/src/components/json_rpc/methods/pczt_create.rs` § `build_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L154) |
| Proving capacity | `PROVING_SLOTS` is a semaphore of two permits. Send, shield and extract acquire a permit before their pooled connection, so an operation waiting for a proving slot does not occupy a connection that a prover needs. | [`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L165); [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L282) |
| Cancellation | There is no cancellation token. Dropping `StartupTaskOwner` aborts the supervised asynchronous tasks of `start`; an asynchronous operation is spawned independently by `AsyncOperation::new` and is not among them. A signal cancels the command future at its current `.await`. | [`zallet-core/src/commands/start.rs` § `drop(task_owner)`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L122); [`zallet-core/src/components/json_rpc/asyncop.rs` § `AsyncOperation::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L115); [Startup and supervision](startup-and-supervision.md) |

The sequence of a write that must be atomic, and the four questions a
contributor answers for it, are on the [data model page](data-model.md).

## Conditional compilation

The build configurations and features, with the items each gates, are listed
on the [building blocks page](building-blocks.md). The discipline that keeps
them correct is:

- `cfg(zallet_build)` takes `"wallet"` or `"merchant_terminal"`. Both build
  scripts emit `"wallet"` when neither is set, and setting both is a
  `compile_error!`
  ([`zallet-core/build.rs` § `zallet_build`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L44);
  [`zallet-core/src/lib.rs` § `compile_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/lib.rs#L58)).
- Every custom cfg is declared in the `unexpected_cfgs` lint, so a misspelt
  cfg is a warning
  ([`zallet-core/Cargo.toml` § `unexpected_cfgs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/Cargo.toml#L221)).
- Feature `zcashd-import` enables `transparent-key-import`. CI therefore also
  runs clippy on `zallet-core` with no features and with
  `transparent-key-import` alone, which detects an item used outside its gate
  but not a gate narrower than needed
  ([`.github/workflows/lints.yml` § `no features`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L39)).
- `cfg(zallet_unimplemented)` is declared and never set; the [Sprout](../glossary.md#sprout-pool) fields of
  `getrawtransaction` behind it are never compiled.
- A statement about behaviour in this guide gives its build condition, because
  the merchant terminal build omits `KeyStore` and the methods of the
  `WalletRpc` trait. It keeps the general `Rpc` trait, which includes
  wallet-related queries such as `getwalletstatus` and `z_listaccounts`
  ([`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123);
  [`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L373)).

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
Zebra backend binary have `#![forbid(unsafe_code)]`
([`backends/zebra/src/main.rs` § `forbid`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/main.rs#L9)).

## Testing strategy

### Kinds of test

| Kind | Where | May assert | Condition | Example |
|---|---|---|---|---|
| Unit | `#[cfg(test)] mod tests` in the module, or a sibling `tests.rs` (`components/database/tests.rs`, `components/json_rpc/methods/tests.rs`) | pure logic, parsing, error mapping, response shapes, database effects on an in-memory or temporary wallet database; no chain, no network | root workspace only for `zallet-core` | [`zallet-core/src/components/database/tests.rs` § `verify_schema`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database/tests.rs#L18) |
| Property | `proptest!` blocks beside the unit tests | a property over generated inputs, preferred to a fixed fixture | as unit | [`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `transparent_source_spends_only_that_address_and_no_shielded_pool`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L408) |
| Book golden | `zallet-core/tests/book_rpc_reference.rs`, `book_rpc_status.rs` | the generated method reference equals `book/src/rpc/methods.md`; the headings of the zcashd status page agree with the method names that the build script extracts from the RPC trait declarations (the server is not started) | wallet build | [`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16) |
| Command-line golden | `backends/zebra/tests/cli_tests.rs` over `tests/cmd/*.toml` (`trycmd`) | the standard output, standard error, output files and exit status that each case specifies for `example-config` and `migrate-zcash-conf`, with wildcards for variable output | wallet build; target requires feature `zcashd-import` | [`backends/zebra/tests/cli_tests.rs` § `cli_tests`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/cli_tests.rs#L3) |
| Subprocess acceptance | `backends/zebra/tests/acceptance.rs` | exit codes, output and files of the built binary; for example `start` with no configuration must exit with code 1 | partly wallet build | [`backends/zebra/tests/acceptance.rs` § `start_no_args`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/tests/acceptance.rs#L37) |
| Stack | the separate repository [`zcash/integration-tests`](../references.md#integration-tests) | behaviour of Zallet with a node over real RPC on a regtest chain | dispatched by CI | [`.github/workflows/integration.yml` § `zallet-interop-request`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L157) |

The repository hosts unit and property tests, the book and command-line
[golden tests](../glossary.md#golden-file-test), subprocess acceptance tests, and the launcher dispatch smoke test in CI;
it hosts no test that runs a node.
A test that stands up a chain, mines
blocks or sends a transaction end to end belongs in `zcash/integration-tests`
and is paired with this repository through a [`ZIT-Revision:` line](../glossary.md#zit-revision) in the pull
request description
([`AGENTS.md` § `Testing Scope`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L203);
[`.github/workflows/integration.yml` § `ZIT-Revision`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L140)).
The repository rules require a change to a multi-statement write to come with
a unit test that returns an error inside the transaction and asserts that
nothing persisted; this is a contribution rule, not a property every existing
write has been checked against
([`AGENTS.md` § `Test evidence`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/AGENTS.md#L342)).
[Working on Zallet](../working-on-zallet.md) gives the commands and an exercise
on choosing where a test belongs.

### How CI runs them

| Workflow job | Workspaces | Features | Required |
|---|---|---|---|
| `test-msrv-required` (Linux) | root, then `backends/zebra`; also the lockstep check, the lockfile sync check and a launcher dispatch smoke test | `zcashd-import,rpc-cli,tokio-console` | yes |
| `test-msrv` (macOS, Windows; Linux with `zallet_build="merchant_terminal"`) | root only | same | no, `continue-on-error` |
| `build-latest` | both, without lockfiles, latest stable Rust (backend on Linux only) | same | yes |
| `clippy`, `fmt`, `doc-links` | both | as listed in the workflow | yes |
| `trigger-integration` | dispatches `zallet-interop-request`, except for changes that touch only the excluded paths (book, Markdown, other workflows, licence and supply-chain files). A same-repository pull request sends `github.sha` (the pull request's merge commit) and the `ZIT-Revision` from its description; a fork's pull request waits for approval of the `integration-tests-fork-prs` environment and sends the approved head commit with no `ZIT-Revision`; a push to `main` sends the pushed commit | none | result reported by the other repository |

Sources:
[`.github/workflows/ci.yml` § `test-msrv-required`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L17),
[`.github/workflows/ci.yml` § `test-msrv`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L118),
[`.github/workflows/ci.yml` § `build-latest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/ci.yml#L159),
[`.github/workflows/lints.yml` § `clippy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/lints.yml#L18),
[`.github/workflows/integration.yml` § `SHA`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/.github/workflows/integration.yml#L149).

Two consequences follow from these settings and are derived from the
configuration at the baseline, not from a test. First, `zallet-core`'s unit
tests compile only in the root workspace, so they run against `Cargo.lock`, not
against `backends/zebra/Cargo.lock`, which ships. Second, no job enables
feature `spend-index` for `zallet-core`'s own tests, while every shipped Zebra
backend binary has it on by default; the spend index code paths are compiled
in the backend build but their unit tests do not run in CI
([`backends/zebra/Cargo.toml` § `spend-index`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/Cargo.toml#L62)).

## Trust boundaries

### The running system

![Data-flow diagram of the trust boundaries: the operator and an optional remote RPC client outside the host; inside the host a local RPC client, the launcher, the zallet-zebra process, the data directory with zallet.toml, wallet.db, .cookie and .lock, and the encryption identity file; a co-located zebrad with its state database, indexer gRPC, JSON-RPC and cookie file; and an optional age plugin executable. Arrows point from the party that initiates an access; labels name the control where one exists.](../diagrams/a13-trust-boundaries.svg)

*Figure A13-2. Trust boundaries of a running `zallet start` with the Zebra
backend in the wallet build. Dashed rectangles are trust zones; the zebrad
zone on the same host is the deployment assumption of the Zebra backend, not an
enforced boundary. An arrow points from the party that initiates the access,
so data read by Zallet flows against the arrow; labels name the controlling
function where one exists. `zallet.toml` and `wallet.db` are drawn at their
default locations; both paths can be absolute. The identity file is drawn
apart from the data directory because its path is configurable; its default is
`encryption-identity.txt` inside the data directory. Omits: the one-shot
commands, which unlock on the terminal in their own process, the temporary
RocksDB secondary directory, and backups.*

| Boundary | What crosses it | Control at the baseline | Source |
|---|---|---|---|
| RPC client to Zallet | JSON-RPC over plaintext HTTP | At most one listener; a non-loopback address is refused unless `rpc.allow_insecure_remote_bind`; HTTP Basic authentication with the per-process cookie or `[[rpc.auth]]` users; a request without an `Authorization` header receives 401 at once, and one with invalid credentials receives 401 after 250 ms; request bodies are capped at 10 MiB. An empty `rpc.bind` starts no server and writes no cookie; otherwise a fresh cookie is written at each start, in addition to any configured users, replacing a stale one, and `CookieGuard` removes it on normal teardown. | [`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45); [`zallet-core/src/components/json_rpc/server/authorization.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L237); [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44); [`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `MAX_REQUEST_BODY_SIZE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L111) |
| Operator to launcher to backend | argv, the config file's `backend` key | The `backend` value is any non-empty string of lowercase ASCII letters, digits and hyphens; there is no fixed list. An absent key, a missing or an unreadable config file selects `zebra`; readable but malformed TOML is an error. The launcher runs `zallet-<backend>` from its own directory, else from `PATH`, with `exec` on Unix and as a child process whose exit status it forwards elsewhere; the backend refuses a config file that names another backend. | [`zallet/src/main.rs` § `parse_backend_name`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L46); [`zallet/src/main.rs` § `select_backend`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L181); [`zallet/src/main.rs` § `locate_backend_binary`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet/src/main.rs#L198); [`zallet-core/src/application.rs` § `after_config`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/application.rs#L151) |
| OS user to data directory | every file Zallet owns | On Unix, each lock attempt sets the data directory to mode 0700 before taking the lock, and `wallet.db` is created or tightened to 0600 before SQLite opens it. On Windows, a new `wallet.db` gets an owner-only access control list, and an existing directory or database keeps its access control list. One exclusive lock per directory; the lock file is created at the process umask. | [`zallet-core/src/commands.rs` § `lock_datadir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands.rs#L58); [`zallet-core/src/fs.rs` § `restrict_dir`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/fs.rs#L141) |
| Database content to spending | ciphertexts, recipients, cached addresses | Decrypted material must reproduce the row's key; each ordinary transparent output must match a requested payment or re-derive from the account's seed-derived key (see [Where secrets live](#where-secrets-live)); a new ciphertext is encrypted to the recipient rows that `maybe_encryptor` read when its encryptor was built, so a recipient appended later affects encryptors built after that. | see [Secrets](#where-secrets-live); [`zallet-core/src/components/keystore.rs` § `maybe_encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L566) |
| Identity file to keystore | age identities | At start `KeyStore::new` reads the file. A passphrase-encrypted file is kept as ciphertext in memory, starts locked, and each unlock decrypts the cached bytes. Otherwise the probe buffer is wiped and `age::IdentityFile::from_file` reopens the path to parse it. The file's permissions are not checked. With feature `plugin` (enabled), a plugin identity makes `age` run the installed plugin executable, which is then trusted as well. | [`zallet-core/src/components/keystore.rs` § `KeyStore::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L216) |
| zebrad to Zallet | blocks, trees, transactions, [mempool](../glossary.md#mempool), [chain tip](../glossary.md#chain-tip) | Zallet trusts its node: it opens the Zebra state database as a read-only secondary, follows the non-finalized state over plaintext `http://` gRPC, and calls the node's JSON-RPC over plaintext HTTP with Basic credentials, configured or read afresh from the node's cookie file when cookie authentication is configured. At start the backend requires its configuration, resolves the gRPC address and checks for a compatible on-disk state database; `start` then runs the consensus compatibility check before it opens the wallet database. An active divergence refuses start-up, and a future one sets the height at which sync shuts down. Chain data itself is not otherwise validated. | [`backends/zebra/src/read_state.rs` § `init_read_state_service`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/read_state.rs#L163); [`backends/zebra/src/chain/rpc.rs` § `ValidatorRpcClient::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain/rpc.rs#L52); [`zallet-core/src/components/chain.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/chain.rs#L517); [`zallet-core/src/commands/start.rs` § `check_consensus_compatibility`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L174) |

### Reconciliation with the threat model

The operator-facing [threat model](../../security/threat-model.md) states what
Zallet defends against. The table compares its statements with the code at the
baseline. A row marked "differs" or "not covered" is derived from the source;
no test asserting it is cited.

| Threat model statement | Code at the baseline | Result |
|---|---|---|
| RPC logging records only the method name and an `is_error` flag. | `MethodLoggerMiddleware` records these at `debug` level. Handlers log selected input-derived values, and at `trace` level the server transport logs request headers and the `zallet rpc` client transport logs requests and responses (see [Logging and tracing](#logging-and-tracing)). | consistent for Zallet's middleware; the transport dependencies are not covered |
| The data directory is set to 0700 on lock and `wallet.db` is created 0600. | On Unix, `lock_datadir` and `Database::open` do this, and also tighten an existing database. On Windows, new private files get an owner-only access control list, and an existing directory or database keeps its access control list. The cookie and generated identity files are also owner-only. | consistent on Unix; differs on Windows for existing files |
| Non-loopback binding is "discouraged". | A non-loopback `rpc.bind` is refused at start unless `rpc.allow_insecure_remote_bind` is set, which logs a warning ([`zallet-core/src/components/json_rpc.rs` § `allow_insecure_remote_bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L90)). | differs: stricter |
| Spending keys are stored as age ciphertexts. | The stored ciphertexts are mnemonic phrases, legacy seeds, standalone Sapling spending keys and imported transparent private keys; unified spending keys are derived when a transaction is built. | consistent for imported keys; account keys are derived, not stored |
| A swapped transparent change address is caught because outputs are re-derived before broadcast. | `check_transparent_outputs` requires each ordinary transparent output to match a requested payment or re-derive from the account's seed-derived key, and every requested payment to be present. | consistent |
| A UFVK signature produced at import time prevents a swapped UFVK. | No signature over a unified full viewing key was found in `zallet-core/src` (search for UFVK signatures). | not found in code |
| An appended age recipient silently receives future ciphertexts. | `maybe_encryptor` builds each encryptor from the recipient rows stored at that time, so every encryptor built after the append includes the new recipient ([`zallet-core/src/components/keystore.rs` § `maybe_encryptor`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/keystore.rs#L566)). | consistent |
| (no statement) | Chain data from zebrad is trusted, and both channels to it are plaintext. | not covered |
| Transaction history, addresses and viewing keys in `wallet.db` are stored in the clear. | Only the keystore columns are age ciphertexts; the encoded unified full viewing keys and the history are plaintext rows, readable whether or not the keystore is locked. | consistent |
| (no statement) | Relocking does not revoke key material an operation has already decrypted. | not covered |
| (no statement) | The launcher executes the backend binary named by the config file, from its own directory or `PATH`. | not covered |

## Open questions

- Whether the absence of a unified full viewing key signature mechanism is a
  gap in the code or an error in the threat model page is not recorded.
- The dispatch establishes only which revisions Zallet requests. The local
  checkout of `zcash/integration-tests` that was read (commit `91b3dca`, dated
  2026-04-14, older than the baseline) builds `--bin zallet` for a
  `zallet-interop-request`. Which targets the current revision builds, and
  whether stack tests exercise `zallet-zebra`, is not established here.
- Whether `zallet-core`'s unit tests are meant to run with `spend-index`, the
  configuration that ships, is not recorded.

## References

- [Integration tests](../references.md#integration-tests)
- [`abscissa_core`](../references.md#abscissa_core),
  [`jsonrpsee`](../references.md#jsonrpsee),
  [`age`](../references.md#age-crate),
  [`rusqlite`](../references.md#rusqlite),
  [`tokio`](../references.md#tokio)
- [JSON-RPC 2.0](../references.md#json-rpc)
- [Threat model](../../security/threat-model.md)
- [Dependencies](dependencies.md)
