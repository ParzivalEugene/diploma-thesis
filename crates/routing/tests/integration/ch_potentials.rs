use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use proptest::prelude::*;
use road_graph::{Duration, NodeId, PERIOD_MS_U64, RoadGraph, Timestamp};
use routing::{
    AltIndex, ChIndex, ChPotential, LandmarkSelection, TdAlt, TdChPotentials, TdDijkstra, TdRouter,
    TracedTdRouter, verify_route,
};

use crate::fixtures::{
    ARRIVAL_TOL_MS, check_golden_suite, dead_end_graph, equal_length_diamond_graph, golden_graph,
    grid_graph, random_td_graph_strategy, stale_heap_entry_graph,
};

fn static_backward_dijkstra(graph: &RoadGraph, target: NodeId) -> Vec<Option<Duration>> {
    let n = graph.node_count();
    let mut dist = vec![None::<Duration>; n];
    let mut heap = BinaryHeap::new();
    dist[target.as_usize()] = Some(Duration::ZERO);
    heap.push((Reverse(Duration::ZERO), Reverse(target)));
    while let Some((Reverse(d), Reverse(node))) = heap.pop() {
        if dist[node.as_usize()].is_some_and(|best| d > best) {
            continue;
        }
        for (arc, prev) in graph.incoming(node) {
            let cand = d + graph.min_weight(arc);
            if dist[prev.as_usize()].is_none_or(|best| cand < best) {
                dist[prev.as_usize()] = Some(cand);
                heap.push((Reverse(cand), Reverse(prev)));
            }
        }
    }
    dist
}

fn check_differential(
    graph: &RoadGraph,
    ch: &ChIndex,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
) {
    let mut dijkstra = TdDijkstra::new(graph);
    let mut router = TdChPotentials::new(graph, ch);
    let expected = dijkstra.query(source, target, departure);
    let actual = router.query(source, target, departure);
    match (actual, expected) {
        (None, None) => {}
        (Some(got), Some(want)) => {
            verify_route(graph, source, target, departure, &got)
                .expect("сертификат TD-CH-Potentials должен быть корректен");
            let tol = Duration::from_ms(ARRIVAL_TOL_MS).expect("допуск положителен");
            assert!(
                got.arrival.approx_eq(want.arrival, tol),
                "TD-CH-Potentials arrival {} != TD-Dijkstra {}",
                got.arrival.as_ms(),
                want.arrival.as_ms()
            );
            assert!(got.stats.settled_nodes >= 1);
        }
        (got, want) => {
            panic!("расхождение достижимости: TD-CH-Potentials={got:?}, TD-Dijkstra={want:?}")
        }
    }
}

fn check_traced_consistency(
    router: &mut impl TracedTdRouter,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
) {
    let plain = router.query(source, target, departure);
    let traced = router.query_with_search_space(source, target, departure);
    match (plain, traced) {
        (None, None) => {}
        (Some(expected), Some((actual, space))) => {
            assert_eq!(actual, expected);
            assert_eq!(space.len() as u64, actual.stats.settled_nodes);
            assert_eq!(space.first().copied(), Some(source));
            assert_eq!(space.last().copied(), Some(target));
            let unique: HashSet<NodeId> = space.iter().copied().collect();
            assert_eq!(unique.len(), space.len());
        }
        (p, t) => panic!("расхождение query ({p:?}) и query_with_search_space ({t:?})"),
    }
}

#[test]
fn td_ch_potentials_matches_golden_graphs() {
    check_golden_suite(|graph, s, t, dep| {
        let ch = ChIndex::build(graph);
        TdChPotentials::new(graph, &ch).query(s, t, dep)
    });
}

#[test]
fn ch_potential_dead_end_pruning_skips_ttf_evaluation() {
    let graph = dead_end_graph();
    let ch = ChIndex::build(&graph);
    let mut router = TdChPotentials::new(&graph, &ch);
    let route = router
        .query(NodeId::new(0), NodeId::new(1), Timestamp::from_int_ms(0))
        .unwrap();
    assert_eq!(route.stats.settled_nodes, 2);
    assert_eq!(route.stats.relaxed_arcs, 2);
    assert_eq!(route.stats.ttf_evals, 1);
}

#[test]
fn td_ch_potentials_grid_settles_fewer_than_dijkstra_and_no_more_than_alt() {
    let graph = grid_graph(10);
    let ch = ChIndex::build(&graph);
    let alt_index = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);
    let dep = Timestamp::from_int_ms(0);

    let mut dijkstra = TdDijkstra::new(&graph);
    let mut alt = TdAlt::new(&graph, &alt_index);
    let mut ch_pot = TdChPotentials::new(&graph, &ch);

    for (s, t, expected_exact_settled) in [(50_u32, 59_u32, 10_u64), (0, 99, 19), (22, 77, 11)] {
        let source = NodeId::new(s);
        let target = NodeId::new(t);
        let r_dijk = dijkstra.query(source, target, dep).unwrap();
        let r_alt = alt.query(source, target, dep).unwrap();
        let r_ch = ch_pot.query(source, target, dep).unwrap();

        verify_route(&graph, source, target, dep, &r_ch).unwrap();
        assert_eq!(r_ch.arrival, r_dijk.arrival);
        assert_eq!(r_ch.stats.settled_nodes, expected_exact_settled);
        assert!(r_ch.stats.settled_nodes < r_dijk.stats.settled_nodes);
        assert!(r_ch.stats.settled_nodes <= r_alt.stats.settled_nodes);
        assert!(r_ch.stats.relaxed_arcs < r_dijk.stats.relaxed_arcs);
        assert!(r_ch.stats.ttf_evals >= expected_exact_settled - 1);
    }
}

#[test]
fn ch_potentials_skips_stale_heap_entry_and_equal_length_repush() {
    let stale_graph = stale_heap_entry_graph();
    let stale_ch = ChIndex::build(&stale_graph);
    let mut stale_router = TdChPotentials::new(&stale_graph, &stale_ch);
    let dep = Timestamp::from_int_ms(28_800_000);
    let stale_route = stale_router
        .query(NodeId::new(0), NodeId::new(3), dep)
        .unwrap();
    verify_route(
        &stale_graph,
        NodeId::new(0),
        NodeId::new(3),
        dep,
        &stale_route,
    )
    .unwrap();
    assert_eq!(stale_route.stats.settled_nodes, 4);

    let diamond_graph = equal_length_diamond_graph();
    let diamond_ch = ChIndex::build(&diamond_graph);
    let mut diamond_router = TdChPotentials::new(&diamond_graph, &diamond_ch);
    let diamond_route = diamond_router
        .query(NodeId::new(0), NodeId::new(4), dep)
        .unwrap();
    verify_route(
        &diamond_graph,
        NodeId::new(0),
        NodeId::new(4),
        dep,
        &diamond_route,
    )
    .unwrap();
    assert!(diamond_route.stats.settled_nodes <= 5);
}

#[test]
fn repeated_queries_on_same_ch_potential_and_router_match_fresh_instances() {
    let graph = golden_graph("rush_hour_switches_optimal_route");
    let ch = ChIndex::build(&graph);
    let mut reused = TdChPotentials::new(&graph, &ch);
    for (s, t, dep) in [(0, 3, 0), (0, 3, 28_800_000), (3, 0, 0), (2, 2, 1_000)] {
        let mut fresh = TdChPotentials::new(&graph, &ch);
        assert_eq!(
            reused.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep)),
            fresh.query(NodeId::new(s), NodeId::new(t), Timestamp::from_int_ms(dep))
        );
    }

    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(3));
    let first = pot.lower_bound(NodeId::new(0));
    let cached = pot.lower_bound(NodeId::new(0));
    assert_eq!(first, cached);
    assert_eq!(first, Some(Duration::from_int_ms(10_000)));
    pot.init(NodeId::new(0));
    assert_eq!(pot.lower_bound(NodeId::new(3)), None);
    assert_eq!(pot.lower_bound(NodeId::new(0)), Some(Duration::ZERO));
}

#[test]
fn traced_routers_return_exact_search_space_matching_query() {
    let graph = grid_graph(6);
    let alt_index = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);
    let ch = ChIndex::build(&graph);

    let mut dijkstra = TdDijkstra::new(&graph);
    let mut alt = TdAlt::new(&graph, &alt_index);
    let mut ch_pot = TdChPotentials::new(&graph, &ch);

    for (s, t) in [(0_u32, 35_u32), (14, 21), (7, 7)] {
        let dep = Timestamp::from_int_ms(10_000);
        check_traced_consistency(&mut dijkstra, NodeId::new(s), NodeId::new(t), dep);
        check_traced_consistency(&mut alt, NodeId::new(s), NodeId::new(t), dep);
        check_traced_consistency(&mut ch_pot, NodeId::new(s), NodeId::new(t), dep);
    }

    let dead = dead_end_graph();
    let dead_alt_idx = AltIndex::build(&dead, 2, LandmarkSelection::Farthest);
    let dead_ch = ChIndex::build(&dead);
    check_traced_consistency(
        &mut TdDijkstra::new(&dead),
        NodeId::new(3),
        NodeId::new(1),
        Timestamp::ZERO,
    );
    check_traced_consistency(
        &mut TdAlt::new(&dead, &dead_alt_idx),
        NodeId::new(3),
        NodeId::new(1),
        Timestamp::ZERO,
    );
    check_traced_consistency(
        &mut TdChPotentials::new(&dead, &dead_ch),
        NodeId::new(3),
        NodeId::new(1),
        Timestamp::ZERO,
    );
}

#[test]
#[should_panic(expected = "не совпадает")]
fn td_ch_potentials_new_panics_on_mismatched_index_node_count() {
    let small = grid_graph(2);
    let large = grid_graph(3);
    let ch = ChIndex::build(&large);
    let _ = TdChPotentials::new(&small, &ch);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn td_ch_potentials_query_panics_on_out_of_bounds_source() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let mut router = TdChPotentials::new(&graph, &ch);
    let _ = router.query(NodeId::new(9), NodeId::new(0), Timestamp::ZERO);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn td_ch_potentials_query_panics_on_out_of_bounds_target() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let mut router = TdChPotentials::new(&graph, &ch);
    let _ = router.query(NodeId::new(0), NodeId::new(9), Timestamp::ZERO);
}

#[test]
#[should_panic(expected = "init(target)")]
fn ch_potential_lower_bound_panics_before_init() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let mut pot = ChPotential::new(&ch);
    let _ = pot.lower_bound(NodeId::new(0));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn ch_potential_init_panics_on_out_of_bounds_target() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(9));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn ch_potential_lower_bound_panics_on_out_of_bounds_from() {
    let graph = grid_graph(2);
    let ch = ChIndex::build(&graph);
    let mut pot = ChPotential::new(&ch);
    pot.init(NodeId::new(0));
    let _ = pot.lower_bound(NodeId::new(9));
}

proptest! {
    #[test]
    fn ch_potential_equals_exact_static_distance_on_random_directed_graphs(
        graph in random_td_graph_strategy(24, 72),
        raw_t in 0_u32..24,
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let target = NodeId::new(raw_t % n);
        let expected = static_backward_dijkstra(&graph, target);
        let ch = ChIndex::build(&graph);
        let mut pot = ChPotential::new(&ch);
        pot.init(target);

        let tol = Duration::from_ms(ARRIVAL_TOL_MS).expect("допуск положителен");
        for u in 0..n {
            let actual = pot.lower_bound(NodeId::new(u));
            match (actual, expected[u as usize]) {
                (None, None) => {}
                (Some(got), Some(want)) => prop_assert!(
                    got.approx_eq(want, tol),
                    "ChPotential({u} -> {}) = {} != d_min = {}",
                    target.as_u32(),
                    got.as_ms(),
                    want.as_ms()
                ),
                (got, want) => prop_assert!(
                    false,
                    "расхождение достижимости для {u} -> {}: got={got:?}, want={want:?}",
                    target.as_u32()
                ),
            }
        }
    }

    #[test]
    fn ch_potential_is_admissible_and_consistent_across_every_arc(
        graph in random_td_graph_strategy(20, 60),
        raw_s in 0_u32..20,
        raw_t in 0_u32..20,
        dep_ms in 0_u64..(PERIOD_MS_U64 * 2),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let ch = ChIndex::build(&graph);
        let mut pot = ChPotential::new(&ch);
        pot.init(target);

        let mut dijkstra = TdDijkstra::new(&graph);
        if let Some(route) = dijkstra.query(source, target, Timestamp::from_int_ms(dep_ms)) {
            let h = pot
                .lower_bound(source)
                .expect("достижимая цель не может иметь бесконечный потенциал");
            prop_assert!(h.as_ms() <= route.travel_time.as_ms() + ARRIVAL_TOL_MS);
        }

        for u in 0..n {
            let from = NodeId::new(u);
            let h_u = pot.lower_bound(from);
            for (arc, to) in graph.outgoing(from) {
                let w_min = graph.min_weight(arc).as_ms();
                let h_v = pot.lower_bound(to);
                match (h_u, h_v) {
                    (_, None) => {}
                    (None, Some(hv)) => prop_assert!(
                        false,
                        "нарушена согласованность: h({u})=∞ > w_min={w_min} + h({})={}",
                        to.as_u32(),
                        hv.as_ms()
                    ),
                    (Some(hu), Some(hv)) => prop_assert!(
                        hu.as_ms() <= w_min + hv.as_ms() + ARRIVAL_TOL_MS,
                        "нарушена согласованность: h({u})={} > w_min={w_min} + h({})={}",
                        hu.as_ms(),
                        to.as_u32(),
                        hv.as_ms()
                    ),
                }
            }
        }
    }

    #[test]
    fn td_ch_potentials_matches_td_dijkstra_across_midnight(
        graph in random_td_graph_strategy(24, 72),
        raw_s in 0_u32..24,
        raw_t in 0_u32..24,
        dep_ms in 0_u64..(PERIOD_MS_U64 * 2),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let departure = Timestamp::from_int_ms(dep_ms);
        let ch = ChIndex::build(&graph);
        check_differential(&graph, &ch, source, target, departure);
    }
}
