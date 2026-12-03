use super::{CAPABILITY_ATTRIBUTES_CONTRACT, capabilities};

#[test]
fn capability_document_is_complete_and_truthful() {
    let document = capabilities();
    assert_eq!(document.operations.len(), 5);
    assert!(document.operations.iter().all(|operation| {
        operation.attributes["contract"] == CAPABILITY_ATTRIBUTES_CONTRACT
            && operation.controls.cancellation
            && operation.controls.deadline
            && operation.controls.idempotency_key
    }));
}
