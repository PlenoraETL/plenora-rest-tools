use super::{SplitMix64, derive};

#[test]
fn the_sequence_is_fixed_by_the_seed() {
    let mut first = SplitMix64::new(42);
    let mut second = SplitMix64::new(42);
    for _ in 0..1_000 {
        assert_eq!(first.next_u64(), second.next_u64());
    }
    // Valore di riferimento di SplitMix64 per seed 0.
    assert_eq!(SplitMix64::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(derive(7, 3), derive(7, 3));
    assert_ne!(derive(7, 3), derive(7, 4));
}

#[test]
fn bounded_values_stay_in_range() {
    let mut rng = SplitMix64::new(9);
    for _ in 0..10_000 {
        assert!(rng.below(7) < 7);
        let value = rng.between(3, 5);
        assert!((3..=5).contains(&value));
    }
    assert_eq!(rng.below(0), 0);
    assert_eq!(rng.between(5, 5), 5);
    assert_eq!(rng.between(6, 2), 6);
}
