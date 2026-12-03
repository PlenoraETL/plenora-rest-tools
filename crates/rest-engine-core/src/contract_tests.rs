use serde_json::{Value, json};

use super::{OutputMapping, ParameterSpec, ResponseTransform};

#[test]
fn an_explicit_null_is_kept_apart_from_an_absent_value() {
    let explicit: ParameterSpec =
        serde_json::from_value(json!({"name": "p", "mode": "fixed", "value": null})).unwrap();
    assert_eq!(explicit.value, Some(Value::Null));
    let absent: ParameterSpec =
        serde_json::from_value(json!({"name": "p", "mode": "fixed"})).unwrap();
    assert_eq!(absent.value, None);

    let transform: ResponseTransform = serde_json::from_value(
        json!({"column": "c", "source": "s", "operation": "default_if_null", "value": null}),
    )
    .unwrap();
    assert_eq!(transform.value, Some(Value::Null));

    let mapping: OutputMapping =
        serde_json::from_value(json!({"path": "a", "column": "c", "default": null})).unwrap();
    assert_eq!(mapping.default, Some(Value::Null));
}

#[test]
fn null_means_absent_for_typed_optional_fields() {
    let request: super::RequestConfig =
        serde_json::from_value(json!({"timeout_ms": null})).unwrap();
    assert_eq!(request.timeout_ms, None);
    let response: super::ResponseConfig = serde_json::from_value(json!({
        "records_path": null,
        "error_path": null,
        "success_when": null
    }))
    .unwrap();
    assert_eq!(response.records_path, None);
    assert_eq!(response.error_path, None);
    assert_eq!(response.success_when, None);
}

#[test]
fn serialization_round_trips_absent_and_null() {
    for document in [
        json!({"name": "p", "mode": "fixed", "value": null}),
        json!({"name": "p", "mode": "fixed"}),
    ] {
        let spec: ParameterSpec = serde_json::from_value(document.clone()).unwrap();
        let again: ParameterSpec =
            serde_json::from_value(serde_json::to_value(&spec).unwrap()).unwrap();
        assert_eq!(again.value, spec.value, "{document}");
    }
}

#[test]
fn a_cookie_session_token_has_one_canonical_128_bit_spelling() {
    let session = super::CookieSession {
        engine: 0x0123_4567_89ab_cdef,
        slot: 7,
        generation: 42,
        nonce: u128::MAX - 1,
    };
    let token = session.to_token();
    assert_eq!(
        token,
        "rcs1.0123456789abcdef.7.42.fffffffffffffffffffffffffffffffe"
    );
    assert_eq!(super::CookieSession::from_token(&token), Some(session));
    for malformed in [
        // A 64-bit nonce, the earlier format.
        "rcs1.0123456789abcdef.7.42.fffffffffffffffe",
        // Uppercase, a sign, leading zeros, extra parts.
        "rcs1.0123456789ABCDEF.7.42.fffffffffffffffffffffffffffffffe",
        "rcs1.0123456789abcdef.+7.42.fffffffffffffffffffffffffffffffe",
        "rcs1.0123456789abcdef.07.42.fffffffffffffffffffffffffffffffe",
        "rcs1.0123456789abcdef.7.42.fffffffffffffffffffffffffffffffe.0",
    ] {
        assert_eq!(
            super::CookieSession::from_token(malformed),
            None,
            "{malformed}"
        );
    }
}
