use super::*;
use std::time::UNIX_EPOCH;
#[test]
fn remote_token_expiration_boundaries() {
    for arcgis in [false, true] {
        let key = if arcgis { "expires" } else { "expires_in" };
        for value in [
            serde_json::json!(-1),
            serde_json::json!(1.5),
            serde_json::json!("NaN"),
            serde_json::json!("inf"),
            serde_json::json!("18446744073709551616"),
            Value::Null,
        ] {
            assert!(matches!(
                token_seconds(&serde_json::json!({key: value}), arcgis, 300, UNIX_EPOCH),
                Err(EngineError::Authentication(_))
            ));
        }
        for value in [0, 1, u64::MAX] {
            let seconds =
                token_seconds(&serde_json::json!({key: value}), arcgis, 300, UNIX_EPOCH).unwrap();
            assert_eq!(seconds, if arcgis { value / 1_000 } else { value });
            assert_eq!(
                crate::temporal::token_expiry(Instant::now(), seconds).is_some(),
                value != u64::MAX
            );
        }
        assert_eq!(
            token_seconds(&serde_json::json!({}), arcgis, 300, UNIX_EPOCH).unwrap(),
            300
        );
    }
}
