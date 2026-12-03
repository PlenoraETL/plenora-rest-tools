use super::*;

#[test]
fn remote_time_queue_epoch_and_lease_boundaries() {
    let now = Instant::now();
    let edge = instant_after(now, millis(MAX_TIMER_MS)).unwrap();
    assert!(rate_slot(now, now, Duration::ZERO).is_some());
    assert!(rate_slot(edge, now, Duration::ZERO).is_some());
    assert!(rate_slot(edge, now, millis(1)).is_none());
    assert!(rate_slot(now, now, Duration::MAX).is_none());
    assert_eq!(epoch_ttl(SystemTime::UNIX_EPOCH, 0), Some(0));
    assert_eq!(
        epoch_ttl(SystemTime::UNIX_EPOCH, u64::MAX),
        Some(u64::MAX / 1_000)
    );
    let later = SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(1))
        .unwrap();
    assert_eq!(epoch_ttl(later, 0), Some(0));
    let cap = Duration::from_secs(900);
    for value in [0, 1, u64::MAX] {
        let duration = millis(value);
        let expected = duration
            .saturating_add(duration)
            .saturating_mul(u32::MAX)
            .max(duration)
            .min(cap);
        assert_eq!(
            probe_lease(duration, duration, duration, u32::MAX, cap),
            expected
        );
    }
    assert_eq!(ceil_millis(Duration::from_nanos(1)), 1);
    assert_eq!(ceil_millis(Duration::from_millis(1)), 1);
    assert_eq!(ceil_millis(Duration::MAX), u64::MAX);
}

#[test]
fn remote_time_boundaries() {
    let now = Instant::now();
    for value in [0, 1, MAX_TIMER_MS, MAX_TIMER_MS + 1, u64::MAX] {
        assert_eq!(timer_millis(value).is_some(), value <= MAX_TIMER_MS);
        assert_eq!(
            instant_after(now, millis(value)).is_some(),
            value <= MAX_TIMER_MS
        );
        assert_eq!(
            system_after(SystemTime::UNIX_EPOCH, millis(value)).is_some(),
            value <= MAX_TIMER_MS
        );
    }
    assert_eq!(token_expiry(now, 0), Some(now));
    assert_eq!(token_expiry(now, 1), Some(now));
    assert!(token_expiry(now, MAX_TIMER_MS / 1_000).is_some());
    assert!(token_expiry(now, MAX_TIMER_MS / 1_000 + 1).is_none());
    assert!(token_expiry(now, u64::MAX).is_none());
    for value in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.0,
        0.0,
        f64::MAX,
        f64::MIN_POSITIVE,
    ] {
        assert!(positive_seconds(value).is_none());
    }
    assert_eq!(positive_seconds(1.0), Some(Duration::from_secs(1)));
    assert!(timer_sum(millis(MAX_TIMER_MS), millis(1)).is_none());
    assert!(timer_sum(Duration::MAX, Duration::MAX).is_none());
    for (value, expected) in [
        ("0", Some(0)),
        ("18446744073709551615", Some(u64::MAX)),
        ("18446744073709551616", Some(u64::MAX)),
        ("NaN", None),
        ("-1", None),
    ] {
        assert_eq!(remote_seconds_ms(value), expected);
    }
}
