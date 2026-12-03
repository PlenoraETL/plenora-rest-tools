use super::*;

#[test]
fn decisions_preserve_method_budget_status_and_failure_boundaries() {
    for (method, opt_in, allowed) in [
        (HttpMethod::Get, false, true),
        (HttpMethod::Post, false, false),
        (HttpMethod::Post, true, true),
    ] {
        let policy = RetryPolicy {
            max_attempts: 2,
            retry_non_idempotent: opt_in,
            retry_on_status: vec![503],
            backoff_base_ms: 7,
            ..RetryPolicy::default()
        };
        for attempt in [1, 2] {
            for (outcome, eligible) in [
                (
                    AttemptOutcome::Response {
                        status: 503,
                        retry_after_ms: None,
                    },
                    true,
                ),
                (
                    AttemptOutcome::Response {
                        status: 200,
                        retry_after_ms: None,
                    },
                    false,
                ),
                (AttemptOutcome::Failed(&EngineError::Timeout), true),
                (AttemptOutcome::Failed(&EngineError::Cancelled), false),
            ] {
                let mut session = RetrySession::new(&policy, &method).unwrap();
                let decision = session.decide(attempt, outcome);
                assert_eq!(
                    matches!(decision, RetryDecision::After(_)),
                    allowed && attempt == 1 && eligible
                );
                if let RetryDecision::After(delay) = decision {
                    assert_eq!(delay, Duration::from_millis(7));
                }
            }
        }
    }
}

#[test]
fn refused_outcomes_do_not_consume_backoff_and_zero_budget_still_sends_once() {
    let policy = RetryPolicy {
        max_attempts: 4,
        backoff_base_ms: 7,
        backoff_factor: 2.0,
        max_retry_after_ms: 20,
        respect_retry_after: true,
        retry_on_status: vec![503],
        ..RetryPolicy::default()
    };
    let mut session = RetrySession::new(&policy, &HttpMethod::Get).unwrap();
    for (status, header, expected) in [
        (200, None, None),
        (503, Some(21), None),
        (503, Some(3), Some(3)),
        (503, None, Some(14)),
    ] {
        let actual = match session.decide(
            1,
            AttemptOutcome::Response {
                status,
                retry_after_ms: header,
            },
        ) {
            RetryDecision::Stop => None,
            RetryDecision::After(delay) => Some(delay.as_millis()),
        };
        assert_eq!(actual, expected);
    }
    let zero = RetryPolicy {
        max_attempts: 0,
        ..policy
    };
    let mut session = RetrySession::new(&zero, &HttpMethod::Get).unwrap();
    assert_eq!(session.attempts().collect::<Vec<_>>(), vec![1]);
    assert!(matches!(
        session.decide(1, AttemptOutcome::Failed(&EngineError::Timeout)),
        RetryDecision::Stop
    ));
}
