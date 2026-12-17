use network_import::{summarize_segment_speeds, weekday_slot_for_timestamp};

#[test]
fn weekday_slot_applies_utc_plus_three_shift() {
    let sunday_2130_utc_ms = 1_719_783_000_000_i64;
    assert_eq!(weekday_slot_for_timestamp(sunday_2130_utc_ms, 3), Some(1));
    assert_eq!(weekday_slot_for_timestamp(sunday_2130_utc_ms, 0), None);

    let monday_1500_utc_ms = 1_719_846_000_000_i64;
    assert_eq!(weekday_slot_for_timestamp(monday_1500_utc_ms, 3), Some(36));
}

#[test]
fn weekday_slot_skips_weekend_timestamps() {
    let friday_2130_utc_ms = 1_720_215_000_000_i64;
    assert_eq!(weekday_slot_for_timestamp(friday_2130_utc_ms, 3), None);
    assert_eq!(weekday_slot_for_timestamp(friday_2130_utc_ms, 0), Some(43));

    let saturday_1200_utc_ms = 1_720_267_200_000_i64;
    assert_eq!(weekday_slot_for_timestamp(saturday_1200_utc_ms, 3), None);
}

#[test]
fn segment_summary_computes_p90_slowdown_ratios() {
    let mut slots = Vec::new();
    let mut speeds = Vec::new();

    for _ in 0..9 {
        slots.push(Some(6));
        speeds.push(Some(60.0));
    }
    for _ in 0..9 {
        slots.push(Some(37));
        speeds.push(Some(30.0));
    }
    slots.push(None);
    speeds.push(Some(10.0));
    slots.push(Some(37));
    speeds.push(Some(f64::NAN));
    slots.push(Some(37));
    speeds.push(None);

    let summary = summarize_segment_speeds(&slots, &speeds, 10).unwrap();
    assert_eq!(summary.weekday_observations, 18);
    assert!((summary.v_p90_kmh - 60.0).abs() < 1e-6);
    assert!((summary.slowdown_48[6] - 1.0).abs() < 1e-6);
    assert!((summary.slowdown_48[37] - 2.0).abs() < 1e-6);
    assert!((summary.slowdown_48[0] - 1.0).abs() < 1e-6);
}

#[test]
fn segment_summary_rejects_insufficient_observations() {
    let slots = vec![Some(10); 5];
    let speeds = vec![Some(50.0), Some(0.0), Some(-5.0), None, Some(f64::NAN)];
    assert!(summarize_segment_speeds(&slots, &speeds, 2).is_none());
}
