include!("../tests/support/injected_transport.rs");
include!("../tests/support/frozen_retry.rs");
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    time::{Duration, UNIX_EPOCH},
};

use super::{
    EXECUTION_TALLY, ExecutionTally, RECORD_SCOPE, enter_phase, is_public_address,
    parse_retry_after, same_origin,
};
use crate::ErrorPhase;
use reqwest::Url;
use std::sync::Arc;

#[tokio::test]
async fn records_never_move_the_phase_of_the_execution() {
    // Determinism: inside a record scope only the record's phase moves,
    // whatever order concurrent records run in; the execution's phase
    // moves only outside any record.
    let tally = Arc::new(ExecutionTally::default());
    EXECUTION_TALLY
        .scope(tally.clone(), async {
            enter_phase(ErrorPhase::Prepare);
            RECORD_SCOPE
                .scope(Arc::from([0_usize]), async {
                    enter_phase(ErrorPhase::Read);
                })
                .await;
            RECORD_SCOPE
                .scope(Arc::from([1_usize, 2]), async {
                    enter_phase(ErrorPhase::Connect);
                })
                .await;
        })
        .await;
    assert_eq!(tally.phase(None), Some(ErrorPhase::Prepare));
    assert_eq!(tally.phase(Some(0)), Some(ErrorPhase::Read));
    assert_eq!(tally.phase(Some(1)), Some(ErrorPhase::Connect));
    assert_eq!(tally.phase(Some(2)), Some(ErrorPhase::Connect));
    assert_eq!(tally.phase(Some(3)), None);
}

#[test]
fn blocks_non_public_addresses() {
    assert!(!is_public_address(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    assert!(!is_public_address(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))));
    assert!(!is_public_address(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(is_public_address(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
}

#[test]
fn redirects_must_keep_the_origin() {
    let origin = Url::parse("https://example.com/path").unwrap();
    assert!(same_origin(
        &origin,
        &Url::parse("https://example.com/next").unwrap()
    ));
    assert!(!same_origin(
        &origin,
        &Url::parse("https://other.example/next").unwrap()
    ));
}

#[test]
fn remote_time_headers_and_cookies() {
    use reqwest::cookie::CookieStore;
    for (text, expected) in [
        ("0", Some(0)),
        ("18446744073709551", Some(18_446_744_073_709_551_000)),
        ("18446744073709552", Some(u64::MAX)),
        ("18446744073709551615", Some(u64::MAX)),
        ("18446744073709551616", Some(u64::MAX)),
        ("NaN", None),
        ("-1", None),
        ("inf", None),
    ] {
        assert_eq!(parse_retry_after(text, UNIX_EPOCH), expected);
        let headers = std::collections::BTreeMap::from([(
            "cache-control".to_owned(),
            format!("max-age={text}"),
        )]);
        assert_eq!(super::cache::cache_max_age_ms(&headers), expected);
    }
    assert!(parse_retry_after("Fri, 31 Dec 9999 23:59:59 GMT", UNIX_EPOCH).is_some());
    assert!(parse_retry_after("Fri, 31 Dec 10000 23:59:59 GMT", UNIX_EPOCH).is_none());
    let policy = crate::RetryPolicy {
        max_retry_after_ms: u64::MAX,
        ..Default::default()
    };
    for delay in [crate::temporal::MAX_TIMER_MS + 1, u64::MAX] {
        assert!(
            super::retry_wait(
                &policy,
                &mut super::backoff_for(&policy).unwrap(),
                Some(delay)
            )
            .is_none()
        );
    }
    let url = Url::parse("https://example.com/").unwrap();
    for (cookie, stored) in [
        ("id=1; Max-Age=0", false),
        ("id=1; Max-Age=-1", false),
        ("id=1; Max-Age=9223372036854775807", true),
        ("id=1; Max-Age=18446744073709551615", true),
        ("id=1; Max-Age=18446744073709551616", true),
        ("id=1; Max-Age=NaN", true),
        ("id=1; Expires=Fri, 31 Dec 9999 23:59:59 GMT", true),
        ("id=1; Expires=Fri, 31 Dec 10000 23:59:59 GMT", true),
    ] {
        let jar = super::BoundedJar::default();
        jar.set_cookies(
            &mut [reqwest::header::HeaderValue::from_static(cookie)].iter(),
            &url,
        );
        assert_eq!(jar.cookies(&url).is_some(), stored, "{cookie}");
    }
}

#[test]
fn retry_after_accepts_seconds_and_http_dates() {
    let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
    let later = now + Duration::from_millis(3_250);
    assert_eq!(parse_retry_after("7", now), Some(7_000));
    assert_eq!(
        parse_retry_after(&httpdate::fmt_http_date(later), now),
        Some(3_000)
    );
    assert_eq!(
        parse_retry_after(&httpdate::fmt_http_date(now - Duration::from_secs(1)), now),
        Some(0)
    );
}

#[test]
fn the_cookie_header_does_not_depend_on_hash_order() {
    // Found by the remote_headers fuzz target: two jars holding the same
    // cookies sent them in different orders, because the inner jar
    // iterates hash maps with a per-instance random seed.
    use reqwest::cookie::CookieStore;
    let url = Url::parse("https://example.com/").unwrap();
    let headers = ["h=8", "c=3", "a=1", "g=7", "e=5", "b=2", "f=6", "d=4"]
        .map(reqwest::header::HeaderValue::from_static);
    for _ in 0..4 {
        let jar = super::BoundedJar::default();
        jar.set_cookies(&mut headers.iter(), &url);
        assert_eq!(
            jar.cookies(&url).unwrap(),
            "a=1; b=2; c=3; d=4; e=5; f=6; g=7; h=8"
        );
    }
}

#[test]
fn retry_after_beyond_the_representable_wait_saturates() {
    // Found by the property test against RFC 9110: both values used to
    // read as "no Retry-After", so the retry came after the exponential
    // backoff instead of after max_retry_after_ms.
    let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
    assert_eq!(parse_retry_after("18446744073709552", now), Some(u64::MAX));
    assert_eq!(
        parse_retry_after("99999999999999999999999", now),
        Some(u64::MAX)
    );
    let policy = crate::RetryPolicy::default();
    let mut backoff = super::backoff_for(&policy).unwrap();
    assert_eq!(
        super::retry_delay(
            &policy,
            &mut backoff,
            parse_retry_after("99999999999999999999999", now)
        ),
        Duration::from_millis(policy.max_retry_after_ms)
    );
}

#[tokio::test]
async fn an_exhausted_generation_retires_the_slot_instead_of_wrapping() {
    let transport = super::Transport::new(crate::EngineConfig {
        allow_cookie_store: true,
        max_cookie_sessions: 1,
        ..crate::EngineConfig::default()
    });
    let first = transport.open_cookie_session().await.unwrap();
    transport.close_cookie_session(&first).await.unwrap();
    // Jump the only slot to the last generation it can represent.
    transport.sessions.lock().await.slots[0].generation = u64::MAX;
    let last = transport.open_cookie_session().await.unwrap();
    assert_eq!(last.generation, u64::MAX);
    transport.close_cookie_session(&last).await.unwrap();

    // Wrapping to generation 0 would make `first` look current again.
    assert!(matches!(
        transport.sessions.lock().await.slots[0].state,
        super::SlotState::Retired
    ));
    assert!(transport.close_cookie_session(&first).await.is_err());
    assert!(transport.close_cookie_session(&last).await.is_err());
    // With its only slot retired the engine refuses, explicitly.
    assert!(transport.open_cookie_session().await.is_err());
}

#[tokio::test]
async fn a_reused_slot_refuses_every_earlier_generation() {
    let transport = super::Transport::new(crate::EngineConfig {
        allow_cookie_store: true,
        max_cookie_sessions: 1,
        ..crate::EngineConfig::default()
    });
    let first = transport.open_cookie_session().await.unwrap();
    transport.close_cookie_session(&first).await.unwrap();
    let second = transport.open_cookie_session().await.unwrap();
    assert_eq!(second.slot, first.slot);
    assert!(second.generation > first.generation);
    // The generation alone refuses the old session, even with the current
    // random part: it does not rely on the nonce being different.
    let earlier = crate::CookieSession {
        generation: first.generation,
        ..second.clone()
    };
    let mut registry = transport.sessions.lock().await;
    assert_eq!(
        registry.resolve(&earlier).err(),
        Some(super::SessionRefusal::Stale)
    );
    assert!(registry.resolve(&second).is_ok());
}

#[tokio::test]
async fn eviction_moves_the_slot_to_a_new_generation() {
    let transport = super::Transport::new(crate::EngineConfig {
        allow_cookie_store: true,
        max_cookie_sessions: 1,
        ..crate::EngineConfig::default()
    });
    let evicted = transport.open_cookie_session().await.unwrap();
    // The only slot is taken and idle, so opening evicts it.
    let current = transport.open_cookie_session().await.unwrap();
    assert_eq!(current.slot, evicted.slot);
    assert!(current.generation > evicted.generation);
    let earlier = crate::CookieSession {
        generation: evicted.generation,
        ..current.clone()
    };
    assert_eq!(
        transport.sessions.lock().await.resolve(&earlier).err(),
        Some(super::SessionRefusal::Stale)
    );
}

#[tokio::test]
async fn a_handle_naming_another_engine_is_refused_as_foreign() {
    let transport = super::Transport::new(crate::EngineConfig {
        allow_cookie_store: true,
        ..crate::EngineConfig::default()
    });
    let current = transport.open_cookie_session().await.unwrap();
    // Everything matches but the engine identifier.
    let foreign = crate::CookieSession {
        engine: current.engine.wrapping_add(1),
        ..current.clone()
    };
    let mut registry = transport.sessions.lock().await;
    assert_eq!(
        registry.resolve(&foreign).err(),
        Some(super::SessionRefusal::ForeignEngine)
    );
    assert!(registry.resolve(&current).is_ok());
}
