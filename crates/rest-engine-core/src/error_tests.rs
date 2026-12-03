use super::{EngineError, ErrorDetail};

#[test]
fn event_reduction_preserves_the_whole_tuple() {
    use super::{
        ErrorPhase as P, ExecutionEvent, FailureContext, RemoteEffect as E, RetryKind as R,
    };
    // Independent transition cases: cache-only, sent without a recorded
    // phase, later local refusal, known unknown and committed effects.
    let cases = [
        (
            EngineError::InvalidUrl("x".into()),
            None,
            false,
            P::Validate,
            E::None,
            R::Never,
        ),
        (
            EngineError::InvalidUrl("x".into()),
            Some(P::Connect),
            false,
            P::Connect,
            E::None,
            R::Never,
        ),
        (
            EngineError::InvalidUrl("x".into()),
            None,
            true,
            P::Read,
            E::Unknown,
            R::RequiresRecovery,
        ),
        (
            EngineError::InvalidUrl("x".into()),
            Some(P::Prepare),
            true,
            P::Prepare,
            E::Unknown,
            R::RequiresRecovery,
        ),
        (
            EngineError::CircuitOpen,
            Some(P::Read),
            false,
            P::Connect,
            E::None,
            R::Safe,
        ),
        (
            EngineError::CircuitOpen,
            Some(P::Read),
            true,
            P::Connect,
            E::Unknown,
            R::RequiresRecovery,
        ),
        (
            EngineError::Cancelled,
            Some(P::Read),
            true,
            P::Cleanup,
            E::Unknown,
            R::Quarantine,
        ),
        (
            EngineError::CleanupAfterPublish("x".into()),
            Some(P::Read),
            true,
            P::Cleanup,
            E::Committed,
            R::Never,
        ),
    ];
    for (variant, entered, sent, phase, effect, retry) in cases {
        let mut context = FailureContext::default();
        if sent {
            context.observe(ExecutionEvent::RequestSent);
        }
        if let Some(entered) = entered {
            context.observe(ExecutionEvent::Entered(entered));
        }
        let mut error = variant.execution_error(Some(7));
        context.apply(&mut error);
        assert_eq!(
            (error.phase, error.remote_effect, error.retry.kind),
            (phase, effect, retry)
        );
        let once = serde_json::to_value(&error).unwrap();
        context.apply(&mut error);
        assert_eq!(serde_json::to_value(&error).unwrap(), once);
        let payload = super::execution_error_payload(&error);
        assert_eq!(
            (payload.phase, payload.remote_effect, payload.retry.kind),
            (phase, effect, retry)
        );
        assert_eq!(payload.code, variant.payload().code);
        assert_eq!(error.input_index, Some(7));
    }
}

#[test]
fn local_failures_after_a_request_keep_the_remote_effect_honest() {
    use super::{ErrorCategory, ErrorPhase, RemoteEffect, RetryKind};
    // Shared runtime matrix, case 9a/9d: the request went out, the local
    // write failed; nothing proves the remote side did not act.
    let write = EngineError::DownloadWrite(ErrorDetail::from("disk full")).payload();
    assert_eq!(write.category, ErrorCategory::Io);
    assert_eq!(write.phase, ErrorPhase::Write);
    assert_eq!(write.remote_effect, RemoteEffect::Unknown);
    assert_eq!(write.retry.kind, RetryKind::RequiresRecovery);
    // Case 9e: published, then local cleanup failed.
    let cleanup =
        EngineError::CleanupAfterPublish(ErrorDetail::from("staging file kept")).payload();
    assert_eq!(cleanup.category, ErrorCategory::Io);
    assert_eq!(cleanup.phase, ErrorPhase::Cleanup);
    assert_eq!(cleanup.remote_effect, RemoteEffect::Committed);
    assert_eq!(cleanup.retry.kind, RetryKind::Never);
    // Case 7b: an expired deadline before invocation.
    let expired = EngineError::DeadlineExpired.payload();
    assert_eq!(expired.category, ErrorCategory::Timeout);
    assert_eq!(expired.phase, ErrorPhase::Validate);
    assert_eq!(expired.remote_effect, RemoteEffect::None);
    assert_eq!(expired.retry.kind, RetryKind::Never);
}

#[test]
fn display_is_the_static_public_message() {
    let errors = [
        EngineError::Transport(ErrorDetail::from("connection reset")),
        EngineError::Application(ErrorDetail::from("error_path reported a failure")),
        EngineError::InvalidResponse(ErrorDetail::at("response body is not valid JSON", 3, 7)),
        EngineError::CircuitOpen,
        EngineError::ChecksumMismatch,
    ];
    for error in errors {
        assert_eq!(error.to_string(), error.payload().message);
    }
}

#[test]
fn a_parse_detail_carries_only_its_position() {
    let detail = ErrorDetail::at("response body is not valid JSON", 3, 7);
    assert_eq!(detail.text(), "response body is not valid JSON");
    assert_eq!(detail.position(), Some((3, 7)));
    assert_eq!(ErrorDetail::from("x").position(), None);
}
