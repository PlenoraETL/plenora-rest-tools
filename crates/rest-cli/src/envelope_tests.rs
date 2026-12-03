use plenora_rest_core::ErrorCategory;
use serde_json::Value;

use super::{SERIALIZATION_FALLBACK, exit_code};

#[test]
fn exit_codes_follow_the_cli_projection() {
    let expected = [
        (ErrorCategory::InvalidPlan, 2),
        (ErrorCategory::InvalidConfiguration, 2),
        (ErrorCategory::Schema, 3),
        (ErrorCategory::DataMapping, 3),
        (ErrorCategory::Unsupported, 3),
        (ErrorCategory::ResourceLimit, 4),
        (ErrorCategory::Io, 5),
        (ErrorCategory::Protocol, 5),
        (ErrorCategory::Authentication, 5),
        (ErrorCategory::Authorization, 5),
        (ErrorCategory::Timeout, 5),
        (ErrorCategory::Transient, 5),
        (ErrorCategory::Execution, 6),
        (ErrorCategory::Internal, 70),
        (ErrorCategory::Cancelled, 130),
    ];
    for (category, code) in expected {
        assert_eq!(exit_code(category), code, "{category:?}");
        assert_ne!(exit_code(category), 0);
    }
}

#[test]
fn the_serialization_fallback_is_a_valid_error_envelope() {
    let document: Value = serde_json::from_str(SERIALIZATION_FALLBACK).unwrap();
    assert_eq!(document["status"], "error");
    assert_eq!(document["protocol_version"], 2);
    assert_eq!(document["component_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(document["error"]["category"], "internal");
}
