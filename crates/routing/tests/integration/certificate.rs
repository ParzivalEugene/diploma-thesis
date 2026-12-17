use road_graph::{ArcId, ArcInput, Duration, NodeId, RoadGraph, Timestamp, Ttf};
use routing::{CertificateError, QueryStats, RouteResult, verify_route};

use crate::fixtures::sample_coords;

fn line_graph() -> RoadGraph {
    let nodes = sample_coords(3);
    let arcs = vec![
        ArcInput {
            from: NodeId::new(0),
            to: NodeId::new(1),
            ttf: Ttf::constant(Duration::from_int_ms(600_000)),
        },
        ArcInput {
            from: NodeId::new(1),
            to: NodeId::new(2),
            ttf: Ttf::piecewise(&[
                (Timestamp::from_int_ms(0), Duration::from_int_ms(300_000)),
                (
                    Timestamp::from_int_ms(43_200_000),
                    Duration::from_int_ms(900_000),
                ),
            ])
            .expect("профиль валиден"),
        },
    ];
    RoadGraph::build(nodes, arcs).expect("тестовый граф валиден")
}

fn check_certificate(
    graph: &RoadGraph,
    source: u32,
    target: u32,
    departure_ms: u64,
    route: &RouteResult,
    expected: Result<(), CertificateError>,
) {
    let actual = verify_route(
        graph,
        NodeId::new(source),
        NodeId::new(target),
        Timestamp::from_int_ms(departure_ms),
        route,
    );
    assert_eq!(actual, expected);
}

fn route_with(arrival_ms: f64, travel_ms: f64, arcs: Vec<ArcId>) -> RouteResult {
    RouteResult {
        arrival: Timestamp::from_ms(arrival_ms).expect("arrival валиден"),
        travel_time: Duration::from_ms(travel_ms).expect("travel_time валиден"),
        arcs,
        stats: QueryStats::default(),
    }
}

#[test]
fn valid_route_across_midnight_passes_certificate() {
    let graph = line_graph();
    let a0 = graph.outgoing(NodeId::new(0)).next().unwrap().0;
    let a1 = graph.outgoing(NodeId::new(1)).next().unwrap().0;
    let arrival = 87_004_166.666_666_67;
    let travel = arrival - 86_100_000.0;
    check_certificate(
        &graph,
        0,
        2,
        86_100_000,
        &route_with(arrival, travel, vec![a0, a1]),
        Ok(()),
    );
}

#[test]
fn empty_route_for_same_endpoints_passes_certificate() {
    let graph = line_graph();
    check_certificate(
        &graph,
        1,
        1,
        5_000,
        &route_with(5_000.0, 0.0, vec![]),
        Ok(()),
    );
}

#[test]
fn out_of_bounds_endpoint_fails_certificate() {
    let graph = line_graph();
    check_certificate(
        &graph,
        9,
        0,
        0,
        &route_with(0.0, 0.0, vec![]),
        Err(CertificateError::InvalidEndpoint {
            node: NodeId::new(9),
            node_count: 3,
        }),
    );
    check_certificate(
        &graph,
        0,
        7,
        0,
        &route_with(0.0, 0.0, vec![]),
        Err(CertificateError::InvalidEndpoint {
            node: NodeId::new(7),
            node_count: 3,
        }),
    );
}

#[test]
fn arc_not_leaving_current_node_fails_certificate() {
    let graph = line_graph();
    let a1 = graph.outgoing(NodeId::new(1)).next().unwrap().0;
    check_certificate(
        &graph,
        0,
        2,
        0,
        &route_with(900_000.0, 900_000.0, vec![a1]),
        Err(CertificateError::DisconnectedArc {
            step: 0,
            from: NodeId::new(0),
            arc: a1,
        }),
    );
}

#[test]
fn route_ending_at_wrong_node_fails_certificate() {
    let graph = line_graph();
    let a0 = graph.outgoing(NodeId::new(0)).next().unwrap().0;
    check_certificate(
        &graph,
        0,
        2,
        0,
        &route_with(600_000.0, 600_000.0, vec![a0]),
        Err(CertificateError::TargetMismatch {
            expected: NodeId::new(2),
            actual: NodeId::new(1),
        }),
    );
}

#[test]
fn route_with_wrong_arrival_time_fails_certificate() {
    let graph = line_graph();
    let a0 = graph.outgoing(NodeId::new(0)).next().unwrap().0;
    check_certificate(
        &graph,
        0,
        1,
        0,
        &route_with(601_000.0, 601_000.0, vec![a0]),
        Err(CertificateError::ArrivalMismatch {
            expected: Timestamp::from_int_ms(600_000),
            actual: Timestamp::from_int_ms(601_000),
        }),
    );
}

#[test]
fn route_with_wrong_travel_time_fails_certificate() {
    let graph = line_graph();
    let a0 = graph.outgoing(NodeId::new(0)).next().unwrap().0;
    check_certificate(
        &graph,
        0,
        1,
        10_000,
        &route_with(610_000.0, 500_000.0, vec![a0]),
        Err(CertificateError::TravelTimeMismatch {
            expected: Duration::from_int_ms(600_000),
            actual: Duration::from_int_ms(500_000),
        }),
    );
}
