use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Instant;

use road_graph::{NodeId, RoadGraph, Timestamp};
use routing::{
    RouteResult, TdAlt, TdChPotentials, TdDijkstra, TdRouter, TracedTdRouter, verify_route,
};
use tokio::sync::oneshot;

use crate::engine::{EngineData, EngineError};

/// Результат одного прогона алгоритма с трассировкой пространства поиска.
#[derive(Debug, Clone)]
pub(crate) struct TracedRun {
    pub(crate) route: RouteResult,
    pub(crate) search_space: Vec<NodeId>,
    pub(crate) query_time_ms: f64,
    pub(crate) verified: bool,
}

/// Результат сравнения всех трёх алгоритмов на одной паре вершин.
#[derive(Debug, Clone)]
pub(crate) struct ComparisonOutcome {
    pub(crate) dijkstra: TracedRun,
    pub(crate) alt: TracedRun,
    pub(crate) ch_potentials: TracedRun,
}

/// Результат расчёта маршрута на одном моменте отправления без трассировки.
#[derive(Debug, Clone)]
pub(crate) struct SingleRouteOutcome {
    pub(crate) route: RouteResult,
    pub(crate) verified: bool,
}

/// Результат сопоставления ночного и пикового маршрутов.
#[derive(Debug, Clone)]
pub(crate) struct ShiftOutcome {
    pub(crate) night: SingleRouteOutcome,
    pub(crate) peak: SingleRouteOutcome,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorkerClosed;

enum WorkerRequest {
    Compare {
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
        reply: oneshot::Sender<Option<ComparisonOutcome>>,
    },
    Shift {
        source: NodeId,
        target: NodeId,
        night_departure: Timestamp,
        peak_departure: Timestamp,
        reply: oneshot::Sender<Option<ShiftOutcome>>,
    },
}

/// Выделенный поток исполнения маршрутных запросов с переиспользуемыми таблицами эпох.
pub(crate) struct RoutingWorker {
    sender: mpsc::Sender<WorkerRequest>,
}

impl RoutingWorker {
    pub(crate) fn spawn(data: Arc<EngineData>) -> Result<Self, EngineError> {
        let (sender, receiver) = mpsc::channel::<WorkerRequest>();
        thread::Builder::new()
            .name("routing-worker".to_owned())
            .spawn(move || run_worker_loop(&data, &receiver))
            .map_err(EngineError::WorkerSpawn)?;
        Ok(Self { sender })
    }

    pub(crate) async fn compare(
        &self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Result<Option<ComparisonOutcome>, WorkerClosed> {
        let (reply, rx) = oneshot::channel();
        self.sender
            .send(WorkerRequest::Compare {
                source,
                target,
                departure,
                reply,
            })
            .map_err(|_| WorkerClosed)?;
        rx.await.map_err(|_| WorkerClosed)
    }

    pub(crate) async fn shift(
        &self,
        source: NodeId,
        target: NodeId,
        night_departure: Timestamp,
        peak_departure: Timestamp,
    ) -> Result<Option<ShiftOutcome>, WorkerClosed> {
        let (reply, rx) = oneshot::channel();
        self.sender
            .send(WorkerRequest::Shift {
                source,
                target,
                night_departure,
                peak_departure,
                reply,
            })
            .map_err(|_| WorkerClosed)?;
        rx.await.map_err(|_| WorkerClosed)
    }
}

fn run_worker_loop(data: &EngineData, receiver: &mpsc::Receiver<WorkerRequest>) {
    let graph = data.snapshot.graph();
    let mut dijkstra = TdDijkstra::new(graph);
    let mut alt = TdAlt::new(graph, &data.alt_index);
    let mut ch = TdChPotentials::new(graph, &data.ch_index);

    while let Ok(request) = receiver.recv() {
        match request {
            WorkerRequest::Compare {
                source,
                target,
                departure,
                reply,
            } => {
                let outcome = execute_compare(
                    graph,
                    &mut dijkstra,
                    &mut alt,
                    &mut ch,
                    source,
                    target,
                    departure,
                );
                let _ = reply.send(outcome);
            }
            WorkerRequest::Shift {
                source,
                target,
                night_departure,
                peak_departure,
                reply,
            } => {
                let outcome = execute_shift(
                    graph,
                    &mut ch,
                    source,
                    target,
                    night_departure,
                    peak_departure,
                );
                let _ = reply.send(outcome);
            }
        }
    }
}

fn execute_compare(
    graph: &RoadGraph,
    dijkstra: &mut TdDijkstra<'_>,
    alt: &mut TdAlt<'_>,
    ch: &mut TdChPotentials<'_>,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
) -> Option<ComparisonOutcome> {
    let dijkstra = run_traced(graph, dijkstra, source, target, departure)?;
    let alt = run_traced(graph, alt, source, target, departure)?;
    let ch_potentials = run_traced(graph, ch, source, target, departure)?;
    Some(ComparisonOutcome {
        dijkstra,
        alt,
        ch_potentials,
    })
}

fn execute_shift(
    graph: &RoadGraph,
    ch: &mut TdChPotentials<'_>,
    source: NodeId,
    target: NodeId,
    night_departure: Timestamp,
    peak_departure: Timestamp,
) -> Option<ShiftOutcome> {
    let night_route = ch.query(source, target, night_departure)?;
    let night_verified = verify_route(graph, source, target, night_departure, &night_route).is_ok();
    let peak_route = ch.query(source, target, peak_departure)?;
    let peak_verified = verify_route(graph, source, target, peak_departure, &peak_route).is_ok();
    Some(ShiftOutcome {
        night: SingleRouteOutcome {
            route: night_route,
            verified: night_verified,
        },
        peak: SingleRouteOutcome {
            route: peak_route,
            verified: peak_verified,
        },
    })
}

fn run_traced(
    graph: &RoadGraph,
    router: &mut impl TracedTdRouter,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
) -> Option<TracedRun> {
    let started = Instant::now();
    let (route, search_space) = router.query_with_search_space(source, target, departure)?;
    let query_time_ms = started.elapsed().as_secs_f64() * 1000.0;
    let verified = verify_route(graph, source, target, departure, &route).is_ok();
    Some(TracedRun {
        route,
        search_space,
        query_time_ms,
        verified,
    })
}
