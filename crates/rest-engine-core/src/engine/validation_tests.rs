use super::*;
use crate::temporal::MAX_TIMER_MS;
use serde_json::json;

#[test]
fn remote_time_wire_domain_is_not_truncated() {
    for literal in ["18446744073709551616", "-1", "1.5", "NaN", "Infinity"] {
        for name in [
            "connect_timeout_ms",
            "request_timeout_ms",
            "pool_idle_timeout_ms",
        ] {
            let input = format!("{{\"{name}\":{literal}}}");
            assert!(serde_json::from_str::<EngineConfig>(&input).is_err());
        }
        for (section, field) in [
            ("request", "timeout_ms"),
            ("retry", "backoff_base_ms"),
            ("retry", "max_backoff_ms"),
            ("retry", "max_retry_after_ms"),
            ("cache", "fresh_for_ms"),
            ("circuit_breaker", "recovery_timeout_ms"),
            ("polling", "interval_ms"),
            ("polling", "max_interval_ms"),
            ("polling", "max_wait_ms"),
        ] {
            let input = format!(
                "{{\"url\":\"https://example.com\",\"{section}\":{{\"{field}\":{literal}}}}}"
            );
            assert!(
                serde_json::from_str::<ConnectionConfig>(&input).is_err(),
                "{section}.{field}: {literal}"
            );
        }
    }
}

#[test]
fn remote_time_engine_fields() {
    for name in [
        "connect_timeout_ms",
        "request_timeout_ms",
        "pool_idle_timeout_ms",
    ] {
        for value in [0, 1, MAX_TIMER_MS, MAX_TIMER_MS + 1, u64::MAX] {
            let mut input = serde_json::to_value(EngineConfig::default()).unwrap();
            input[name] = json!(value);
            let config = serde_json::from_value(input).unwrap();
            assert_eq!(
                validate_engine_configuration(&config).is_ok(),
                value <= MAX_TIMER_MS && (value != 0 || name == "pool_idle_timeout_ms"),
                "{name}: {value}"
            );
        }
    }
}

#[test]
fn remote_time_request_fields() {
    for (section, field, zero_allowed) in [
        ("request", "timeout_ms", false),
        ("retry", "backoff_base_ms", true),
        ("retry", "max_backoff_ms", true),
        ("polling", "interval_ms", true),
        ("polling", "max_interval_ms", true),
        ("polling", "max_wait_ms", false),
        ("cancel", "timeout_ms", false),
    ] {
        for value in [0, 1, MAX_TIMER_MS, MAX_TIMER_MS + 1, u64::MAX] {
            let mut input = json!({"schema_version":1,"operation":"test","connection":{"url":"https://example.com"}});
            if section == "cancel" {
                input["connection"]["polling"] = json!({"cancel":{"timeout_ms":value}});
            } else {
                input["connection"][section] = json!({field:value});
            }
            let request: ExecutionRequest = serde_json::from_value(input).unwrap();
            assert_eq!(
                validate_execution_configuration(&request).is_ok(),
                value <= MAX_TIMER_MS && (zero_allowed || value != 0),
                "{section}.{field}: {value}"
            );
        }
    }
}
