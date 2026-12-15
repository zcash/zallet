use std::io::Write as _;

use serde_json::{Value, json};

#[cfg(zallet_build = "wallet")]
use super::help_command;
use super::{RpcCliError, convert_params, read_indirect_param};

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// The language loader is process-global. A parallel test can reload its Fluent
/// bundles between `load_languages` disabling isolation and this test formatting a
/// message, transiently restoring the default directionality markers. Remove only
/// those presentation markers so the message text remains an exact assertion.
fn without_fluent_isolation_marks(message: &str) -> String {
    message.replace(['\u{2068}', '\u{2069}'], "")
}

/// Writes `contents` to a temporary file and returns its path.
fn temp_file(contents: &[u8]) -> tempfile::TempPath {
    let mut f = tempfile::NamedTempFile::new().expect("creates temp file");
    f.write_all(contents).expect("writes temp file");
    f.into_temp_path()
}

/// Only the first line is taken, and the line terminator is not part of the value:
/// a here-doc or `echo` adds a trailing newline that is not part of the secret.
#[test]
fn reads_first_line_without_terminator() {
    for (contents, expected) in [
        (&b"secret-key"[..], "secret-key"),
        (&b"secret-key\n"[..], "secret-key"),
        (&b"secret-key\r\n"[..], "secret-key"),
        (&b"secret-key\nnot this\n"[..], "secret-key"),
        (&b""[..], ""),
    ] {
        let path = temp_file(contents);
        assert_eq!(
            read_indirect_param(path.to_str().expect("valid path")).expect("reads param"),
            expected,
            "contents {contents:?}",
        );
    }
}

#[test]
fn known_strings_accept_bare_and_json_quoted_values() {
    for raw in ["alice", r#""alice""#] {
        assert_eq!(
            convert_params("z_getaccount", &args(&[raw])).expect("valid parameter"),
            vec![json!("alice")],
        );
    }

    assert_eq!(
        convert_params("z_getaccount", &args(&["null"])).expect("valid string"),
        vec![json!("null")],
    );
}

#[cfg(zallet_build = "wallet")]
#[test]
fn nullable_strings_distinguish_null_from_the_string_null() {
    assert_eq!(
        convert_params("help", &args(&["null"])).expect("valid null"),
        vec![Value::Null],
    );
    assert_eq!(
        convert_params("help", &args(&[r#""null""#])).expect("valid string"),
        vec![json!("null")],
    );
}

#[test]
fn known_json_parameters_remain_strict_json() {
    for raw in ["null", "true", "42", "[]", "{}", r#""alice""#] {
        assert_eq!(
            convert_params("z_getaddressforaccount", &args(&["0", raw]))
                .expect("valid JSON parameter"),
            vec![
                json!(0),
                serde_json::from_str::<Value>(raw).expect("test JSON")
            ],
        );
    }
}

#[test]
fn invalid_json_names_the_position_without_echoing_contents() {
    crate::i18n::load_languages(&[]);

    let sensitive = "not-json-sensitive-address";
    let error = convert_params("z_getaddressforaccount", &args(&["0", sensitive]))
        .expect_err("JSON parameter must stay strict");

    assert_eq!(
        error,
        RpcCliError::InvalidJsonParameter {
            position: 2,
            name: Some("receiver_types"),
        },
    );
    let message = error.to_string();
    assert_eq!(
        without_fluent_isolation_marks(&message),
        "Parameter 2 (receiver_types) must be valid JSON.",
    );
    assert!(!message.contains(sensitive));
}

#[test]
fn any_json_positions_accept_bare_strings() {
    let uuid = "0f3c8a4e-6b1d-4e2a-9c7f-2d5b8e1a3c90";
    for raw in [uuid.to_owned(), format!("\"{uuid}\"")] {
        assert_eq!(
            convert_params("z_getaddressforaccount", &args(&[raw.as_str()])),
            Ok(vec![json!(uuid)]),
        );
    }

    // Arguments that are JSON keep their JSON meaning, such as a legacy account index.
    for (raw, expected) in [("0", json!(0)), ("null", Value::Null), ("[1]", json!([1]))] {
        assert_eq!(
            convert_params("z_getaddressforaccount", &args(&[raw])),
            Ok(vec![expected]),
        );
    }
}

#[test]
fn any_json_positions_reject_malformed_json_structures() {
    crate::i18n::load_languages(&[]);

    for raw in [r#""unterminated"#, "[1,", r#"{"key": "#, r#"  {"key"}"#] {
        let error = convert_params("z_getaddressforaccount", &args(&[raw]))
            .expect_err("malformed JSON must not become a string");
        assert_eq!(
            error,
            RpcCliError::InvalidJsonParameter {
                position: 1,
                name: Some("account"),
            },
        );
        assert_eq!(
            without_fluent_isolation_marks(&error.to_string()),
            "Parameter 1 (account) must be valid JSON.",
        );
    }
}

#[test]
fn validates_known_method_arity() {
    crate::i18n::load_languages(&[]);

    let too_few = convert_params("z_getaccount", &[]).expect_err("one required parameter");
    assert_eq!(
        too_few,
        RpcCliError::WrongParameterCount {
            command: "z_getaccount".to_owned(),
            minimum: 1,
            maximum: 1,
            provided: 0,
        },
    );
    let message = too_few.to_string();
    assert_eq!(
        without_fluent_isolation_marks(&message),
        "Wrong number of parameters for 'z_getaccount': expected 1 to 1, received 0.",
    );
    assert_eq!(
        convert_params("z_getaccount", &args(&[r#""a""#, r#""b""#]))
            .expect_err("one maximum parameter"),
        RpcCliError::WrongParameterCount {
            command: "z_getaccount".to_owned(),
            minimum: 1,
            maximum: 1,
            provided: 2,
        },
    );
}

#[test]
fn required_vec_parameter_is_not_optional() {
    assert!(matches!(
        convert_params("pczt_combine", &[]),
        Err(RpcCliError::WrongParameterCount { minimum: 1, .. })
    ));
}

#[cfg(zallet_build = "wallet")]
#[test]
fn supports_optional_parameters_and_vecs() {
    assert_eq!(convert_params("help", &[]), Ok(vec![]));
    assert_eq!(convert_params("z_getoperationstatus", &[]), Ok(vec![]));
}

#[cfg(zallet_build = "wallet")]
#[test]
fn later_required_parameter_sets_the_minimum_position() {
    let raw = args(&[
        r#""account-id""#,
        r#""orchard""#,
        "[]",
        "null",
        "AllowRevealedAmounts",
    ]);
    assert_eq!(
        convert_params("z_sendfromaccount", &raw).expect("explicit null placeholder"),
        vec![
            json!("account-id"),
            json!("orchard"),
            json!([]),
            Value::Null,
            json!("AllowRevealedAmounts"),
        ],
    );
    assert!(matches!(
        convert_params("z_sendfromaccount", &raw[..4]),
        Err(RpcCliError::WrongParameterCount {
            minimum: 5,
            maximum: 5,
            provided: 4,
            ..
        })
    ));
}

#[test]
fn unknown_methods_keep_json_only_parsing_without_an_arity_limit() {
    crate::i18n::load_languages(&[]);

    assert_eq!(
        convert_params("remote_only", &args(&["1", "true", "null", "[]", "{}"])),
        Ok(vec![
            json!(1),
            json!(true),
            Value::Null,
            json!([]),
            json!({}),
        ]),
    );

    let sensitive = "bare-string";
    let error = convert_params("remote_only", &args(&[sensitive]))
        .expect_err("unknown methods remain JSON-only");
    assert_eq!(
        error,
        RpcCliError::InvalidJsonParameter {
            position: 1,
            name: None,
        },
    );
    let message = error.to_string();
    assert_eq!(
        without_fluent_isolation_marks(&message),
        "Parameter 1 must be valid JSON.",
    );
    assert!(!message.contains(sensitive));
}

#[test]
fn indirect_parameters_are_strings_for_every_conversion() {
    let path = temp_file(b"indirect-value\n");
    let indirect = format!("@{}", path.display());

    for command in ["z_getaccount", "z_getaddressforaccount"] {
        assert_eq!(
            convert_params(command, std::slice::from_ref(&indirect))
                .expect("reads indirect parameter"),
            vec![json!("indirect-value")],
        );
    }

    #[cfg(zallet_build = "wallet")]
    assert_eq!(
        convert_params("help", std::slice::from_ref(&indirect))
            .expect("reads nullable indirect parameter"),
        vec![json!("indirect-value")],
    );
}

#[test]
fn arity_is_validated_before_indirect_io() {
    let raw = args(&["@C:/definitely/not/a/zallet/parameter", r#""extra""#]);
    assert!(matches!(
        convert_params("z_getaccount", &raw),
        Err(RpcCliError::WrongParameterCount {
            minimum: 1,
            maximum: 1,
            provided: 2,
            ..
        })
    ));
}

#[cfg(zallet_build = "wallet")]
#[test]
fn local_help_consumes_the_common_conversion() {
    for raw in ["z_getaccount", r#""z_getaccount""#] {
        let params = convert_params("help", &args(&[raw])).expect("valid help parameter");
        assert_eq!(help_command(&params), Some("z_getaccount"));
    }

    assert_eq!(help_command(&[]), None);
    let null = convert_params("help", &args(&["null"])).expect("valid null");
    assert_eq!(help_command(&null), None);
}

#[test]
fn missing_file_is_an_error() {
    assert!(matches!(
        read_indirect_param("/nonexistent/zallet-rpc-param"),
        Err(RpcCliError::ParamReadFailed { .. })
    ));
}
