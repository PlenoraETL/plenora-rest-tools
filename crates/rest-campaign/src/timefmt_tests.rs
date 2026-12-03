use super::rfc3339;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn known_instants_are_formatted_exactly() {
    assert_eq!(
        rfc3339(UNIX_EPOCH).as_deref(),
        Some("1970-01-01T00:00:00.000Z")
    );
    // 2000-02-29T12:00:00.250Z: anno bisestile secolare.
    let leap = UNIX_EPOCH + Duration::from_millis(951_825_600_250);
    assert_eq!(rfc3339(leap).as_deref(), Some("2000-02-29T12:00:00.250Z"));
    // 2026-10-05T23:59:59.999Z
    let recent = UNIX_EPOCH + Duration::from_millis(1_791_244_799_999);
    assert_eq!(rfc3339(recent).as_deref(), Some("2026-10-05T23:59:59.999Z"));
}
