# The JSON-RPC interface

Status: Reviewed. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

## Abstract

This page describes the [JSON-RPC](../glossary.md#json-rpc) interface of Zallet from the
inside: the server, the layers every request passes through, how methods are
registered per build, the complete method inventory, error codes, the
[sync gate](../glossary.md#sync-gate), [asynchronous operations](../glossary.md#asynchronous-operation),
and the documentation generated from the method traits. After reading it, an
engineer can trace any request to its handler and the components it uses, and
can add a method without missing any of the places that must change.

## Terminology

The page relies on these glossary entries: [JSON-RPC](../glossary.md#json-rpc),
[bind policy](../glossary.md#bind-policy), [cookie authentication](../glossary.md#cookie-authentication),
[legacy error code](../glossary.md#legacy-error-code), [sync gate](../glossary.md#sync-gate),
[sync status](../glossary.md#sync-status), [lock threshold](../glossary.md#lock-threshold),
[asynchronous operation](../glossary.md#asynchronous-operation), [OpenRPC](../glossary.md#openrpc),
[wallet build](../glossary.md#wallet-build), [merchant terminal build](../glossary.md#merchant-terminal-build),
[keystore](../glossary.md#keystore), [keystore lock](../glossary.md#keystore-lock),
[backup confirmation](../glossary.md#backup-confirmation), [wallet database](../glossary.md#wallet-database),
[connection pool](../glossary.md#connection-pool), [chain view](../glossary.md#chain-view),
[proving slots](../glossary.md#proving-slots), [partially created Zcash transaction](../glossary.md#partially-created-zcash-transaction).

## The server

`JsonRpc::spawn` starts at most one listener. With `rpc.bind` empty, the
default, it logs a warning and returns a task named "No JSON-RPC" that never completes, so that
the supervision logic in [startup and supervision](startup-and-supervision.md)
is the same with and without a server. With more than one address it fails
startup with "Only one RPC bind address is supported (for now)"
[`zallet-core/src/components/json_rpc.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L74);
[`zallet-core/src/config.rs` § `RpcSection::bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L802).
`StartCmd` spawns the server before the [sync engine](../glossary.md#sync-engine), so
requests can arrive while the [wallet database](../glossary.md#wallet-database) is still
catching up
[`zallet-core/src/commands/start.rs` § `JsonRpc::spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/start.rs#L189).

The [bind policy](../glossary.md#bind-policy) is decided per address by
`BindPolicy::for_addr`:

| Address | `rpc.allow_insecure_remote_bind` | Result |
|---|---|---|
| loopback | any | `Loopback`: start |
| not loopback | `true` | `InsecureRemote`: start, log warning `warn-init-rpc-bind-insecure-remote` |
| not loopback | `false` (default) | `Refused`: startup error `err-init-rpc-bind-not-loopback` |

Source: [`zallet-core/src/components/json_rpc.rs` § `BindPolicy::for_addr`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L59);
[`zallet-core/src/config.rs` § `RpcSection::allow_insecure_remote_bind`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L837).
Two property tests in the same file pin the table.

The transport is plaintext HTTP. There is no TLS: the server is built with
`http_only()`, and the doc comment on `BindPolicy` states that credentials and
request bodies, which can contain a [wallet passphrase](../glossary.md#master-key) or a
[spending key](../glossary.md#spending-key), travel unencrypted
[`zallet-core/src/components/json_rpc.rs` § `BindPolicy`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc.rs#L45).

`server::spawn` then performs, in order: it starts the proving-key warm-up
(`spawn_proving_cache_warmer`); builds `WalletRpcImpl` (wallet build) and
`RpcImpl`; refuses a configured user named `__cookie__`
(`err-init-rpc-auth-cookie-user-reserved`), before any cookie exists; writes the cookie
file; builds the HTTP and RPC middleware; builds the `jsonrpsee` server; merges
the `WalletRpc` module into the `Rpc` module (wallet build); and spawns the
task "JSON-RPC server", which holds the cookie guard until the server stops
[`zallet-core/src/components/json_rpc/server.rs` § `spawn`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L36).

### Limits and constants

| Limit | Value | Set by | Source |
|---|---|---|---|
| Request body | `MAX_REQUEST_BODY_SIZE` = `TEN_MB_SIZE_BYTES` (10 MiB), enforced twice from the one constant | Zallet | [`server/http_request_compatibility.rs` § `MAX_REQUEST_BODY_SIZE`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L111); [`server.rs` § `max_request_body_size`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L106) |
| Request timeout | `rpc.timeout`, default 30 s | Zallet | [`zallet-core/src/config.rs` § `RpcSection::timeout`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L844) |
| Failed-authentication delay | 250 ms | Zallet | [`server/authorization.rs` § `sleep`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L248) |
| Queued asynchronous operations | `rpc.async_operation_limit`, default 1000 | Zallet | [`zallet-core/src/config.rs` § `RpcSection::async_operation_limit`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L829) |
| Admission to proving and extraction | `PROVING_SLOTS`, 2 permits; see [Timeout](#3-timeout) for what a permit does not bound | Zallet | [`methods/pczt_common.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L165) |
| Concurrent HTTP requests in the inner service | 100 permits (`MAX_CONNECTIONS`), taken after authentication and the shim, released after processing; exhaustion returns 429 | `jsonrpsee` default | [`jsonrpsee-server 0.24.11` `src/server.rs` § `MAX_CONNECTIONS`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L71); [`src/server.rs` § `conn_permit`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L1040) |
| Response body | 10 MiB, applied before the shim rewrites the response | `jsonrpsee` default | [`jsonrpsee-server 0.24.11` `src/server.rs` § `max_response_body_size`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L342) |
| Batch members | unlimited count | `jsonrpsee` default | [`jsonrpsee-server 0.24.11` `src/server.rs` § `batch_requests_config`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L345) |

The three `jsonrpsee` rows are derived from source: Zallet does not set them,
so the defaults apply.

## The request pipeline

The HTTP middleware is a `tower::ServiceBuilder` with three layers. The first
layer added is the outermost, so a request meets them in the order
authorization, compatibility shim, timeout. Inside `jsonrpsee`, two RPC
middlewares wrap each call: the method logger, then the error-code rewriter.
`RpcServiceBuilder::rpc_logger` is not used, because it would log parameters
and results
[`zallet-core/src/components/json_rpc/server.rs` § `RpcServiceBuilder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L98).

![Sequence diagram: a client request passes Authorization, HttpRequestMiddleware, the tower timeout, the jsonrpsee server, MethodLoggerMiddleware, FixRpcResponseMiddleware and the generated callback before reaching RpcImpl or WalletRpcImpl; 401, 413 and 400 replies end the request early, a timeout returns an error that bypasses response rewriting, and otherwise the response passes back through the same layers.](../diagrams/a9-request-pipeline.svg)

*Figure A9-1. One request through the server layers, with the early rejections,
the timeout exit and the conditional response rewriting. Omits: batch requests,
notifications, the framework's own HTTP errors (405, 415, 429), and the handler
body.*

### 1. Authentication

`Authorization::call` answers a request with no `Authorization` header at once
with 401 and `WWW-Authenticate: Basic realm="jsonrpc"`. A header that does not
verify gets the same 401 after a 250 ms sleep. `is_authorized` accepts only
`Basic <base64(user:password)>`, splits at the first colon, looks the user up,
and checks the password hash
[`zallet-core/src/components/json_rpc/server/authorization.rs` § `is_authorized`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L124);
[`zallet-core/src/components/json_rpc/server/authorization.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L237).

Two kinds of credential exist:

- **Configured users** (`[[rpc.auth]]`). An entry has either a bare `password`
  or a `pwhash`. A password hash follows Bitcoin Core PR 7044:
  `HMAC-SHA256` keyed with the salt string over the password, stored as
  `<salt>$<hex hash>`; the hash must be 32 bytes. Comparison uses a
  constant-time output type. A bare password is hashed at startup with a fresh
  16-byte hex salt
  [`zallet-core/src/components/json_rpc/server/authorization.rs` § `hash_password`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L37);
  [`zallet-core/src/components/json_rpc/server/authorization.rs` § `PasswordHash::from_str`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L69).
  `server::spawn` first refuses an entry named `__cookie__` with
  `err-init-rpc-auth-cookie-user-reserved`
  [`zallet-core/src/components/json_rpc/server.rs` § `err-init-rpc-auth-cookie-user-reserved`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L79).
  `AuthorizationLayer::new` then fails startup (`err-init-rpc-auth-invalid`) for
  an empty bare password, a `pwhash` that verifies
  the empty password, or an entry with both or neither of `password` and
  `pwhash`
  [`zallet-core/src/components/json_rpc/server/authorization.rs` § `AuthorizationLayer::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/authorization.rs#L156).
  `zallet add-rpc-user` prints a `[[rpc.auth]]` block with a `pwhash`; it does
  not edit the configuration file
  [`zallet-core/src/commands/add_rpc_user.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/add_rpc_user.rs#L13);
  see [`add-rpc-user`](../../cli/add-rpc-user.md).
- **The cookie** ([cookie authentication](../glossary.md#cookie-authentication)). User
  `COOKIE_USER` = `__cookie__`; password 32 random bytes, base64-encoded; file
  `.cookie` in the [data directory](../glossary.md#data-directory), written owner-only
  through a temporary file and replacing any earlier cookie. A new cookie is
  written on every start of an enabled server. When the server task ends,
  `CookieGuard::drop` attempts to delete the file and logs a warning if that
  fails; a crash, or a failed deletion, leaves the file until the next enabled
  start replaces it
  [`zallet-core/src/components/json_rpc/server/cookie.rs` § `CookieGuard`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L26).
  Tests pin mode `0600` on Unix and an owner-only access list
  on Windows
  [`zallet-core/src/components/json_rpc/server/cookie.rs` § `generate_cookie`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L44);
  [`zallet-core/src/components/json_rpc/server/cookie.rs` § `unix_file_permissions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/cookie.rs#L178).

### 2. Compatibility shims

`HttpRequestMiddleware` adapts clients written for `zcashd`, `bitcoind` and
`lightwalletd` to the JSON-RPC 2.0 that `jsonrpsee` implements:

1. `insert_or_replace_content_type_header` sets `Content-Type:
   application/json` when the header is absent or starts with `text/plain`.
   Other types reach `jsonrpsee`, which accepts `application/json` and
   `application/json-rpc` (case-insensitive, optionally with a UTF-8 charset),
   answers any other `POST` media type with 415 and any other HTTP method with
   405
   [`jsonrpsee-server 0.24.11` `src/transport/http.rs` § `is_json`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/transport/http.rs#L20);
   [`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `insert_or_replace_content_type_header`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L79).
2. `request_to_json_rpc_2` buffers the body up to `MAX_REQUEST_BODY_SIZE`
   (413 or 400 with an empty body, returned at once without calling the next
   layer), classifies a body that decodes as a single request with a string
   `method`, and rewrites a recognised one to `"jsonrpc": "2.0"`
   [`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `request_to_json_rpc_2`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L122).
3. `response_from_json_rpc_2` restores the caller's dialect on the way back.
   Every response body that decodes as a single response is reserialized, an
   `Unknown` one included, so a `null` `result` there is dropped from the body;
   other bodies pass through byte for byte
   [`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `response_from_json_rpc_2`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L166).

| `JsonRpcVersion` | Recognised by | Error response HTTP status | Response body |
|---|---|---|---|
| `TwoPointZero` | `"jsonrpc": "2.0"`, `id` absent, null, string or number | 200 (unchanged) | a missing `result` on success becomes `null` |
| `Lightwalletd` | `"jsonrpc": "1.0"` with non-null `params` and `id` | for an RPC error: 400 for invalid request, 404 for method not found, 500 otherwise; 200 on success | `"jsonrpc": "1.0"`; `result` and `error` both present |
| `Bitcoind` | no `jsonrpc`, with non-null `params` and `id` | as `Lightwalletd` | no `jsonrpc`; `result` and `error` both present |
| `Unknown` | anything else, including batches and unparsable bodies | unchanged | unchanged unless the body decodes as a single response (see item 3) |

Source: [`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `JsonRpcRequest::version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L291);
[`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `JsonRpcResponse::into_version`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L402).

The following is derived from source. The shim's `id` field is an `Option`,
so an explicit `"id": null` decodes as absent, and the rewritten 2.0 request is
serialized without an `id`. `jsonrpsee` treats a single request without an
`id` as a notification: it does not dispatch the method and answers HTTP 200
with an empty body. A batch (a JSON array) is not rewritten: each member gets
native 2.0 handling, with no legacy conversion. `jsonrpsee` runs the members
one after another in input order, skips notifications, answers an invalid
member with -32600, and answers an empty batch with -32600. If appending a
member's response exceeds the response limit, it stops and returns that error,
after the earlier members have run and before the later ones run
[`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `JsonRpcRequest`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L279);
[`jsonrpsee-server 0.24.11` `src/server.rs` § `handle_rpc_call`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L1274).

Parameters can be positional (a JSON array) or named (a JSON object). The
`jsonrpsee` macro decodes an object into a struct whose fields accept both the
snake_case and the lowerCamelCase form of each Rust parameter name. In the
array form an `Option<T>` parameter that is absent or `null` becomes `None`;
any other absent parameter fails with code -32602, `message` "Invalid params"
and `data` "No more params"
[`jsonrpsee-proc-macros 0.24.11` `src/render_server.rs` § `render_params_decoding`](https://docs.rs/crate/jsonrpsee-proc-macros/0.24.11/source/src/render_server.rs#L346);
[`jsonrpsee-types 0.24.11` `src/params.rs` § `next`](https://docs.rs/crate/jsonrpsee-types/0.24.11/source/src/params.rs#L221);
[`jsonrpsee-types 0.24.11` `src/params.rs` § `invalid_params`](https://docs.rs/crate/jsonrpsee-types/0.24.11/source/src/params.rs#L409).

### 3. Timeout

`tower`'s timeout wraps everything inside the shim with `rpc.timeout`
(default 30 s). The following consequences are derived from source. The shim
buffers the request body before it calls the timeout service and the response
body after, so body transfer, and the authentication delay, are outside the
budget. `tower` polls the inner future before it checks the deadline. On
expiry it drops the handler future and returns an `Elapsed` error, which the
shim propagates with `?` instead of a response: the caller receives no
JSON-RPC response, and no response rewriting happens. Work already handed to
`spawn_blocking`, such as proving in `pczt_prove` or extraction and storage in
`pczt_extract`, and an asynchronous operation already spawned, continue
[`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `HttpRequestMiddleware`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L42);
[`tower 0.4.13` `src/timeout/future.rs` § `Elapsed`](https://docs.rs/crate/tower/0.4.13/source/src/timeout/future.rs#L50).

`PROVING_SLOTS` holds two permits. In `pczt_prove` and `pczt_extract` the
awaiting future holds the permit while a separate blocking closure runs, so a
timeout releases the permit while a started closure continues: the two permits
govern admission, not the number of live blocking jobs. `pczt_extract` builds
its verifying keys before it takes a permit
[`zallet-core/src/components/json_rpc/methods/pczt_prove.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L75);
[`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `PROVING_SLOTS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L106).
The rustdoc of `pczt_prove` says that the first proof per circuit version can
exceed the timeout and that a retry reuses the cached key. The warm-up started
by `server::spawn` exists to pay that cost before the first call. It is
detached and best-effort: it skips the work if it cannot read the [chain tip](../glossary.md#chain-tip),
prepares the keys for the branch of the next block, and holds a permit while
it runs, so a first request can wait on it
[`zallet-core/src/components/json_rpc/methods/pczt_common.rs` § `spawn_proving_cache_warmer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_common.rs#L248).

### 4. Method logging

`MethodLoggerMiddleware` logs, at `debug`, the method name and whether the
response is an error. The middleware itself never logs parameters or results,
which can carry passphrases, keys and private transaction data
[`zallet-core/src/components/json_rpc/server/method_logger.rs` § `MethodLoggerMiddleware`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/method_logger.rs#L14).
Handlers log separately, for example `pczt_sign` at `debug` for each input left
unsigned
[`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `debug`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L91).

Dependencies on the same path log more. At `trace`, the server transport logs
the `Debug` form of each HTTP request, which includes its headers
[`jsonrpsee-server 0.24.11` `src/server.rs` § `trace`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/server.rs#L1037),
and the HTTP client used by `zallet rpc` logs each request and response,
truncated to 4096 bytes
[`jsonrpsee-http-client 0.24.11` `src/transport.rs` § `tx_log_from_str`](https://docs.rs/crate/jsonrpsee-http-client/0.24.11/source/src/transport.rs#L343);
[`zallet-core/src/commands/rpc_cli.rs` § `HttpClientBuilder`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L106). The `jsonrpsee` body reader emits the
whole received request body at `trace` (target `jsonrpsee-http`), and the
generated parameter decoding logs the decoding error at `debug`, which can
quote a parameter. Zallet's filter defaults to `info` and is read from the
environment, so these events are written only when the operator raises the
level for those targets; they can then contain wallet secrets
[`jsonrpsee-core 0.24.11` `src/http_helpers.rs` § `trace`](https://docs.rs/crate/jsonrpsee-core/0.24.11/source/src/http_helpers.rs#L179);
[`jsonrpsee-core 0.24.11` `src/proc_macros_support.rs` § `log_fail_parse`](https://docs.rs/crate/jsonrpsee-core/0.24.11/source/src/proc_macros_support.rs#L7);
[`zallet-core/src/components/tracing.rs` § `EnvFilter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/tracing.rs#L16).

### 5. Error-code rewriting

`FixRpcResponseMiddleware` inspects error responses only. `MethodNotFound`
(-32601) passes unchanged. `InvalidParams` (-32602) with data "No more params"
passes unchanged. Any other `InvalidParams` becomes
`LegacyCode::InvalidParameter` (-8), with the error data, or else the message,
as the new message. Every other error passes unchanged. Only the codes are
logged
[`zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs` § `FixRpcResponseMiddleware`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs#L28).

## Method traits and registration

Methods are declared in two `jsonrpsee` server traits in
`zallet-core/src/components/json_rpc/methods.rs`:

| Trait | Implemented by | Compiled in | Methods | Holds |
|---|---|---|---|---|
| `Rpc` | `RpcImpl<C: Chain>` | every build | 18 | `Database`, `KeyStore` (wallet build only), the chain, `SyncStatusReader` |
| `WalletRpc` | `WalletRpcImpl<C: Chain>` | `zallet_build = "wallet"` | 27 | an `RpcImpl` (`general`), `KeyStore`, `WalletDecryptorHandle`, `OperationQueue` |

Source: [`zallet-core/src/components/json_rpc/methods.rs` § `Rpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L123);
[`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L373);
[`zallet-core/src/components/json_rpc/methods.rs` § `RpcImpl`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1011);
[`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpcImpl`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1053).

The [wallet build](../glossary.md#wallet-build) is the default: `build.rs` sets
`zallet_build = "wallet"` when no known value is configured
[`zallet-core/build.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L34). In the
[merchant terminal build](../glossary.md#merchant-terminal-build) only the `Rpc` module is
registered, and the handler modules that serve `WalletRpc` are not compiled
[`zallet-core/src/components/json_rpc/server.rs` § `merge`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server.rs#L123).
Two `Rpc` methods also behave differently there, in three ways:
`z_getaddressforaccount` accepts only a UUID as its account parameter and
skips the backup gate, and `z_viewtransaction` omits the `accounts` field and the legacy
[outgoing viewing keys](../glossary.md#outgoing-viewing-key)
[`zallet-core/src/components/json_rpc/utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307).
[Building blocks](building-blocks.md) lists the build configurations and
features.

Methods registered but not functional in some build:

| Method | Condition | Behaviour | Source |
|---|---|---|---|
| `stop` | not [regtest](../glossary.md#zcash-network), or Windows | returns -32601 method not found; on regtest elsewhere it raises `SIGINT` | [`methods/stop.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/stop.rs#L20) |
| `z_importaddress` | feature `transparent-key-import` off | returns -1 "z_importaddress requires the transparent-key-import feature" | [`methods/z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L107) |

`stop` is the one entry of `REGTEST_ONLY_METHODS`, which `help` uses to hide it
on other networks
[`zallet-core/src/components/json_rpc/methods.rs` § `REGTEST_ONLY_METHODS`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L36).
Because `stop` is in `Rpc`, it is registered in the merchant terminal build
too, where `REGTEST_ONLY_METHODS` and `help` do not exist. The feature
`transparent-key-import` is not a default feature; `zcashd-import` enables it.
Inside other registered methods it also enables [standalone key](../glossary.md#standalone-key)
handling: imported transparent sources in `signmessage`, `z_listaccounts` and
`listaddresses`, and decryption of standalone transparent keys in `z_sendmany`
and `z_shieldcoinbase` (`z_sendfromaccount` signs through `pczt_sign`, which
derives keys from the seed)
[`zallet-core/src/components/json_rpc/utils.rs` § `decrypt_standalone_transparent_keys`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L139).

## Method inventory

Columns: **Trait** R = `Rpc`, W = `WalletRpc`. **Build** all = every build,
wallet = wallet build only. **Unlock** yes = the handler calls
`ensure_wallet_is_unlocked` first (-13 when locked); implicit = the handler
reaches a decryption that needs an unlocked [keystore](../glossary.md#keystore)
and does not check the lock first (the outcome per method is below the table);
no = never. **Gate** yes = the handler calls
`ensure_synced` first. **Mode** sync = the result is in the response; async =
the response is an operation ID. **Components** D `Database`, K `KeyStore`,
C chain, S `SyncStatusReader`, Q `OperationQueue`, X `WalletDecryptorHandle`;
"params" means network parameters only. Parameters and result fields are in
the [method reference](../../rpc/methods.md). Each handler cited is its `call`
function (`status` and `result` for the two operation lookups).

| Method | Trait | Handler | Build | Unlock | Gate | Mode | Components |
|---|---|---|---|---|---|---|---|
| [`getwalletstatus`](../../rpc/methods.md#getwalletstatus) | R | [`get_wallet_status.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L96) | all | no | no | sync | D C S |
| [`z_listaccounts`](../../rpc/methods.md#z_listaccounts) | R | [`list_accounts.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_accounts.rs#L92) | all | no | no | sync | D |
| [`z_getaccount`](../../rpc/methods.md#z_getaccount) | R | [`get_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_account.rs#L55) | all | no | no | sync | D |
| [`z_getaddressforaccount`](../../rpc/methods.md#z_getaddressforaccount) | R | [`get_address_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_address_for_account.rs#L59) | all; numeric account and backup gate wallet only | no | no | sync | D K |
| [`listaddresses`](../../rpc/methods.md#listaddresses) | R | [`list_addresses.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_addresses.rs#L157) | all | no | no | sync | D |
| [`z_listunifiedreceivers`](../../rpc/methods.md#z_listunifiedreceivers) | R | [`list_unified_receivers.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unified_receivers.rs#L44) | all | no | no | sync | D (params) |
| [`z_listtransactions`](../../rpc/methods.md#z_listtransactions) | R | [`list_transactions.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L349) | all | no | no | sync | D |
| [`getrawtransaction`](../../rpc/methods.md#getrawtransaction) | R | [`get_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L554) | all | no | no | sync | C, D (params) |
| [`decoderawtransaction`](../../rpc/methods.md#decoderawtransaction) | R | [`decode_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs#L18) | all | no | no | sync | params |
| [`z_viewtransaction`](../../rpc/methods.md#z_viewtransaction) | R | [`view_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L316) | all; `accounts` and legacy keys wallet only | no | no | sync | D C K |
| [`stop`](../../rpc/methods.md#stop) | R | [`stop.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/stop.rs#L20) | all; regtest only; not Windows | no | no | sync | params |
| [`validateaddress`](../../rpc/methods.md#validateaddress) | R | [`validate_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/validate_address.rs#L40) | all | no | no | sync | params |
| [`verifymessage`](../../rpc/methods.md#verifymessage) | R | [`verify_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/verify_message.rs#L61) | all | no | no | sync | params |
| [`z_converttex`](../../rpc/methods.md#z_converttex) | R | [`convert_tex.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/convert_tex.rs#L26) | all | no | no | sync | params |
| [`decodescript`](../../rpc/methods.md#decodescript) | R | [`decode_script.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_script.rs#L60) | all | no | no | sync | params |
| [`pczt_combine`](../../rpc/methods.md#pczt_combine) | R | [`pczt_combine.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_combine.rs#L29) | all | no | no | sync | none |
| [`pczt_prove`](../../rpc/methods.md#pczt_prove) | R | [`pczt_prove.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L52) | all | no | no | sync | none (proving slot) |
| [`pczt_inspect`](../../rpc/methods.md#pczt_inspect) | R | [`pczt_inspect.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_inspect.rs#L205) | all | no | no | sync | params |
| [`help`](../../rpc/methods.md#help) | W | [`help.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/help.rs#L19) | wallet | no | no | sync | params |
| [`rpc.discover`](../../rpc/methods.md#rpcdiscover) | W | [`openrpc.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/openrpc.rs#L20) | wallet | no | no | sync (non-`async` Rust function) | none |
| [`z_listoperationids`](../../rpc/methods.md#z_listoperationids) | W | [`list_operation_ids.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_operation_ids.rs#L19) | wallet | no | no | sync | Q |
| [`z_getoperationstatus`](../../rpc/methods.md#z_getoperationstatus) | W | [`get_operation.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L23) | wallet | no | no | sync | Q |
| [`z_getoperationresult`](../../rpc/methods.md#z_getoperationresult) | W | [`get_operation.rs` § `result`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L38) | wallet | no | no | sync | Q |
| [`getwalletinfo`](../../rpc/methods.md#getwalletinfo) | W | [`get_wallet_info.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_info.rs#L77) | wallet | no | no | sync | K |
| [`walletpassphrase`](../../rpc/methods.md#walletpassphrase) | W | [`unlock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/unlock_wallet.rs#L24) | wallet | n/a | no | sync | K |
| [`walletlock`](../../rpc/methods.md#walletlock) | W | [`lock_wallet.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/lock_wallet.rs#L16) | wallet | n/a | no | sync | K |
| [`z_getnewaccount`](../../rpc/methods.md#z_getnewaccount) | W | [`get_new_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L106) | wallet | yes | no | sync | D K C X |
| [`z_recoveraccounts`](../../rpc/methods.md#z_recoveraccounts) | W | [`recover_accounts.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L57) | wallet | yes | no | sync | D K C X |
| [`z_getbalances`](../../rpc/methods.md#z_getbalances) | W | [`get_balances.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L156) | wallet | no | yes | sync | D S |
| [`z_getbalanceforaccount`](../../rpc/methods.md#z_getbalanceforaccount) | W | [`z_get_balance_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs#L76) | wallet | no | yes | sync | D K S |
| [`z_importaddress`](../../rpc/methods.md#z_importaddress) | W | [`z_import_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L42) | wallet; functional only with `transparent-key-import` | no | no | sync | D C |
| [`z_importviewingkey`](../../rpc/methods.md#z_importviewingkey) | W | [`import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80) | wallet | no | no | sync | D C |
| [`z_gettotalbalance`](../../rpc/methods.md#z_gettotalbalance) | W | [`z_get_total_balance.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L37) | wallet | no | yes | sync | D S |
| [`z_listunspent`](../../rpc/methods.md#z_listunspent) | W | [`list_unspent.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L159) | wallet | no | yes | sync | D S |
| [`z_getnotescount`](../../rpc/methods.md#z_getnotescount) | W | [`get_notes_count.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_notes_count.rs#L48) | wallet | no | yes | sync | D S |
| [`z_exportkey`](../../rpc/methods.md#z_exportkey) | W | [`export_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/export_key.rs#L27) | wallet | yes | no | sync | K, params |
| [`z_importkey`](../../rpc/methods.md#z_importkey) | W | [`import_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L88) | wallet | no (encryption needs only the recipients) | no | sync | D K C X |
| [`z_sendmany`](../../rpc/methods.md#z_sendmany) | W | [`z_send_many.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L92) | wallet | implicit | yes | async | D K C S Q |
| [`z_sendfromaccount`](../../rpc/methods.md#z_sendfromaccount) | W | [`z_send_from_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L53) | wallet | implicit | **no** | sync | D K C |
| [`z_shieldcoinbase`](../../rpc/methods.md#z_shieldcoinbase) | W | [`z_shieldcoinbase.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_shieldcoinbase.rs#L159) | wallet | implicit | yes | async, with a preview in the response | D K C S Q |
| [`z_exportviewingkey`](../../rpc/methods.md#z_exportviewingkey) | W | [`z_export_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_export_viewing_key.rs#L34) | wallet | yes | no | sync | D K |
| [`pczt_create`](../../rpc/methods.md#pczt_create) | W | [`pczt_create.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_create.rs#L86) | wallet | no | yes | sync | D S |
| [`pczt_sign`](../../rpc/methods.md#pczt_sign) | W | [`pczt_sign.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L137) | wallet | implicit | no | sync | K, params |
| [`pczt_extract`](../../rpc/methods.md#pczt_extract) | W | [`pczt_extract.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L84) | wallet | no | yes | sync | D S (proving slot) |
| [`signmessage`](../../rpc/methods.md#signmessage) | W | [`sign_message.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L43) | wallet | implicit | no | sync | D K |

The count is 18 `Rpc` and 27 `WalletRpc` methods, 45 in all, which matches the
45 method headings of the generated reference. The trait implementations
perform the gate checks and the queue admission; `z_getoperationresult`
removes results through `collect_finished` in its handler module
[`zallet-core/src/components/json_rpc/methods.rs` § `WalletRpcServer`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1241);
[`zallet-core/src/components/json_rpc/methods/get_operation.rs` § `result`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L38).

The handlers with an implicit unlock compare the `to_string()` of the keystore
error with "Wallet is locked", intending -13. `Display` of Zallet's `Error`
adds text around the message, so at the baseline the comparison never matches
(derived from source; [the keystore](keystore.md) gives the mechanism). The
outcome while locked is therefore:

- `z_sendmany`, `z_shieldcoinbase` and `z_sendfromaccount`: -20 `Database`,
  after the [transaction proposal](../glossary.md#transaction-proposal) is
  built; `signmessage`: -20 after the address lookup
  [`zallet-core/src/components/json_rpc/methods/sign_message.rs` § `map_wallet_locked_error`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/sign_message.rs#L169).
- `pczt_sign`: the inputs that need the wallet's key stay unsigned; with
  `strict = true`, -25 `Verify`
  [`zallet-core/src/components/json_rpc/methods/pczt_sign.rs` § `usk`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_sign.rs#L234).

`z_importkey` encrypts to the keystore's recipients, which needs no unlocked
identity, and maps an encryption failure (no recipients) to -4
[`zallet-core/src/components/json_rpc/methods/import_key.rs` § `encrypt_standalone_sapling_key`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L134).
`z_getnewaccount`, `z_recoveraccounts` and, for accounts with a recorded seed
derivation, imported ones included, `z_getaddressforaccount` also apply the
[backup confirmation](../glossary.md#backup-confirmation) gate: -18 when the
seed's backup is unconfirmed and `keystore.require_backup` is in force, which
by default it is on every network except regtest. `zallet confirm-backup`
clears it for the seed of a stored [mnemonic](../glossary.md#mnemonic-phrase);
a [legacy seed](../glossary.md#legacy-seed) has none, so its accounts stay
refused while the gate is in force
[`zallet-core/src/components/json_rpc/utils.rs` § `ensure_seed_is_backed_up`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L82);
[`zallet-core/src/config.rs` § `require_backup`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/config.rs#L192).
[The keystore](keystore.md) describes the lock state and the backup gate.

![Component diagram: nine method families on the left and right, each connected to the components it calls (Database, KeyStore, Chain, SyncStatusReader, OperationQueue, WalletDecryptorHandle), every edge labelled with the call and, where it applies, its condition.](../diagrams/a9-method-dependencies.svg)

*Figure A9-4. Which components each method family uses in the wallet build,
with a representative call per edge. Omits: the methods that use network
parameters only (`decoderawtransaction`, `decodescript`, `validateaddress`,
`verifymessage`, `z_converttex`, `pczt_inspect`, `help`, `stop`), the methods
that use none of the pictured components (`pczt_combine`, `pczt_prove`,
`rpc.discover`), network parameters taken alongside a pictured component, the
proving slots, and the connection pool inside `Database`.*

A handler MUST NOT hold a pooled `DbHandle` while it acquires another or calls
a keystore method that takes its own connection; the rule is stated on
`Database::handle` and repeated on `wallet_handle`. Handlers therefore stage
their reads in scoped blocks. `methods/tests.rs` runs, on a pool of one
connection where a violation deadlocks at once, the affected methods reachable
without a chain or funds; it excludes the funded sends, the PCZT flow and the
legacy outgoing-key collection of `z_viewtransaction`, whose coverage belongs
in the [integration tests](../references.md#integration-tests)
[`zallet-core/src/components/json_rpc/methods/tests.rs` § `z_sendmany`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/tests.rs#L11)
[`zallet-core/src/components/json_rpc/utils.rs` § `wallet_handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L56);
[`zallet-core/src/components/database.rs` § `handle`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/database.rs#L224).
The rule is part of the concurrency rules in
[cross-cutting concerns](crosscutting.md).

## Error codes

Every error a handler produces is either a `jsonrpsee` code or a
[legacy error code](../glossary.md#legacy-error-code) from `LegacyCode`, converted with
`ErrorCode::ServerError(code)`
[`zallet-core/src/components/json_rpc/server/error.rs` § `LegacyCode`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/error.rs#L13).
The enumeration mirrors the legacy application, wallet and peer codes of
`zcashd`'s `RPCErrorCode`; the standard JSON-RPC codes and the
backward-compatibility aliases of that list are not duplicated, and Zallet
takes the standard codes from `jsonrpsee`
[`zcashd` `src/rpc/protocol.h` § `RPCErrorCode`](https://github.com/zcash/zcash/blob/558f686599586f55def3db86955d74d3be44605e/src/rpc/protocol.h#L33).
The codes that a search of `zallet-core/src` finds in use at the baseline:

| Code | `LegacyCode` | Typical producer in Zallet |
|---|---|---|
| -1 | `Misc` | generic failure; `z_importaddress` without its feature; panic or serialisation failure inside an operation |
| -2 | `ForbiddenBySafeMode` | sync gate while the [sync status](../glossary.md#sync-status) is recovering |
| -3 | `Type` | malformed amount; unsupported address type in `verifymessage` and `signmessage` |
| -4 | `Wallet` | wallet-level refusal, for example address generation errors, build failures inside a send, an account number that resolves to no account or is ambiguous, account-level key derivation for a [legacy Sapling child account](../glossary.md#legacy-sapling-child-account) |
| -5 | `InvalidAddressOrKey` | unknown transaction, address or key |
| -7 | `OutOfMemory` | operation queue full of unfinished operations |
| -8 | `InvalidParameter` | invalid parameter, including every rewritten -32602 and an invalid operation ID |
| -10 | `ClientInInitialDownload` | sync gate while catching up |
| -11 | `WalletAccountsUnsupported` | request that needs the [legacy pool account](../glossary.md#legacy-pool-account) while none is configured |
| -13 | `WalletUnlockNeeded` | locked keystore, in the methods that call `ensure_wallet_is_unlocked`; the send methods and `signmessage` intend it but return -20 at the baseline |
| -14 | `WalletPassphraseIncorrect` | `walletpassphrase` with a wrong passphrase |
| -15 | `WalletWrongEncState` | `walletpassphrase` or `walletlock` without encrypted identities |
| -18 | `WalletBackupRequired` | seed whose backup is not confirmed |
| -20 | `Database` | database error; locked keystore in the send methods and `signmessage` |
| -22 | `Deserialization` | undecodable transaction, script or [PCZT](../glossary.md#partially-created-zcash-transaction) |
| -25 | `Verify` | failure of a PCZT step: combine, prove, finalize, sign or extract |
| -28 | `InWarmup` | "Wallet sync required": no chain height or no wallet summary yet |

The remaining variants (-6, -9, -12, -16, -17, -23, -24, -26, -27, -29, -30)
are defined but not used. Codes outside `LegacyCode`:

| Condition | JSON-RPC code | HTTP status for `bitcoind`/`lightwalletd` callers |
|---|---|---|
| Parameter missing in the array form | -32602, `data` "No more params" | 500 |
| Method not found (also `stop` off regtest) | -32601 | 404 |
| Invalid request | -32600 | 400 |
| Database pool failure in `wallet_handle` | -32603 | 500 |
| Any `LegacyCode` | its value | 500 |
| Missing or wrong credentials (checked first, whatever the body size) | no JSON body | 401, every caller |
| Body over 10 MiB / unreadable, in the shim | no JSON body | 413 / 400, every caller |
| Body empty, or not starting with `{` or `[` | -32700 | 400 from `jsonrpsee` |
| Unsupported `POST` media type / HTTP method | no JSON body | 415 / 405 from `jsonrpsee` |
| All 100 request permits in use | no JSON body | 429 from `jsonrpsee` |
| `rpc.timeout` elapsed | no JSON-RPC response | none written by Zallet |

Source: [`zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/rpc_call_compatibility.rs#L42);
[`zallet-core/src/components/json_rpc/server/http_request_compatibility.rs` § `response_from_json_rpc_2`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/server/http_request_compatibility.rs#L166);
[`jsonrpsee-server 0.24.11` `src/transport/http.rs` § `too_many_requests`](https://docs.rs/crate/jsonrpsee-server/0.24.11/source/src/transport/http.rs#L187).
The [method status page](../../zcashd/rpc_status.md) and
[JSON-RPC methods compared with zcashd](../zcashd-gap/rpc.md) cover the
caller's view.

## The sync gate

`RpcImpl::ensure_synced` calls `SyncStatusReader::ensure_available`, which
reads the [sync status](../glossary.md#sync-status) published by the
[sync engine](../glossary.md#sync-engine):

| Status | Result |
|---|---|
| `Synced` | the handler runs |
| `CatchingUp { fully_synced, tip }` | -10 "Wallet is still catching up (N blocks behind the chain tip) ..." |
| `Recovering { rolled_back_to }` | -2 "Wallet is recovering from a [chain reorganization](../glossary.md#reorganization) ..." |

Source: [`zallet-core/src/components/sync/status.rs` § `SyncStatusReader::ensure_available`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L131);
[`zallet-core/src/components/json_rpc/methods.rs` § `ensure_synced`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1047).

A detected divergence yields `Recovering` whatever the distance to the tip.
Otherwise the status is `Synced` only when [steady-state sync](../glossary.md#steady-state-sync) has reached the tip at
least once and the [fully scanned height](../glossary.md#fully-scanned-height) is known and trails the
tip by at most the [lock threshold](../glossary.md#lock-threshold) (`sync.lock_threshold`,
default 100)
[`zallet-core/src/components/sync/status.rs` § `status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/sync/status.rs#L59). The gate is a check at entry only; nothing holds the status for
the rest of the handler. Nine handlers are gated: `z_getbalances`,
`z_getbalanceforaccount`, `z_gettotalbalance`, `z_listunspent`,
`z_getnotescount`, `z_sendmany`, `z_shieldcoinbase`, `pczt_create` and
`pczt_extract`. `z_sendfromaccount` is not gated, and no `Rpc` method is.
`getwalletstatus` bypasses the gate, so it remains callable while catching up
or recovering; when its reads succeed, its `locked` field is true for any
status other than `Synced`. It still fails with -28 if the chain snapshot or
tip cannot be read, -20 on a database read error, and -32603 if no pooled
connection can be acquired
[`zallet-core/src/components/json_rpc/methods/get_wallet_status.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L96). [The sync engine](sync-engine.md) describes how the status is
derived.

## Asynchronous operations

`z_sendmany` and `z_shieldcoinbase` return an operation ID of the form
`opid-<UUID v4>`. Decoding an ID without the prefix or with an invalid UUID
fails with -8. `OperationId::try_from` produces the text "Invalid operation
ID", but the parameter decoder wraps it and the error rewriter makes the
formatted decoder data the final message, so only the code is stable. A valid
ID is kept as the original string, so a caller matches IDs by the exact string
the server returned
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationId`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L24).

What runs before the ID is returned, in the request: the sync gate;
`OperationQueue::check_capacity`; the method's `call`, which parses the
request, resolves the account, selects inputs, builds the
[transaction proposal](../glossary.md#transaction-proposal), applies every proposal check
and decrypts the seed; then `OperationQueue::insert`, which spawns the task.
A failure in any of these is an RPC error and no operation exists. What runs in
the operation: taking a proving slot, building, proving and storing the
transactions, verifying their [transparent outputs](../glossary.md#unspent-transaction-output), and
`broadcast_transactions`
[`zallet-core/src/components/json_rpc/methods.rs` § `z_send_many`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1424).
`z_shieldcoinbase` also returns its preview (`remainingUTXOs`,
`remainingValue`, `shieldingUTXOs`, `shieldingValue`) with the ID, after the
insertion succeeds
[`zallet-core/src/components/json_rpc/methods.rs` § `z_shieldcoinbase`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1471).
All three send methods end in `broadcast_transactions`. With
`external.broadcast` false (default true) it submits nothing and returns the
recorded [transaction IDs](../glossary.md#transaction-id) with `broadcast: false`; the wallet has still stored
the transactions and counts their inputs as spent. Otherwise it submits the
transactions one at a time and returns the first submission error, so earlier
transactions of the same send may already have been submitted
[`zallet-core/src/components/json_rpc/payments.rs` § `broadcast_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/payments.rs#L1661).

`z_sendfromaccount` has no operation ID: it runs proving, signing, extraction
with storage, output verification and submission inside the request, bounded
by `rpc.timeout`. The following is derived from source. A timeout during
proving can leave the proving worker running. A timeout during extraction can
leave the transaction recorded, with its inputs counted as spent, and no
submission by this call. A timeout during submission can hide a submission
that succeeded. The timeout alone therefore does not tell the caller whether
to retry
[`zallet-core/src/components/json_rpc/methods/z_send_from_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L53);
[`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `extract_and_store_transaction_from_pczt`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L117).

Selecting, reserving and recording inputs are distinct. The proposal builder
requests no input lock, `pczt_create` included, so returning a proposal or a
PCZT reserves nothing. `pczt_extract` records the transaction, and so marks
its inputs as spent, only for a PCZT that carries the wallet's proposal
metadata; it extracts an external PCZT without storing it
[`zallet-core/src/components/json_rpc/methods/pczt_extract.rs` § `wallet_created`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_extract.rs#L98).

[Transaction construction](transaction-construction.md) details both phases,
and [end-to-end traces](end-to-end-traces.md) follows one payment through
them.

![State machine: an operation enters Ready on insertion, moves to Executing when its task starts, and ends in Success or Failed; Cancelled is defined but unreachable; finished operations leave the queue when collected or evicted.](../diagrams/a9-async-operation.svg)

*Figure A9-2. The states of one operation and the guards on each transition,
with the string each state reports. Omits: the fields of `OperationStatus` and
the queue-wide eviction order.*

| State | Reported as | Entered when | Source |
|---|---|---|---|
| `Ready` | `"queued"` | `AsyncOperation::new`, called by `insert` | [`asyncop.rs` § `AsyncOperation::new`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L115) |
| `Executing` | `"executing"` | the spawned task starts and the state is not `Cancelled` | same |
| `Success` | `"success"` | the future returns `Ok` and its value serialises to JSON | same |
| `Failed` | `"failed"` | the future returns `Err`, serialisation fails, or the future panics; the panic is caught and recorded as -1 | same |
| `Cancelled` | `"cancelled"` | never: no code assigns it, and no cancel method exists | [`asyncop.rs` § `OperationState`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L59) |

Retention. `OperationQueue` is a `RwLock<Vec<AsyncOperation>>` with a limit
(`rpc.async_operation_limit`, default 1000). A finished operation stays in the
queue until `z_getoperationresult` removes it, or until `insert` evicts it:
when the queue is full, `insert` removes the oldest finished operations to
free one slot, and fails with -7 "Too many pending asynchronous operations;
collect finished operations with z_getoperationresult" if none is evictable.
The finished set is sampled before the write lock is taken, so an operation
that finishes in between does not count for that insertion. The task is spawned only after a slot is guaranteed.
`check_capacity` is an advisory pre-check that callers make before the
expensive work. A limit of 0 rejects every insertion
[`zallet-core/src/components/json_rpc/asyncop.rs` § `OperationQueue::insert`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L276);
[`zallet-core/src/components/json_rpc/asyncop.rs` § `check_capacity`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L317).

Lookup. `z_getoperationstatus` returns the status of each operation in
insertion order and leaves it in the queue; an empty list means all.
`z_getoperationresult` removes and returns the finished operations that match,
under the write lock, so two concurrent calls cannot collect the same result.
The removal happens before the response is serialized and delivered: if the
reply is lost, a retry finds nothing for those IDs. `z_getoperationstatus` is
the non-destructive lookup. Every authenticated client reaches the same queue,
filtered by ID only, so any of them can read or collect any operation and its
stored context
[`zallet-core/src/components/json_rpc/methods/get_operation.rs` § `result`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_operation.rs#L38).
`z_listoperationids` filters by state string; an unknown string matches
nothing
[`zallet-core/src/components/json_rpc/asyncop.rs` § `collect_finished`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/asyncop.rs#L336).
The stored context omits some parameters: `z_sendmany` records
`fromaddress`, `amounts` and `minconf`, and `z_shieldcoinbase` records
`fromaddress`, `toaddress` and `limit`
[`zallet-core/src/components/json_rpc/methods/z_send_many.rs` § `ContextInfo`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_many.rs#L226).

Restart. The queue exists only in the memory of `WalletRpcImpl`. The
following is derived from source. After a restart every earlier operation ID
is unknown, and `z_getoperationstatus` or `z_getoperationresult` for it
returns an empty array, not an error. The spawned task is not joined at
shutdown, so an operation interrupted by shutdown leaves no record in the
queue. What it had already committed to the database, and what the node had
already accepted, remain; [end-to-end traces](end-to-end-traces.md) lists
those states per failure point.

## How read handlers obtain their data

All balance methods read one snapshot from `get_wallet_summary` of
[`zcash_client_sqlite`](../references.md#zcash_client_sqlite), under a
[confirmations policy](../glossary.md#confirmations-policy) built from `minconf`
[`zcash_client_sqlite 0.24.0` `src/wallet.rs` § `get_wallet_summary`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet.rs#L3349).
[Data model](data-model.md) describes the query side, the views and the
spendability rules.

| Method | Data source | Mapping |
|---|---|---|
| `z_getbalances` | `get_wallet_summary`; `minconf` omitted: `new_symmetrical(1, false)`; `minconf = 0`: `new_symmetrical(1, true)` | per pool: `spendable` = spendable value; `pending` = [change pending confirmation](../glossary.md#pending-balance) + value pending spendability; `dust` = [uneconomic value](../glossary.md#uneconomic-value). `total.dust` is the account's uneconomic value, counted once, [post-quantum](../glossary.md#post-quantum-receiver) transparent value included. `transparent` covers the legacy regular and [coinbase](../glossary.md#coinbase-transaction) buckets only. Immature coinbase value appears under `transparent.coinbase.pending` unless it is uneconomic or locked, which take precedence |
| `z_getbalanceforaccount` | `get_wallet_summary`; `minconf` omitted or 0: `new_symmetrical(1, true)` | [spendable balance](../glossary.md#spendable-balance) only, per pool; zero pools omitted |
| `z_gettotalbalance` | `get_wallet_summary`, policy as `z_getbalances` | `transparent` and `private` are `Balance::total()`, which includes pending and locked value and excludes uneconomic value; `transparent` sums the legacy regular and coinbase buckets and excludes the separate post-quantum transparent bucket |
| `z_listunspent` | per transparent [receiver](../glossary.md#receiver), `get_spendable_transparent_outputs` twice (non-coinbase, coinbase) with `SpendPurpose::Shielding`; per account, one `select_unspent_notes` call over the three [shielded pools](../glossary.md#shielded-pool); all with `LockFilter::Unfiltered` | [confirmations](../glossary.md#confirmation) = [target height](../glossary.md#target-height) minus mined height, saturating at 0; 0 for an unmined output. The transparent query excludes immature coinbase outputs, and an output whose transaction index is unknown is classed as non-coinbase, so `blockstomaturity` is 0 on every returned coinbase output and absent on the others. With no `as_of_height` and no known wallet height the result is empty |
| `z_getnotescount` | `get_account_metadata` | per pool, notes of accounts with a [UFVK](../glossary.md#unified-full-viewing-key) that have positive value, a mined receiving transaction, and are unspent as of the target derived from `minconf` and `as_of_height`, locked notes included. The target enters only the spentness test, so a counted note's transaction need not have `minconf` confirmations. `sprout` always 0 |
| `z_listtransactions` | SQL over `v_transactions` and `v_tx_outputs` in one read transaction | one row per account and transaction |
| `z_viewtransaction` | `get_transaction`, viewing keys, the chain view, SQL over `*_received_notes`, `sent_notes`, `v_transactions` | transparent outputs enumerated from `vout` and annotated with script and wallet metadata; shielded outputs by [trial decryption](../glossary.md#trial-decryption), else recovery with an outgoing viewing key |
| `getrawtransaction` | the [chain view](../glossary.md#chain-view), not the wallet | a transaction of the [best chain](../glossary.md#best-chain), a side chain or the [mempool](../glossary.md#mempool); with `blockhash`, only one mined in that block (else -5). Hex by default; the verbose object adds block fields |
| `z_listaccounts`, `z_getaccount`, `listaddresses` | account and address metadata of the wallet database | `listaddresses` emits the sources `imported_watchonly` and `mnemonic_seed` only |
| `getwalletstatus` | chain view tip; `chain_height`, `block_metadata`, `block_fully_scanned`, `suggest_scan_ranges`, `get_wallet_summary` | `locked` = status is not `Synced` |

Source: [`methods/get_balances.rs` § `balance_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L230);
[`methods/z_get_balance_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs#L76);
[`methods/z_get_total_balance.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L37);
[`methods/list_unspent.rs` § `get_spendable_transparent_outputs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L252);
[`methods/list_transactions.rs` § `query_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L232);
[`methods/get_wallet_status.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_status.rs#L96);
[`methods/list_unspent.rs` § `SpendPurpose::Shielding`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L259);
[`zcash_client_sqlite 0.24.0` `src/wallet/common.rs` § `unspent_notes_meta`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/common.rs#L1154);
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `add_value`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3106).

Zallet never reports the locked bucket: `Balance.locked` is always omitted.
The field's TODO cites librustzcash issue 2161, but the pinned
`zcash_client_backend` 0.26.0 already exposes `Balance::locked_value`. Locked
value therefore appears in no field of `z_getbalances` or
`z_getbalanceforaccount`, while `z_gettotalbalance` includes it, for the
buckets it sums, through `total()`
[`methods/get_balances.rs` § `opt_balance_from`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L260);
[`zcash_client_backend 0.26.0` `src/data_api.rs` § `locked_value`](https://docs.rs/crate/zcash_client_backend/0.26.0/source/src/data_api.rs#L283).

The different `minconf` defaults of `z_getbalances` (`new_symmetrical(1, false)`)
and `z_getbalanceforaccount` (`new_symmetrical(1, true)`) give the same
transparent spendability: the wallet summary computes it for
`SpendPurpose::Payment`, to which the zero-confirmation [shielding](../glossary.md#shielding) allowance
does not apply. `z_listunspent` differs, because its transparent query uses
`SpendPurpose::Shielding`
[`zcash_client_sqlite 0.24.0` `src/wallet/transparent.rs` § `SpendPurpose::Payment`](https://docs.rs/crate/zcash_client_sqlite/0.24.0/source/src/wallet/transparent.rs#L3232).

## Semantics that differ from what a caller might assume

Each item is derived from source at the baseline unless a test is cited.
[JSON-RPC altered semantics](../../zcashd/json_rpc.md) is the operator-facing
list.

| Method | Behaviour | Source |
|---|---|---|
| `getwalletinfo` | `walletversion`, `balance`, `unconfirmed_balance`, `immature_balance`, `shielded_balance`, `shielded_unconfirmed_balance`, `txcount`, `keypoololdest` and `keypoolsize` are fixed zero placeholders; every call logs a warning (issue 620) | [`get_wallet_info.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_wallet_info.rs#L77) |
| `z_getbalances` | `legacy_transparent` and `legacy_transparent_watchonly` are always omitted (issue 384); `transparent_watchonly` is always empty, and so omitted from the response; `minconf = 0` is approximated by the smallest policy | [`get_balances.rs` § `account_balance_response`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_balances.rs#L194) |
| `z_getbalanceforaccount` | an omitted `minconf` builds the zero-confirmation shielding policy, unlike `z_getbalances`, with the same transparent spendability (see above); `minimum_confirmations` echoes 1 when `minconf` is omitted and 0 when it is 0 | [`z_get_balance_for_account.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_balance_for_account.rs#L76) |
| `z_gettotalbalance` | `include_watchonly` must be `true`; omitted or `false`, although documented with default `false`, is -1; with no wallet summary the result is zeros, not -28 | [`z_get_total_balance.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_get_total_balance.rs#L37) |
| `z_listunspent` | `include_watchonly` is ignored and [view-only accounts](../glossary.md#view-only-account) are always included; the `addresses` filter is not applied to transparent outputs; a [shielded note](../glossary.md#shielded-note) must match every listed address, by exact receiver, whereas the rustdoc promises account-wide matching | [`list_unspent.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_unspent.rs#L159) |
| `z_listtransactions` | `start_height` has no default, although the rustdoc says it defaults to the birthday; outputs are not filtered by account; the rustdoc marks the method experimental | [`list_transactions.rs` § `query_transactions`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_transactions.rs#L232) |
| `z_viewtransaction` | an unmined transaction always has `confirmations = -1` (issue 237); when the keystore is locked the legacy outgoing viewing keys are skipped silently | [`view_transaction.rs` § `confirmations`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/view_transaction.rs#L1129) |
| `getrawtransaction` | reads the node, not the wallet; the hex form is the default; in verbose mode `height` and `confirmations` are present when the node reports a mined height (`height` also requires it to fit in `i32`). The [Zebra](../glossary.md#zebra) backend returns a side-chain transaction with a block hash and no mined height; with a matching `blockhash`, the handler then reaches an `expect` that panics | [`get_raw_transaction.rs` § `mined_height`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_raw_transaction.rs#L599); [`backends/zebra/src/chain.rs` § `side_chain_transaction`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/backends/zebra/src/chain.rs#L539) |
| `decoderawtransaction` | passes the [branch ID](../glossary.md#consensus-branch-id) of [NU6](../glossary.md#network-upgrade) as context; it applies only to [transaction versions](../glossary.md#transaction-version) that do not encode a branch ID, since V5 and later take it from the wire | [`decode_raw_transaction.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/decode_raw_transaction.rs#L18); [`zcash_primitives 0.32.1` `src/transaction/mod.rs` § `try_consensus_branch_id`](https://docs.rs/crate/zcash_primitives/0.32.1/source/src/transaction/mod.rs#L2639) |
| `z_recoveraccounts` | each account is imported in its own database transaction and `reload_keys` runs only after all succeed; a failure partway leaves the earlier accounts imported and skips the reload, and retrying the same list meets the existing accounts | [`recover_accounts.rs` § `import_account_hd`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/recover_accounts.rs#L126) |
| `z_getnewaccount` | `account` is never returned | [`get_new_account.rs` § `Account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/get_new_account.rs#L194) |
| `z_importkey`, `z_importviewingkey` | `rescan = "yes"` for a key already present does not rescan; `z_importviewingkey` does not ask the sync engine to reload keys | [`import_key.rs` § `rescan`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_key.rs#L162); [`import_viewing_key.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/import_viewing_key.rs#L80) |
| `z_importaddress` | `rescan` defaults to true; with it, `rewind_to_chain_state` rewinds the scan state of the whole wallet, not only the imported account. The key or script is registered before the chain state is read and the rewind runs, so a rescan error returns an error with the address already registered | [`z_import_address.rs` § `rewind_to_chain_state`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_import_address.rs#L99) |
| `listaddresses` | of the five sources its rustdoc lists, only `imported_watchonly` and `mnemonic_seed` are produced; for a legacy Sapling child account a `unified` group has `legacy_address_index` in place of `account`, and the `zip32KeyPath` of a `sapling` group, present only when the account has a bare [Sapling address](../glossary.md#shielded-payment-address), ends in the child index | [`list_addresses.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_addresses.rs#L157) |
| `z_listaccounts` | `account` duplicates `zip32_account_index`; both are omitted, and `legacy_address_index` is present, for a legacy Sapling child account, in every build; `z_getaccount` reports the same, without `account` | [`list_accounts.rs` § `account_details`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/list_accounts.rs#L120) |
| `z_getaddressforaccount`, `z_getbalanceforaccount`, `z_sendfromaccount` | an account number is resolved from the recorded derivations: accounts without a derivation, accounts whose [seed fingerprint](../glossary.md#seed-fingerprint) is that of a stored [legacy seed](../glossary.md#legacy-seed) and legacy Sapling child accounts are skipped and need the UUID; a number is refused with -4 when the remaining accounts, the one at the reserved index `0x7FFFFFFF` included, have more than one seed fingerprint, or when none has that index | [`utils.rs` § `parse_account_parameter`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L307) |
| `z_sendmany`, `z_sendfromaccount`, `pczt_create`, `z_shieldcoinbase`, `signmessage`, `z_exportviewingkey` | a request that needs account-level key derivation is refused with -4 for a legacy Sapling child account, because its key is a child of the key the handler would derive; `z_exportviewingkey` with `ivk = true` or a [unified address](../glossary.md#unified-address), and `signmessage` with a standalone key, are not affected; `z_shieldcoinbase` first refuses, with -8, the UUID of an account without legacy transparent receivers, which a freshly migrated child account is | [`utils.rs` § `ensure_account_level_derivation`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/utils.rs#L292) |
| `z_getoperationstatus`, `z_getoperationresult` | `operationid` is documented as optional, but omitting `params` or sending `"params": []` fails with -32602 (`data` "No more params"), because the parameter is a `Vec` and the array decoder requires every non-`Option` parameter. All operations are requested with an empty list as the first argument: `"params": [[]]` or `"params": {"operationid": []}`. The CLI test `supports_optional_parameters_and_vecs` accepts zero parameters client-side | [`methods.rs` § `get_operation_status`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L409); [`commands/rpc_cli.rs` § `supports_optional_parameters_and_vecs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L530) |
| `validateaddress` | [transparent address](../glossary.md#transparent-address) only; no `ismine` or other wallet fields | [`validate_address.rs` § `call`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/validate_address.rs#L40) |
| `z_sendfromaccount` | not sync-gated; runs to submission inside the request, bounded by `rpc.timeout`, with no operation ID; a timeout can leave the transaction recorded or submitted (see [Asynchronous operations](#asynchronous-operations)) | [`methods.rs` § `z_send_from_account`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods.rs#L1450) |
| `pczt_prove`, `z_sendfromaccount` | a PCZT from `pczt_create` carries no [Sapling](../glossary.md#sapling-pool) [proof generation key](../glossary.md#proof-generation-key) for a real Sapling spend, and `pczt_prove` adds none, so proving a transaction that spends a Sapling note fails with -25 (`MissingProofGenerationKey`); `z_sendfromaccount` builds and proves the same PCZT, so a send that selects a Sapling note fails the same way, unless the account has already been refused for its derivation (-4, -5) or its seed (-20). Sapling outputs alone, and `z_sendmany`, which proves with the spending key, are not affected. Derived from source, not executed | [`z_send_from_account.rs` § `pczt_prove`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/z_send_from_account.rs#L137); [`pczt_prove.rs` § `create_sapling_proofs`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/components/json_rpc/methods/pczt_prove.rs#L87); [`sapling-crypto 0.10.0` `src/pczt/prover.rs` § `MissingProofGenerationKey`](https://docs.rs/crate/sapling-crypto/0.10.0/source/src/pczt/prover.rs#L33); [Transaction construction](transaction-construction.md#the-pczt_-methods) |

## Generated artefacts

`zallet-core/build.rs` writes up to three files to `OUT_DIR`, each from its
own generator, which parses `methods.rs` with `syn` when its build condition
holds (table below); a merchant terminal build without `rpc-cli` generates
none. The script re-runs when `build.rs`, `src/cli.rs`, `src/i18n.rs`,
`methods.rs` or a translation file `i18n/*/zallet.ftl` change
[`zallet-core/build.rs` § `main`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L34).

![Activity diagram: during cargo build, build.rs generates rpc_cli_params.rs when the rpc-cli feature is on, and rpc_openrpc.rs and rpc_methods.md unless the build is merchant_terminal, each generator parsing methods.rs itself; the crate includes the OpenRPC table in wallet builds and the CLI table with rpc-cli; separately, two wallet-build tests compare the generated reference with the book.](../diagrams/a9-doc-generation.svg)

*Figure A9-3. How the three generated artefacts are produced, consumed and
pinned. Omits: shell completions, manual pages and `shadow.rs`, which
`build.rs` also writes.*

| Artefact | Generator | Condition | Content | Consumer | Pinned by |
|---|---|---|---|---|---|
| `rpc_methods.md` | `generate_rpc_book_reference` | not `merchant_terminal` | one heading per method of both traits, sorted, with the rustdoc; `WalletRpc` methods marked "Only available in wallet builds of Zallet" | checked-in copy `book/src/rpc/methods.md`, included by the [method reference](../../rpc/README.md) | `book_rpc_reference_is_current`; `book_rpc_status_page_matches_registry` |
| `rpc_openrpc.rs` | `generate_rpc_openrpc` | not `merchant_terminal` | `phf` map `METHODS` of `RpcMethod { description, params, result, deprecated }` | `rpc.discover` (OpenRPC 1.3.2 document) and `help` | none directly |
| `rpc_cli_params.rs` | `generate_rpc_cli_params` | feature `rpc-cli` | `phf` map of parameter name, required flag and conversion per method; `WalletRpc` methods unless `merchant_terminal` | `zallet rpc` | unit tests in `methods/rpc_cli.rs` |

Source: [`zallet-core/build.rs` § `generate_rpc_book_reference`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L175);
[`zallet-core/build.rs` § `generate_rpc_openrpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L495);
[`zallet-core/build.rs` § `generate_rpc_cli_params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L478);
[`zallet-core/tests/book_rpc_reference.rs` § `book_rpc_reference_is_current`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_reference.rs#L16);
[`zallet-core/tests/book_rpc_status.rs` § `book_rpc_status_page_matches_registry`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/tests/book_rpc_status.rs#L48).

The generated reference and the [OpenRPC](../glossary.md#openrpc) document describe the
wallet build, with both traits, whatever the features: `build.rs` reads the
source text, so `z_importaddress` appears even when its feature is off, and
`stop` appears on every network. In the merchant terminal build neither is
generated, and `help` and `rpc.discover` do not exist (a TODO in `build.rs`).

`parse_rpc_method` takes the handler module from the first path segment of the
return type (`get_balances::Response` gives `get_balances`). It recognises the
types syntactically: a bare `Option<T>` is optional, and every other type is
required, except a type whose first path segment is `Vec`,
whose requiredness it reads from a `PARAM_<NAME>_REQUIRED` constant in the
module; it maps `age::secrecy::SecretString` to `String` for the schema. The
generated code names parameter types textually, so `openrpc.rs` imports
`AmountParameter`, `OperationId` and `recover_accounts` to make those names
resolve
[`zallet-core/build.rs` § `parse_rpc_method`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L325).

`book_rpc_reference_is_current` (wallet build) compares the generated
reference with `book/src/rpc/methods.md`, ignoring line-ending differences;
with `ZALLET_BLESS` set it first overwrites the book copy.
`book_rpc_status_page_matches_registry` (wallet build) checks that the
hand-written [method status page](../../zcashd/rpc_status.md) marks every
registered method as implemented and no other, and lists every registered
method somewhere: as a table row, or as a backticked name anywhere in the
section "Methods Zallet adds". It does not check whether a method sits in a
row or in a bullet. "Registered" there means "declared with `#[method]`", so
`z_importaddress` without its feature and `stop` off regtest count as
registered.

## The `rpc` client command

`zallet rpc [--timeout SECS] <command> [params...]` (feature `rpc-cli`) calls a
running Zallet. `RpcCliCmd::run` does, in order:

1. Convert the parameters. For a method in the generated table it checks the
   arity and converts each parameter (`String`, `NullableString` or JSON);
   `@PATH` reads the first line of a file and `@-` reads standard input,
   without echo on a terminal, always as a JSON string. A method unknown to
   the binary gets JSON parsing and no arity check. An invalid JSON parameter
   is reported by position and name, never by content; an arity error names
   the command and the counts, a file-read error names the source, and server
   errors are printed as received.
2. Answer `help` locally from the static metadata (wallet build).
3. Choose the client timeout: default `DEFAULT_HTTP_CLIENT_TIMEOUT` = 900 s;
   `0` means unlimited.
4. Choose credentials: the first `[[rpc.auth]]` entry with a bare `password`,
   else the cookie file. An entry with only a `pwhash` cannot be used. If the
   cookie cannot be read, a warning is logged and the request is sent without
   credentials.
5. Connect to `http://<bind>` (error if `rpc.bind` is empty), send the
   parameters as an array (with no parameters, `params` is omitted), and print a string result as is and any other
   result as pretty JSON.

Source: [`zallet-core/src/commands/rpc_cli.rs` § `run`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L49);
[`zallet-core/src/commands/rpc_cli.rs` § `convert_params`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L172);
[`zallet-core/src/commands/rpc_cli.rs` § `read_indirect_param`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/src/commands/rpc_cli.rs#L218).
The operator page is [the `rpc` command](../../cli/rpc.md);
[commands and configuration](cli-and-config.md) places it among the other
commands.

## Adding a method

The key words "MUST" and "MUST NOT" in this procedure are to be interpreted as
described in [BCP 14](../references.md#bcp-14) when, and only when, they appear
in all capitals. Each is used only where the repository states the rule.

1. Create `zallet-core/src/components/json_rpc/methods/<module>.rs`. The
   generated code references, and the crate does not compile without:
   `pub(crate) type Response = RpcResult<ResultType>`; a `ResultType`
   implementing `Serialize`, `Documented` and `JsonSchema` (derived, or
   through a type alias; its rustdoc becomes the OpenRPC result description);
   one `pub(super) const PARAM_<NAME>_DESC: &str` per parameter; and a
   `PARAM_<NAME>_REQUIRED: bool` for each `Vec` parameter. The handler
   function is a convention, not a generated reference: most modules name it
   `call`, the operation lookups use `status` and `result`
   [`zallet-core/build.rs` § `generate_rpc_openrpc`](https://github.com/zcash/zallet/blob/60175376b95cbab0cb833b6d3258b236aba390c8/zallet-core/build.rs#L495).
2. Declare the module in `methods.rs`, under `#[cfg(zallet_build = "wallet")]`
   if it needs state that only the wallet build has, such as the keystore or
   the operation queue; the merchant terminal build also has a wallet
   database.
3. Declare the method in `Rpc` (every build) or `WalletRpc` (wallet build) with
   `#[method(name = "...")]`, a rustdoc that serves as help text, OpenRPC
   description and book entry, and the return type written
   `<module>::Response`.
4. Give every parameter type a `JsonSchema` implementation, and import into
   `methods/openrpc.rs` any type name that the generated code cannot resolve.
5. Implement the method in `impl RpcServer for RpcImpl` or
   `impl WalletRpcServer for WalletRpcImpl`, choosing the trait by the builds
   that must offer the method and the components it needs. Decide the sync
   gate explicitly: the nine gated methods call `self.general.ensure_synced()`
   first, while `z_sendfromaccount` does not. An asynchronous method calls
   `check_capacity` before its expensive work and builds its response from the
   ID that `insert` returns (`z_shieldcoinbase` adds a preview). The handler MUST NOT hold a pooled `DbHandle` while acquiring
   another or calling a keystore method that takes its own connection.
6. If the handler answers only on regtest, the method MUST be listed in
   `REGTEST_ONLY_METHODS`, as the comment on that constant requires.
7. Regenerate the book copy:
   `ZALLET_BLESS=1 cargo test -p zallet-core --test book_rpc_reference`.
8. Add the method to `book/src/zcashd/rpc_status.md`: by convention a table
   row for a `zcashd` method, or a bullet under "Methods Zallet adds".
   `book_rpc_status_page_matches_registry` fails if the method appears in
   neither place; it does not enforce the row or bullet choice.
9. If its semantics differ from `zcashd`, add an entry to
   `book/src/zcashd/json_rpc.md`.
10. Add an entry to the root `CHANGELOG.md`. `AGENTS.md` makes an entry
    required for any new method or change of request or response shape, and
    the entry MUST be part of the same commit as the change.
11. Add unit tests for parameter parsing, error mapping and response shape,
    the scope that `AGENTS.md` assigns to this repository; if the handler mixes
    keystore and database access and is reachable without a chain or funds,
    add it to the one-connection tests in `methods/tests.rs`. Tests that need a
    chain or funds belong in the
    [integration tests](../references.md#integration-tests). A change to a
    multi-statement database write MUST come with a unit test that returns an
    error from inside the transaction and asserts that none of the writes
    persisted, as `AGENTS.md` requires.

[Working on Zallet](../working-on-zallet.md) covers the build, test and
contribution rules in general.

## Open questions

- Whether `z_sendfromaccount` routinely exceeds the default 30 s timeout was
  not established: the source shows what a timeout can leave behind, but not
  how long proving, extraction and submission take across hardware,
  transaction shapes, proving-cache states and node latency.

## References

- [JSON-RPC](../references.md#json-rpc)
- [`jsonrpsee`](../references.md#jsonrpsee)
- [`zcash_client_sqlite`](../references.md#zcash_client_sqlite)
- [`zcash_client_backend`](../references.md#zcash_client_backend)
- [`zcashd`](../references.md#zcashd)
- [UML](../references.md#uml)
- [PlantUML](../references.md#plantuml)
- [BCP 14](../references.md#bcp-14)
