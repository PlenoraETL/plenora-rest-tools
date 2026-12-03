use serde_json::json;

use super::{get, is_valid};

#[test]
fn supports_dot_and_bracket_paths() {
    let value = json!({
        "data": {
            "items": [
                {"name": "Ada", "kind": "person"},
                {"name": "Grace", "kind": "admin"}
            ]
        }
    });
    assert_eq!(get(&value, "$.data.items[0].name"), Some(&json!("Ada")));
    assert_eq!(get(&value, "data['items'][0].name"), Some(&json!("Ada")));
    assert_eq!(get(&value, "data.items[-1].name"), Some(&json!("Grace")));
    assert_eq!(
        get(&value, "data.items[kind=admin].name"),
        Some(&json!("Grace"))
    );
    assert_eq!(
        get(&value, "data.items[kind='person'].name"),
        Some(&json!("Ada"))
    );
    assert_eq!(get(&value, "$"), Some(&value));
    assert_eq!(get(&value, "missing"), None);
}

#[test]
fn malformed_paths_are_not_valid() {
    for path in ["a[", "a[0", "[]", "[ ]", "a[=b]", "a[b=]", "a[unquoted]"] {
        assert!(!is_valid(path), "{path:?} must be refused");
        assert_eq!(get(&json!({"a": 1}), path), None);
    }
    for path in [
        "", "$", "a", "$.a.b", "a[0]", "a[-1]", "a['b']", "a[k=v]", "a..b",
    ] {
        assert!(is_valid(path), "{path:?} must be accepted");
    }
}
