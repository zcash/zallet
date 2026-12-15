//! `rpc` subcommand

use std::fmt;
use std::time::Duration;

use abscissa_core::Runnable;
use age::secrecy::zeroize::Zeroizing;
use base64ct::{Base64, Encoding};
use hyper::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use jsonrpsee::core::{client::ClientT, params::ArrayParams};
use jsonrpsee_http_client::HttpClientBuilder;
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use tracing::warn;

use crate::{
    cli::RpcCliCmd,
    commands::AsyncRunnable,
    components::json_rpc::{methods::rpc_cli, server::cookie},
    error::Error,
    fl,
    prelude::*,
};

const DEFAULT_HTTP_CLIENT_TIMEOUT: u64 = 900;

macro_rules! wfl {
    ($f:ident, $message_id:literal) => {
        write!($f, "{}", $crate::fl!($message_id))
    };

    ($f:ident, $message_id:literal, $($args:expr),* $(,)?) => {
        write!($f, "{}", $crate::fl!($message_id, $($args), *))
    };
}

#[allow(unused_macros)]
macro_rules! wlnfl {
    ($f:ident, $message_id:literal) => {
        writeln!($f, "{}", $crate::fl!($message_id))
    };

    ($f:ident, $message_id:literal, $($args:expr),* $(,)?) => {
        writeln!($f, "{}", $crate::fl!($message_id, $($args), *))
    };
}

impl AsyncRunnable for RpcCliCmd {
    async fn run(&self) -> Result<(), Error> {
        let converted_params = convert_params(&self.command, &self.params)?;
        let config = APP.config();

        // `help` is generated from static method metadata, so answer it locally
        // instead of requiring a wallet with a running JSON-RPC server.
        #[cfg(zallet_build = "wallet")]
        if self.command == "help" {
            print!(
                "{}",
                crate::components::json_rpc::methods::help::text(
                    config.consensus.network,
                    help_command(&converted_params),
                )
            );
            return Ok(());
        }

        let timeout = Duration::from_secs(match self.timeout {
            Some(0) => u64::MAX,
            Some(timeout) => timeout,
            None => DEFAULT_HTTP_CLIENT_TIMEOUT,
        });

        // Find credentials: prefer configured password, fall back to cookie file.
        let credentials = config
            .rpc
            .auth
            .iter()
            .find_map(|auth| {
                auth.password
                    .as_ref()
                    .map(|pw| SecretString::new(format!("{}:{}", auth.user, pw.expose_secret())))
            })
            .or_else(|| {
                // Fall back to cookie-based auth.
                cookie::read_cookie(config.datadir())
                    .map_err(|err| {
                        warn!("{}", fl!("rpc-cookie-read-failed", error = err.to_string()));
                    })
                    .ok()
                    .map(SecretString::new)
            });

        // Build auth header if credentials are available.
        let mut headers = HeaderMap::new();
        if let Some(creds) = &credentials {
            let encoded = Base64::encode_string(creds.expose_secret().as_bytes());
            let mut value = HeaderValue::from_str(&format!("Basic {encoded}"))
                .map_err(|_| RpcCliError::FailedToConnect)?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }

        // Connect to the Zallet wallet.
        let client = match config.rpc.bind.as_slice() {
            &[] => Err(RpcCliError::WalletHasNoRpcServer),
            &[bind] => HttpClientBuilder::default()
                .request_timeout(timeout)
                .set_headers(headers.clone())
                .build(format!("http://{bind}"))
                .map_err(|_| RpcCliError::FailedToConnect),
            addrs => addrs
                .iter()
                .find_map(|bind| {
                    HttpClientBuilder::default()
                        .request_timeout(timeout)
                        .set_headers(headers.clone())
                        .build(format!("http://{bind}"))
                        .ok()
                })
                .ok_or(RpcCliError::FailedToConnect),
        }?;

        // Construct the request.
        let mut params = ArrayParams::new();
        for value in converted_params {
            params
                .insert(value)
                .expect("serde_json::Value always serializes");
        }

        // Make the request.
        let response: Value = client
            .request(&self.command, params)
            .await
            .map_err(|e| RpcCliError::RequestFailed(e.to_string()))?;

        // Print the response.
        match response {
            Value::String(s) => print!("{s}"),
            _ => serde_json::to_writer_pretty(std::io::stdout(), &response)
                .expect("response should be valid"),
        }

        Ok(())
    }
}

fn convert_direct_param(
    raw: &str,
    position: usize,
    parameter: Option<&rpc_cli::Parameter>,
) -> Result<Value, RpcCliError> {
    match parameter.map_or(rpc_cli::Conversion::Json, |parameter| {
        parameter.conversion()
    }) {
        rpc_cli::Conversion::String => Ok(Value::String(
            serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.to_owned()),
        )),
        rpc_cli::Conversion::NullableString if raw == "null" => Ok(Value::Null),
        rpc_cli::Conversion::NullableString => Ok(Value::String(
            serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.to_owned()),
        )),
        rpc_cli::Conversion::JsonOrString => match serde_json::from_str(raw) {
            Ok(value) => Ok(value),
            // Malformed JSON stays an error rather than silently becoming a string.
            Err(_) if starts_json_structure(raw) => Err(RpcCliError::InvalidJsonParameter {
                position,
                name: parameter.map(rpc_cli::Parameter::name),
            }),
            Err(_) => Ok(Value::String(raw.to_owned())),
        },
        rpc_cli::Conversion::Json => {
            serde_json::from_str(raw).map_err(|_| RpcCliError::InvalidJsonParameter {
                position,
                name: parameter.map(rpc_cli::Parameter::name),
            })
        }
    }
}

/// Returns whether `raw` opens a JSON string, array or object, so that a parse
/// failure is a malformed JSON value rather than a bare string.
fn starts_json_structure(raw: &str) -> bool {
    raw.trim_start().starts_with(['"', '[', '{'])
}

fn convert_params(command: &str, raw_params: &[String]) -> Result<Vec<Value>, RpcCliError> {
    let method = rpc_cli::get(command);
    if let Some(method) = method {
        let minimum = method.minimum_params();
        let maximum = method.maximum_params();
        let provided = raw_params.len();
        if !(minimum..=maximum).contains(&provided) {
            return Err(RpcCliError::WrongParameterCount {
                command: command.to_owned(),
                minimum,
                maximum,
                provided,
            });
        }
    }

    raw_params
        .iter()
        .enumerate()
        .map(|(index, raw)| match raw.strip_prefix('@') {
            Some(source) => read_indirect_param(source).map(Value::String),
            None => convert_direct_param(
                raw,
                index + 1,
                method.and_then(|method| method.params().get(index)),
            ),
        })
        .collect()
}

#[cfg(zallet_build = "wallet")]
fn help_command(params: &[Value]) -> Option<&str> {
    match params {
        [] | [Value::Null] => None,
        [Value::String(command)] => Some(command),
        _ => unreachable!("generated help metadata only yields a nullable string"),
    }
}

/// Reads the value of an `@PATH` parameter: the first line of `PATH`, without its line
/// terminator.
///
/// `-` means standard input, prompting without echo when it is a terminal. This exists so
/// that secret parameters (a `z_importkey` spending key, a `walletpassphrase` passphrase)
/// never have to appear in the process argument vector, where other local users can read
/// them from process listings and where the shell records them in its history.
fn read_indirect_param(source: &str) -> Result<String, RpcCliError> {
    use std::io::{BufRead, IsTerminal};

    let read_failed = |e: std::io::Error| RpcCliError::ParamReadFailed {
        source: source.to_string(),
        error: e.to_string(),
    };

    if source == "-" && std::io::stdin().is_terminal() {
        return rpassword::prompt_password(fl!("rpc-cli-param-prompt")).map_err(read_failed);
    }

    // The buffer holds the parameter in the clear, so zeroize it on drop.
    let mut buf = Zeroizing::new(Vec::new());
    if source == "-" {
        std::io::stdin()
            .lock()
            .read_until(b'\n', &mut buf)
            .map_err(read_failed)?;
    } else {
        let file = std::fs::File::open(source).map_err(read_failed)?;
        std::io::BufReader::new(file)
            .read_until(b'\n', &mut buf)
            .map_err(read_failed)?;
    }

    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }

    std::str::from_utf8(&buf)
        .map(|s| s.to_owned())
        .map_err(|e| RpcCliError::ParamReadFailed {
            source: source.to_string(),
            error: e.to_string(),
        })
}

impl Runnable for RpcCliCmd {
    fn run(&self) {
        self.run_on_runtime();
    }
}

/// Errors that can occur while running the `zallet rpc` client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RpcCliError {
    /// The wallet's JSON-RPC server could not be reached.
    FailedToConnect,
    /// A request parameter was not valid JSON.
    InvalidJsonParameter {
        /// The one-based position of the invalid parameter.
        position: usize,
        /// The generated parameter name, when the method is known to this binary.
        name: Option<&'static str>,
    },
    /// An `@PATH` request parameter could not be read.
    ParamReadFailed {
        /// The `PATH` the parameter was to be read from.
        source: String,
        /// Why reading it failed.
        error: String,
    },
    /// The JSON-RPC request failed.
    RequestFailed(String),
    /// The wallet is not running a JSON-RPC server.
    WalletHasNoRpcServer,
    /// A known RPC method received the wrong number of parameters.
    WrongParameterCount {
        /// The RPC method name.
        command: String,
        /// The minimum accepted number of positional parameters.
        minimum: usize,
        /// The maximum accepted number of positional parameters.
        maximum: usize,
        /// The number of positional parameters provided.
        provided: usize,
    },
}

impl fmt::Display for RpcCliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FailedToConnect => wfl!(f, "err-rpc-cli-conn-failed"),
            Self::InvalidJsonParameter {
                position,
                name: Some(name),
            } => {
                wfl!(
                    f,
                    "err-rpc-cli-invalid-named-param",
                    position = position.to_string(),
                    name = (*name).to_owned()
                )
            }
            Self::InvalidJsonParameter {
                position,
                name: None,
            } => {
                wfl!(
                    f,
                    "err-rpc-cli-invalid-param",
                    position = position.to_string()
                )
            }
            Self::ParamReadFailed { source, error } => {
                wfl!(
                    f,
                    "err-rpc-cli-param-read-failed",
                    path = source,
                    error = error
                )
            }
            Self::RequestFailed(e) => {
                wfl!(f, "err-rpc-cli-request-failed", error = e)
            }
            Self::WalletHasNoRpcServer => wfl!(f, "err-rpc-cli-no-server"),
            Self::WrongParameterCount {
                command,
                minimum,
                maximum,
                provided,
            } => {
                wfl!(
                    f,
                    "err-rpc-cli-wrong-param-count",
                    method = command.as_str().to_owned(),
                    minimum = minimum.to_string(),
                    maximum = maximum.to_string(),
                    provided = provided.to_string()
                )
            }
        }
    }
}

impl std::error::Error for RpcCliError {}

#[cfg(test)]
mod tests;
