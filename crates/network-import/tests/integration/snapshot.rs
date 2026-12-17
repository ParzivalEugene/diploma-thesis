use std::path::{Path, PathBuf};

use network_import::{
    BuiltSnapshot, CompressedArc, CompressedNetwork, MOSCOW_BBOX, NetworkSnapshot, RoadClass,
    SnapshotError, SnapshotSource, generate_profiles, haversine_meters, snapshot_sha256,
};
use road_graph::{ArcId, Coords, NodeId, RoadGraph, Timestamp};
use routing::{TdDijkstra, TdRouter, verify_route};
use tempfile::tempdir;

use crate::fixtures::synthetic_calibration;

fn sample_snapshot() -> BuiltSnapshot {
    let p0 = Coords::new(55.88, 37.45).expect("допустимые координаты Химок");
    let mid = Coords::new(55.82, 37.53).expect("допустимые промежуточные координаты");
    let p1 = Coords::new(55.7558, 37.6173).expect("допустимые координаты центра");
    let p2 = Coords::new(55.72, 37.65).expect("допустимые координаты юга");

    let network = CompressedNetwork {
        coords: vec![p0, p1, p2],
        arcs: vec![
            CompressedArc {
                from: NodeId::new(0),
                to: NodeId::new(1),
                road_class: RoadClass::Primary,
                length_m: 16_000.0,
                free_travel_ms: 960_000.0,
                geometry: vec![p0, mid, p1],
            },
            CompressedArc {
                from: NodeId::new(1),
                to: NodeId::new(2),
                road_class: RoadClass::LivingStreet,
                length_m: 4_500.0,
                free_travel_ms: 540_000.0,
                geometry: vec![p1, p2],
            },
            CompressedArc {
                from: NodeId::new(2),
                to: NodeId::new(0),
                road_class: RoadClass::Trunk,
                length_m: 20_000.0,
                free_travel_ms: 800_000.0,
                geometry: vec![p2, p0],
            },
        ],
    };

    let cal = synthetic_calibration(1.9);
    let profiles =
        generate_profiles(&network, &cal, 42).expect("генерация профилей тестового снимка");
    let source = SnapshotSource {
        seed: 42,
        osm_sha256: [0x11; 32],
        calibration_sha256: [0x22; 32],
        bbox: MOSCOW_BBOX,
    };
    NetworkSnapshot::from_compressed(source, &network, profiles).expect("сборка тестового снимка")
}

#[test]
fn snapshot_full_roundtrip_preserves_graph_geometry() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("moscow-mini.snapshot");
    let snap = sample_snapshot();
    snap.save(&path).unwrap();

    let loaded = NetworkSnapshot::load(&path).unwrap();
    assert_eq!(loaded.metadata(), snap.metadata());
    assert_eq!(loaded.geometry(), snap.geometry());
    assert_eq!(loaded.graph().node_count(), 3);
    assert_eq!(loaded.graph().arc_count(), 3);
    assert_eq!(loaded.metadata().dynamic_arc_count, 2);

    for node_idx in 0..loaded.graph().node_count() {
        let from = NodeId::new(u32::try_from(node_idx).unwrap());
        for (arc, to) in loaded.graph().outgoing(from) {
            let line = loaded.geometry().points(arc);
            assert_eq!(line.first().copied(), Some(loaded.graph().coords(from)));
            assert_eq!(line.last().copied(), Some(loaded.graph().coords(to)));
        }
    }

    let hash_a = snapshot_sha256(&path).unwrap();
    let hash_b = snapshot_sha256(&path).unwrap();
    assert_eq!(hash_a, hash_b);
}

#[test]
fn snapshot_graph_only_matches_full_load() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("graph-only.snapshot");
    let snap = sample_snapshot();
    snap.save(&path).unwrap();

    let full = NetworkSnapshot::load(&path).unwrap();
    let (meta_only, graph_only) = NetworkSnapshot::load_graph_only(&path).unwrap();
    assert_eq!(&meta_only, full.metadata());
    assert_eq!(graph_only.node_count(), full.graph().node_count());
    assert_eq!(graph_only.arc_count(), full.graph().arc_count());

    let ts = Timestamp::from_int_ms(8 * 3_600_000 + 1_800_000);
    for idx in 0..full.graph().arc_count() {
        let arc = ArcId::new(u32::try_from(idx).unwrap());
        assert_eq!(graph_only.ttf(arc).eval(ts), full.graph().ttf(arc).eval(ts));
    }
}

#[test]
fn corrupted_payload_fails_full_load_crc32() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("corrupt-full.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    let mantissa_low = bytes.len() - 8;
    bytes[mantissa_low] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        NetworkSnapshot::load(&path),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));
}

#[test]
fn corrupted_payload_fails_graph_only_crc32() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("corrupt-graph.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    let mantissa_low = bytes.len() - 8;
    bytes[mantissa_low] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        NetworkSnapshot::load_graph_only(&path),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));
}

#[test]
fn corrupted_header_seed_fails_full_load_crc32() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("corrupt-hdr-full.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    bytes[12] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        NetworkSnapshot::load(&path),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));
}

#[test]
fn corrupted_header_seed_fails_graph_only_crc32() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("corrupt-hdr-graph.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    bytes[12] ^= 0x01;
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        NetworkSnapshot::load_graph_only(&path),
        Err(SnapshotError::ChecksumMismatch { .. })
    ));
}

#[test]
fn degenerate_geometry_polyline_below_two_points_is_rejected() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad-geom.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    let total_points = u32::from_le_bytes(bytes[128..132].try_into().unwrap()) as usize;
    let arc_count = u32::from_le_bytes(bytes[120..124].try_into().unwrap()) as usize;
    let offsets_start = bytes.len() - total_points * 16 - (arc_count + 1) * 4;
    bytes[offsets_start + 4..offsets_start + 8].copy_from_slice(&1_u32.to_le_bytes());
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&bytes[..132]);
    hasher.update(&bytes[136..]);
    let new_crc = hasher.finalize();
    bytes[132..136].copy_from_slice(&new_crc.to_le_bytes());
    std::fs::write(&path, &bytes).unwrap();

    assert!(matches!(
        NetworkSnapshot::load(&path),
        Err(SnapshotError::CorruptPayload(_))
    ));
}

#[test]
fn invalid_magic_is_rejected() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad-magic.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    bytes[0] = b'X';
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        NetworkSnapshot::load(&path),
        Err(SnapshotError::InvalidMagic)
    ));
}

#[test]
fn unsupported_version_is_rejected() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad-version.snapshot");
    sample_snapshot().save(&path).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    bytes[8..12].copy_from_slice(&99_u32.to_le_bytes());
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        NetworkSnapshot::load(&path),
        Err(SnapshotError::UnsupportedVersion(99))
    ));
}

#[test]
fn td_dijkstra_observes_longer_morning_route_on_reloaded_snapshot() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("route.snapshot");
    sample_snapshot().save(&path).unwrap();

    let (_, graph) = NetworkSnapshot::load_graph_only(&path).unwrap();
    let mut router = TdDijkstra::new(&graph);

    let night = Timestamp::from_int_ms(3 * 3_600_000);
    let morning = Timestamp::from_int_ms(8 * 3_600_000 + 1_800_000);

    let night_route = router.query(NodeId::new(0), NodeId::new(2), night).unwrap();
    let morning_route = router
        .query(NodeId::new(0), NodeId::new(2), morning)
        .unwrap();

    verify_route(&graph, NodeId::new(0), NodeId::new(2), night, &night_route).unwrap();
    verify_route(
        &graph,
        NodeId::new(0),
        NodeId::new(2),
        morning,
        &morning_route,
    )
    .unwrap();

    assert!(morning_route.travel_time > night_route.travel_time);
}

fn nearest_node(graph: &RoadGraph, target: Coords) -> NodeId {
    let mut best_id = NodeId::new(0);
    let mut best_dist = f64::INFINITY;
    for idx in 0..graph.node_count() {
        let id = NodeId::new(u32::try_from(idx).expect("индекс вершины умещается в u32"));
        let d = haversine_meters(graph.coords(id), target);
        if d < best_dist {
            best_dist = d;
            best_id = id;
        }
    }
    best_id
}

fn resolve_moscow_snapshot_path() -> PathBuf {
    if let Some(custom) = std::env::var_os("MOSCOW_SNAPSHOT_PATH") {
        return PathBuf::from(custom);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/moscow.snapshot")
}

#[test]
#[ignore = "требует локально собранный data/moscow.snapshot"]
fn moscow_snapshot_routes_shift_in_rush_hours() {
    let snapshot_path = resolve_moscow_snapshot_path();
    let snapshot = NetworkSnapshot::load(&snapshot_path).unwrap();
    let graph = snapshot.graph();
    let geometry = snapshot.geometry();
    let mut router = TdDijkstra::new(graph);

    let khimki = nearest_node(graph, Coords::new(55.890, 37.445).unwrap());
    let center = nearest_node(graph, Coords::new(55.7558, 37.6173).unwrap());
    let mkad_north = nearest_node(graph, Coords::new(55.905, 37.588).unwrap());
    let mkad_south = nearest_node(graph, Coords::new(55.576, 37.596).unwrap());

    let night = Timestamp::from_int_ms(3 * 3_600_000);
    let morning = Timestamp::from_int_ms(8 * 3_600_000 + 1_800_000);
    let evening = Timestamp::from_int_ms(18 * 3_600_000 + 1_800_000);

    let in_night = router.query(khimki, center, night).unwrap();
    let in_morning = router.query(khimki, center, morning).unwrap();
    let in_evening = router.query(khimki, center, evening).unwrap();
    verify_route(graph, khimki, center, night, &in_night).unwrap();
    verify_route(graph, khimki, center, morning, &in_morning).unwrap();
    verify_route(graph, khimki, center, evening, &in_evening).unwrap();

    let out_night = router.query(center, khimki, night).unwrap();
    let out_morning = router.query(center, khimki, morning).unwrap();
    let out_evening = router.query(center, khimki, evening).unwrap();
    verify_route(graph, center, khimki, evening, &out_evening).unwrap();

    let ns_night = router.query(mkad_north, mkad_south, night).unwrap();
    let ns_morning = router.query(mkad_north, mkad_south, morning).unwrap();
    let ns_evening = router.query(mkad_north, mkad_south, evening).unwrap();
    verify_route(graph, mkad_north, mkad_south, night, &ns_night).unwrap();
    verify_route(graph, mkad_north, mkad_south, morning, &ns_morning).unwrap();
    verify_route(graph, mkad_north, mkad_south, evening, &ns_evening).unwrap();

    println!(
        "Химки -> Центр: 03:00={:.1} мин, 08:30={:.1} мин, 18:30={:.1} мин (дуг={})",
        in_night.travel_time.as_ms() / 60_000.0,
        in_morning.travel_time.as_ms() / 60_000.0,
        in_evening.travel_time.as_ms() / 60_000.0,
        in_morning.arcs.len()
    );
    println!(
        "Центр -> Химки: 03:00={:.1} мин, 08:30={:.1} мин, 18:30={:.1} мин (дуг={})",
        out_night.travel_time.as_ms() / 60_000.0,
        out_morning.travel_time.as_ms() / 60_000.0,
        out_evening.travel_time.as_ms() / 60_000.0,
        out_evening.arcs.len()
    );
    println!(
        "МКАД-север -> МКАД-юг: 03:00={:.1} мин, 08:30={:.1} мин, 18:30={:.1} мин (дуг={})",
        ns_night.travel_time.as_ms() / 60_000.0,
        ns_morning.travel_time.as_ms() / 60_000.0,
        ns_evening.travel_time.as_ms() / 60_000.0,
        ns_morning.arcs.len()
    );

    assert!(in_morning.travel_time > in_night.travel_time);
    assert!(out_evening.travel_time > out_night.travel_time);
    assert!(in_morning.travel_time > out_morning.travel_time);
    assert!(out_evening.travel_time > in_evening.travel_time);
    assert!(ns_morning.travel_time > ns_night.travel_time);
    assert!(ns_evening.travel_time > ns_night.travel_time);

    for pair in ns_morning.arcs.windows(2) {
        let end_prev = geometry.points(pair[0]).last().copied();
        let start_next = geometry.points(pair[1]).first().copied();
        assert_eq!(end_prev, start_next);
    }
}
