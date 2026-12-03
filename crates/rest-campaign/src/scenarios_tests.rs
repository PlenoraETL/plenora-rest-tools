use super::{Scenario, uuid};
use crate::rng::SplitMix64;

#[test]
fn names_round_trip_and_are_unique() {
    let mut seen = std::collections::BTreeSet::new();
    for scenario in Scenario::ALL {
        assert_eq!(Scenario::from_name(scenario.name()), Some(*scenario));
        assert!(seen.insert(scenario.name()));
    }
    assert_eq!(Scenario::from_name("inesistente"), None);
}

#[test]
fn generated_uuids_are_canonical_v4() {
    let mut rng = SplitMix64::new(1);
    for _ in 0..100 {
        let value = uuid(&mut rng);
        assert_eq!(value.len(), 36);
        assert_eq!(&value[14..15], "4");
        assert!(matches!(&value[19..20], "8" | "9" | "a" | "b"));
        assert!(
            value
                .bytes()
                .all(|byte| byte == b'-' || byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
    }
}
