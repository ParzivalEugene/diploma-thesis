use network_import::{
    RawArc, RawRoadNetwork, RoadClass, compress_two_valent, extract_largest_scc,
    polyline_length_meters,
};
use road_graph::Coords;

fn mk_arc(from: u32, to: u32, road_class: RoadClass, length_m: f64, free_travel_ms: f64) -> RawArc {
    RawArc {
        from,
        to,
        road_class,
        length_m,
        free_travel_ms,
    }
}

#[test]
fn largest_scc_retains_bigger_component() {
    let coords = vec![
        Coords::new(55.70, 37.60).unwrap(),
        Coords::new(55.71, 37.60).unwrap(),
        Coords::new(55.72, 37.60).unwrap(),
        Coords::new(55.73, 37.60).unwrap(),
        Coords::new(55.74, 37.60).unwrap(),
        Coords::new(55.75, 37.60).unwrap(),
    ];

    let arcs = vec![
        mk_arc(0, 1, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(1, 0, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(1, 2, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(2, 3, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(3, 4, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(4, 5, RoadClass::Primary, 100.0, 6000.0),
        mk_arc(5, 2, RoadClass::Primary, 100.0, 6000.0),
    ];

    let scc = extract_largest_scc(&RawRoadNetwork { coords, arcs });
    assert_eq!(scc.coords.len(), 4);
    assert_eq!(scc.arcs.len(), 4);
    assert_eq!(scc.coords[0], Coords::new(55.72, 37.60).unwrap());
}

#[test]
fn iterative_tarjan_handles_deep_twenty_thousand_node_cycle() {
    let n = 20_000_u32;
    let coords: Vec<Coords> = (0..n)
        .map(|i| Coords::new(55.50 + 1e-5 * f64::from(i), 37.50).unwrap())
        .collect();
    let arcs: Vec<RawArc> = (0..n)
        .map(|i| mk_arc(i, (i + 1) % n, RoadClass::Trunk, 50.0, 2000.0))
        .collect();

    let scc = extract_largest_scc(&RawRoadNetwork { coords, arcs });
    assert_eq!(scc.coords.len(), n as usize);
    assert_eq!(scc.arcs.len(), n as usize);
}

#[test]
fn two_valent_compression_preserves_merged_polyline() {
    let p0 = Coords::new(55.70, 37.60).unwrap();
    let p1 = Coords::new(55.71, 37.61).unwrap();
    let p2 = Coords::new(55.72, 37.62).unwrap();
    let p3 = Coords::new(55.73, 37.60).unwrap();
    let p4 = Coords::new(55.70, 37.65).unwrap();

    let raw = RawRoadNetwork {
        coords: vec![p0, p1, p2, p3, p4],
        arcs: vec![
            mk_arc(0, 1, RoadClass::Primary, 1200.0, 72_000.0),
            mk_arc(1, 2, RoadClass::Primary, 1300.0, 78_000.0),
            mk_arc(2, 3, RoadClass::Primary, 1500.0, 90_000.0),
            mk_arc(3, 0, RoadClass::Primary, 3300.0, 198_000.0),
            mk_arc(0, 4, RoadClass::Secondary, 3100.0, 186_000.0),
            mk_arc(4, 0, RoadClass::Secondary, 3100.0, 186_000.0),
            mk_arc(3, 4, RoadClass::Secondary, 4000.0, 240_000.0),
            mk_arc(4, 3, RoadClass::Secondary, 4000.0, 240_000.0),
        ],
    };

    let compressed = compress_two_valent(&raw);
    assert_eq!(compressed.coords.len(), 2);
    let merged = compressed
        .arcs
        .iter()
        .find(|a| a.geometry.len() == 4)
        .expect("цепочка 0->1->2->3 должна сжаться в одну дугу с полилинией из 4 точек");
    assert_eq!(merged.geometry, vec![p0, p1, p2, p3]);
    assert!((merged.length_m - 4000.0).abs() < 1e-6);
    assert!((merged.free_travel_ms - 240_000.0).abs() < 1e-6);
    assert!(polyline_length_meters(&merged.geometry) > 3000.0);
}

#[test]
fn bidirectional_curvature_nodes_compress_into_opposite_polylines() {
    let p0 = Coords::new(55.70, 37.60).unwrap();
    let p1 = Coords::new(55.71, 37.61).unwrap();
    let p2 = Coords::new(55.72, 37.60).unwrap();
    let p3 = Coords::new(55.70, 37.63).unwrap();

    let raw = RawRoadNetwork {
        coords: vec![p0, p1, p2, p3],
        arcs: vec![
            mk_arc(0, 1, RoadClass::Secondary, 500.0, 30_000.0),
            mk_arc(1, 0, RoadClass::Secondary, 500.0, 30_000.0),
            mk_arc(1, 2, RoadClass::Secondary, 600.0, 36_000.0),
            mk_arc(2, 1, RoadClass::Secondary, 600.0, 36_000.0),
            mk_arc(0, 3, RoadClass::Primary, 1000.0, 60_000.0),
            mk_arc(3, 0, RoadClass::Primary, 1000.0, 60_000.0),
            mk_arc(2, 3, RoadClass::Tertiary, 1000.0, 60_000.0),
            mk_arc(3, 2, RoadClass::Tertiary, 1000.0, 60_000.0),
        ],
    };

    let compressed = compress_two_valent(&raw);
    assert_eq!(compressed.coords.len(), 3);
    assert!(
        compressed
            .arcs
            .iter()
            .any(|a| a.geometry == vec![p0, p1, p2])
    );
    assert!(
        compressed
            .arcs
            .iter()
            .any(|a| a.geometry == vec![p2, p1, p0])
    );
}

#[test]
fn parallel_ramps_between_same_intersections_keep_distinct_polylines() {
    let p0 = Coords::new(55.70, 37.60).unwrap();
    let p1 = Coords::new(55.72, 37.60).unwrap();
    let ramp_a = Coords::new(55.71, 37.59).unwrap();
    let ramp_b = Coords::new(55.71, 37.61).unwrap();
    let p4 = Coords::new(55.71, 37.64).unwrap();

    let raw = RawRoadNetwork {
        coords: vec![p0, p1, ramp_a, ramp_b, p4],
        arcs: vec![
            mk_arc(0, 2, RoadClass::TrunkLink, 500.0, 30_000.0),
            mk_arc(2, 1, RoadClass::TrunkLink, 500.0, 30_000.0),
            mk_arc(0, 3, RoadClass::TrunkLink, 700.0, 42_000.0),
            mk_arc(3, 1, RoadClass::TrunkLink, 700.0, 42_000.0),
            mk_arc(1, 4, RoadClass::Trunk, 1000.0, 40_000.0),
            mk_arc(4, 0, RoadClass::Trunk, 1000.0, 40_000.0),
        ],
    };

    let compressed = compress_two_valent(&raw);
    assert_eq!(compressed.coords.len(), 2);
    let parallel: Vec<_> = compressed
        .arcs
        .iter()
        .filter(|a| a.from == 0 && a.to == 1)
        .collect();
    assert_eq!(parallel.len(), 2);
    assert!(parallel.iter().any(|a| a.geometry == vec![p0, ramp_a, p1]));
    assert!(parallel.iter().any(|a| a.geometry == vec![p0, ramp_b, p1]));
}
