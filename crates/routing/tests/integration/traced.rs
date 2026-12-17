use std::collections::HashSet;

use road_graph::{NodeId, Timestamp};
use routing::{
    AltIndex, ChIndex, LandmarkSelection, TdAlt, TdChPotentials, TdDijkstra, TracedTdRouter,
};

use crate::fixtures::{dead_end_graph, grid_graph};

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
fn traced_dijkstra_matches_query_on_reachable_pairs() {
    let graph = grid_graph(6);
    let mut router = TdDijkstra::new(&graph);
    let dep = Timestamp::from_int_ms(10_000);
    for (s, t) in [(0_u32, 35_u32), (14, 21), (7, 7)] {
        check_traced_consistency(&mut router, NodeId::new(s), NodeId::new(t), dep);
    }
}

#[test]
fn traced_alt_matches_query_on_reachable_pairs() {
    let graph = grid_graph(6);
    let index = AltIndex::build(&graph, 4, LandmarkSelection::Farthest);
    let mut router = TdAlt::new(&graph, &index);
    let dep = Timestamp::from_int_ms(10_000);
    for (s, t) in [(0_u32, 35_u32), (14, 21), (7, 7)] {
        check_traced_consistency(&mut router, NodeId::new(s), NodeId::new(t), dep);
    }
}

#[test]
fn traced_ch_potentials_matches_query_on_reachable_pairs() {
    let graph = grid_graph(6);
    let ch = ChIndex::build(&graph);
    let mut router = TdChPotentials::new(&graph, &ch);
    let dep = Timestamp::from_int_ms(10_000);
    for (s, t) in [(0_u32, 35_u32), (14, 21), (7, 7)] {
        check_traced_consistency(&mut router, NodeId::new(s), NodeId::new(t), dep);
    }
}

#[test]
fn traced_dijkstra_returns_none_on_unreachable_target() {
    let graph = dead_end_graph();
    let mut router = TdDijkstra::new(&graph);
    check_traced_consistency(&mut router, NodeId::new(3), NodeId::new(1), Timestamp::ZERO);
}

#[test]
fn traced_alt_returns_none_on_unreachable_target() {
    let graph = dead_end_graph();
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let mut router = TdAlt::new(&graph, &index);
    check_traced_consistency(&mut router, NodeId::new(3), NodeId::new(1), Timestamp::ZERO);
}

#[test]
fn traced_ch_potentials_returns_none_on_unreachable_target() {
    let graph = dead_end_graph();
    let ch = ChIndex::build(&graph);
    let mut router = TdChPotentials::new(&graph, &ch);
    check_traced_consistency(&mut router, NodeId::new(3), NodeId::new(1), Timestamp::ZERO);
}
