use proptest::prelude::*;
use road_graph::{ArcInput, Duration, NodeId, PERIOD_MS_U64, RoadGraph, Timestamp, Ttf};
use routing::{AltIndex, LandmarkSelection, TdDijkstra, TdRouter};

use crate::fixtures::{
    ARRIVAL_TOL_MS, dead_end_graph, grid_graph, landmark_selection_strategy,
    random_td_graph_strategy, sample_coords,
};

fn undirected_edge(u: u32, v: u32, weight_ms: u64) -> [ArcInput; 2] {
    let ttf = Ttf::constant(Duration::from_int_ms(weight_ms));
    [
        ArcInput {
            from: NodeId::new(u),
            to: NodeId::new(v),
            ttf: ttf.clone(),
        },
        ArcInput {
            from: NodeId::new(v),
            to: NodeId::new(u),
            ttf,
        },
    ]
}

fn one_way_chain_graph() -> RoadGraph {
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
        ArcInput {
            from: NodeId::new(1),
            to: NodeId::new(2),
            ttf: Ttf::constant(Duration::from_int_ms(2_000)),
        },
        ArcInput {
            from: NodeId::new(2),
            to: NodeId::new(3),
            ttf: Ttf::constant(Duration::from_int_ms(3_000)),
        },
    ];
    RoadGraph::build(sample_coords(4), arcs).expect("цепочка валидна")
}

#[test]
fn empty_graph_builds_zero_landmark_index() {
    let graph = RoadGraph::build(vec![], vec![]).unwrap();
    let index = AltIndex::build(&graph, 8, LandmarkSelection::Farthest);
    assert_eq!(index.landmark_count(), 0);
    assert_eq!(index.memory_bytes(), 0);
}

#[test]
fn zero_landmarks_returns_zero_lower_bound() {
    let graph = grid_graph(3);
    let index = AltIndex::build(&graph, 0, LandmarkSelection::Farthest);
    assert_eq!(index.landmark_count(), 0);
    assert_eq!(index.memory_bytes(), 0);
    assert_eq!(
        index.lower_bound(NodeId::new(0), NodeId::new(8)),
        Some(Duration::ZERO)
    );
}

#[test]
fn landmark_count_clamps_to_node_count_and_reports_exact_memory() {
    let graph = grid_graph(2);
    let index = AltIndex::build(&graph, 10, LandmarkSelection::Farthest);
    assert_eq!(index.landmark_count(), 4);
    assert_eq!(
        index.memory_bytes(),
        graph.node_count() * index.landmark_count() * 2 * std::mem::size_of::<f64>()
    );
}

#[test]
fn directed_chain_computes_forward_landmark_bound() {
    let graph = one_way_chain_graph();
    let from_start = AltIndex::from_landmarks(&graph, &[NodeId::new(0)]);
    assert_eq!(
        from_start.lower_bound(NodeId::new(1), NodeId::new(3)),
        Some(Duration::from_int_ms(5_000))
    );
}

#[test]
fn directed_chain_computes_backward_landmark_bound() {
    let graph = one_way_chain_graph();
    let from_end = AltIndex::from_landmarks(&graph, &[NodeId::new(3)]);
    assert_eq!(
        from_end.lower_bound(NodeId::new(0), NodeId::new(2)),
        Some(Duration::from_int_ms(3_000))
    );
}

#[test]
fn dead_end_node_proves_unreachability_via_none_lower_bound() {
    let graph = dead_end_graph();
    let index = AltIndex::from_landmarks(&graph, &[NodeId::new(1)]);
    assert_eq!(
        index.lower_bound(NodeId::new(0), NodeId::new(1)),
        Some(Duration::from_int_ms(7_514))
    );
    assert_eq!(index.lower_bound(NodeId::new(3), NodeId::new(1)), None);
}

#[test]
fn forward_unreachable_target_returns_none_lower_bound() {
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
        ArcInput {
            from: NodeId::new(2),
            to: NodeId::new(3),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
    ];
    let graph = RoadGraph::build(sample_coords(4), arcs).unwrap();
    let index = AltIndex::from_landmarks(&graph, &[NodeId::new(0)]);
    assert_eq!(index.lower_bound(NodeId::new(1), NodeId::new(3)), None);
}

#[test]
fn farthest_selection_places_landmarks_at_branch_extremes() {
    let mut arcs = Vec::new();
    arcs.extend(undirected_edge(0, 1, 1_000));
    arcs.extend(undirected_edge(1, 2, 2_000));
    arcs.extend(undirected_edge(2, 3, 3_000));
    arcs.extend(undirected_edge(1, 4, 10_000));
    arcs.extend(undirected_edge(1, 5, 10_000));
    let graph = RoadGraph::build(sample_coords(6), arcs).unwrap();

    let two = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    assert_eq!(two.landmark_count(), 2);
    assert_eq!(
        two.lower_bound(NodeId::new(3), NodeId::new(4)),
        Some(Duration::from_int_ms(15_000))
    );

    let three = AltIndex::build(&graph, 3, LandmarkSelection::Farthest);
    assert_eq!(three.landmark_count(), 3);
    assert_eq!(
        three.lower_bound(NodeId::new(0), NodeId::new(3)),
        Some(Duration::from_int_ms(6_000))
    );
    assert_eq!(
        three.lower_bound(NodeId::new(3), NodeId::new(0)),
        Some(Duration::from_int_ms(6_000))
    );
}

#[test]
fn farthest_selection_covers_three_disconnected_directed_components() {
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(5_000)),
        },
        ArcInput {
            from: NodeId::new(3),
            to: NodeId::new(2),
            ttf: Ttf::constant(Duration::from_int_ms(7_000)),
        },
        ArcInput {
            from: NodeId::new(4),
            to: NodeId::new(5),
            ttf: Ttf::constant(Duration::from_int_ms(9_000)),
        },
    ];
    let graph = RoadGraph::build(sample_coords(6), arcs).unwrap();
    let index = AltIndex::build(&graph, 3, LandmarkSelection::Farthest);
    assert_eq!(
        index.lower_bound(NodeId::new(0), NodeId::new(1)),
        Some(Duration::from_int_ms(5_000))
    );
    assert_eq!(
        index.lower_bound(NodeId::new(3), NodeId::new(2)),
        Some(Duration::from_int_ms(7_000))
    );
    assert_eq!(
        index.lower_bound(NodeId::new(4), NodeId::new(5)),
        Some(Duration::from_int_ms(9_000))
    );
    assert_eq!(index.lower_bound(NodeId::new(0), NodeId::new(2)), None);
}

#[test]
fn random_selection_is_deterministic_and_varies_by_seed() {
    let graph = grid_graph(10);
    let idx_a = AltIndex::build(&graph, 2, LandmarkSelection::Random { seed: 1 });
    let idx_a_repeat = AltIndex::build(&graph, 2, LandmarkSelection::Random { seed: 1 });
    let idx_b = AltIndex::build(&graph, 2, LandmarkSelection::Random { seed: 2 });

    assert_eq!(idx_a.landmark_count(), 2);
    assert_eq!(idx_b.landmark_count(), 2);

    let mut any_nonzero = false;
    let mut any_diff = false;
    for target in 0..100_u32 {
        let a = idx_a.lower_bound(NodeId::new(0), NodeId::new(target));
        let a2 = idx_a_repeat.lower_bound(NodeId::new(0), NodeId::new(target));
        let b = idx_b.lower_bound(NodeId::new(0), NodeId::new(target));
        assert_eq!(a, a2);
        if a.is_some_and(|d| d > Duration::ZERO) {
            any_nonzero = true;
        }
        if a != b {
            any_diff = true;
        }
    }
    assert!(any_nonzero);
    assert!(any_diff);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn from_landmarks_panics_on_empty_graph_with_landmark() {
    let graph = RoadGraph::build(vec![], vec![]).unwrap();
    let _ = AltIndex::from_landmarks(&graph, &[NodeId::new(0)]);
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn lower_bound_panics_on_out_of_bounds_node_with_zero_landmarks() {
    let graph = grid_graph(2);
    let index = AltIndex::build(&graph, 0, LandmarkSelection::Farthest);
    let _ = index.lower_bound(NodeId::new(9), NodeId::new(0));
}

#[test]
#[should_panic(expected = "вне диапазона")]
fn lower_bound_panics_on_out_of_bounds_target_with_landmarks() {
    let graph = grid_graph(2);
    let index = AltIndex::build(&graph, 2, LandmarkSelection::Farthest);
    let _ = index.lower_bound(NodeId::new(0), NodeId::new(9));
}

proptest! {
    #[test]
    fn alt_lower_bound_never_overestimates_optimal_travel_time(
        graph in random_td_graph_strategy(20, 60),
        raw_s in 0_u32..20,
        raw_t in 0_u32..20,
        dep_ms in 0_u64..(PERIOD_MS_U64 * 2),
        landmark_count in 0_usize..=6,
        selection in landmark_selection_strategy(),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let source = NodeId::new(raw_s % n);
        let target = NodeId::new(raw_t % n);
        let departure = Timestamp::from_int_ms(dep_ms);

        let index = AltIndex::build(&graph, landmark_count, selection);
        let mut dijkstra = TdDijkstra::new(&graph);
        if let Some(route) = dijkstra.query(source, target, departure) {
            let h = index
                .lower_bound(source, target)
                .expect("достижимая цель не может быть помечена недостижимой");
            prop_assert!(
                h.as_ms() <= route.travel_time.as_ms() + ARRIVAL_TOL_MS,
                "недопустимая эвристика: h={} > T*={}",
                h.as_ms(),
                route.travel_time.as_ms()
            );
        }
    }

    #[test]
    fn alt_lower_bound_is_consistent_across_every_arc(
        graph in random_td_graph_strategy(20, 60),
        raw_t in 0_u32..20,
        landmark_count in 0_usize..=6,
        selection in landmark_selection_strategy(),
    ) {
        let n = u32::try_from(graph.node_count()).expect("размер графа мал");
        let target = NodeId::new(raw_t % n);
        let index = AltIndex::build(&graph, landmark_count, selection);
        for u in 0..n {
            let from = NodeId::new(u);
            let h_u = index.lower_bound(from, target);
            for (arc, to) in graph.outgoing(from) {
                let w_min = graph.min_weight(arc).as_ms();
                let h_v = index.lower_bound(to, target);
                match (h_u, h_v) {
                    (_, None) => {}
                    (None, Some(hv)) => prop_assert!(
                        false,
                        "нарушена согласованность недостижимости: h({u})=∞ > w_min={w_min} + h({})={}",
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
}
