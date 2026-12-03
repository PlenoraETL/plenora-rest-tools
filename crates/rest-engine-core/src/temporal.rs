//! Checked time arithmetic shared by the engine and workspace adapters.
//!
//! Active timers have a portable, explicit horizon. Passive elapsed-time
//! comparisons may retain the full u64 millisecond domain.

use std::time::{Duration, Instant, SystemTime};

pub(crate) use crate::exact::{Backoff, rate_interval};

/// Maximum active timer delay, in milliseconds (ten millennia).
pub const MAX_TIMER_MS: u64 = 315_537_897_599_000;

/// Lossless conversion of any u64 millisecond count, including passive ages.
pub const fn millis(value: u64) -> Duration {
    Duration::from_millis(value)
}

/// A portable timer delay; out-of-horizon values are refused, never shortened.
pub fn timer_millis(value: u64) -> Option<Duration> {
    (value <= MAX_TIMER_MS).then(|| millis(value))
}

/// Checked monotonic addition, also enforcing the portable timer horizon.
pub fn instant_after(now: Instant, delay: Duration) -> Option<Instant> {
    if delay > millis(MAX_TIMER_MS) {
        return None;
    }
    now.checked_add(delay)
}

/// Checked wall-clock addition, also enforcing the portable timer horizon.
pub fn system_after(now: SystemTime, delay: Duration) -> Option<SystemTime> {
    if delay > millis(MAX_TIMER_MS) {
        return None;
    }
    now.checked_add(delay)
}

/// Checked sum of active timer budgets.
pub fn timer_sum(left: Duration, right: Duration) -> Option<Duration> {
    left.checked_add(right)
        .filter(|sum| *sum <= millis(MAX_TIMER_MS))
}

/// Checked floating-point seconds for the campaign ticker; zero is refused.
pub fn positive_seconds(value: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(value)
        .ok()
        .filter(|duration| !duration.is_zero() && *duration <= millis(MAX_TIMER_MS))
}

/// Decimal remote seconds as milliseconds. Overflow is an explicit sentinel.
pub(crate) fn remote_seconds_ms(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    match value.parse::<u64>() {
        Ok(seconds) => Some(seconds.saturating_mul(1_000)),
        Err(error) if *error.kind() == std::num::IntErrorKind::PosOverflow => Some(u64::MAX),
        Err(_) => None,
    }
}

/// Saturating millisecond ceiling, so an HTTP-date retry never starts early.
pub(crate) fn ceil_millis(delay: Duration) -> u64 {
    let millis = delay
        .as_millis()
        .saturating_add(u128::from(!delay.subsec_nanos().is_multiple_of(1_000_000)));
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// ArcGIS absolute epoch milliseconds as whole remaining seconds.
pub(crate) fn epoch_ttl(now: SystemTime, expires_ms: u64) -> Option<u64> {
    let now_ms =
        u64::try_from(now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis()).ok()?;
    Some(expires_ms.saturating_sub(now_ms) / 1_000)
}

/// Reserve a rate slot without allowing the queue to exceed the timer horizon.
pub(crate) fn rate_slot(
    next: Instant,
    now: Instant,
    interval: Duration,
) -> Option<(Instant, Duration)> {
    let wait = next.saturating_duration_since(now);
    timer_sum(wait, interval)?;
    Some((instant_after(next.max(now), interval)?, wait))
}

/// Bounded circuit probe lease, an estimate rather than a remote deadline.
pub(crate) fn probe_lease(
    recovery: Duration,
    timeout: Duration,
    retry: Duration,
    attempts: u32,
    cap: Duration,
) -> Duration {
    recovery
        .max(timeout.saturating_add(retry).saturating_mul(attempts))
        .min(cap)
}

/// OAuth TTL including the refresh margin; never cache beyond the remote TTL.
pub(crate) fn token_expiry(now: Instant, seconds: u64) -> Option<Instant> {
    let delay = Duration::from_secs(seconds);
    if delay > millis(MAX_TIMER_MS) {
        return None;
    }
    let margin = (seconds / 10).clamp(1, 30);
    instant_after(now, Duration::from_secs(seconds.saturating_sub(margin)))
}

#[cfg(test)]
#[path = "temporal_tests.rs"]
mod tests;
