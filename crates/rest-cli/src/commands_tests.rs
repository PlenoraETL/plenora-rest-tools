use plenora_rest_core::{
    ErrorCategory, ExecutionMetrics, ExecutionOutput, ExecutionResult, ExecutionStatus,
};
use serde_json::{Value, json};

use super::{Document, OperationOutcome, capability_document, outcome_of, read_bounded};

#[test]
fn capabilities_add_the_cli_interface_and_surface() {
    let document = capability_document().unwrap();
    let interfaces = document["interfaces"].as_array().unwrap();
    assert_eq!(interfaces[0]["kind"], "rust");
    assert_eq!(
        interfaces[1],
        json!({"kind": "cli", "contract": "plenora-cli-v2", "version": 2, "artifact": "plenora-rest"})
    );
    for operation in document["operations"].as_array().unwrap() {
        assert_eq!(
            operation["surfaces"],
            json!(["rust", "cli", "python_sdk", "runtime"])
        );
    }
    assert_eq!(document["operations"].as_array().unwrap().len(), 5);
}

fn result(status: ExecutionStatus, errors: Value, recoveries: Value) -> ExecutionResult {
    let errors = serde_json::from_value::<Vec<Value>>(errors).unwrap();
    let recoveries = serde_json::from_value::<Vec<Value>>(recoveries).unwrap();
    ExecutionResult {
        schema_version: 1,
        status,
        output: ExecutionOutput::None,
        metrics: ExecutionMetrics::default(),
        responses: Vec::new(),
        errors: errors
            .into_iter()
            .map(|error| plenora_rest_core::ExecutionError {
                category: ErrorCategory::Execution,
                phase: plenora_rest_core::ErrorPhase::Read,
                remote_effect: plenora_rest_core::RemoteEffect::Unknown,
                retry: plenora_rest_core::RetryAdvice {
                    kind: plenora_rest_core::RetryKind::Never,
                },
                code: error["code"].as_str().unwrap().to_owned(),
                message: "m".to_owned(),
                input_index: Some(3),
                details: Default::default(),
            })
            .collect(),
        recoveries: recoveries
            .into_iter()
            .map(|recovery| plenora_rest_core::AsyncJobRecovery {
                contract: "plenora-rest-async-job-recovery-v1".to_owned(),
                job_id: recovery.as_str().unwrap().to_owned(),
                cancel_requested: false,
                cancel_accepted: None,
            })
            .collect(),
    }
}

#[test]
fn partial_results_are_successes() {
    let outcome = outcome_of(result(
        ExecutionStatus::Partial,
        json!([{"code": "HTTP_STATUS"}]),
        json!([]),
    ));
    let OperationOutcome::Success(value) = outcome else {
        panic!("partial must be a success envelope");
    };
    assert_eq!(value["status"], "partial");
    assert_eq!(value["errors"][0]["input_index"], 3);
}

#[test]
fn failures_carry_the_first_error_and_the_recovery_handles() {
    let outcome = outcome_of(result(
        ExecutionStatus::Failed,
        json!([{"code": "POLLING_TIMEOUT"}, {"code": "HTTP_STATUS"}]),
        json!(["job-1"]),
    ));
    let OperationOutcome::Failure(error) = outcome else {
        panic!("failed must be an error envelope");
    };
    assert_eq!(error.code, "POLLING_TIMEOUT");
    let value = serde_json::to_value(&error).unwrap();
    assert!(value.get("input_index").is_none());
    assert_eq!(value["details"]["async_jobs"][0]["job_id"], "job-1");
}

#[test]
fn a_failure_without_errors_is_internal() {
    let OperationOutcome::Failure(error) =
        outcome_of(result(ExecutionStatus::Failed, json!([]), json!([])))
    else {
        panic!("failed must be an error envelope");
    };
    assert_eq!(error.category, ErrorCategory::Internal);
}

#[tokio::test]
async fn reads_are_bounded_without_truncation() {
    let exact = read_bounded(&b"abcd"[..], 4, Document::Request).await;
    assert_eq!(exact.ok(), Some(b"abcd".to_vec()));
    let Err(OperationOutcome::Failure(error)) =
        read_bounded(&b"abcde"[..], 4, Document::Request).await
    else {
        panic!("an oversized input must be refused");
    };
    assert_eq!(error.category, ErrorCategory::ResourceLimit);
    assert_eq!(error.details["limit_bytes"], 4);
}
