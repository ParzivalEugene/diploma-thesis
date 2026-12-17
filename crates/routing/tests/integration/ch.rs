use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use road_graph::{ArcInput, Duration, NodeId, RoadGraph, Timestamp, Ttf};
use routing::{AltIndex, CacheError, ChIndex, ChPotential, LandmarkSelection};

use crate::fixtures::{dead_end_graph, grid_graph, sample_coords};

pub(crate) struct TempCachePath(PathBuf);

impl TempCachePath {
    pub(crate) fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!("nir-routing-{tag}-{}-{id}.bin", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempCachePath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn const_arc(from: u32, to: u32, weight_ms: u64) -> ArcInput {
    ArcInput {
        from: NodeId::new(from),
        to: NodeId::new(to),
        ttf: Ttf::constant(Duration::from_int_ms(weight_ms)),
    }
}

fn shortcut_improves_direct_arc_graph() -> RoadGraph {
    let arcs = vec![
        const_arc(0, 1, 1_000),
        const_arc(1, 2, 1_000),
        const_arc(0, 2, 50_000),
        const_arc(2, 3, 1_000),
        const_arc(0, 3, 100_000),
    ];
    RoadGraph::build(sample_coords(4), arcs).expect("граф улучшения дуги валиден")
}

fn three_hop_witness_cycle_graph() -> RoadGraph {
    let arcs = vec![
        const_arc(1, 0, 10_000),
        const_arc(0, 3, 10_000),
        const_arc(1, 2, 1_000),
        const_arc(2, 5, 1_000),
        const_arc(5, 3, 1_000),
        const_arc(3, 4, 1_000),
        const_arc(4, 1, 1_000),
    ];
    RoadGraph::build(sample_coords(6), arcs).expect("граф с трёххоповым свидетелем валиден")
}

fn four_node_directed_cycle_graph() -> RoadGraph {
    let arcs = vec![
        const_arc(0, 1, 1_000),
        const_arc(1, 2, 2_000),
        const_arc(2, 3, 3_000),
        const_arc(3, 0, 4_000),
    ];
    RoadGraph::build(sample_coords(4), arcs).expect("ориентированный цикл валиден")
}

#[test]
fn empty_graph_produces_empty_ch_index() {
    let graph = RoadGraph::build(vec![], vec![]).unwrap();
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.node_count(), 0);
    assert_eq!(ch.shortcut_count(), 0);
    assert_eq!(ch.memory_bytes(), 0);
}

#[test]
fn single_node_with_self_loop_has_zero_shortcuts() {
    let graph = RoadGraph::build(sample_coords(1), vec![const_arc(0, 0, 1_000)]).unwrap();
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.node_count(), 1);
    assert_eq!(ch.rank(NodeId::new(0)), 0);
    assert_eq!(ch.shortcut_count(), 0);
    assert_eq!(ch.memory_bytes(), 20);
}

#[test]
fn two_node_bidirectional_ch_reports_exact_memory_bytes() {
    let arcs = vec![const_arc(0, 1, 1_000), const_arc(1, 0, 2_000)];
    let graph = RoadGraph::build(sample_coords(2), arcs).unwrap();
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.node_count(), 2);
    assert_eq!(ch.shortcut_count(), 0);
    let expected = 2 * std::mem::size_of::<u32>()
        + 2 * (3 * std::mem::size_of::<u32>())
        + 2 * (std::mem::size_of::<NodeId>() + std::mem::size_of::<Duration>());
    assert_eq!(ch.memory_bytes(), expected);
}

#[test]
fn ranks_form_bijection_over_all_nodes() {
    let graph = grid_graph(6);
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.node_count(), 36);
    let mut seen = vec![false; ch.node_count()];
    for v in 0..36_u32 {
        let r = ch.rank(NodeId::new(v)) as usize;
        assert!(r < 36);
        assert!(!seen[r]);
        seen[r] = true;
    }
    assert!(
        ch.shortcut_count() > 0 && ch.shortcut_count() < graph.arc_count(),
        "свидетельский поиск должен сдерживать рост шорткатов: shortcuts={}, arcs={}",
        ch.shortcut_count(),
        graph.arc_count()
    );
}

#[test]
fn witness_search_avoids_redundant_shortcut_on_three_hop_bypass() {
    let graph = three_hop_witness_cycle_graph();
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.rank(NodeId::new(0)), 0);
    assert_eq!(ch.shortcut_count(), 3);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(3));
    assert_eq!(
        pot.lower_bound(NodeId::new(1)),
        Some(Duration::from_int_ms(3_000))
    );
    assert_eq!(
        pot.lower_bound(NodeId::new(0)),
        Some(Duration::from_int_ms(10_000))
    );
}

#[test]
fn directed_cycle_counts_both_upward_and_downward_shortcuts() {
    let graph = four_node_directed_cycle_graph();
    let ch = ChIndex::build(&graph);
    assert_eq!(ch.shortcut_count(), 2);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(3));
    assert_eq!(
        pot.lower_bound(NodeId::new(0)),
        Some(Duration::from_int_ms(6_000))
    );
    assert_eq!(
        pot.lower_bound(NodeId::new(1)),
        Some(Duration::from_int_ms(5_000))
    );
    assert_eq!(
        pot.lower_bound(NodeId::new(2)),
        Some(Duration::from_int_ms(3_000))
    );
}

#[test]
fn shortcut_replaces_slower_direct_arc_weight() {
    let graph = shortcut_improves_direct_arc_graph();
    let ch = ChIndex::build(&graph);
    assert!(ch.shortcut_count() >= 1);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(3));
    assert_eq!(
        pot.lower_bound(NodeId::new(0)),
        Some(Duration::from_int_ms(3_000))
    );
    assert_eq!(
        pot.lower_bound(NodeId::new(1)),
        Some(Duration::from_int_ms(2_000))
    );
    assert_eq!(
        pot.lower_bound(NodeId::new(2)),
        Some(Duration::from_int_ms(1_000))
    );
}

#[test]
fn parallel_arcs_deduplicate_to_minimum_weight_in_ch() {
    let arcs = vec![
        const_arc(0, 1, 9_000),
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::piecewise(&[
                (Timestamp::from_int_ms(0), Duration::from_int_ms(2_500)),
                (
                    Timestamp::from_int_ms(28_800_000),
                    Duration::from_int_ms(8_000),
                ),
            ])
            .unwrap(),
        },
    ];
    let graph = RoadGraph::build(sample_coords(2), arcs).unwrap();
    let ch = ChIndex::build(&graph);
    let expected_bytes = 2 * std::mem::size_of::<u32>()
        + 2 * (3 * std::mem::size_of::<u32>())
        + (std::mem::size_of::<NodeId>() + std::mem::size_of::<Duration>());
    assert_eq!(ch.memory_bytes(), expected_bytes);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(1));
    assert_eq!(
        pot.lower_bound(NodeId::new(0)),
        Some(Duration::from_int_ms(2_500))
    );
}

#[test]
fn zero_weight_cycle_preserves_zero_distance() {
    let arcs = vec![const_arc(0, 1, 0), const_arc(1, 2, 0), const_arc(2, 0, 0)];
    let graph = RoadGraph::build(sample_coords(3), arcs).unwrap();
    let ch = ChIndex::build(&graph);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(2));
    assert_eq!(pot.lower_bound(NodeId::new(0)), Some(Duration::ZERO));
    assert_eq!(pot.lower_bound(NodeId::new(1)), Some(Duration::ZERO));
}

#[test]
fn ch_cache_roundtrip_and_hash_mismatch() {
    let graph = grid_graph(6);
    let ch = ChIndex::build(&graph);
    let file = TempCachePath::new("ch-roundtrip");
    let hash = [0x5A; 32];

    ch.save_cache(file.path(), hash).unwrap();
    let loaded = ChIndex::load_cache(file.path(), hash).unwrap();
    assert_eq!(loaded, ch);
    assert_eq!(loaded.memory_bytes(), ch.memory_bytes());
    assert_eq!(loaded.shortcut_count(), ch.shortcut_count());

    let err = ChIndex::load_cache(file.path(), [0x5B; 32]).unwrap_err();
    assert!(matches!(err, CacheError::HashMismatch { .. }));

    let empty = ChIndex::build(&RoadGraph::build(vec![], vec![]).unwrap());
    empty.save_cache(file.path(), hash).unwrap();
    assert_eq!(ChIndex::load_cache(file.path(), hash).unwrap(), empty);
}

#[test]
fn alt_cache_roundtrip_and_hash_mismatch() {
    let graph = dead_end_graph();
    let file = TempCachePath::new("alt-roundtrip");
    let hash = [0x77; 32];

    let alt_partial = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    alt_partial.save_cache(file.path(), hash).unwrap();
    let loaded_partial = AltIndex::load_cache(file.path(), hash).unwrap();
    assert_eq!(loaded_partial.landmark_count(), 2);

    let alt = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);

    alt.save_cache(file.path(), hash).unwrap();
    let loaded = AltIndex::load_cache(file.path(), hash).unwrap();
    assert_eq!(loaded.node_count(), alt.node_count());
    assert_eq!(loaded.landmark_count(), alt.landmark_count());
    assert_eq!(loaded.memory_bytes(), alt.memory_bytes());
    for u in 0..4_u32 {
        for v in 0..4_u32 {
            assert_eq!(
                loaded.lower_bound(NodeId::new(u), NodeId::new(v)),
                alt.lower_bound(NodeId::new(u), NodeId::new(v))
            );
        }
    }

    let wrong_hash = AltIndex::load_cache(file.path(), [0x78; 32]).unwrap_err();
    assert!(matches!(wrong_hash, CacheError::HashMismatch { .. }));

    let wrong_kind = ChIndex::load_cache(file.path(), hash).unwrap_err();
    assert!(matches!(wrong_kind, CacheError::InvalidMagic { .. }));

    let empty_graph = RoadGraph::build(vec![], vec![]).unwrap();
    let empty_alt = AltIndex::build(&empty_graph, 4, LandmarkSelection::Farthest);
    empty_alt.save_cache(file.path(), hash).unwrap();
    let loaded_empty = AltIndex::load_cache(file.path(), hash).unwrap();
    assert_eq!(loaded_empty.node_count(), 0);
    assert_eq!(loaded_empty.landmark_count(), 0);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn ch_rank_panics_on_out_of_bounds_node() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let _ = ch.rank(NodeId::new(9));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn ch_rank_panics_on_empty_graph() {
    let graph = RoadGraph::build(vec![], vec![]).unwrap();
    let ch = ChIndex::build(&graph);
    let _ = ch.rank(NodeId::new(0));
}
