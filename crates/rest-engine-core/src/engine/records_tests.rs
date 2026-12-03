use super::*;
use serde_json::json;

fn request(options: Value, batch: Value) -> ExecutionRequest {
    serde_json::from_value(json!({"schema_version":1,"operation":"enrich",
        "connection":{"url":"https://example.com", "batch":batch}, "options":options}))
    .unwrap()
}

#[test]
fn plan_validation_preserves_dispatch_precedence() {
    let serial = request(
        json!({"enrichment_concurrency":7,"continue_on_error":false}),
        Value::Null,
    );
    assert!(matches!(
        RecordPlan::new(&serial).unwrap().executor,
        Executor::Serial
    ));
    let concurrent = request(
        json!({"enrichment_concurrency":7,"continue_on_error":true}),
        Value::Null,
    );
    assert!(matches!(
        RecordPlan::new(&concurrent).unwrap().executor,
        Executor::Concurrent(_)
    ));
    let invalid = request(json!({"enrichment_concurrency":0}), Value::Null);
    assert!(matches!(
        RecordPlan::new(&invalid),
        Err(EngineError::InvalidInput(_))
    ));
    let batch = request(
        json!({"enrichment_concurrency":0}),
        json!({"enabled":true,"max_size":2}),
    );
    let plan = RecordPlan::new(&batch).unwrap();
    assert!(matches!(plan.executor, Executor::Batch(_, _)));
    assert!(plan.connection.batch.is_none());
    let invalid_batch = request(json!({}), json!({"enabled":true,"max_size":0}));
    assert!(matches!(
        RecordPlan::new(&invalid_batch),
        Err(EngineError::InvalidInput(_))
    ));
}

#[test]
fn record_outcomes_preserve_empty_expanded_and_failed_rows() {
    let record: JsonObject = serde_json::from_value(json!({"id":7,"name":"local"})).unwrap();
    let empty = complete_record(3, &record, Ok(Vec::new()));
    assert_eq!(empty.rows, vec![record.clone()]);
    assert_eq!(empty.succeeded, 1);
    let additions = serde_json::from_value(json!([{"name":"remote"},{"extra":2}])).unwrap();
    let expanded = complete_record(3, &record, Ok(additions));
    assert_eq!(
        serde_json::to_value(expanded.rows).unwrap(),
        json!([{"id":7,"name":"remote"},{"id":7,"name":"local","extra":2}])
    );
    assert_eq!(expanded.succeeded, 2);
    let failed = complete_record(3, &record, Err(&EngineError::HttpStatus { status: 400 }));
    assert_eq!(failed.rows, vec![record]);
    assert_eq!(failed.succeeded, 0);
    assert_eq!(failed.error.unwrap().input_index, Some(3));
}
