use super::*;
#[test]
fn remote_time_calendar_horizon() {
    let last = UNIX_EPOCH
        .checked_add(Duration::from_secs(253_402_300_799))
        .unwrap();
    assert!(rfc3339(last).unwrap().starts_with("9999-12-31"));
    assert!(rfc3339(last.checked_add(Duration::from_secs(1)).unwrap()).is_none());
    assert!(deadline_after(Duration::MAX).is_none());
}
