use std::time::Duration;

use super::{Backoff, dyadic, rate_interval};

#[test]
fn rate_intervals_are_exact_or_refused() {
    assert_eq!(rate_interval(1.0), Some(Duration::from_secs(1)));
    assert_eq!(rate_interval(1e9), Some(Duration::from_nanos(1)));
    // 10^9 / 3 = 333 333 333.3... ns, rounded up: never faster.
    assert_eq!(rate_interval(3.0), Some(Duration::from_nanos(333_333_334)));
    assert_eq!(rate_interval(0.5), Some(Duration::from_secs(2)));
    // Shorter than one nanosecond.
    assert_eq!(rate_interval(2e9), None);
    assert_eq!(rate_interval(1e9_f64.next_up()), None);
    assert_eq!(rate_interval(f64::MAX), None);
    // Longer than u64::MAX nanoseconds: 2^-35 per second is an interval
    // of 10^9 · 2^35 ns, about 1 089 years, which a Duration could hold
    // but the declared domain does not.
    assert_eq!(rate_interval(2_f64.powi(-35)), None);
    assert_eq!(rate_interval(f64::MIN_POSITIVE), None);
    assert_eq!(rate_interval(5e-324), None);
    assert_eq!(rate_interval(5e-11), None);
    assert!(rate_interval(6e-11).is_some());
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(rate_interval(invalid), None, "{invalid}");
    }
}

#[test]
fn the_longest_accepted_interval_is_at_most_u64_max_nanoseconds() {
    // The smallest accepted rate r satisfies 10^9 / r <= u64::MAX, i.e.
    // 10^9 · 2^k <= u64::MAX · m for r = m / 2^k: found from the declared
    // limit, not from the implementation.
    let accepted = |rate: f64| {
        let (mantissa, exponent) = dyadic(rate).unwrap();
        assert!(exponent < 0);
        (1_000_000_000_u128 << exponent.unsigned_abs())
            <= u128::from(u64::MAX) * u128::from(mantissa)
    };
    #[allow(clippy::cast_precision_loss)]
    let mut rate = 1e9 / u64::MAX as f64;
    while accepted(rate) {
        rate = rate.next_down();
    }
    while !accepted(rate) {
        rate = rate.next_up();
    }
    let longest = rate_interval(rate).unwrap();
    assert!(longest.as_nanos() <= u128::from(u64::MAX));
    // One ulp of the rate is about 2^-87 per second: the interval it
    // spans is a few thousand nanoseconds at this scale.
    assert!(longest.as_nanos() > u128::from(u64::MAX) - (1 << 20));
    assert_eq!(rate_interval(rate.next_down()), None);
}

fn sequence(base: u64, factor: f64, max: u64, steps: usize) -> Vec<u64> {
    let mut backoff = Backoff::new(base, factor, max).unwrap();
    (0..steps).map(|_| backoff.next_ms()).collect()
}

#[test]
fn a_small_base_with_a_fractional_factor_reaches_the_cap() {
    // floor(1.5^n): 1, 1, 2, 3, 5, 7, 11, ... and the cap at n = 26.
    // 1.5^n is exact in f64 for these n (3^n < 2^53).
    let delays = sequence(1, 1.5, 30_000, 30);
    let mut ideal = 1.0_f64;
    for (step, delay) in delays.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let expected = (ideal.floor() as u64).min(30_000);
        assert_eq!(*delay, expected, "step {step}");
        ideal *= 1.5;
    }
    assert_eq!(delays.get(25), Some(&25_251));
    assert_eq!(delays.get(26), Some(&30_000));
}

#[test]
fn the_smallest_factor_above_one_still_grows() {
    let base = 1_u64 << 62;
    let delays = sequence(base, 1.0 + f64::EPSILON, u64::MAX, 4);
    // base · 2^-52 = 1 024 ms more per step.
    assert_eq!(delays, vec![base, base + 1_024, base + 2_048, base + 3_072]);
}

#[test]
fn backoff_with_a_zero_base_never_waits() {
    assert_eq!(sequence(0, f64::MAX, 30_000, 10), vec![0; 10]);
    assert_eq!(sequence(1, f64::MAX, 30_000, 3), vec![1, 30_000, 30_000]);
    assert_eq!(
        sequence(500, 2.0, 30_000, 8),
        vec![500, 1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]
    );
    assert_eq!(sequence(u64::MAX, 2.0, u64::MAX, 2), vec![u64::MAX; 2]);
    assert_eq!(sequence(7, 1.0, 30_000, 3), vec![7; 3]);
    assert_eq!(sequence(40_000, 1.0, 30_000, 2), vec![30_000; 2]);
    assert!(Backoff::new(1, 0.5, 10).is_none());
    assert!(Backoff::new(1, f64::NAN, 10).is_none());
    assert!(Backoff::new(1, f64::INFINITY, 10).is_none());
}

#[test]
fn dyadic_decomposition_is_exact() {
    for value in [
        1.0,
        0.5,
        3.0,
        1e9,
        2.5e-11,
        f64::MIN_POSITIVE,
        5e-324,
        f64::MAX,
    ] {
        let (mantissa, exponent) = dyadic(value).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let rebuilt = (mantissa as f64) * 2_f64.powi(exponent);
        if exponent > -1022 && exponent < 970 {
            assert_eq!(rebuilt, value);
        }
    }
}
