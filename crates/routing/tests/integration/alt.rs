use proptest::prelude::*;
use road_graph::{Duration, NodeId, PERIOD_MS_U64, RoadGraph, Timestamp};
use routing::{AltIndex, LandmarkSelection, TdAlt, TdDijkstra, TdRouter, verify_route};

use crate::fixtures::{
    ARRIVAL_TOL_MS, check_golden_suite, dead_end_graph, equal_length_diamond_graph, golden_graph,
    grid_graph, landmark_selection_strategy, random_td_graph_strategy, stale_heap_entry_graph,
};

fn check_differential(
    graph: &RoadGraph,
    index: &AltIndex,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
) {
    let mut dijkstra = TdDijkstra::new(graph);
    let mut alt = TdAlt::new(graph, index);
    let expected = dijkstra.query(source, target, departure);
    let actual = alt.query(source, target, departure);
    match (actual, expected) {
        (None, None) => {}
        (Some(got), Some(want)) => {
            verify_route(graph, source, target, departure, &got)
                .expect("сертификат TD-ALT должен быть корректен");
            let tol = Duration::from_ms(ARRIVAL_TOL_MS).expect("допуск положителен");
            assert!(
                got.arrival.approx_eq(want.arrival, tol),
                "TD-ALT arrival {} != TD-Dijkstra {}",
                got.arrival.as_ms(),
                want.arrival.as_ms()
            );
            assert!(got.stats.settled_nodes >= 1);
        }
        (got, want) => panic!("расхождение достижимости: TD-ALT={got:?}, TD-Dijkstra={want:?}"),
    }
}

#[test]
fn td_alt_farthest_matches_golden_graphs() {
    check_golden_suite(|graph, s, t, dep| {
        let index = AltIndex::build(graph, 4, LandmarkSelection::Farthest);
        TdAlt::new(graph, &index).query(s, t, dep)
    });
}

#[test]
fn td_alt_random_matches_golden_graphs() {
    check_golden_suite(|graph, s, t, dep| {
        let index = AltIndex::build(graph, 4, LandmarkSelection::Random { seed: 42 });
        TdAlt::new(graph, &index).query(s, t, dep)
    });
}

#[test]
fn dead_end_pruning_skips_ttf_evaluation() {
    let graph = dead_end_graph();
    let index = AltIndex::from_landmarks(&graph, &[NodeId::new(1)]);
    let mut alt = TdAlt::new(&graph, &index);
    let route = alt
        .query(NodeId::new(0), NodeId::new(1), Timestamp::from_int_ms(0))
        .unwrap();
    assert_eq!(route.stats.settled_nodes, 2);
    assert_eq!(route.stats.relaxed_arcs, 2);
    assert_eq!(route.stats.ttf_evals, 1);
}

#[test]
fn td_alt_settles_strictly_fewer_nodes_than_td_dijkstra_on_grid() {
    let graph = grid_graph(10);
    let index = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);
    let source = NodeId::new(50);
    let target = NodeId::new(59);
    let dep = Timestamp::from_int_ms(0);

    let mut dijkstra = TdDijkstra::new(&graph);
    let mut alt = TdAlt::new(&graph, &index);
    let r_dijk = dijkstra.query(source, target, dep).unwrap();
    let r_alt = alt.query(source, target, dep).unwrap();

    verify_route(&graph, source, target, dep, &r_alt).unwrap();
    assert_eq!(r_alt.arrival, r_dijk.arrival);
    assert!(r_alt.stats.settled_nodes >= 2);
    assert!(r_alt.stats.relaxed_arcs >= 2);
    assert!(r_alt.stats.ttf_evals >= 2);
    assert!(
        r_alt.stats.settled_nodes < r_dijk.stats.settled_nodes,
        "alt={} dijkstra={}",
        r_alt.stats.settled_nodes,
        r_dijk.stats.settled_nodes
    );
    assert!(r_alt.stats.relaxed_arcs < r_dijk.stats.relaxed_arcs);
}

#[test]
fn td_alt_diagonal_tie_breaking_avoids_plateau_explosion() {
    let graph = grid_graph(10);
    let index = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);
    let source = NodeId::new(0);
    let target = NodeId::new(99);
    let dep = Timestamp::from_int_ms(0);

    let mut dijkstra = TdDijkstra::new(&graph);
    let mut alt = TdAlt::new(&graph, &index);
    let r_dijk = dijkstra.query(source, target, dep).unwrap();
    let r_alt = alt.query(source, target, dep).unwrap();

    verify_route(&graph, source, target, dep, &r_alt).unwrap();
    assert_eq!(r_alt.arrival, r_dijk.arrival);
    assert_eq!(r_alt.stats.settled_nodes, 19);
    assert!(r_alt.stats.settled_nodes < r_dijk.stats.settled_nodes);
    assert!(r_alt.stats.relaxed_arcs >= 18);
    assert!(r_alt.stats.ttf_evals >= 18);
}

#[test]
fn alt_skips_stale_heap_entry_without_extra_settlement() {
    let graph = stale_heap_entry_graph();
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let mut alt = TdAlt::new(&graph, &index);
    let dep = Timestamp::from_int_ms(28_800_000);
    let route = alt.query(NodeId::new(0), NodeId::new(3), dep).unwrap();
    verify_route(&graph, NodeId::new(0), NodeId::new(3), dep, &route).unwrap();
    assert_eq!(route.stats.settled_nodes, 4);
    assert!(route.stats.relaxed_arcs >= 4);
    assert!(route.stats.ttf_evals >= 4);
}

#[test]
fn alt_equal_length_paths_do_not_repush_settled_node() {
    let graph = equal_length_diamond_graph();
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let mut alt = TdAlt::new(&graph, &index);
    let dep = Timestamp::from_int_ms(28_800_000);
    let route = alt.query(NodeId::new(0), NodeId::new(4), dep).unwrap();
    verify_route(&graph, NodeId::new(0), NodeId::new(4), dep, &route).unwrap();
    assert_eq!(route.stats.settled_nodes, 5);
}

#[test]
fn repeated_queries_on_same_td_alt_match_fresh_instances() {
    let graph = golden_graph("rush_hour_switches_optimal_route");
    let index = AltIndex::build(&graph, 3, LandmarkSelection::Farthest);
    let mut reused = TdAlt::new(&graph, &index);
    for (s, t, dep) in [(0, 3, 0), (0, 3, 28_800_000), (3, 0, 0), (2, 2, 1_000)] {
        let mut fresh = TdAlt::new(&graph, &index);
        assert_eq!(
            reused.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep)),
            fresh.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep))
        );
    }
}

#[test]
#[should_panic(expected = "не совпадает")]
fn td_alt_new_panics_on_mismatched_index_node_count() {
    let small = grid_graph(2);
    let large = grid_graph(3);
    let index = AltIndex::build(&large, 2, LandmarkSelection::Farthest);
    let _ = TdAlt::new(&small, &index);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn td_alt_query_panics_on_out_of_bounds_source() {
    let graph = grid_graph(2);
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let mut alt = TdAlt::new(&graph, &index);
    let _ = alt.query(NodeId::new(9), NodeId::new(0), Timestamp::from_int_ms(0));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn td_alt_query_panics_on_out_of_bounds_target() {
    let graph = grid_graph(2);
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let mut alt = TdAlt::new(&graph, &index);
    let _ = alt.query(NodeId::new(0), NodeId::new(9), Timestamp::from_int_ms(0));
}

proptest! {
    #[test]
    fn td_alt_matches_td_dijkstra_on_random_td_graphs(
        graph in random_td_graph_strategy(24, 72),
        raw_s in 0_u32..24,
        raw_t in 0_u32..24,
        dep_ms in 0_u64..(PERIOD_MS_U64 * 2),
        landmark_count in 0_usize..=6,
        selection in landmark_selection_strategy(),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let departure = Timestamp::from_int_ms(dep_ms);
        let index = AltIndex::build(&graph, landmark_count, selection);
        check_differential(&graph, &index, source, target, departure);
    }
}
