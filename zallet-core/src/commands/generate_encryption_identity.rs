//! `generate-encryption-identity` subcommand

use std::{fmt::Write as _, io::Write as _, path::Path};

use abscissa_core::Runnable;
use age::secrecy::{
    ExposeSecret, SecretString,
    zeroize::{Zeroize, Zeroizing},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::io::{self, AsyncWriteExt};

use crate::{
    cli::GenerateEncryptionIdentityCmd,
    commands::AsyncRunnable,
    error::{Error, ErrorKind},
    fl,
    fs::{Publish, PublishError, write_private_file},
    prelude::*,
};

impl AsyncRunnable for GenerateEncryptionIdentityCmd {
    async fn run(&self) -> Result<(), Error> {
        let config = APP.config();

        // Generate a fresh native X25519 identity (equivalent to `rage-keygen`).
        #[expect(
            deprecated,
            reason = "earlier Zallet releases cannot read a post-quantum identity"
        )]
        let identity = age::x25519::Identity::generate();
        let pubkey = identity.to_public();

        // Build the file body, either as a plain identity or passphrase-encrypted
        // (equivalent to `rage -p`).
        let passphrase = if self.passphrase {
            Some(read_passphrase(self.passphrase_file.as_deref())?)
        } else {
            None
        };
        let body = encode_identity(&identity, passphrase)?;

        // Resolve the output target.
        let output_path = match self.output.as_deref() {
            None => Some(config.encryption_identity()),
            Some("-") => None,
            Some(path) => Some(path.into()),
        };

        if let Some(path) = output_path {
            // Ensure the parent directory exists; `generate-encryption-identity`
            // is typically the first command run against a fresh data directory.
            //
            // Directories created here hold the encryption identity, and for the default
            // layout later the wallet database too, so create them owner-only rather than
            // at the process umask (commonly 022, which would leave them world-readable).
            // This command does not take the data directory lock, so it cannot rely on
            // `lock_datadir` to restrict the datadir on a later run.
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                crate::fs::create_private_dir_all(parent).map_err(|e| {
                    ErrorKind::Init.context(fl!(
                        "cmd-generate-encryption-identity-write-failed",
                        path = path.display().to_string(),
                        error = e.to_string(),
                    ))
                })?;
            }

            write_identity_file(&path, body.as_slice())?;
            eprintln!(
                "{}",
                fl!(
                    "cmd-generate-encryption-identity-written",
                    path = path.display().to_string()
                )
            );
            // Print the public key (recipient) to stderr, like `rage-keygen` does
            // when writing to a file. Suppressed for stdout output (below) so
            // scripted / non-interactive consumers get output identical to
            // `rage-keygen`.
            eprintln!(
                "{}",
                fl!(
                    "cmd-generate-encryption-identity-public-key",
                    pubkey = pubkey.to_string()
                )
            );
        } else {
            let mut stdout = io::stdout();
            stdout
                .write_all(body.as_slice())
                .await
                .map_err(|e| ErrorKind::Generic.context(e))?;
            stdout
                .flush()
                .await
                .map_err(|e| ErrorKind::Generic.context(e))?;
        }

        Ok(())
    }
}

/// Writes the identity file without overwriting any existing identity.
///
/// The body is key material, so it is staged in an owner-only temporary file
/// alongside the destination, fully written and `fsync`ed, then published.
/// This ensures the destination only ever observes a complete, durable file:
/// an interruption mid-write leaves the temporary file (which is cleaned up)
/// rather than a truncated identity at `path`.
///
/// An existing identity is never overwritten, since clobbering would risk
/// irrecoverable loss of an in-use wallet's key material; the file must be
/// removed deliberately to regenerate. [`Publish::NoClobberStrict`] fails
/// closed on filesystems that cannot refuse atomically, so that promise holds
/// everywhere.
fn write_identity_file(path: &Path, body: &[u8]) -> Result<(), Error> {
    write_private_file(path, Publish::NoClobberStrict, body).map_err(|e| match e {
        // Surface a dedicated, actionable message for an identity that is
        // already present rather than the generic write failure.
        PublishError::DestinationExists => ErrorKind::Init
            .context(fl!(
                "cmd-generate-encryption-identity-exists",
                path = path.display().to_string(),
            ))
            .into(),
        // A failure after the identity is already visible at `path` must not
        // read as "nothing was written": a retry would be refused, and the
        // generic message would invite deleting a complete identity. When a
        // temporary twin (holding the same key material) remains, name it so
        // the operator can remove exactly that file.
        PublishError::PostPublish {
            leftover_temp: Some(twin),
            source,
        } => ErrorKind::Init
            .context(fl!(
                "cmd-generate-encryption-identity-post-publication-twin",
                path = path.display().to_string(),
                twin = twin.display().to_string(),
                error = source.to_string(),
            ))
            .into(),
        PublishError::PostPublish {
            leftover_temp: None,
            source,
        } => ErrorKind::Init
            .context(fl!(
                "cmd-generate-encryption-identity-post-publication",
                path = path.display().to_string(),
                error = source.to_string(),
            ))
            .into(),
        PublishError::Create { source, .. } => write_failed(path, source),
        PublishError::Fill(e) | PublishError::Publish(e) => write_failed(path, e),
    })
}

fn write_failed(path: &Path, error: impl ToString) -> Error {
    ErrorKind::Init
        .context(fl!(
            "cmd-generate-encryption-identity-write-failed",
            path = path.display().to_string(),
            error = error.to_string(),
        ))
        .into()
}

/// Encodes an age identity into the bytes to write to the identity file.
///
/// The identity is rendered in `rage-keygen`'s format: a `created` timestamp and
/// the public key as comments, followed by the secret key line. When
/// `passphrase` is `Some`, that rendering is passphrase-encrypted and
/// ASCII-armored (equivalent to `rage -p <(rage-keygen)`); otherwise it is
/// written as a plain identity file (equivalent to `rage-keygen`).
fn encode_identity(
    identity: &age::x25519::Identity,
    passphrase: Option<SecretString>,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let mut rendered = String::new();
    let now = OffsetDateTime::now_utc();
    if let Ok(created) = now.replace_nanosecond(0).unwrap_or(now).format(&Rfc3339) {
        let _ = writeln!(rendered, "# created: {created}");
    }
    let _ = writeln!(rendered, "# public key: {}", identity.to_public());
    let _ = writeln!(rendered, "{}", identity.to_string().expose_secret());

    let result = match passphrase {
        Some(passphrase) => encrypt_identity(&rendered, passphrase),
        None => Ok(Zeroizing::new(rendered.as_bytes().to_vec())),
    };

    // `rendered` holds the secret key in the clear; zero it before returning,
    // regardless of whether encryption succeeded.
    rendered.zeroize();
    result
}

/// Passphrase-encrypts and ASCII-armors the rendered identity file.
fn encrypt_identity(rendered: &str, passphrase: SecretString) -> Result<Zeroizing<Vec<u8>>, Error> {
    let encryptor = age::Encryptor::with_user_passphrase(passphrase);

    let mut out = vec![];
    let armored = age::armor::ArmoredWriter::wrap_output(&mut out, age::armor::Format::AsciiArmor)
        .map_err(|e| ErrorKind::Generic.context(e))?;
    let mut writer = encryptor
        .wrap_output(armored)
        .map_err(|e| ErrorKind::Generic.context(e))?;
    writer
        .write_all(rendered.as_bytes())
        .map_err(|e| ErrorKind::Generic.context(e))?;
    writer
        .finish()
        .and_then(|armored| armored.finish())
        .map_err(|e| ErrorKind::Generic.context(e))?;
    Ok(Zeroizing::new(out))
}

/// Obtains the passphrase used to encrypt the identity.
///
/// With `passphrase_file` set, the passphrase is read from that source;
/// otherwise the user is prompted for it (with confirmation).
fn read_passphrase(passphrase_file: Option<&str>) -> Result<SecretString, Error> {
    if let Some(source) = passphrase_file {
        return validate_passphrase(read_passphrase_line(source)?);
    }

    // Take ownership of each prompt's buffer in a `SecretString` immediately, so
    // both passphrase copies are zeroized on drop (including on the mismatch
    // path) rather than lingering in plain `String`s.
    let passphrase = SecretString::from(
        rpassword::prompt_password(fl!("cmd-generate-encryption-identity-passphrase-prompt"))
            .map_err(|e| ErrorKind::Generic.context(e))?,
    );
    let confirm = SecretString::from(
        rpassword::prompt_password(fl!("cmd-generate-encryption-identity-passphrase-confirm"))
            .map_err(|e| ErrorKind::Generic.context(e))?,
    );

    if passphrase.expose_secret() != confirm.expose_secret() {
        return Err(ErrorKind::Generic
            .context(fl!("cmd-generate-encryption-identity-passphrase-mismatch"))
            .into());
    }

    validate_passphrase(passphrase)
}

/// Reads the first line of the given passphrase source (`-` for standard
/// input), without its line terminator.
fn read_passphrase_line(source: &str) -> Result<SecretString, Error> {
    use std::io::BufRead;

    let read_failed = |e: std::io::Error| -> Error {
        ErrorKind::Generic
            .context(fl!(
                "cmd-generate-encryption-identity-passphrase-file-failed",
                path = source.to_string(),
                error = e.to_string(),
            ))
            .into()
    };

    // The buffer holds the passphrase in the clear, so zeroize it on drop.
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

    Ok(SecretString::from(
        std::str::from_utf8(&buf)
            .map_err(|e| ErrorKind::Generic.context(e))?
            .to_owned(),
    ))
}

/// Rejects passphrases that would not meaningfully encrypt the identity.
///
/// An empty passphrase produces a file that parses as passphrase-encrypted (so the
/// keystore treats the wallet as encrypted) while being trivially decryptable.
fn validate_passphrase(passphrase: SecretString) -> Result<SecretString, Error> {
    if passphrase.expose_secret().is_empty() {
        return Err(ErrorKind::Generic
            .context(fl!("cmd-generate-encryption-identity-passphrase-empty"))
            .into());
    }

    Ok(passphrase)
}

impl Runnable for GenerateEncryptionIdentityCmd {
    fn run(&self) {
        self.run_on_runtime();
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Read};

    use age::secrecy::SecretString;

    use super::{encode_identity, validate_passphrase, write_identity_file};

    /// Decrypts a passphrase-encrypted, armored identity body, returning the
    /// recovered plaintext.
    fn decrypt(body: &[u8], passphrase: SecretString) -> Result<String, age::DecryptError> {
        let decryptor = age::Decryptor::new(age::armor::ArmoredReader::new(body))?;
        let identity = age::scrypt::Identity::new(passphrase);
        let mut reader = decryptor.decrypt(std::iter::once(&identity as &dyn age::Identity))?;
        let mut plaintext = String::new();
        reader.read_to_string(&mut plaintext).expect("valid UTF-8");
        Ok(plaintext)
    }

    #[test]
    fn plain_identity_round_trips() {
        #[expect(deprecated, reason = "Zallet generates this type of identity")]
        let identity = age::x25519::Identity::generate();
        let pubkey = identity.to_public().to_string();

        let body = encode_identity(&identity, None).expect("encoding succeeds");
        let body = String::from_utf8(body.to_vec()).expect("plain identity is UTF-8");

        // The body is in `rage-keygen` format: comment header plus secret line.
        assert!(body.contains("# public key: "));
        let secret_line = body
            .lines()
            .find(|l| l.starts_with("AGE-SECRET-KEY-1"))
            .expect("has a secret key line");

        // The secret line is parseable back into the same identity.
        let recovered: age::x25519::Identity = secret_line.parse().expect("parses as identity");
        assert_eq!(recovered.to_public().to_string(), pubkey);
    }

    #[test]
    fn passphrase_identity_is_decryptable() {
        #[expect(deprecated, reason = "Zallet generates this type of identity")]
        let identity = age::x25519::Identity::generate();
        let pubkey = identity.to_public().to_string();
        let passphrase = SecretString::from("correct horse battery staple".to_owned());

        let body = encode_identity(&identity, Some(passphrase.clone())).expect("encoding succeeds");

        assert!(body.starts_with(b"-----BEGIN AGE ENCRYPTED FILE-----"));

        // Decrypting with the passphrase recovers the original secret key.
        let recovered = decrypt(&body, passphrase).expect("decryption succeeds");
        let secret_line = recovered
            .lines()
            .find(|l| l.starts_with("AGE-SECRET-KEY-1"))
            .expect("has a secret key line");
        let recovered: age::x25519::Identity = secret_line.parse().expect("parses as identity");
        assert_eq!(recovered.to_public().to_string(), pubkey);
    }

    #[test]
    fn passphrase_identity_rejects_wrong_passphrase() {
        #[expect(deprecated, reason = "Zallet generates this type of identity")]
        let identity = age::x25519::Identity::generate();
        let passphrase = SecretString::from("the right passphrase".to_owned());

        let body = encode_identity(&identity, Some(passphrase)).expect("encoding succeeds");

        let result = decrypt(&body, SecretString::from("the wrong passphrase".to_owned()));
        assert!(matches!(result, Err(age::DecryptError::DecryptionFailed)));
    }

    #[test]
    fn empty_passphrase_is_rejected() {
        assert!(validate_passphrase(SecretString::from(String::new())).is_err());
        assert!(validate_passphrase(SecretString::from("a passphrase".to_owned())).is_ok());
    }

    #[test]
    fn write_identity_file_creates_private_file() {
        let dir = tempfile::tempdir().expect("creates tempdir");
        let path = dir.path().join("identity.txt");

        write_identity_file(&path, b"identity body").expect("writes identity file");

        assert_eq!(
            fs::read(&path).expect("reads identity file"),
            b"identity body"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;

            let mode = fs::metadata(&path)
                .expect("reads identity file metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn write_identity_file_does_not_overwrite_existing_file() {
        let dir = tempfile::tempdir().expect("creates tempdir");
        let path = dir.path().join("identity.txt");
        fs::write(&path, b"existing identity").expect("writes existing identity");

        let result = write_identity_file(&path, b"new identity");

        assert!(result.is_err());
        assert_eq!(
            fs::read(&path).expect("reads existing identity"),
            b"existing identity"
        );
        assert_eq!(
            fs::read_dir(dir.path()).expect("reads tempdir").count(),
            1,
            "failed persist should clean up its temporary file"
        );
    }
}
