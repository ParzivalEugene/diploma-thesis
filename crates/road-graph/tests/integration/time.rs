use std::cmp::Ordering;

use proptest::prelude::*;
use road_graph::{Duration, TimeError, Timestamp};

fn check_timestamp(ms: f64, expected: Result<f64, TimeError>) {
    let actual = Timestamp::from_ms(ms).map(Timestamp::as_ms);
    assert_eq!(actual, expected);
}

fn check_duration(ms: f64, expected: Result<f64, TimeError>) {
    let actual = Duration::from_ms(ms).map(Duration::as_ms);
    assert_eq!(actual, expected);
}

#[test]
fn non_finite_timestamp_is_rejected() {
    check_timestamp(f64::NAN, Err(TimeError::NotFinite));
    check_timestamp(f64::INFINITY, Err(TimeError::NotFinite));
    check_timestamp(f64::NEG_INFINITY, Err(TimeError::NotFinite));
}

#[test]
fn negative_timestamp_is_rejected() {
    check_timestamp(-1.0, Err(TimeError::Negative(-1.0)));
    check_timestamp(
        -f64::MIN_POSITIVE,
        Err(TimeError::Negative(-f64::MIN_POSITIVE)),
    );
}

#[test]
fn non_finite_duration_is_rejected() {
    check_duration(f64::NAN, Err(TimeError::NotFinite));
    check_duration(f64::INFINITY, Err(TimeError::NotFinite));
    check_duration(f64::NEG_INFINITY, Err(TimeError::NotFinite));
}

#[test]
fn negative_duration_is_rejected() {
    check_duration(-0.5, Err(TimeError::Negative(-0.5)));
}

#[test]
fn negative_zero_timestamp_normalizes_to_positive_zero() {
    let neg_t = Timestamp::from_ms(-0.0).unwrap();
    let pos_t = Timestamp::from_ms(0.0).unwrap();
    assert!(neg_t.as_ms().is_sign_positive());
    assert_eq!(neg_t, pos_t);
    assert_eq!(neg_t.cmp(&pos_t), Ordering::Equal);
}

#[test]
fn negative_zero_duration_normalizes_to_positive_zero() {
    let neg_d = Duration::from_ms(-0.0).unwrap();
    let pos_d = Duration::from_ms(0.0).unwrap();
    assert!(neg_d.as_ms().is_sign_positive());
    assert_eq!(neg_d, pos_d);
    assert_eq!(neg_d.cmp(&pos_d), Ordering::Equal);
}

#[test]
fn distinct_timestamps_are_not_equal() {
    let a = Timestamp::from_int_ms(100);
    let b = Timestamp::from_int_ms(200);
    assert_ne!(a, b);
    assert_eq!(a.partial_cmp(&b), Some(Ordering::Less));
    assert!(a < b);
}

#[test]
fn distinct_durations_order_strictly_by_length() {
    let short = Duration::from_int_ms(100);
    let long = Duration::from_int_ms(250);
    assert_ne!(short, long);
    assert_eq!(short.partial_cmp(&long), Some(Ordering::Less));
    assert!(short < long);
    assert!(long > short);
}

#[test]
fn adding_duration_across_midnight_increases_timestamp_monotonically() {
    let departure = Timestamp::from_int_ms(85_800_000);
    let travel = Duration::from_int_ms(1_800_000);
    let arrival = departure + travel;
    assert!(arrival > departure);
    assert_eq!(arrival, Timestamp::from_int_ms(87_600_000));
}

#[test]
fn checked_sub_yields_duration_when_later() {
    let early = Timestamp::from_int_ms(1_000);
    let late = Timestamp::from_int_ms(3_500);
    assert_eq!(late.checked_sub(early), Some(Duration::from_int_ms(2_500)));
    assert_eq!(early.checked_sub(early), Some(Duration::ZERO));
}

#[test]
fn checked_sub_returns_none_when_earlier() {
    let early = Timestamp::from_int_ms(1_000);
    let late = Timestamp::from_int_ms(3_500);
    assert_eq!(early.checked_sub(late), None);
}

#[test]
fn saturating_sub_clamps_underflow_to_zero() {
    let short = Duration::from_int_ms(400);
    let long = Duration::from_int_ms(1_000);
    assert_eq!(long.saturating_sub(short), Duration::from_int_ms(600));
    assert_eq!(short.saturating_sub(long), Duration::ZERO);
}

#[test]
fn duration_approx_eq_respects_explicit_tolerance() {
    let a = Duration::from_ms(100.0).unwrap();
    let b = Duration::from_ms(100.0 + 5e-7).unwrap();
    let tight = Duration::from_ms(1e-7).unwrap();
    let wide = Duration::from_ms(1e-6).unwrap();
    assert!(!a.approx_eq(b, tight));
    assert!(a.approx_eq(b, wide));
}

#[test]
fn timestamp_approx_eq_respects_explicit_tolerance() {
    let ta = Timestamp::from_ms(500.0).unwrap();
    let tb = Timestamp::from_ms(500.0 + 5e-7).unwrap();
    let tight = Duration::from_ms(1e-7).unwrap();
    let wide = Duration::from_ms(1e-6).unwrap();
    assert!(!ta.approx_eq(tb, tight));
    assert!(ta.approx_eq(tb, wide));
}

proptest! {
    #[test]
    fn timestamp_plus_duration_roundtrips_via_checked_sub(
        base in 0_u64..1_000_000_000,
        delta in 0_u64..1_000_000_000,
    ) {
        let t0 = Timestamp::from_int_ms(base);
        let d = Duration::from_int_ms(delta);
        let t1 = t0 + d;
        prop_assert!(t1 >= t0);
        prop_assert_eq!(t1.checked_sub(t0), Some(d));
    }

    #[test]
    fn duration_addition_is_commutative_on_integers(
        a in 0_u64..1_000_000_000,
        b in 0_u64..1_000_000_000,
    ) {
        let da = Duration::from_int_ms(a);
        let db = Duration::from_int_ms(b);
        prop_assert_eq!(da + db, db + da);
        prop_assert_eq!((da + db).saturating_sub(da), db);
    }
}
