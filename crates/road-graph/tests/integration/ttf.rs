use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;
use proptest::prelude::*;
use road_graph::{Duration, FifoDirection, PERIOD_MS, PERIOD_MS_U64, Timestamp, Ttf, TtfError};

const EVAL_TOL_MS: f64 = 1e-7;

fn ts(ms: u64) -> Timestamp {
    Timestamp::from_int_ms(ms)
}

fn dur(ms: u64) -> Duration {
    Duration::from_int_ms(ms)
}

fn check_eval(ttf: &Ttf, at_ms: u64, expected_ms: f64) {
    let actual = ttf.eval(ts(at_ms));
    let expected = Duration::from_ms(expected_ms).expect("ожидаемое время в тесте корректно");
    let tol = Duration::from_ms(EVAL_TOL_MS).expect("допуск положителен");
    assert!(
        actual.approx_eq(expected, tol),
        "at {at_ms} ms: got {} ms, expected {expected_ms} ms",
        actual.as_ms()
    );
}

fn rational_eval(points: &[(u64, u64)], at_ms: u64) -> f64 {
    let period = i128::from(PERIOD_MS_U64);
    let t = i128::from(at_ms % PERIOD_MS_U64);
    let idx = points.partition_point(|&(x, _)| i128::from(x) <= t);
    let (a, b) = if idx == 0 {
        let last = points[points.len() - 1];
        (
            (i128::from(last.0) - period, i128::from(last.1)),
            (i128::from(points[0].0), i128::from(points[0].1)),
        )
    } else if idx == points.len() {
        let last = points[points.len() - 1];
        (
            (i128::from(last.0), i128::from(last.1)),
            (i128::from(points[0].0) + period, i128::from(points[0].1)),
        )
    } else {
        (
            (i128::from(points[idx - 1].0), i128::from(points[idx - 1].1)),
            (i128::from(points[idx].0), i128::from(points[idx].1)),
        )
    };
    let ax = BigInt::from(a.0);
    let ay = BigInt::from(a.1);
    let bx = BigInt::from(b.0);
    let by = BigInt::from(b.1);
    let tr = BigRational::from_integer(BigInt::from(t));
    let val = BigRational::from_integer(ay.clone())
        + BigRational::new(by - ay, bx - &ax) * (tr - BigRational::from_integer(ax));
    val.to_f64().expect("рациональное время представимо в f64")
}

fn raw_breakpoints_strategy() -> impl Strategy<Value = Vec<(u64, u64)>> {
    prop::collection::btree_map(0_u64..PERIOD_MS_U64, 1_000_u64..300_000_u64, 2..=12)
        .prop_map(|map| map.into_iter().collect())
}

fn fifo_breakpoints_strategy() -> impl Strategy<Value = Vec<(u64, u64)>> {
    raw_breakpoints_strategy().prop_map(|mut pts| {
        let n = pts.len();
        for _ in 0..2 {
            for i in 0..n {
                let next = (i + 1) % n;
                let dx = if next > i {
                    pts[next].0 - pts[i].0
                } else {
                    PERIOD_MS_U64 - pts[i].0 + pts[next].0
                };
                if pts[next].1 + dx < pts[i].1 {
                    pts[next].1 = pts[i].1 - dx;
                }
            }
        }
        pts
    })
}

#[test]
fn ttf_fits_in_sixteen_bytes() {
    assert_eq!(std::mem::size_of::<Ttf>(), 16);
}

#[test]
fn constant_ttf_returns_same_duration_for_any_departure() {
    let ttf = Ttf::constant(dur(12_500));
    assert!(ttf.is_constant());
    assert_eq!(ttf.min_weight(), dur(12_500));
    assert_eq!(ttf.max_weight(), dur(12_500));
    check_eval(&ttf, 0, 12_500.0);
    check_eval(&ttf, 43_200_000, 12_500.0);
    check_eval(&ttf, PERIOD_MS_U64 + 999, 12_500.0);
}

#[test]
fn piecewise_ttf_interpolates_linearly_between_breakpoints() {
    let ttf = Ttf::piecewise(&[
        (ts(0), dur(10_000)),
        (ts(28_800_000), dur(30_000)),
        (ts(57_600_000), dur(10_000)),
    ])
    .unwrap();
    assert!(!ttf.is_constant());
    assert_eq!(ttf.min_weight(), dur(10_000));
    assert_eq!(ttf.max_weight(), dur(30_000));
    check_eval(&ttf, 0, 10_000.0);
    check_eval(&ttf, 7_200_000, 15_000.0);
    check_eval(&ttf, 14_400_000, 20_000.0);
    check_eval(&ttf, 43_200_000, 20_000.0);
    check_eval(&ttf, 72_000_000, 10_000.0);
}

#[test]
fn piecewise_ttf_interpolates_across_midnight_wrap() {
    let ttf =
        Ttf::piecewise(&[(ts(10_000_000), dur(20_000)), (ts(76_400_000), dur(40_000))]).unwrap();
    check_eval(&ttf, 0, 30_000.0);
    check_eval(&ttf, PERIOD_MS_U64, 30_000.0);
    check_eval(&ttf, PERIOD_MS_U64 * 3, 30_000.0);
    check_eval(&ttf, 81_400_000, 35_000.0);
    check_eval(&ttf, 5_000_000, 25_000.0);
    check_eval(&ttf, PERIOD_MS_U64 + 5_000_000, 25_000.0);

    let just_below = Timestamp::from_ms(PERIOD_MS.next_down()).unwrap();
    assert!(ttf.eval(just_below).approx_eq(
        Duration::from_ms(30_000.0).unwrap(),
        Duration::from_ms(1e-3).unwrap()
    ));
}

#[test]
fn arrival_adds_travel_time_monotonically_across_midnight() {
    let ttf =
        Ttf::piecewise(&[(ts(10_000_000), dur(20_000)), (ts(76_400_000), dur(40_000))]).unwrap();
    let at_midnight = ts(PERIOD_MS_U64);
    assert_eq!(ttf.arrival(at_midnight), ts(PERIOD_MS_U64 + 30_000));
    assert_eq!(ttf.arrival(ts(5_000_000)), ts(5_025_000));
}

#[test]
fn eval_clamps_f64_rounding_within_min_max_weights() {
    let ttf = Ttf::piecewise(&[
        (
            Timestamp::from_ms(10.0).unwrap(),
            Duration::from_ms(84_552.062_316_001_7).unwrap(),
        ),
        (
            Timestamp::from_ms(1_000.0).unwrap(),
            Duration::from_ms(432_048.992_207_114_24).unwrap(),
        ),
    ])
    .unwrap();
    let at = Timestamp::from_ms(10.0_f64.next_down()).unwrap();
    let val = ttf.eval(at);
    assert!(val >= ttf.min_weight());
    assert!(val <= ttf.max_weight());
}

#[test]
fn equal_value_piecewise_collapses_to_constant() {
    let single = Ttf::piecewise(&[(ts(1_000), dur(5_000))]).unwrap();
    assert!(single.is_constant());

    let flat = Ttf::piecewise(&[
        (ts(0), dur(5_000)),
        (ts(10_000), dur(5_000)),
        (ts(50_000), dur(5_000)),
    ])
    .unwrap();
    assert!(flat.is_constant());
}

#[test]
fn empty_breakpoints_are_rejected() {
    assert_eq!(Ttf::piecewise(&[]), Err(TtfError::Empty));
}

#[test]
fn breakpoint_at_or_beyond_period_is_rejected() {
    assert_eq!(
        Ttf::piecewise(&[(ts(PERIOD_MS_U64), dur(1_000))]),
        Err(TtfError::OutOfPeriod)
    );
}

#[test]
fn non_increasing_breakpoints_are_rejected() {
    assert_eq!(
        Ttf::piecewise(&[(ts(10_000), dur(1_000)), (ts(10_000), dur(2_000))]),
        Err(TtfError::NotStrictlyIncreasing)
    );
    assert_eq!(
        Ttf::piecewise(&[(ts(20_000), dur(1_000)), (ts(10_000), dur(2_000))]),
        Err(TtfError::NotStrictlyIncreasing)
    );
}

#[test]
fn non_fifo_interior_segment_is_rejected() {
    assert_eq!(
        Ttf::piecewise(&[
            (ts(0), dur(20_000)),
            (ts(5_000), dur(10_000)),
            (ts(43_200_000), dur(10_000)),
        ]),
        Err(TtfError::FifoViolated)
    );
}

#[test]
fn tiny_fifo_drop_is_strictly_rejected() {
    assert_eq!(
        Ttf::piecewise(&[
            (
                Timestamp::from_ms(0.0).unwrap(),
                Duration::from_ms(10_000.0).unwrap()
            ),
            (
                Timestamp::from_ms(100.0).unwrap(),
                Duration::from_ms(9_900.0 - 1e-7).unwrap()
            ),
        ]),
        Err(TtfError::FifoViolated)
    );
}

#[test]
fn non_fifo_midnight_wrap_segment_is_rejected() {
    assert_eq!(
        Ttf::piecewise(&[
            (ts(0), dur(10_000)),
            (ts(PERIOD_MS_U64 - 5_000), dur(20_000)),
        ]),
        Err(TtfError::FifoViolated)
    );
}

#[test]
fn fifoize_down_lowers_points_to_preserve_lower_bound() {
    let raw = [
        (ts(0), dur(20_000)),
        (ts(5_000), dur(10_000)),
        (ts(43_200_000), dur(10_000)),
    ];
    let ttf = Ttf::from_raw_fifoized(&raw, FifoDirection::Down).unwrap();
    check_eval(&ttf, 0, 15_000.0);
    check_eval(&ttf, 5_000, 10_000.0);
    check_eval(&ttf, 43_200_000, 10_000.0);
}

#[test]
fn fifoize_up_raises_points_to_preserve_upper_bound() {
    let raw = [
        (ts(0), dur(20_000)),
        (ts(5_000), dur(10_000)),
        (ts(43_200_000), dur(10_000)),
    ];
    let ttf = Ttf::from_raw_fifoized(&raw, FifoDirection::Up).unwrap();
    check_eval(&ttf, 0, 20_000.0);
    check_eval(&ttf, 5_000, 15_000.0);
    check_eval(&ttf, 43_200_000, 10_000.0);
}

#[test]
fn fifoize_down_fixes_midnight_wrap_violation() {
    let raw = [
        (ts(0), dur(10_000)),
        (ts(PERIOD_MS_U64 - 5_000), dur(20_000)),
    ];
    let down = Ttf::from_raw_fifoized(&raw, FifoDirection::Down).unwrap();
    check_eval(&down, 0, 10_000.0);
    check_eval(&down, PERIOD_MS_U64 - 5_000, 15_000.0);
}

#[test]
fn fifoize_up_fixes_midnight_wrap_violation() {
    let raw = [
        (ts(0), dur(10_000)),
        (ts(PERIOD_MS_U64 - 5_000), dur(20_000)),
    ];
    let up = Ttf::from_raw_fifoized(&raw, FifoDirection::Up).unwrap();
    check_eval(&up, 0, 15_000.0);
    check_eval(&up, PERIOD_MS_U64 - 5_000, 20_000.0);
}

proptest! {
    #[test]
    fn eval_matches_exact_rational_oracle(
        pts in fifo_breakpoints_strategy(),
        at_ms in 0_u64..(PERIOD_MS_U64 * 3),
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::piecewise(&typed).unwrap();
        let expected = rational_eval(&pts, at_ms);
        let actual = ttf.eval(ts(at_ms)).as_ms();
        prop_assert!((actual - expected).abs() <= EVAL_TOL_MS, "actual={actual}, expected={expected}");
    }

    #[test]
    fn arrival_equals_departure_plus_eval(
        pts in fifo_breakpoints_strategy(),
        at_ms in 0_u64..(PERIOD_MS_U64 * 3),
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::piecewise(&typed).unwrap();
        let departure = ts(at_ms);
        prop_assert_eq!(ttf.arrival(departure), departure + ttf.eval(departure));
    }

    #[test]
    fn later_departure_never_arrives_earlier(
        pts in fifo_breakpoints_strategy(),
        t1_ms in 0_u64..(PERIOD_MS_U64 * 2),
        delta_ms in 0_u64..PERIOD_MS_U64,
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::piecewise(&typed).unwrap();
        let a1 = ttf.arrival(ts(t1_ms)).as_ms();
        let a2 = ttf.arrival(ts(t1_ms + delta_ms)).as_ms();
        prop_assert!(a2 + EVAL_TOL_MS >= a1, "FIFO broken: a1={a1}, a2={a2}");
    }

    #[test]
    fn periodic_shift_preserves_travel_time(
        pts in fifo_breakpoints_strategy(),
        base_ms in 0_u64..PERIOD_MS_U64,
        days in 1_u64..5,
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::piecewise(&typed).unwrap();
        let d0 = ttf.eval(ts(base_ms));
        let dk = ttf.eval(ts(base_ms + days * PERIOD_MS_U64));
        prop_assert!(d0.approx_eq(dk, Duration::from_ms(EVAL_TOL_MS).unwrap()));
    }

    #[test]
    fn extrema_weights_bound_all_evaluations(
        pts in fifo_breakpoints_strategy(),
        at_ms in 0_u64..(PERIOD_MS_U64 * 2),
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::piecewise(&typed).unwrap();
        let val = ttf.eval(ts(at_ms));
        prop_assert!(val >= ttf.min_weight());
        prop_assert!(val <= ttf.max_weight());
    }

    #[test]
    fn fifoize_down_never_exceeds_raw_points(
        pts in raw_breakpoints_strategy(),
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::from_raw_fifoized(&typed, FifoDirection::Down).unwrap();
        for &(x, y) in &pts {
            prop_assert!(ttf.eval(ts(x)).as_ms() <= dur(y).as_ms() + EVAL_TOL_MS);
        }
    }

    #[test]
    fn fifoize_down_produces_monotonic_arrival(
        pts in raw_breakpoints_strategy(),
        t1_ms in 0_u64..PERIOD_MS_U64,
        delta_ms in 0_u64..PERIOD_MS_U64,
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::from_raw_fifoized(&typed, FifoDirection::Down).unwrap();
        let a1 = ttf.arrival(ts(t1_ms)).as_ms();
        let a2 = ttf.arrival(ts(t1_ms + delta_ms)).as_ms();
        prop_assert!(a2 + EVAL_TOL_MS >= a1);
    }

    #[test]
    fn fifoize_up_never_undershoots_raw_points(
        pts in raw_breakpoints_strategy(),
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::from_raw_fifoized(&typed, FifoDirection::Up).unwrap();
        for &(x, y) in &pts {
            prop_assert!(ttf.eval(ts(x)).as_ms() + EVAL_TOL_MS >= dur(y).as_ms());
        }
    }

    #[test]
    fn fifoize_up_produces_monotonic_arrival(
        pts in raw_breakpoints_strategy(),
        t1_ms in 0_u64..PERIOD_MS_U64,
        delta_ms in 0_u64..PERIOD_MS_U64,
    ) {
        let typed: Vec<_> = pts.iter().map(|&(x, y)| (ts(x), dur(y))).collect();
        let ttf = Ttf::from_raw_fifoized(&typed, FifoDirection::Up).unwrap();
        let a1 = ttf.arrival(ts(t1_ms)).as_ms();
        let a2 = ttf.arrival(ts(t1_ms + delta_ms)).as_ms();
        prop_assert!(a2 + EVAL_TOL_MS >= a1);
    }
}
