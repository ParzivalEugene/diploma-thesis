use std::collections::BTreeMap;

use proptest::prelude::*;
use road_graph::{ArcInput, Coords, Duration, GraphError, NodeId, RoadGraph, Timestamp, Ttf};

fn sample_coords(count: usize) -> Vec<Coords> {
    (0..count)
        .map(|i| {
            let offset = f64::from(u32::try_from(i).expect("размер тестового графа мал")) * 0.01;
            Coords::new(55.75 + offset, 37.61 + offset).expect("тестовые координаты в WGS-84")
        })
        .collect()
}

fn const_arc(from: u32, to: u32, ms: u64) -> ArcInput {
    ArcInput {
        from: NodeId::new(from),
        to: NodeId::new(to),
        ttf: Ttf::constant(Duration::from_int_ms(ms)),
    }
}

fn check_graph_error(node_count: usize, arcs: Vec<ArcInput>, expected: GraphError) {
    let result = RoadGraph::build(sample_coords(node_count), arcs);
    assert_eq!(result.expect_err("ожидалась ошибка сборки графа"), expected);
}

#[test]
fn invalid_coords_are_rejected() {
    assert!(matches!(
        Coords::new(f64::NAN, 37.6),
        Err(GraphError::InvalidCoords { .. })
    ));
    assert!(matches!(
        Coords::new(55.7, f64::INFINITY),
        Err(GraphError::InvalidCoords { .. })
    ));
    assert_eq!(
        Coords::new(90.1, 0.0),
        Err(GraphError::InvalidCoords {
            lat: 90.1,
            lon: 0.0
        })
    );
    assert_eq!(
        Coords::new(-90.1, 0.0),
        Err(GraphError::InvalidCoords {
            lat: -90.1,
            lon: 0.0
        })
    );
    assert_eq!(
        Coords::new(0.0, 180.1),
        Err(GraphError::InvalidCoords {
            lat: 0.0,
            lon: 180.1
        })
    );
    assert_eq!(
        Coords::new(0.0, -180.1),
        Err(GraphError::InvalidCoords {
            lat: 0.0,
            lon: -180.1
        })
    );
}

#[test]
fn boundary_coords_are_accepted_with_positive_zero() {
    let origin = Coords::new(-0.0, -0.0).unwrap();
    assert!(origin.lat().is_sign_positive());
    assert!(origin.lon().is_sign_positive());
    let extreme = Coords::new(-90.0, 180.0).unwrap();
    assert_eq!(extreme.lat(), -90.0);
    assert_eq!(extreme.lon(), 180.0);
}

#[test]
fn empty_graph_builds_with_zero_counts() {
    let graph = RoadGraph::build(vec![], vec![]).unwrap();
    assert_eq!(graph.node_count(), 0);
    assert_eq!(graph.arc_count(), 0);
}

#[test]
fn out_of_bounds_source_node_is_rejected() {
    check_graph_error(
        2,
        vec![const_arc(2, 0, 1_000)],
        GraphError::InvalidNode {
            node: NodeId::new(2),
            node_count: 2,
        },
    );
}

#[test]
fn out_of_bounds_target_node_is_rejected() {
    check_graph_error(
        2,
        vec![const_arc(0, 5, 1_000)],
        GraphError::InvalidNode {
            node: NodeId::new(5),
            node_count: 2,
        },
    );
}

#[test]
fn isolated_node_has_empty_adjacency() {
    let graph = RoadGraph::build(sample_coords(3), vec![const_arc(0, 1, 500)]).unwrap();
    assert_eq!(graph.outgoing(NodeId::new(2)).count(), 0);
    assert_eq!(graph.incoming(NodeId::new(2)).count(), 0);
}

#[test]
fn self_loop_appears_in_both_csr_directions() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(1, 1, 750)]).unwrap();
    let out: Vec<_> = graph.outgoing(NodeId::new(1)).collect();
    let inc: Vec<_> = graph.incoming(NodeId::new(1)).collect();
    assert_eq!(out.len(), 1);
    assert_eq!(out, inc);
    assert_eq!(out[0].1, NodeId::new(1));
    assert_eq!(graph.min_weight(out[0].0), Duration::from_int_ms(750));
}

#[test]
fn parallel_arcs_preserve_distinct_travel_time_functions() {
    let fast = Ttf::constant(Duration::from_int_ms(1_000));
    let slow = Ttf::piecewise(&[
        (Timestamp::from_int_ms(0), Duration::from_int_ms(2_000)),
        (
            Timestamp::from_int_ms(43_200_000),
            Duration::from_int_ms(4_000),
        ),
    ])
    .unwrap();
    let graph = RoadGraph::build(
        sample_coords(2),
        vec![
            ArcInput {
                from: NodeId::new(0),
                to: NodeId::new(1),
                ttf: fast,
            },
            ArcInput {
                from: NodeId::new(0),
                to: NodeId::new(1),
                ttf: slow,
            },
        ],
    )
    .unwrap();
    let mut mins: Vec<_> = graph
        .outgoing(NodeId::new(0))
        .map(|(arc, to)| {
            assert_eq!(to, NodeId::new(1));
            assert_eq!(graph.min_weight(arc), graph.ttf(arc).min_weight());
            graph.min_weight(arc).as_ms()
        })
        .collect();
    mins.sort_by(f64::total_cmp);
    assert_eq!(mins, vec![1_000.0, 2_000.0]);
}

#[test]
fn node_coords_roundtrip_unchanged() {
    let coords = vec![
        Coords::new(55.7558, 37.6173).unwrap(),
        Coords::new(55.7029, 37.5308).unwrap(),
    ];
    let graph = RoadGraph::build(coords.clone(), vec![]).unwrap();
    assert_eq!(graph.coords(NodeId::new(0)), coords[0]);
    assert_eq!(graph.coords(NodeId::new(1)), coords[1]);
}

proptest! {
    #[test]
    fn reverse_csr_transposes_forward_multigraph_exactly(
        node_count in 1_u32..32,
        raw_arcs in prop::collection::vec((0_u32..32, 0_u32..32, 100_u64..100_000), 0..80),
    ) {
        let arc_specs: Vec<(u32, u32, u64)> = raw_arcs
            .into_iter()
            .map(|(u, v, w)| (u % node_count, v % node_count, w))
            .collect();
        let arcs: Vec<ArcInput> = arc_specs.iter().map(|&(u, v, w)| const_arc(u, v, w)).collect();
        let graph = RoadGraph::build(sample_coords(node_count as usize), arcs).unwrap();

        prop_assert_eq!(graph.node_count(), node_count as usize);
        prop_assert_eq!(graph.arc_count(), arc_specs.len());

        let mut expected_multiset: BTreeMap<(u32, u32, Duration), usize> = BTreeMap::new();
        for &(u, v, w) in &arc_specs {
            *expected_multiset.entry((u, v, Duration::from_int_ms(w))).or_insert(0) += 1;
        }

        let mut forward_multiset: BTreeMap<(u32, u32, Duration), usize> = BTreeMap::new();
        let mut forward_by_arc: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
        for u in 0..node_count {
            for (arc_id, to) in graph.outgoing(NodeId::new(u)) {
                let w = graph.min_weight(arc_id);
                *forward_multiset.entry((u, to.as_u32(), w)).or_insert(0) += 1;
                prop_assert!(forward_by_arc.insert(arc_id.as_u32(), (u, to.as_u32())).is_none());
            }
        }
        prop_assert_eq!(forward_multiset, expected_multiset);

        let mut reverse_by_arc: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
        for v in 0..node_count {
            for (arc_id, from) in graph.incoming(NodeId::new(v)) {
                prop_assert!(reverse_by_arc.insert(arc_id.as_u32(), (from.as_u32(), v)).is_none());
            }
        }
        prop_assert_eq!(reverse_by_arc, forward_by_arc);
    }
}
