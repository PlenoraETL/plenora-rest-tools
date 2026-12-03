use std::path::PathBuf;

use super::{RuntimeResources, validate_reference};
use crate::error::ErrorDetail;
use crate::{AuthConfig, EngineError};

struct EmptyResources;

impl RuntimeResources for EmptyResources {
    fn resolve_credentials(&self, _reference: &str) -> Result<AuthConfig, EngineError> {
        Ok(AuthConfig::None)
    }

    fn resolve_artifact_source(&self, _reference: &str) -> Result<PathBuf, EngineError> {
        Err(EngineError::InvalidInput(ErrorDetail::from(
            "missing source",
        )))
    }

    fn resolve_artifact_sink(&self, _reference: &str) -> Result<PathBuf, EngineError> {
        Err(EngineError::InvalidInput(ErrorDetail::from("missing sink")))
    }
}

#[test]
fn a_later_limit_keeps_the_omitted_recovery_count() {
    use super::*;
    let payload = EngineError::Timeout.payload();
    let first = crate::ExecutionError {
        category: payload.category,
        phase: payload.phase,
        remote_effect: payload.remote_effect,
        retry: payload.retry,
        code: payload.code,
        message: payload.message,
        input_index: Some(0),
        details: BTreeMap::from([("recoveries_omitted".to_owned(), Value::from(7))]),
    };
    let mut limit = first.clone();
    limit.category = ErrorCategory::ResourceLimit;
    limit.code = "RESPONSE_TOO_LARGE".to_owned();
    limit.details.clear();
    let request = RuntimeMessage {
        schema_version: 1,
        contract: RUNTIME_INTERFACE_CONTRACT.to_owned(),
        kind: RuntimeMessageKind::Request,
        content_type: JSON_CONTENT_TYPE.to_owned(),
        metadata: BTreeMap::new(),
        payload: Value::Null,
    };
    for status in [ExecutionStatus::Partial, ExecutionStatus::Failed] {
        let result = ExecutionResult {
            schema_version: 1,
            status,
            output: crate::ExecutionOutput::None,
            metrics: Default::default(),
            responses: vec![],
            errors: vec![first.clone(), limit.clone()],
            recoveries: vec![],
        };
        let response = execution_message(&request, EXECUTION_RESULT_CONTRACT, result);
        assert_eq!(response.kind, RuntimeMessageKind::Error);
        assert_eq!(response.payload["category"], "resource_limit");
        assert_eq!(response.payload["details"]["recoveries_omitted"], 7);
    }
}

#[test]
fn runtime_references_are_opaque_and_not_paths() {
    for accepted in [
        "artifact://tenant/item",
        "secret://rest/vector",
        "artifact:tenant-a/8d936f1d",
        "s3+v2://bucket/key.csv",
        "artifact://tenant/$HOME/report",
        "artifact://tenant/a..b",
    ] {
        assert!(validate_reference(accepted).is_ok(), "{accepted}");
    }
    for refused in [
        "",
        "../private/file",
        "./report.csv",
        "C:\\private\\file",
        "c:/private/file",
        "/etc/passwd",
        "dir/report.csv",
        "report.csv",
        "~/report.csv",
        "\\\\server\\share",
        "file:///etc/passwd",
        "FILE:x",
        "artifact://tenant/../other",
        "artifact://tenant/.",
        "artifact:..",
        "artifact://tenant/%2e%2e/x",
        "artifact://tenant/%2E",
        "artifact://tenant/a b",
        "artifact://tenant/a\u{1f}b",
        "artifact://tenant\\x",
        "artifact://",
        "artifact:",
        "a://x",
        "Artifact://x",
        "1rtifact://x",
    ] {
        assert!(validate_reference(refused).is_err(), "{refused:?}");
    }
    let too_long = format!("artifact://{}", "a".repeat(super::MAX_REFERENCE_BYTES));
    assert!(validate_reference(&too_long).is_err());
    let _resources = EmptyResources;
}
