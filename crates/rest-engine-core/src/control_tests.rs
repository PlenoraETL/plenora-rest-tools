use super::*;
use std::cell::Cell;

#[test]
fn remote_time_deadline_calendar_boundaries() {
    for value in ["1970-01-01T00:00:00Z", "9999-12-31T23:59:59Z"] {
        assert!(parse_deadline(value).is_ok());
    }
    for value in ["10000-01-01T00:00:00Z", "NaN", "-1", "infinity"] {
        assert!(matches!(
            parse_deadline(value),
            Err(EngineError::InvalidInput(_))
        ));
    }
}

#[tokio::test(start_paused = true)]
async fn admission_and_running_control_have_explicit_precedence() {
    let token = CancellationToken::new();
    token.cancel();
    let control = ExecutionControl {
        cancellation: token,
        deadline: Some(Instant::now() - Duration::from_secs(1)),
    };
    assert!(matches!(
        control.check_admission(),
        Err(EngineError::DeadlineExpired)
    ));
    let polled = Cell::new(false);
    let outcome = control
        .run(async {
            polled.set(true);
        })
        .await;
    assert!(matches!(outcome, ControlOutcome::Cancelled));
    assert!(
        !polled.get(),
        "cancellation must win even over ready work and deadline"
    );
}

#[tokio::test(start_paused = true)]
async fn the_same_race_handles_absent_and_elapsed_deadlines() {
    let control = ExecutionControl::default();
    assert!(matches!(
        control.run(async { 7 }).await,
        ControlOutcome::Finished(7)
    ));
    let control = ExecutionControl {
        deadline: Some((tokio::time::Instant::now() + Duration::from_secs(10)).into_std()),
        ..ExecutionControl::default()
    };
    assert!(matches!(
        control.run(pending::<()>()).await,
        ControlOutcome::Deadline
    ));
}

#[tokio::test]
async fn cancellation_during_execution_drops_the_inflight_future() {
    struct Dropped<'a>(&'a Cell<bool>);
    impl Drop for Dropped<'_> {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    let dropped = Cell::new(false);
    let control = ExecutionControl::default();
    let work = async {
        let _guard = Dropped(&dropped);
        control.cancellation.cancel();
        pending::<()>().await;
    };
    assert!(matches!(control.run(work).await, ControlOutcome::Cancelled));
    assert!(dropped.get());
}
