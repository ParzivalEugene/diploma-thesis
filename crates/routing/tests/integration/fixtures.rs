use proptest::prelude::*;
use road_graph::{
    ArcInput, Coords, Duration, FifoDirection, NodeId, PERIOD_MS_U64, RoadGraph, Timestamp, Ttf,
};
use routing::{LandmarkSelection, RouteResult, verify_route};
use serde::Deserialize;

pub(crate) const ARRIVAL_TOL_MS: f64 = 1e-6;

#[derive(Debug, Deserialize)]
pub(crate) struct GoldenGraphSpec {
    pub(crate) name: String,
    pub(crate) node_count: usize,
    pub(crate) arcs: Vec<GoldenArcSpec>,
    pub(crate) queries: Vec<GoldenQuerySpec>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GoldenArcSpec {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) points: Vec<(u64, u64)>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GoldenQuerySpec {
    pub(crate) source: u32,
    pub(crate) target: u32,
    pub(crate) departure_ms: u64,
    pub(crate) expected_arrival_ms: Option<f64>,
    pub(crate) expected_nodes: Option<Vec<u32>>,
}

pub(crate) fn sample_coords(count: usize) -> Vec<Coords> {
    (0..count)
        .map(|i| {
            let offset = f64::from(u32::try_from(i).expect("размер графа мал")) * 0.01;
            Coords::new(55.75 + offset, 37.61 + offset).expect("координаты валидны")
        })
        .collect()
}

pub(crate) fn load_golden_graphs() -> Vec<GoldenGraphSpec> {
    let raw = include_str!("../fixtures/golden_graphs.json");
    serde_json::from_str(raw).expect("золотые графы в JSON корректны")
}

pub(crate) fn golden_graph(name: &str) -> RoadGraph {
    let specs = load_golden_graphs();
    let spec = specs
        .iter()
        .find(|spec| spec.name == name)
        .unwrap_or_else(|| panic!("золотой граф {name:?} не найден"));
    build_golden_graph(spec)
}

pub(crate) fn build_golden_graph(spec: &GoldenGraphSpec) -> RoadGraph {
    let nodes = sample_coords(spec.node_count);
    let arcs = spec
        .arcs
        .iter()
        .map(|arc| {
            let points: Vec<_> = arc
                .points
                .iter()
                .map(|&(t, d)| (Timestamp::from_int_ms(t), Duration::from_int_ms(d)))
                .collect();
            ArcInput {
                from: NodeId::new(arc.from),
                to: NodeId::new(arc.to),
                ttf: Ttf::piecewise(&points).expect("золотая TTF валидна"),
            }
        })
        .collect();
    RoadGraph::build(nodes, arcs).expect("золотой граф валиден")
}

pub(crate) fn route_nodes(graph: &RoadGraph, source: NodeId, route: &RouteResult) -> Vec<u32> {
    let mut nodes = vec![source.as_u32()];
    let mut current = source;
    for &arc in &route.arcs {
        let (_, next) = graph
            .outgoing(current)
            .find(|&(id, _)| id == arc)
            .expect("дуга должна исходить из текущей вершины");
        nodes.push(next.as_u32());
        current = next;
    }
    nodes
}

pub(crate) fn check_golden_suite(
    mut run_query: impl FnMut(&RoadGraph, NodeId, NodeId, Timestamp) -> Option<RouteResult>,
) {
    let tol = Duration::from_ms(ARRIVAL_TOL_MS).expect("допуск положителен");
    for spec in load_golden_graphs() {
        let graph = build_golden_graph(&spec);
        for query in &spec.queries {
            let source = NodeId::new(query.source);
            let target = NodeId::new(query.target);
            let departure = Timestamp::from_int_ms(query.departure_ms);
            let actual = run_query(&graph, source, target, departure);
            match (actual, query.expected_arrival_ms) {
                (None, None) => {}
                (Some(route), Some(expected_arrival)) => {
                    verify_route(&graph, source, target, departure, &route)
                        .expect("сертификат золотого маршрута должен быть корректен");
                    let expected_ts =
                        Timestamp::from_ms(expected_arrival).expect("ожидаемое прибытие валидно");
                    assert!(
                        route.arrival.approx_eq(expected_ts, tol),
                        "{}: arrival got {}, expected {expected_arrival}",
                        spec.name,
                        route.arrival.as_ms()
                    );
                    if let Some(expected_nodes) = &query.expected_nodes {
                        assert_eq!(
                            &route_nodes(&graph, source, &route),
                            expected_nodes,
                            "{}: неверный путь",
                            spec.name
                        );
                    }
                    assert!(route.stats.settled_nodes >= 1);
                }
                (got, want) => panic!("{}: got {got:?}, expected arrival {want:?}", spec.name),
            }
        }
    }
}

pub(crate) fn stale_heap_entry_graph() -> RoadGraph {
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(10_000)),
        },
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(2),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
        ArcInput {
            from: NodeId::new(2),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(2_000)),
        },
        ArcInput {
            from: NodeId::new(1),
            to: NodeId::new(3),
            ttf: Ttf::piecewise(&[
                (Timestamp::from_int_ms(0), Duration::from_int_ms(1_000)),
                (
                    Timestamp::from_int_ms(28_800_000),
                    Duration::from_int_ms(10_000),
                ),
                (
                    Timestamp::from_int_ms(57_600_000),
                    Duration::from_int_ms(1_000),
                ),
            ])
            .expect("профиль валиден"),
        },
    ];
    RoadGraph::build(sample_coords(4), arcs).expect("граф со stale-записью валиден")
}

pub(crate) fn equal_length_diamond_graph() -> RoadGraph {
    let five_sec = Ttf::constant(Duration::from_int_ms(5_000));
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: five_sec.clone(),
        },
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(2),
            ttf: five_sec.clone(),
        },
        ArcInput {
            from: NodeId::new(1),
            to: NodeId::new(3),
            ttf: five_sec.clone(),
        },
        ArcInput {
            from: NodeId::new(2),
            to: NodeId::new(3),
            ttf: five_sec,
        },
        ArcInput {
            from: NodeId::new(3),
            to: NodeId::new(4),
            ttf: Ttf::piecewise(&[
                (Timestamp::from_int_ms(0), Duration::from_int_ms(1_000)),
                (
                    Timestamp::from_int_ms(28_800_000),
                    Duration::from_int_ms(10_000),
                ),
                (
                    Timestamp::from_int_ms(57_600_000),
                    Duration::from_int_ms(1_000),
                ),
            ])
            .expect("профиль валиден"),
        },
    ];
    RoadGraph::build(sample_coords(5), arcs).expect("равный ромб валиден")
}

pub(crate) fn grid_graph(side: u32) -> RoadGraph {
    let mut coords = Vec::with_capacity((side * side) as usize);
    for r in 0..side {
        for c in 0..side {
            coords.push(
                Coords::new(55.7 + f64::from(r) * 0.01, 37.5 + f64::from(c) * 0.01)
                    .expect("координаты сетки валидны"),
            );
        }
    }
    let mut arcs = Vec::new();
    let id = |r: u32, c: u32| NodeId::new(r * side + c);
    let step = Ttf::constant(Duration::from_int_ms(1_000));
    for r in 0..side {
        for c in 0..side {
            if c + 1 < side {
                arcs.push(ArcInput {
                    from: id(r, c),
                    to: id(r, c + 1),
                    ttf: step.clone(),
                });
                arcs.push(ArcInput {
                    from: id(r, c + 1),
                    to: id(r, c),
                    ttf: step.clone(),
                });
            }
            if r + 1 < side {
                arcs.push(ArcInput {
                    from: id(r, c),
                    to: id(r + 1, c),
                    ttf: step.clone(),
                });
                arcs.push(ArcInput {
                    from: id(r + 1, c),
                    to: id(r, c),
                    ttf: step.clone(),
                });
            }
        }
    }
    RoadGraph::build(coords, arcs).expect("сетка валидна")
}

pub(crate) fn dead_end_graph() -> RoadGraph {
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(7_514)),
        },
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(3),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
        ArcInput {
            from: NodeId::new(2),
            to: NodeId::new(0),
            ttf: Ttf::constant(Duration::from_int_ms(1_000)),
        },
    ];
    RoadGraph::build(sample_coords(4), arcs).expect("граф с тупиком валиден")
}

pub(crate) fn landmark_selection_strategy() -> impl Strategy<Value = LandmarkSelection> {
    prop_oneof![
        Just(LandmarkSelection::Farthest),
        any::<u64>().prop_map(|seed| LandmarkSelection::Random { seed }),
    ]
}

pub(crate) fn random_td_graph_strategy(
    max_nodes: u32,
    max_arcs: usize,
) -> impl Strategy<Value = RoadGraph> {
    (
        2_u32..=max_nodes,
        prop::collection::vec(
            (
                0_u32..max_nodes,
                0_u32..max_nodes,
                prop::collection::vec(1_000_u64..120_000_u64, 1..=4),
            ),
            0..=max_arcs,
        ),
    )
        .prop_map(|(node_count, raw_arcs)| {
            let coords = (0..node_count)
                .map(|i| {
                    let offset = f64::from(i) * 0.005;
                    Coords::new(55.7 + offset, 37.5 + offset).expect("координаты валидны")
                })
                .collect();
            let arcs = raw_arcs
                .into_iter()
                .map(|(u, v, weights)| {
                    let ttf = if weights.len() == 1 {
                        Ttf::constant(Duration::from_int_ms(weights[0]))
                    } else {
                        let step = PERIOD_MS_U64 / (weights.len() as u64);
                        let pts: Vec<_> = weights
                            .into_iter()
                            .enumerate()
                            .map(|(idx, w)| {
                                (
                                    Timestamp::from_int_ms((idx as u64) * step),
                                    Duration::from_int_ms(w),
                                )
                            })
                            .collect();
                        Ttf::from_raw_fifoized(&pts, FifoDirection::Up).expect("профиль валиден")
                    };
                    ArcInput {
                        from: NodeId::new(u % node_count),
                        to: NodeId::new(v % node_count),
                        ttf,
                    }
                })
                .collect();
            RoadGraph::build(coords, arcs).expect("случайный TD-граф валиден")
        })
}
