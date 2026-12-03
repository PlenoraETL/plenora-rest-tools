use super::validate;

#[test]
fn recursive_unique_members() {
    for input in [
        r#"{"secret":1,"secret":2}"#,
        r#"{"a":[{"secret":1,"secr\u0065t":2}]}"#,
    ] {
        assert_eq!(
            validate(input.as_bytes()).map_err(|error| error.message),
            Err("control document contains duplicate JSON members")
        );
    }
    assert!(validate(br#"{"a":[{"x":null},{"x":true}],"b":[1,-2,1.5,"s"]}"#).is_ok());
    for input in ["{} {}", "{", "[", "1e999"] {
        assert_eq!(
            validate(input.as_bytes()).map_err(|error| error.message),
            Err("control document is not valid JSON")
        );
    }
}
