use proptest::prelude::*;
use road_graph::{Duration, NodeId, PERIOD_MS_U64, RoadGraph, Timestamp};
use routing::{TdDijkstra, TdRouter, verify_route};

use crate::fixtures::{
    ARRIVAL_TOL_MS, check_golden_suite, equal_length_diamond_graph, golden_graph,
    random_td_graph_strategy, stale_heap_entry_graph,
};

fn brute_force_earliest_arrival(
    graph: &RoadGraph,
    current: NodeId,
    target: NodeId,
    time: Timestamp,
    visited: &mut [bool],
) -> Option<Timestamp> {
    if current == target {
        return Some(time);
    }
    visited[current.as_usize()] = true;
    let mut best: Option<Timestamp> = None;
    for (arc, next) in graph.outgoing(current) {
        if visited[next.as_usize()] {
            continue;
        }
        let next_time = graph.ttf(arc).arrival(time);
        if let Some(candidate) =
            brute_force_earliest_arrival(graph, next, target, next_time, visited)
        {
            best = Some(best.map_or(candidate, |prev| prev.min(candidate)));
        }
    }
    visited[current.as_usize()] = false;
    best
}

#[test]
fn golden_graphs_match_hand_calculated_answers() {
    check_golden_suite(|graph, s, t, dep| TdDijkstra::new(graph).query(s, t, dep));
}

#[test]
fn repeated_queries_on_same_dijkstra_match_fresh_instances() {
    let graph = golden_graph("rush_hour_switches_optimal_route");
    let mut reused = TdDijkstra::new(&graph);
    let queries = [
        (0, 3, 0),
        (0, 3, 28_800_000),
        (3, 0, 10_000),
        (1, 1, 50_000),
        (0, 3, 0),
    ];
    for (s, t, dep) in queries {
        let mut fresh = TdDijkstra::new(&graph);
        let a = reused.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep));
        let b = fresh.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep));
        assert_eq!(a, b);
    }
}

#[test]
fn multi_hop_query_records_nonzero_operation_counters() {
    let graph = golden_graph("static_diamond_prefers_two_hop_shortcut");
    let mut router = TdDijkstra::new(&graph);
    let route = router
        .query(NodeId::new(0), NodeId::new(3), Timestamp::from_int_ms(0))
        .unwrap();
    assert!(route.stats.settled_nodes >= 2);
    assert!(route.stats.relaxed_arcs >= 2);
    assert!(route.stats.ttf_evals >= 2);
}

#[test]
fn stale_heap_entry_is_skipped_without_extra_settlement() {
    let graph = stale_heap_entry_graph();
    let mut router = TdDijkstra::new(&graph);
    let route = router
        .query(
            NodeId::new(0),
            NodeId::new(3),
            Timestamp::from_int_ms(28_800_000),
        )
        .unwrap();
    verify_route(
        &graph,
        NodeId::new(0),
        NodeId::new(3),
        Timestamp::from_int_ms(28_800_000),
        &route,
    )
    .unwrap();
    assert_eq!(route.stats.settled_nodes, 4);
}

#[test]
fn equal_length_paths_do_not_repush_settled_node() {
    let graph = equal_length_diamond_graph();
    let mut router = TdDijkstra::new(&graph);
    let route = router
        .query(
            NodeId::new(0),
            NodeId::new(4),
            Timestamp::from_int_ms(28_800_000),
        )
        .unwrap();
    verify_route(
        &graph,
        NodeId::new(0),
        NodeId::new(4),
        Timestamp::from_int_ms(28_800_000),
        &route,
    )
    .unwrap();
    assert_eq!(route.stats.settled_nodes, 5);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn dijkstra_query_panics_on_out_of_bounds_source() {
    let graph = golden_graph("static_diamond_prefers_two_hop_shortcut");
    let mut router = TdDijkstra::new(&graph);
    let _ = router.query(NodeId::new(99), NodeId::new(0), Timestamp::from_int_ms(0));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn dijkstra_query_panics_on_out_of_bounds_target() {
    let graph = golden_graph("static_diamond_prefers_two_hop_shortcut");
    let mut router = TdDijkstra::new(&graph);
    let _ = router.query(NodeId::new(0), NodeId::new(99), Timestamp::from_int_ms(0));
}

proptest! {
    #[test]
    fn td_dijkstra_matches_exhaustive_simple_path_oracle(
        graph in random_td_graph_strategy(6, 16),
        raw_s in 0_u32..6,
        raw_t in 0_u32..6,
        dep_ms in 0_u64..(PERIOD_MS_U64 * 2),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let departure = Timestamp::from_int_ms(dep_ms);

        let mut visited = vec![false; graph.node_count()];
        let oracle = brute_force_earliest_arrival(&graph, source, target, departure, &mut visited);
        let mut router = TdDijkstra::new(&graph);
        let actual = router.query(source, target, departure);

        match (actual, oracle) {
            (None, None) => {}
            (Some(route), Some(expected)) => {
                verify_route(&graph, source, target, departure, &route).unwrap();
                let tol = Duration::from_ms(ARRIVAL_TOL_MS).unwrap();
                prop_assert!(route.arrival.approx_eq(expected, tol));
            }
            (got, want) => prop_assert!(false, "got {got:?}, oracle {want:?}"),
        }
    }

    #[test]
    fn earliest_arrival_is_monotonic_in_departure_time(
        graph in random_td_graph_strategy(16, 48),
        raw_s in 0_u32..16,
        raw_t in 0_u32..16,
        t1_ms in 0_u64..PERIOD_MS_U64,
        delta_ms in 0_u64..PERIOD_MS_U64,
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let mut router = TdDijkstra::new(&graph);
        let r1 = router.query(source, target, Timestamp::from_int_ms(t1_ms));
        let r2 = router.query(source, target, Timestamp::from_int_ms(t1_ms + delta_ms));
        match (r1, r2) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                prop_assert!(b.arrival.as_ms() + ARRIVAL_TOL_MS >= a.arrival.as_ms());
            }
            _ => prop_assert!(false, "достижимость не может зависеть от момента отправления"),
        }
    }
}
