use super::{Conversion, Parameter, get};

#[test]
fn generates_common_text_and_required_vec_metadata() {
    assert_eq!(
        get("z_getaccount").expect("generated method").params(),
        &[Parameter::new("account_uuid", true, Conversion::String)],
    );
    assert_eq!(
        get("pczt_combine").expect("generated method").params(),
        &[Parameter::new("pczts", true, Conversion::Json)],
    );
    assert!(get("not_a_zallet_method").is_none());
}

#[cfg(zallet_build = "wallet")]
#[test]
fn generates_wallet_optional_metadata() {
    assert_eq!(
        get("help").expect("generated method").params(),
        &[Parameter::new("command", false, Conversion::NullableString)],
    );
    assert_eq!(
        get("z_getoperationstatus")
            .expect("generated method")
            .params(),
        &[Parameter::new("operationid", false, Conversion::Json)],
    );
    assert_eq!(
        get("walletpassphrase").expect("generated method").params(),
        &[
            Parameter::new("passphrase", true, Conversion::String),
            Parameter::new("timeout", true, Conversion::Json),
        ],
    );
    assert_eq!(
        get("z_sendmany").expect("generated method").params()[4],
        Parameter::new("privacy_policy", false, Conversion::NullableString),
    );
}

#[test]
fn any_json_values_accept_bare_strings() {
    assert_eq!(
        get("z_getaddressforaccount")
            .expect("generated method")
            .params(),
        &[
            Parameter::new("account", true, Conversion::JsonOrString),
            Parameter::new("receiver_types", false, Conversion::Json),
            Parameter::new("diversifier_index", false, Conversion::Json),
        ],
    );
}

#[cfg(zallet_build = "wallet")]
#[test]
fn optional_any_json_values_accept_bare_strings() {
    assert_eq!(
        get("z_sendmany").expect("generated method").params()[3],
        Parameter::new("fee", false, Conversion::JsonOrString),
    );
}

#[cfg(zallet_build = "merchant_terminal")]
#[test]
fn omits_wallet_only_metadata() {
    assert!(get("help").is_none());
    assert!(get("walletpassphrase").is_none());
}

#[cfg(zallet_build = "wallet")]
#[test]
fn minimum_count_uses_the_last_required_position() {
    let method = get("z_sendfromaccount").expect("generated method");
    assert_eq!(
        method.params(),
        &[
            Parameter::new("account", true, Conversion::JsonOrString),
            Parameter::new("fund_source", true, Conversion::JsonOrString),
            Parameter::new("recipients", true, Conversion::Json),
            Parameter::new("minconf", false, Conversion::Json),
            Parameter::new("privacy_policy", true, Conversion::String),
        ],
    );
    assert_eq!(method.minimum_params(), 5);
    assert_eq!(method.maximum_params(), 5);
}
