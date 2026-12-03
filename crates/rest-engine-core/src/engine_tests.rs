use std::collections::BTreeMap;

use serde_json::json;

use super::{
    evaluate_application_success, is_disallowed_idempotency_header, is_sensitive_header_name,
    link_header_target, map_value, names_an_idempotency_key, render_template, resolve_parameters,
    selected_response_headers,
};
use crate::{ConnectionConfig, OutputMapping, ParameterLocation, ParameterMode, ParameterSpec};

#[test]
fn scoped_idempotency_digest_keeps_its_lowercase_zero_padded_encoding() {
    let options = crate::ExecutionOptions {
        idempotency_key: Some("key".to_owned()),
        ..Default::default()
    };
    // Independent SHA-256 vector for the domain, key and index, including
    // both NUL separators. The expected bytes are not computed by sha2.
    assert_eq!(
        super::scoped_execution_options(&options, 7)
            .idempotency_key
            .as_deref(),
        Some("plenora-df7c0788629c00c65922b16471036a7697997de97e79e1193460292603959a7b")
    );
}

#[test]
fn renders_url_parameters_and_tracks_consumed_keys() {
    let parameters = json!({"id": "a/b", "query": "rust"})
        .as_object()
        .unwrap()
        .clone();
    let (url, consumed) = render_template("https://example.com/{id}", &parameters, true);
    assert_eq!(url, "https://example.com/a%2Fb");
    assert!(consumed.contains("id"));
    assert!(!consumed.contains("query"));
}

#[test]
fn resolves_mapped_and_fixed_parameters() {
    let connection = ConnectionConfig {
        parameters: vec![
            ParameterSpec {
                name: "user_id".to_owned(),
                mode: ParameterMode::Mapped,
                source: Some("user.id".to_owned()),
                value: None,
                required: true,
                location: ParameterLocation::Auto,
                query_serialization: None,
            },
            ParameterSpec {
                name: "limit".to_owned(),
                mode: ParameterMode::Fixed,
                source: None,
                value: Some(json!(10)),
                required: false,
                location: ParameterLocation::Auto,
                query_serialization: None,
            },
        ],
        ..ConnectionConfig::default()
    };
    let source = json!({"user": {"id": 42}}).as_object().unwrap().clone();
    let parameters = resolve_parameters(&connection, &source).unwrap();
    assert_eq!(parameters["user_id"], json!(42));
    assert_eq!(parameters["limit"], json!(10));
}

#[test]
fn maps_response_fields() {
    let mappings = vec![OutputMapping {
        path: "profile.name".to_owned(),
        column: "full_name".to_owned(),
        default: None,
    }];
    let mapped = map_value(&json!({"profile": {"name": "Ada"}}), &mappings);
    assert_eq!(mapped["full_name"], json!("Ada"));
}

#[test]
fn parses_link_headers_with_commas_and_multiple_relations() {
    let headers = BTreeMap::from([(
        "link".to_owned(),
        r#"<https://example.test/items?cursor=a,b>; rel="next alternate", </last>; rel=last"#
            .to_owned(),
    )]);
    assert_eq!(
        link_header_target(&headers, "NEXT").unwrap().as_deref(),
        Some("https://example.test/items?cursor=a,b")
    );
    assert_eq!(
        link_header_target(&headers, "last").unwrap().as_deref(),
        Some("/last")
    );
}

#[test]
fn a_quoted_relation_is_compared_without_its_escapes() {
    // Found by the property test against RFC 8288: the quoted-pair was
    // compared as written, so the next page was never found and the
    // pagination ended as if the service had no more pages.
    let headers = BTreeMap::from([(
        "link".to_owned(),
        r#"</a>; rel="n\ext", </b>; rel="http://example.com/\Rel""#.to_owned(),
    )]);
    assert_eq!(
        link_header_target(&headers, "next").unwrap().as_deref(),
        Some("/a")
    );
    assert_eq!(
        link_header_target(&headers, "http://example.com/Rel")
            .unwrap()
            .as_deref(),
        Some("/b")
    );
}

#[test]
fn only_the_first_rel_parameter_of_a_link_counts() {
    // Found by the property test against RFC 8288: a second rel in the
    // same link value was honoured, so a link declared as prev was
    // followed as the next page.
    let headers = BTreeMap::from([(
        "link".to_owned(),
        "</prev>; rel=prev; rel=next, </next>; rel=next".to_owned(),
    )]);
    assert_eq!(
        link_header_target(&headers, "next").unwrap().as_deref(),
        Some("/next")
    );
    let headers = BTreeMap::from([("link".to_owned(), "</prev>; rel=prev; rel=next".to_owned())]);
    assert_eq!(link_header_target(&headers, "next").unwrap(), None);
}

#[test]
fn idempotency_header_exception_is_granted_only_to_idempotency_names() {
    for name in [
        "Idempotency-Key",
        " Idempotency-Key ",
        "idempotence-key",
        "X-Idempotency-Key",
        "Request-Id",
    ] {
        assert!(
            !is_disallowed_idempotency_header(name),
            "{name} names an idempotency key and must keep the exception"
        );
    }
    // The name is caller configured, so the exception must not become a way
    // of forwarding an auth header. Whitespace matters because
    // `apply_idempotency` trims before inserting the header.
    for name in [
        "Authorization",
        " Authorization ",
        "Authorization-Idempotency",
        "Idempotency-Authorization",
        "Cookie",
        "X-Idempotency-Token",
        "Proxy-Authorization",
        "   ",
        // Gluing the marker onto a credential, or splitting a compound
        // marker with it, must not buy the exception either.
        "AuthorizationIdempotency",
        "X-AuthIdempotency",
        "X-Api-Key-Idempotency",
        "Idempotency-Private-Key",
        "Idempotency-Session-Id",
        // The HTTP token grammar allows more than `-` and `_`, so a name
        // using other legal punctuation must be classified the same way.
        "Idempotency.Token",
        "X!Token",
        // Gluing the marker to the credential must not swallow it either.
        "IdempotencyToken",
        "IdempotencyAuthorization",
        "IdempotencyApiKey",
        "IdempotencyPassword",
    ] {
        assert!(
            is_disallowed_idempotency_header(name),
            "{name} reads as a credential and must lose the exception"
        );
    }
}

#[test]
fn the_cross_origin_exception_requires_naming_an_idempotency_key() {
    // Not being credential-shaped is not enough: the exception has to be
    // earned, or any header name would ride across an origin carrying a
    // caller-controlled value.
    for name in [
        "Idempotency-Key",
        "X-Idempotency-Key",
        "IdempotencyKey",
        "Request-Id",
    ] {
        assert!(
            names_an_idempotency_key(name),
            "{name} names an idempotency key"
        );
    }
    for name in [
        "X-Vendor-Code",
        "X-Trace",
        "Authorization",
        // Mentioning idempotency is not the same as naming a key.
        "Idempotency-Status",
    ] {
        assert!(
            !names_an_idempotency_key(name),
            "{name} must not earn the cross-origin exception"
        );
    }
}

#[test]
fn sensitive_header_classification_matches_components_not_substrings() {
    for name in [
        "Authorization",
        "Proxy-Authorization",
        "WWW-Authenticate",
        "Cookie",
        "Set-Cookie",
        "X-Api-Key",
        "X-ApiKey",
        "X-Auth-Token",
        "X-Amz-Security-Token",
        "X-Secret",
        "X-Session-Id",
        "X-Request-Signature",
        "X_Access_Token",
        // Other legal HTTP token punctuation separates components too.
        "X.Token",
        "X!Api!Key",
        // Concatenated vendor spellings.
        "X-SessionToken",
        "X-ClientToken",
        "X-JWT",
        "X-Passphrase",
        // `key` is not a generic suffix, so the credential-bearing
        // spellings are enumerated; `X-Monkey` below must stay benign.
        "X-ClientKey",
        "X-ConsumerKey",
        "X-SessionKey",
        "X-SecretKey",
        "X-SigningKey",
        "X-SubscriptionKey",
        "X-AppKey",
        "X-AccountKey",
        "X-ServiceKey",
        "X-EncryptionKey",
        // A passkey is an authentication credential.
        "Passkey",
        "X-Passkey",
        "X-Passcode",
        // A one-time code is caught wherever its stem sits in the
        // component: alone, at the front, or at the end.
        "X-OTP",
        "X-TOTP",
        "X-HOTP",
        "X-OTPCode",
        "X-TOTPCode",
        "X-HOTPCode",
        "X-OTPValue",
        "X-VendorOTP",
        "X-Vendor-TOTP",
        "X-OTP-Code",
        // Plural spellings name the same credentials.
        "X-Api-Keys",
        "X-Access-Tokens",
        "X-Secrets",
        "X-SessionIDs",
        "X-Session-Ids",
        "X-Refresh-Tokens",
        "X-ClientSecrets",
        // The routing exemption is granted to verified full names only, so
        // an unrelated header carrying the same component keeps the
        // conservative treatment.
        "X-PartitionKey",
        "X-Master-PartitionKey",
    ] {
        assert!(is_sensitive_header_name(name), "{name} must be sensitive");
    }
    // Substring matching would classify these as credentials and either
    // reject a legitimate runtime request or silently drop the header.
    for name in [
        "ETag",
        "Content-Type",
        "X-RateLimit-Remaining",
        "Keep-Alive",
        "X-Author",
        "X-Authored-By",
        "X-Monkey",
        "X-Monkeys",
        "Retry-After",
        // Compound markers are matched against whole components, so a word
        // that merely contains one is not a credential.
        "X-Secretariat",
        "X-Tokenizer",
        // Documented routing identifiers, not secrets: Cosmos DB requires
        // them on ordinary document operations. Exempted by full name, so
        // the exemption covers exactly what was verified.
        "x-ms-documentdb-partitionkey",
        "x-ms-documentdb-raw-partitionkey",
    ] {
        assert!(
            !is_sensitive_header_name(name),
            "{name} must not be classified as a credential"
        );
    }
}

#[test]
fn response_header_capture_never_exposes_sensitive_values() {
    let headers = BTreeMap::from([
        ("etag".to_owned(), "abc".to_owned()),
        ("set-cookie".to_owned(), "secret=1".to_owned()),
    ]);
    assert_eq!(
        selected_response_headers(&headers, &["ETag".to_owned()]),
        BTreeMap::from([("etag".to_owned(), "abc".to_owned())])
    );
    assert_eq!(
        selected_response_headers(&headers, &["*".to_owned()]),
        BTreeMap::from([("etag".to_owned(), "abc".to_owned())])
    );
}

#[test]
fn the_remote_message_at_error_path_is_not_captured() {
    let connection = ConnectionConfig {
        response: crate::ResponseConfig {
            error_path: Some("error".to_owned()),
            ..crate::ResponseConfig::default()
        },
        ..ConnectionConfig::default()
    };
    let response = json!({"error": {"message": "user abc123 not found at 10.0.0.7"}});
    let Err(crate::EngineError::Application(detail)) =
        evaluate_application_success(&response, &connection)
    else {
        panic!("an error at error_path must fail the request");
    };
    assert_eq!(detail.text(), "the response reports an error at error_path");
    let debug = format!("{detail:?}");
    assert!(
        !debug.contains("abc123") && !debug.contains("10.0.0.7"),
        "{debug}"
    );
}
