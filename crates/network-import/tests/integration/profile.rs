use network_import::{
    CompressedArc, CompressedNetwork, ProfileError, RoadClass, YandexCalibration,
    build_arc_profile, generate_profiles, moscow_center,
};
use proptest::prelude::*;
use road_graph::{Coords, NodeId, PERIOD_MS_U64, Timestamp};
use tempfile::tempdir;

use crate::fixtures::synthetic_calibration;

#[test]
fn local_streets_collapse_to_constant() {
    let cal = synthetic_calibration(2.0);
    let from = Coords::new(55.75, 37.60).unwrap();
    let to = Coords::new(55.76, 37.62).unwrap();

    for class in [RoadClass::LivingStreet, RoadClass::Service] {
        let arc = CompressedArc {
            from: NodeId::new(0),
            to: NodeId::new(1),
            road_class: class,
            length_m: 1500.0,
            free_travel_ms: 180_000.0,
            geometry: vec![from, to],
        };
        let profile = build_arc_profile(&arc, from, to, moscow_center(), &cal, 42, 0).unwrap();
        assert!(profile.is_constant());
    }
}

#[test]
fn spread_below_five_percent_collapses_to_constant() {
    let cal = synthetic_calibration(1.03);
    let from = Coords::new(55.75, 37.60).unwrap();
    let to = Coords::new(55.76, 37.62).unwrap();
    let arc = CompressedArc {
        from: NodeId::new(0),
        to: NodeId::new(1),
        road_class: RoadClass::Primary,
        length_m: 1500.0,
        free_travel_ms: 90_000.0,
        geometry: vec![from, to],
    };
    let profile = build_arc_profile(&arc, from, to, moscow_center(), &cal, 42, 0).unwrap();
    assert!(profile.is_constant());
}

#[test]
fn non_finite_or_negative_duration_is_rejected() {
    let cal = synthetic_calibration(1.8);
    let from = Coords::new(55.75, 37.60).unwrap();
    let to = Coords::new(55.76, 37.62).unwrap();
    for bad_ms in [f64::NAN, f64::INFINITY, 0.0, -10.0] {
        let arc = CompressedArc {
            from: NodeId::new(0),
            to: NodeId::new(1),
            road_class: RoadClass::Primary,
            length_m: 1000.0,
            free_travel_ms: bad_ms,
            geometry: vec![from, to],
        };
        assert!(matches!(
            build_arc_profile(&arc, from, to, moscow_center(), &cal, 42, 0),
            Err(ProfileError::InvalidDuration(_))
        ));
    }
}

#[test]
fn morning_rush_slows_inbound_more_than_outbound() {
    let cal = synthetic_calibration(1.8);
    let outer = Coords::new(55.85, 37.6173).unwrap();
    let inner = Coords::new(55.80, 37.6173).unwrap();

    let inbound_arc = CompressedArc {
        from: NodeId::new(0),
        to: NodeId::new(1),
        road_class: RoadClass::Primary,
        length_m: 5500.0,
        free_travel_ms: 330_000.0,
        geometry: vec![outer, inner],
    };
    let outbound_arc = CompressedArc {
        from: NodeId::new(1),
        to: NodeId::new(0),
        road_class: RoadClass::Primary,
        length_m: 5500.0,
        free_travel_ms: 330_000.0,
        geometry: vec![inner, outer],
    };

    let inbound = build_arc_profile(&inbound_arc, outer, inner, moscow_center(), &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();
    let outbound = build_arc_profile(&outbound_arc, inner, outer, moscow_center(), &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();

    let morning = Timestamp::from_int_ms(9 * 3_600_000);
    assert!(inbound.eval(morning) > outbound.eval(morning));
}

#[test]
fn evening_rush_slows_outbound_more_than_inbound() {
    let cal = synthetic_calibration(1.8);
    let outer = Coords::new(55.85, 37.6173).unwrap();
    let inner = Coords::new(55.80, 37.6173).unwrap();

    let inbound_arc = CompressedArc {
        from: NodeId::new(0),
        to: NodeId::new(1),
        road_class: RoadClass::Primary,
        length_m: 5500.0,
        free_travel_ms: 330_000.0,
        geometry: vec![outer, inner],
    };
    let outbound_arc = CompressedArc {
        from: NodeId::new(1),
        to: NodeId::new(0),
        road_class: RoadClass::Primary,
        length_m: 5500.0,
        free_travel_ms: 330_000.0,
        geometry: vec![inner, outer],
    };

    let inbound = build_arc_profile(&inbound_arc, outer, inner, moscow_center(), &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();
    let outbound = build_arc_profile(&outbound_arc, inner, outer, moscow_center(), &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();

    let evening = Timestamp::from_int_ms(18 * 3_600_000 + 1_800_000);
    assert!(outbound.eval(evening) > inbound.eval(evening));
}

#[test]
fn radial_decay_weakens_congestion_on_periphery() {
    let cal = synthetic_calibration(1.8);
    let center = moscow_center();
    let near_a = Coords::new(55.7558, 37.60).unwrap();
    let near_b = Coords::new(55.7558, 37.63).unwrap();
    let far_a = Coords::new(56.04, 37.60).unwrap();
    let far_b = Coords::new(56.04, 37.63).unwrap();

    let mk = |a: Coords, b: Coords| CompressedArc {
        from: NodeId::new(0),
        to: NodeId::new(1),
        road_class: RoadClass::Primary,
        length_m: 2000.0,
        free_travel_ms: 120_000.0,
        geometry: vec![a, b],
    };

    let near = build_arc_profile(&mk(near_a, near_b), near_a, near_b, center, &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();
    let far = build_arc_profile(&mk(far_a, far_b), far_a, far_b, center, &cal, 42, 0)
        .unwrap()
        .to_ttf()
        .unwrap();

    let peak = Timestamp::from_int_ms(18 * 3_600_000 + 1_800_000);
    assert!(near.eval(peak) > far.eval(peak));
}

#[test]
fn generated_profiles_satisfy_strict_fifo() {
    let cal = synthetic_calibration(2.2);
    let p0 = Coords::new(55.75, 37.60).unwrap();
    let p1 = Coords::new(55.80, 37.62).unwrap();
    let net = CompressedNetwork {
        coords: vec![p0, p1],
        arcs: vec![
            CompressedArc {
                from: NodeId::new(0),
                to: NodeId::new(1),
                road_class: RoadClass::Trunk,
                length_m: 6000.0,
                free_travel_ms: 240_000.0,
                geometry: vec![p0, p1],
            },
            CompressedArc {
                from: NodeId::new(1),
                to: NodeId::new(0),
                road_class: RoadClass::Primary,
                length_m: 6000.0,
                free_travel_ms: 360_000.0,
                geometry: vec![p1, p0],
            },
        ],
    };

    let profiles = generate_profiles(&net, &cal, 99).unwrap();
    for profile in &profiles {
        let ttf = profile
            .to_ttf()
            .expect("профиль обязан удовлетворять строгому FIFO");
        let t1 = Timestamp::from_int_ms(8 * 3_600_000);
        let t2 = Timestamp::from_int_ms(8 * 3_600_000 + 60_000);
        assert!(ttf.arrival(t1) <= ttf.arrival(t2));
    }
}

#[test]
fn generated_profiles_are_deterministic_for_same_seed() {
    let cal = synthetic_calibration(2.0);
    let p0 = Coords::new(55.75, 37.60).unwrap();
    let p1 = Coords::new(55.80, 37.62).unwrap();
    let net = CompressedNetwork {
        coords: vec![p0, p1],
        arcs: vec![CompressedArc {
            from: NodeId::new(0),
            to: NodeId::new(1),
            road_class: RoadClass::Trunk,
            length_m: 6000.0,
            free_travel_ms: 240_000.0,
            geometry: vec![p0, p1],
        }],
    };
    let first = generate_profiles(&net, &cal, 99).unwrap();
    let second = generate_profiles(&net, &cal, 99).unwrap();
    assert_eq!(first, second);
}

#[test]
fn calibration_json_roundtrips_losslessly() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cal.json");
    let cal = synthetic_calibration(1.7);
    cal.save_json(&path).unwrap();

    let loaded = YandexCalibration::load_json(&path).unwrap();
    assert_eq!(loaded, cal);
}

#[test]
fn calibration_rejects_slowdown_below_one() {
    let mut broken = synthetic_calibration(1.7);
    broken.categories[0].slowdown_48[0] = 0.8;
    assert!(broken.validate().is_err());
}

proptest! {
    #[test]
    fn random_moscow_arc_profile_preserves_fifo_monotonicity(
        peak in 1.0_f64..3.5,
        lat1 in 55.57_f64..55.92,
        lon1 in 37.32_f64..37.88,
        lat2 in 55.57_f64..55.92,
        lon2 in 37.32_f64..37.88,
        free_ms in 5_000.0_f64..1_800_000.0,
        seed in any::<u64>(),
        t1_ms in 0_u64..PERIOD_MS_U64,
        dt_ms in 0_u64..3_600_000_u64,
    ) {
        let cal = synthetic_calibration(peak);
        let from = Coords::new(lat1, lon1).unwrap();
        let to = Coords::new(lat2, lon2).unwrap();
        let arc = CompressedArc {
            from: NodeId::new(0),
            to: NodeId::new(1),
            road_class: RoadClass::Primary,
            length_m: 1000.0,
            free_travel_ms: free_ms,
            geometry: vec![from, to],
        };
        let profile = build_arc_profile(&arc, from, to, moscow_center(), &cal, seed, 0).unwrap();
        let ttf = profile.to_ttf().unwrap();
        let t1 = Timestamp::from_int_ms(t1_ms);
        let t2 = Timestamp::from_int_ms(t1_ms + dt_ms);
        prop_assert!(ttf.arrival(t1) <= ttf.arrival(t2));
    }
}
