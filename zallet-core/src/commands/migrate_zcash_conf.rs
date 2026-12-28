//! `migrate-zcash-conf` subcommand

use std::collections::{HashMap, HashSet};
use std::iter;
use std::path::PathBuf;

use abscissa_core::Runnable;
use secrecy::{ExposeSecret, SecretString};
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, BufReader},
};

use crate::{
    cli::MigrateZcashConfCmd,
    commands::{AsyncRunnable, overwrite_allowed, resolve_output_target, write_config_output},
    components::json_rpc::server::{authorization::PasswordHash, cookie},
    config::{RpcAuthSection, TxExpiryDelta, ZalletConfig},
    error::{Error, ErrorKind},
    fl,
    network::RegTestNuParam,
    prelude::*,
};

impl AsyncRunnable for MigrateZcashConfCmd {
    async fn run(&self) -> Result<(), Error> {
        let conf = if self.conf.is_relative() {
            if let Some(datadir) = self.zcashd_datadir.as_ref() {
                datadir.join(&self.conf)
            } else {
                zcashd_default_data_dir()
                    .ok_or(ErrorKind::Generic)?
                    .join(&self.conf)
            }
        } else {
            self.conf.to_path_buf()
        };

        let f = BufReader::new(
            File::open(&conf)
                .await
                .map_err(|e| ErrorKind::Generic.context(e))?,
        );
        let mut lines = f.lines();

        let actions = build_actions();
        let mut config = ZalletConfig::default();
        let mut rpc_credential = RpcCredential::default();
        let mut observed = HashSet::new();
        let mut related = HashMap::<String, String>::new();
        let mut warnings = vec![];

        while let Some(line) = lines
            .next_line()
            .await
            .map_err(|e| ErrorKind::Generic.context(e))?
        {
            // Parse the Boost.Program_options file format.
            let (option, value) = match split_zcashd_conf_line(&line) {
                Ok(Some(res)) => res,
                Ok(None) => continue,
                Err(()) => {
                    return Err(ErrorKind::Generic
                        .context(fl!(
                            "err-migrate-invalid-line",
                            line = line,
                            conf = conf.display().to_string(),
                        ))
                        .into());
                }
            };

            match actions.get(option) {
                Some(Action::MapTo { f, target }) => {
                    if let Some(prev) = target.and_then(|target| related.get(target)) {
                        return Err(ErrorKind::Generic
                            .context(fl!(
                                "err-migrate-multiple-related-zcashd-options",
                                option = option,
                                prev = prev,
                                conf = conf.display().to_string(),
                            ))
                            .into());
                    } else if observed.contains(option) {
                        return Err(ErrorKind::Generic
                            .context(fl!(
                                "err-migrate-duplicate-zcashd-option",
                                option = option,
                                conf = conf.display().to_string(),
                            ))
                            .into());
                    } else {
                        observed.insert(option.to_owned());
                        if let Some(target) = target {
                            related.insert(target.to_string(), option.to_owned());
                        }
                        f(&mut config, value)?
                    }
                }
                Some(Action::MapMulti(f)) => f(&mut config, value)?,
                Some(Action::CollectRpcCredential(f)) => {
                    if !observed.insert(option.to_owned()) {
                        return Err(ErrorKind::Generic
                            .context(fl!(
                                "err-migrate-duplicate-zcashd-option",
                                option = option,
                                conf = conf.display().to_string(),
                            ))
                            .into());
                    }
                    f(&mut rpc_credential, value);
                }
                Some(Action::Ignore) => (),
                Some(Action::Warn(f)) => {
                    if let Some(warning) = f(value) {
                        warnings.push(warning);
                    }
                }
                None => {
                    return Err(ErrorKind::Generic
                        .context(fl!("err-migrate-unknown-zcashd-option", option = option))
                        .into());
                }
            }
        }

        // Zallet refuses to start with the cookie username configured.
        let rpcauth_entries = config.rpc.auth.len();
        config
            .rpc
            .auth
            .retain(|auth| auth.user != cookie::COOKIE_USER);
        if config.rpc.auth.len() != rpcauth_entries {
            warnings.push(fl!(
                "migrate-warn-rpcauth-reserved",
                option = "rpcauth",
                user = cookie::COOKIE_USER,
            ));
        }

        match resolve_rpc_credential(rpc_credential, &config.rpc.auth) {
            RpcCredentialOutcome::Migrate(auth) => config.rpc.auth.push(auth),
            RpcCredentialOutcome::MigrateWithWarning(auth, warning) => {
                config.rpc.auth.push(auth);
                warnings.push(warning);
            }
            RpcCredentialOutcome::Warn(warning) => warnings.push(warning),
            RpcCredentialOutcome::Nothing => (),
        }

        // Inform the user of any warnings.
        if !warnings.is_empty() {
            eprintln!("{}", fl!("migrate-warnings"));
            eprintln!();
            for warning in warnings {
                eprintln!("{warning}");
                eprintln!();
            }

            // Warnings must be allowed by the user.
            if !self.allow_warnings {
                return Err(ErrorKind::Generic
                    .context(fl!("err-migrate-allow-warnings"))
                    .into());
            }
        }

        if !self.this_is_beta_code_and_you_will_need_to_redo_the_migration_later {
            return Err(ErrorKind::Generic.context(fl!("migrate-beta-code")).into());
        }

        // Serialize the config.
        let mut output = format!(
            r"# Zallet configuration file
# Migrated from {}

",
            conf.display(),
        );
        let config_toml =
            toml::Value::try_from(config).map_err(|e| ErrorKind::Generic.context(e))?;
        output +=
            &toml::to_string_pretty(&config_toml).map_err(|e| ErrorKind::Generic.context(e))?;

        // Write the Zallet config file. `--force` may overwrite only a target named
        // explicitly with `-o`; the inferred default path is the live config, which
        // is never overwritten (a re-run migration would discard any manual edits).
        let output_path = resolve_output_target(APP.config().datadir(), self.output.as_deref());
        if let Some(path) = output_path {
            write_config_output(
                &path,
                overwrite_allowed(self.force, self.output.is_some()),
                &output,
            )?;
            println!(
                "{}",
                fl!("migrate-config-written", conf = path.display().to_string())
            );
        } else {
            println!("{output}")
        }

        Ok(())
    }
}

impl Runnable for MigrateZcashConfCmd {
    fn run(&self) {
        self.run_on_runtime();
    }
}

pub(crate) fn zcashd_default_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use known_folders::{KnownFolder, get_known_folder_path};
        get_known_folder_path(KnownFolder::RoamingAppData).map(|base| base.join("Zcash"))
    }

    #[cfg(target_os = "macos")]
    {
        xdg::BaseDirectories::new()
            .get_data_home()
            .map(|data_home| data_home.join("Zcash"))
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        home::home_dir().map(|base| base.join(".zcash"))
    }
}

/// The `rpcuser` and `rpcpassword` options, which together form one Zallet
/// `[[rpc.auth]]` entry and so can only be migrated once both have been read.
#[derive(Default)]
struct RpcCredential {
    user: Option<String>,
    password: Option<SecretString>,
}

/// What to do with the `rpcuser` / `rpcpassword` credential of a `zcashd` config.
enum RpcCredentialOutcome {
    /// Adds the credential to the Zallet config.
    Migrate(RpcAuthSection),
    /// Adds the credential to the Zallet config, and warns the user about it.
    MigrateWithWarning(RpcAuthSection, String),
    /// Warns the user that the credential cannot be migrated.
    Warn(String),
    /// `zcashd` was not using a password credential.
    Nothing,
}

/// The characters `zcashd` trims from both ends of a `zcash.conf` option name and value
/// (the set used by the config file parser of Boost.Program_options).
const ZCASHD_CONF_WHITESPACE: [char; 4] = [' ', '\t', '\r', '\n'];

fn split_zcashd_conf_line(line: &str) -> Result<Option<(&str, &str)>, ()> {
    let content = line
        .split_once('#')
        .map_or(line, |(content, _)| content)
        .trim_matches(ZCASHD_CONF_WHITESPACE);
    if content.is_empty() {
        return Ok(None);
    }
    let (option, value) = content.split_once('=').ok_or(())?;
    Ok(Some((
        option.trim_matches(ZCASHD_CONF_WHITESPACE),
        value.trim_matches(ZCASHD_CONF_WHITESPACE),
    )))
}

/// Decides how the `rpcuser` / `rpcpassword` credential is migrated, given the
/// `rpcauth` entries that have already been migrated.
fn resolve_rpc_credential(
    credential: RpcCredential,
    migrated_auth: &[RpcAuthSection],
) -> RpcCredentialOutcome {
    // Without a password, `zcashd` ignores `rpcuser` and uses cookie authentication,
    // which is also Zallet's default.
    let password = credential
        .password
        .as_ref()
        .map(|password| password.expose_secret())
        .filter(|password| !password.is_empty());
    let Some(password) = password else {
        return RpcCredentialOutcome::Nothing;
    };
    // `zcashd` accepts a password without a username.
    let user = credential.user.clone().unwrap_or_default();

    if user.contains(':') {
        RpcCredentialOutcome::Warn(fl!(
            "migrate-warn-rpcuser-colon",
            option = "rpcuser",
            password = "rpcpassword",
        ))
    } else if user == cookie::COOKIE_USER {
        RpcCredentialOutcome::Warn(fl!(
            "migrate-warn-rpcuser-reserved",
            option = "rpcuser",
            password = "rpcpassword",
            user = user,
        ))
    } else if migrated_auth.iter().any(|auth| auth.user == user) && credential.user.is_none() {
        RpcCredentialOutcome::Warn(fl!(
            "migrate-warn-rpcpassword-duplicate",
            option = "rpcuser",
            password = "rpcpassword",
            rpcauth = "rpcauth",
        ))
    } else if migrated_auth.iter().any(|auth| auth.user == user) {
        RpcCredentialOutcome::Warn(fl!(
            "migrate-warn-rpcuser-duplicate",
            option = "rpcuser",
            password = "rpcpassword",
            rpcauth = "rpcauth",
            user = user,
        ))
    } else {
        let auth = RpcAuthSection {
            user,
            password: None,
            pwhash: Some(PasswordHash::from_bare(password).to_string()),
        };
        if auth.user.is_empty() {
            RpcCredentialOutcome::MigrateWithWarning(
                auth,
                fl!(
                    "migrate-warn-rpcpassword-empty-user",
                    option = "rpcuser",
                    password = "rpcpassword",
                ),
            )
        } else {
            RpcCredentialOutcome::Migrate(auth)
        }
    }
}

type MapAction = Box<dyn Fn(&mut ZalletConfig, &str) -> Result<(), Error>>;
type CollectRpcCredentialAction = Box<dyn Fn(&mut RpcCredential, &str)>;
type WarnMessage = Box<dyn Fn(&str) -> Option<String>>;

/// The action to take when a specific `zcashd` option is encountered.
enum Action {
    /// Maps the option to its equivalent Zallet config option.
    MapTo {
        f: MapAction,
        /// The target Zallet config option, if this is one of a set of related `zcashd` options.
        target: Option<&'static str>,
    },
    /// Maps the multi-valued option to its equivalent Zallet config option.
    MapMulti(MapAction),
    /// Records one of the options that together form the `rpcuser` / `rpcpassword`
    /// credential, which is migrated after the whole file has been read.
    CollectRpcCredential(CollectRpcCredentialAction),
    /// Silently ignores the option.
    Ignore,
    /// Warns the user that the option is not supported in Zallet.
    ///
    /// The warning might be conditional on the configured value of the option.
    Warn(WarnMessage),
}

impl Action {
    fn map<T>(
        option: &'static str,
        f: impl for<'a> Fn(&'a mut ZalletConfig) -> &'a mut Option<T> + 'static,
        v: impl Fn(&str) -> Result<T, ()> + 'static,
    ) -> Option<(&'static str, Self)> {
        Some((
            option,
            Self::MapTo {
                f: Box::new(move |config, value| {
                    let value = match v(value) {
                        Ok(v) => Ok(v),
                        Err(()) => invalid_option_value(option, value),
                    }?;
                    *f(config) = Some(value);
                    Ok(())
                }),
                target: None,
            },
        ))
    }

    fn map_bool(
        option: &'static str,
        f: impl for<'a> Fn(&'a mut ZalletConfig) -> &'a mut Option<bool> + 'static,
    ) -> Option<(&'static str, Self)> {
        Self::map(option, f, |value| match value {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(()),
        })
    }

    /// Maps multiple related boolean flags onto the same config option.
    fn map_related<T>(
        option: &'static str,
        target: &'static str,
        f: impl for<'a> Fn(&'a mut ZalletConfig) -> &'a mut T + 'static,
        v: impl Fn(&str) -> Result<Option<T>, ()> + 'static,
    ) -> Option<(&'static str, Self)> {
        Some((
            option,
            Self::MapTo {
                f: Box::new(move |config, value| {
                    if let Some(value) = match v(value) {
                        Ok(v) => Ok(v),
                        Err(()) => invalid_option_value(option, value),
                    }? {
                        *f(config) = value;
                    }
                    Ok(())
                }),
                target: Some(target),
            },
        ))
    }

    fn map_multi<T>(
        option: &'static str,
        f: impl for<'a> Fn(&'a mut ZalletConfig) -> &'a mut Vec<T> + 'static,
        v: impl Fn(&str) -> Result<T, ()> + 'static,
    ) -> Option<(&'static str, Self)> {
        Some((
            option,
            Self::MapMulti(Box::new(move |config, value| {
                let value = match v(value) {
                    Ok(v) => Ok(v),
                    Err(()) => invalid_option_value(option, value),
                }?;
                f(config).push(value);
                Ok(())
            })),
        ))
    }

    fn collect_rpc_credential(
        option: &'static str,
        f: impl Fn(&mut RpcCredential, &str) + 'static,
    ) -> Option<(&'static str, Self)> {
        Some((option, Self::CollectRpcCredential(Box::new(f))))
    }

    fn ignore(option: &'static str) -> Option<(&'static str, Self)> {
        Some((option, Action::Ignore))
    }

    fn warn(f: impl Fn(&str) -> Option<String> + 'static) -> Self {
        Self::Warn(Box::new(f))
    }
}

fn invalid_option_value<T>(option: &str, value: &str) -> Result<T, Error> {
    Err(ErrorKind::Generic
        .context(fl!(
            "err-migrate-invalid-zcashd-option",
            option = option,
            value = value,
        ))
        .into())
}

fn build_actions() -> HashMap<&'static str, Action> {
    // Documented wallet options.
    let documented_wallet_options = iter::empty()
        .chain(Some((
            "disablewallet",
            Action::warn(|value| {
                (value != "0").then(|| fl!("migrate-warn-disablewallet", option = "disablewallet"))
            }),
        )))
        // Zallet does not support "bare" transparent keys, so there is no need to
        // maintain a keypool for performance.
        .chain(Action::ignore("keypool"))
        .chain(Some((
            "migration",
            Action::warn(|_| Some(fl!("migrate-warn-sprout-migration", option = "migration"))),
        )))
        .chain(Some((
            "migrationdestaddress",
            Action::warn(|_| {
                Some(fl!(
                    "migrate-warn-sprout-migration",
                    option = "migrationdestaddress",
                ))
            }),
        )))
        .chain(Action::map(
            "orchardactionlimit",
            |config| &mut config.builder.limits.orchard_actions,
            |value| value.parse().map_err(|_| ()),
        ))
        .chain(Some((
            "paytxfee",
            Action::warn(|_| Some(fl!("migrate-warn-paytxfee", option = "paytxfee"))),
        )))
        .chain(Some((
            "rescan",
            Action::warn(|_| {
                Some(fl!(
                    "migrate-warn-cli-only",
                    option = "rescan",
                    flag = "--rescan",
                ))
            }),
        )))
        .chain(Some((
            "salvagewallet",
            Action::warn(|_| {
                Some(fl!(
                    "migrate-warn-cli-only",
                    option = "salvagewallet",
                    flag = "--salvage-wallet",
                ))
            }),
        )))
        .chain(Action::map_bool("spendzeroconfchange", |config| {
            &mut config.builder.spend_zeroconf_change
        }))
        .chain(Action::map(
            "txexpirydelta",
            |config| &mut config.builder.tx_expiry_delta,
            |value| {
                value
                    .parse::<u16>()
                    .map_err(|_| ())
                    .and_then(|blocks| TxExpiryDelta::try_from(blocks).map_err(|_| ()))
            },
        ))
        // TODO: Decide if we want to distinguish between database migrations (which we
        // currently require) and wallet format upgrades.
        .chain(Action::ignore("upgradewallet"))
        // TODO: Decide whether we want to allow renaming the `WalletDb` backing file.
        .chain(Action::ignore("wallet"))
        .chain(Action::map_bool("walletbroadcast", |config| {
            &mut config.external.broadcast
        }))
        // TODO: Decide if we want to change how this is configured, or do anything to
        // improve security.
        .chain(Action::map(
            "walletnotify",
            |config| &mut config.external.notify,
            |value| Ok(value.into()),
        ))
        .chain(Action::map_bool("walletrequirebackup", |config| {
            &mut config.keystore.require_backup
        }))
        .chain(Some((
            "zapwallettxes",
            Action::warn(|_| {
                Some(fl!(
                    "migrate-warn-cli-only",
                    option = "zapwallettxes",
                    flag = "--zap-txes=MODE",
                ))
            }),
        )));

    // Documented wallet debugging/testing options.
    let documented_wallet_debug_options = iter::empty()
        // `dblogsize` doesn't have an SQLite analogue.
        .chain(Action::ignore("dblogsize"))
        // `flushwallet` does have SQLite analogues, but they have different semantics, so
        // we aren't migrating this across by default.
        .chain(Some((
            "flushwallet",
            Action::warn(|value| {
                (value != "1").then(|| {
                    fl!(
                        "migrate-warn-unsupported",
                        option = "flushwallet",
                        value = value,
                    )
                })
            }),
        )))
        // TODO: Figure out if SQLite has an analogue for BDB's `DB_PRIVATE`.
        .chain(Action::ignore("privdb"));

    // Undocumented options used only by wallet code.
    let undocumented_wallet_options = iter::empty()
        // TODO: Decide if we want to map this to the eventual "untrusted confirmations"
        // setting for the improved note selection logic.
        .chain(Action::ignore("anchorconfirmations"))
        // Unsupported in `zcashd` since 5.5.0.
        .chain(Action::ignore("mintxfee"))
        // TODO: Determine whether we need this for regtest testing of Zallet.
        .chain(Action::ignore("regtestwalletsetbestchaineveryblock"))
        // Unsupported in `zcashd` since 5.5.0.
        .chain(Action::ignore("sendfreetransactions"))
        // Unsupported in `zcashd` since 5.5.0.
        .chain(Action::ignore("txconfirmtarget"));

    // Node options used directly by wallet code.
    let node_options_direct_wallet = iter::empty()
        // Experimental feature we aren't migrating.
        .chain(Action::ignore("developerencryptwallet"))
        // Used to re-enable CPU mining after disabling it during proving.
        // Irrelevant for Zallet which doesn't include mining.
        .chain(Action::ignore("genproclimit"))
        // TODO: Figure out where this was used, and if we want to keep it.
        .chain(Action::ignore("maxtxfee"))
        // Used to check whether the configured miner address exists in the wallet.
        // Irrelevant for Zallet which doesn't include mining.
        .chain(Action::ignore("mineraddress"))
        // Experimental feature we aren't migrating.
        .chain(Action::ignore("paymentdisclosure"))
        .chain(Some((
            "preferredtxversion",
            Action::warn(|value| {
                Some(fl!(
                    "migrate-warn-unsupported",
                    option = "preferredtxversion",
                    value = value,
                ))
            }),
        )));

    // Node options used indirectly by the `zcashd` wallet (such as in common ambient
    // infrastructure that is being replicated in Zallet).
    let node_options_indirect_wallet = iter::empty()
        // This is likely the file we're migrating from; we don't want its name or path.
        .chain(Action::ignore("conf"))
        .chain(Some((
            "daemon",
            Action::warn(|value| {
                (value != "0").then(|| fl!("migrate-warn-daemon", option = "daemon"))
            }),
        )))
        // We don't want to store Zallet data in the same folder as `zcashd` data.
        .chain(Action::ignore("datadir"))
        // The logging systems of `zcashd` and Zallet differ sufficiently that we don't
        // try to map existing log targets across.
        .chain(Action::ignore("debug"))
        // We aren't going to migrate over the `zcashd` wallet's experimental features
        // compatibly. If we add a similar framework to Zallet it will be for from-scratch
        // features.
        .chain(Action::ignore("experimentalfeatures"))
        .chain(Action::map(
            "exportdir",
            |config| &mut config.external.export_dir,
            |value| Ok(value.into()),
        ))
        .chain(Action::map_multi(
            "nuparams",
            |config| &mut config.consensus.regtest_nuparams,
            |value| RegTestNuParam::try_from(value.to_string()).map_err(|_| ()),
        ))
        .chain(Action::map_related(
            "regtest",
            "network",
            |config| &mut config.consensus.network,
            |value| Ok((value == "1").then_some(zcash_protocol::consensus::NetworkType::Regtest)),
        ))
        // TODO: Support mapping multi-arg options.
        .chain(Action::ignore("rpcallowip"))
        // Unsupported in `zcashd` since 1.0.0-beta1.
        .chain(Action::ignore("rpcasyncthreads"))
        .chain(Action::map_multi(
            "rpcauth",
            |config| &mut config.rpc.auth,
            |value| {
                let (username, pwhash) = value.split_once(':').ok_or(())?;
                Ok(RpcAuthSection {
                    user: username.into(),
                    password: None,
                    pwhash: Some(pwhash.into()),
                })
            },
        ))
        .chain(Action::collect_rpc_credential(
            "rpcuser",
            |credential, value| credential.user = Some(value.into()),
        ))
        .chain(Action::collect_rpc_credential(
            "rpcpassword",
            |credential, value| credential.password = Some(SecretString::new(value.into())),
        ))
        // TODO: Need to check how this interacts with `rpcport`; we may instead need a
        // warning here and no migration.
        .chain(Action::map_multi(
            "rpcbind",
            |config| &mut config.rpc.bind,
            // TODO: Decide on a default Zallet JSON-RPC port.
            |value| format!("{}:{}", value, 8234).parse().map_err(|_| ()),
        ))
        // TODO
        .chain(Action::ignore("rpccookiefile"))
        .chain(Some((
            "rpcport",
            Action::warn(|_| {
                Some(fl!(
                    "migrate-warn-rpcport",
                    option = "rpcport",
                    port = "bind",
                    rpc = "[rpc]",
                ))
            }),
        )))
        .chain(Action::map(
            "rpcservertimeout",
            |config| &mut config.rpc.timeout,
            |value| value.parse().map_err(|_| ()),
        ))
        // Unsupported in `zcashd` since 1.0.8.
        .chain(Action::ignore("rpcssl"))
        // `jsonrpsee` is an async JSON-RPC implementation, so it doesn't have dedicated
        // threads; instead it shares the Tokio worker thread pool.
        .chain(Action::ignore("rpcthreads"))
        // TODO: Not quite the same thing as `ServerBuilder::set_message_buffer_capacity` I think?
        .chain(Action::ignore("rpcworkqueue"))
        .chain(Action::map_related(
            "testnet",
            "network",
            |config| &mut config.consensus.network,
            |value| Ok((value == "1").then_some(zcash_protocol::consensus::NetworkType::Test)),
        ));

    // Node options never used by the `zcashd` wallet. These can be safely ignored if
    // encountered in a `zcashd` config file.
    let node_options_unused_wallet = [
        "addnode",
        "alertnotify",
        "alerts",
        "allowdeprecated",
        "banscore",
        "bantime",
        "benchmark",
        "bind",
        "blockmaxsize",
        "blockminsize",
        "blocknotify",
        "blockprioritysize",
        "blocksonly",
        "blockunpaidactionlimit",
        "blockversion",
        "checkblockindex",
        "checkblocks",
        "checklevel",
        "checkmempool",
        "checkpoints",
        "clockoffset",
        "connect",
        "create",
        "datacarrier",
        "datacarriersize",
        "dbcache",
        "debuglogfile",
        "debugmetrics",
        "debugnet",
        "developersetpoolsizezero",
        "disablesafemode",
        "discover",
        "dns",
        "dnsseed",
        "dropmessagestest",
        "enforcenodebloom",
        "equihashsolver",
        "externalip",
        "forcednsseed",
        "fundingstream",
        "fuzzmessagestest",
        "gen",
        "help",
        "help-debug",
        "i-am-aware-zcashd-will-be-replaced-by-zebrad-and-zallet-in-2025",
        "ibdskiptxverification",
        "insightexplorer",
        "json",
        "lightwalletd",
        "limitancestorcount",
        "limitancestorsize",
        "limitdescendantcount",
        "limitdescendantsize",
        "listen",
        "listenonion",
        "loadblock",
        "logips",
        "logtimestamps",
        "maxconnections",
        "maxorphantx",
        "maxreceivebuffer",
        "maxsendbuffer",
        "maxsigcachesize",
        "maxtipage",
        "maxuploadtarget",
        "mempoolevictionmemoryminutes",
        "mempooltxcostlimit",
        "metricsallowip",
        "metricsbind",
        "metricsrefreshtime",
        "metricsui",
        "minetolocalwallet",
        "minrelaytxfee",
        "mocktime",
        "nodebug",
        "nurejectoldversions",
        "onion",
        "onlynet",
        "optimize-getheaders",
        "par",
        "paramsdir",
        "peerbloomfilters",
        "permitbaremultisig",
        "pid",
        "port",
        "printalert",
        "printpriority",
        "printtoconsole",
        "prometheusport",
        "proxy",
        "proxyrandomize",
        "prune",
        "regtestshieldcoinbase",
        "reindex",
        "reindex-chainstate",
        "rest",
        "rpcclienttimeout",
        "rpcconnect",
        "rpcwait",
        "seednode",
        "sendalert",
        "server",
        "showmetrics",
        "shrinkdebugfile",
        "socks",
        "stdin",
        "stopafterblockimport",
        "sysperms",
        "testsafemode",
        "timeout",
        "tor",
        "torcontrol",
        "torpassword",
        "txexpirynotify",
        "txindex",
        "txunpaidactionlimit",
        "uacomment",
        "version",
        "whitebind",
        "whitelist",
        "whitelistforcerelay",
        "whitelistrelay",
    ];

    // Compose in parts to avoid type system recursion limits.
    iter::empty()
        .chain(documented_wallet_options)
        .chain(documented_wallet_debug_options)
        .chain(undocumented_wallet_options)
        .chain(node_options_direct_wallet)
        .chain(node_options_indirect_wallet)
        .chain(
            node_options_unused_wallet
                .into_iter()
                .filter_map(Action::ignore),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use secrecy::SecretString;

    use super::{
        Action, Error, RpcCredential, RpcCredentialOutcome, build_actions, resolve_rpc_credential,
        split_zcashd_conf_line,
    };
    use crate::{
        components::json_rpc::server::{authorization::PasswordHash, cookie},
        config::{RpcAuthSection, TxExpiryDelta, ZalletConfig},
        fl,
    };

    const PASSWORD: &str = "Correct Horse";

    fn credential(user: Option<&str>, password: Option<&str>) -> RpcCredential {
        RpcCredential {
            user: user.map(Into::into),
            password: password.map(|password| SecretString::new(password.into())),
        }
    }

    /// The parts of a migrated entry that can be compared: its user, whether it holds
    /// a clear-text password, and whether its hash verifies `expected_password`.
    fn migrated(outcome: RpcCredentialOutcome, expected_password: &str) -> (String, bool, bool) {
        match outcome {
            RpcCredentialOutcome::Migrate(auth) => comparable(auth, expected_password),
            RpcCredentialOutcome::MigrateWithWarning(_, warning)
            | RpcCredentialOutcome::Warn(warning) => panic!("unexpected warning: {warning}"),
            RpcCredentialOutcome::Nothing => panic!("credential was not migrated"),
        }
    }

    fn comparable(auth: RpcAuthSection, expected_password: &str) -> (String, bool, bool) {
        (
            auth.user,
            auth.password.is_some(),
            auth.pwhash
                .and_then(|pwhash| pwhash.parse::<PasswordHash>().ok())
                .is_some_and(|pwhash| pwhash.check(expected_password)),
        )
    }

    fn warning(outcome: RpcCredentialOutcome) -> String {
        match outcome {
            RpcCredentialOutcome::Warn(warning) => warning,
            RpcCredentialOutcome::Migrate(auth)
            | RpcCredentialOutcome::MigrateWithWarning(auth, _) => {
                panic!("unexpected migration: {auth:?}")
            }
            RpcCredentialOutcome::Nothing => panic!("no warning was produced"),
        }
    }

    #[test]
    fn whitespace_around_an_option_name_and_value_is_trimmed() {
        assert_eq!(
            split_zcashd_conf_line(" \ttestnet \t= \t1 \r"),
            Ok(Some(("testnet", "1"))),
        );
    }

    #[test]
    fn whitespace_before_a_comment_is_trimmed() {
        assert_eq!(
            split_zcashd_conf_line("testnet = 1 # use the test network"),
            Ok(Some(("testnet", "1"))),
        );
    }

    #[test]
    fn whitespace_that_zcashd_keeps_is_not_trimmed() {
        assert_eq!(
            split_zcashd_conf_line("\u{a0}rpcuser\u{a0}=\u{a0}alice\u{c}"),
            Ok(Some(("\u{a0}rpcuser\u{a0}", "\u{a0}alice\u{c}"))),
        );
    }

    #[test]
    fn blank_and_comment_lines_are_skipped() {
        assert_eq!(
            [
                "",
                " \t\r",
                "# comment",
                "  \t# indented comment",
                "  # testnet=1",
            ]
            .map(split_zcashd_conf_line),
            [Ok(None); 5],
        );
    }

    #[test]
    fn a_comment_before_the_equals_sign_leaves_a_line_without_one() {
        assert_eq!(split_zcashd_conf_line("testnet #c=1"), Err(()));
    }

    #[test]
    fn rpcuser_without_rpcpassword_is_not_migrated() {
        assert!(matches!(
            resolve_rpc_credential(credential(Some("alice"), None), &[]),
            RpcCredentialOutcome::Nothing,
        ));
    }

    #[test]
    fn empty_rpcpassword_is_not_migrated() {
        assert!(matches!(
            resolve_rpc_credential(credential(Some("alice"), Some("")), &[]),
            RpcCredentialOutcome::Nothing,
        ));
    }

    #[test]
    fn rpcuser_and_rpcpassword_migrate_to_a_pwhash_of_the_password() {
        assert_eq!(
            migrated(
                resolve_rpc_credential(credential(Some("alice"), Some(PASSWORD)), &[]),
                PASSWORD,
            ),
            ("alice".to_owned(), false, true),
        );
    }

    #[test]
    fn rpcpassword_without_rpcuser_migrates_with_an_empty_user_and_warns() {
        let RpcCredentialOutcome::MigrateWithWarning(auth, warning) =
            resolve_rpc_credential(credential(None, Some(PASSWORD)), &[])
        else {
            panic!("credential was not migrated with a warning");
        };
        assert_eq!(
            (comparable(auth, PASSWORD), warning),
            (
                (String::new(), false, true),
                fl!(
                    "migrate-warn-rpcpassword-empty-user",
                    option = "rpcuser",
                    password = "rpcpassword",
                ),
            ),
        );
    }

    #[test]
    fn rpcpassword_with_an_empty_rpcuser_migrates_with_an_empty_user_and_warns() {
        let RpcCredentialOutcome::MigrateWithWarning(auth, warning) =
            resolve_rpc_credential(credential(Some(""), Some(PASSWORD)), &[])
        else {
            panic!("credential was not migrated with a warning");
        };
        assert_eq!(
            (comparable(auth, PASSWORD), warning),
            (
                (String::new(), false, true),
                fl!(
                    "migrate-warn-rpcpassword-empty-user",
                    option = "rpcuser",
                    password = "rpcpassword",
                ),
            ),
        );
    }

    #[test]
    fn rpcuser_containing_a_colon_warns() {
        assert_eq!(
            warning(resolve_rpc_credential(
                credential(Some("alice:carol"), Some(PASSWORD)),
                &[],
            )),
            fl!(
                "migrate-warn-rpcuser-colon",
                option = "rpcuser",
                password = "rpcpassword",
            ),
        );
    }

    #[test]
    fn reserved_rpcuser_warns() {
        assert_eq!(
            warning(resolve_rpc_credential(
                credential(Some(cookie::COOKIE_USER), Some(PASSWORD)),
                &[],
            )),
            fl!(
                "migrate-warn-rpcuser-reserved",
                option = "rpcuser",
                password = "rpcpassword",
                user = cookie::COOKIE_USER,
            ),
        );
    }

    #[test]
    fn rpcpassword_without_rpcuser_matching_an_rpcauth_entry_with_an_empty_user_warns() {
        let rpcauth = RpcAuthSection {
            user: String::new(),
            password: None,
            pwhash: Some(PasswordHash::from_bare("carol").to_string()),
        };
        assert_eq!(
            warning(resolve_rpc_credential(
                credential(None, Some(PASSWORD)),
                &[rpcauth],
            )),
            fl!(
                "migrate-warn-rpcpassword-duplicate",
                option = "rpcuser",
                password = "rpcpassword",
                rpcauth = "rpcauth",
            ),
        );
    }

    #[test]
    fn rpcuser_matching_a_migrated_rpcauth_user_warns() {
        let rpcauth = RpcAuthSection {
            user: "alice".into(),
            password: None,
            pwhash: Some(PasswordHash::from_bare("carol").to_string()),
        };
        assert_eq!(
            warning(resolve_rpc_credential(
                credential(Some("alice"), Some(PASSWORD)),
                &[rpcauth],
            )),
            fl!(
                "migrate-warn-rpcuser-duplicate",
                option = "rpcuser",
                password = "rpcpassword",
                rpcauth = "rpcauth",
                user = "alice",
            ),
        );
    }

    /// Runs the `txexpirydelta` migration on `value`, returning the migrated setting.
    fn migrate_tx_expiry_delta(value: &str) -> Result<Option<TxExpiryDelta>, Error> {
        let actions = build_actions();
        let Some(Action::MapTo { f, .. }) = actions.get("txexpirydelta") else {
            panic!("txexpirydelta maps to a Zallet option");
        };
        let mut config = ZalletConfig::default();
        f(&mut config, value)?;
        Ok(config.builder.tx_expiry_delta)
    }

    proptest::proptest! {
        /// The migration accepts exactly the deltas the config file accepts.
        #[test]
        fn tx_expiry_delta_migrates_values_the_config_accepts(
            blocks in TxExpiryDelta::MIN..=u16::MAX,
        ) {
            let migrated = migrate_tx_expiry_delta(&blocks.to_string())
                .expect("a delta at or above the minimum migrates");
            proptest::prop_assert_eq!(migrated, TxExpiryDelta::try_from(blocks).ok());
        }
    }

    /// A delta the config file would refuse is refused by the migration too, rather
    /// than written into a config Zallet then cannot start with.
    #[test]
    fn tx_expiry_delta_migration_rejects_values_the_config_rejects() {
        let below_minimum = (0..TxExpiryDelta::MIN).map(|blocks| blocks.to_string());
        let not_a_block_count = ["-1", "65536", "4.5", "", "forty"].map(String::from);
        for value in below_minimum.chain(not_a_block_count) {
            assert!(
                migrate_tx_expiry_delta(&value).is_err(),
                "{value:?} should be rejected",
            );
        }
    }
}
