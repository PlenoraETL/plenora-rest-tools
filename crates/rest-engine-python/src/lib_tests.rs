#[test]
fn native_config_rejects_duplicates() {
    let result = super::parse_config(Some(
        r#"{"allow_private_networks":false,"allow_private_networks":true}"#,
    ));
    let super::EngineError::InvalidInput(detail) = result.unwrap_err() else {
        panic!("wrong error");
    };
    assert_eq!(
        detail.text(),
        "control document contains duplicate JSON members"
    );
    assert!(super::parse_config(Some("{}")).is_ok());
}
