use super::{BUCKETS, Histogram, bucket_index, bucket_upper_bound, median, trend};

#[test]
fn buckets_cover_every_value_and_bound_it_from_above() {
    let probes = [
        0_u64,
        1,
        63,
        64,
        65,
        127,
        128,
        1_000,
        65_535,
        1 << 40,
        u64::MAX - 1,
        u64::MAX,
    ];
    for value in probes {
        let index = bucket_index(value);
        assert!(index < BUCKETS, "indice fuori dall'istogramma");
        let upper = bucket_upper_bound(index);
        assert!(upper >= value);
        if value >= 64 {
            // Larghezza relativa del bucket al più 1/64.
            assert!(upper - value <= value / 64, "bucket troppo largo");
        } else {
            assert_eq!(upper, value);
        }
    }
    assert_eq!(bucket_index(u64::MAX), BUCKETS - 1);
}

#[test]
fn percentiles_follow_the_nearest_rank_rule() {
    let mut histogram = Histogram::default();
    for value in 1..=100_u64 {
        histogram.record(value);
    }
    // Fino a 127 i bucket sono larghi 1, quindi i percentili sono esatti
    // e mai oltre il massimo osservato.
    assert_eq!(histogram.percentile(500), Some(50));
    assert_eq!(histogram.percentile(990), Some(99));
    assert_eq!(histogram.percentile(1_000), Some(100));
    assert_eq!(Histogram::default().percentile(500), None);
    assert_eq!(histogram.percentile(0), None);
}

#[test]
fn a_linear_leak_is_seen_as_growth_and_a_plateau_is_not() {
    let leak: Vec<(f64, u64)> = (0..100_u32)
        .map(|step| (f64::from(step) * 60.0, 1_000 + u64::from(step) * 10))
        .collect();
    let leaking = trend(&leak, 600.0, 0.2);
    assert!(leaking.growth.unwrap_or_default() > 500);
    assert!(leaking.slope_per_hour.unwrap_or_default() > 500.0);

    let plateau: Vec<(f64, u64)> = (0..100_u32)
        .map(|step| (f64::from(step) * 60.0, 5_000 + u64::from(step % 3)))
        .collect();
    let flat = trend(&plateau, 600.0, 0.2);
    assert!(flat.growth.unwrap_or_default().abs() <= 2);
    assert!(flat.slope_per_hour.unwrap_or_default().abs() < 5.0);
    assert_eq!(median(&[3, 1, 2, 4]), Some(2));
}
