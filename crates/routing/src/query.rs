use std::cmp::Reverse;

use road_graph::{ArcId, Duration, NodeId, RoadGraph, Timestamp};
use thiserror::Error;

/// Машинно-независимые счётчики операций одного маршрутного запроса.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueryStats {
    pub settled_nodes: u64,
    pub relaxed_arcs: u64,
    pub ttf_evals: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteResult {
    pub arrival: Timestamp,
    pub travel_time: Duration,
    pub arcs: Vec<ArcId>,
    pub stats: QueryStats,
}

/// Единый интерфейс алгоритмов поиска кратчайшего по времени прибытия пути.
pub trait TdRouter {
    /// Возвращает оптимальный маршрут из `source` в `target` при выезде в момент `departure`,
    /// либо `None`, если `target` недостижима из `source`.
    ///
    /// # Panics
    /// Паникует, если `source` или `target` вне диапазона вершин графа.
    fn query(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<RouteResult>;
}

/// Расширение [`TdRouter`], возвращающее вместе с маршрутом пространство поиска
/// (последовательность вершин, извлечённых из очереди до достижения цели).
pub trait TracedTdRouter: TdRouter {
    /// Выполняет маршрутный запрос и возвращает найденный маршрут вместе со списком
    /// раскрытых вершин в порядке их фиксации.
    ///
    /// # Panics
    /// Паникует, если `source` или `target` вне диапазона вершин графа.
    fn query_with_search_space(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<(RouteResult, Vec<NodeId>)>;
}

pub(crate) trait SearchSpaceSink {
    fn record_settled(&mut self, node: NodeId);
}

pub(crate) struct NoopSink;

impl SearchSpaceSink for NoopSink {
    #[inline]
    fn record_settled(&mut self, _node: NodeId) {}
}

pub(crate) struct VecSink(pub(crate) Vec<NodeId>);

impl SearchSpaceSink for VecSink {
    #[inline]
    fn record_settled(&mut self, node: NodeId) {
        self.0.push(node);
    }
}

/// При равном `f_score` первым извлекается узел с большим `arrival` (меньшим `h`),
/// чтобы не раскрывать целиком плато равных оценок.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AStarEntry {
    pub(crate) f_score: Reverse<Timestamp>,
    pub(crate) arrival: Timestamp,
    pub(crate) node: Reverse<NodeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CertificateError {
    #[error("вершина {node:?} вне диапазона 0..{node_count}")]
    InvalidEndpoint { node: NodeId, node_count: usize },
    #[error("на шаге {step} дуга {arc:?} не исходит из вершины {from:?}")]
    DisconnectedArc {
        step: usize,
        from: NodeId,
        arc: ArcId,
    },
    #[error("путь завершился в вершине {actual:?} вместо {expected:?}")]
    TargetMismatch { expected: NodeId, actual: NodeId },
    #[error("заявленное время прибытия {actual:?} не совпадает с пересчитанным {expected:?}")]
    ArrivalMismatch {
        expected: Timestamp,
        actual: Timestamp,
    },
    #[error("заявленное время в пути {actual:?} не совпадает с пересчитанным {expected:?}")]
    TravelTimeMismatch {
        expected: Duration,
        actual: Duration,
    },
}

/// Независимо проверяет сертификат маршрута: связность цепочки дуг в графе
/// и совпадение `arrival` и `travel_time` с прямым пересчётом по TTF (допуск 1e-6 мс).
pub fn verify_route(
    graph: &RoadGraph,
    source: NodeId,
    target: NodeId,
    departure: Timestamp,
    route: &RouteResult,
) -> Result<(), CertificateError> {
    let node_count = graph.node_count();
    if source.as_usize() >= node_count {
        return Err(CertificateError::InvalidEndpoint {
            node: source,
            node_count,
        });
    }
    if target.as_usize() >= node_count {
        return Err(CertificateError::InvalidEndpoint {
            node: target,
            node_count,
        });
    }

    let mut current = source;
    let mut time = departure;
    for (step, &arc) in route.arcs.iter().enumerate() {
        let Some((_, next)) = graph.outgoing(current).find(|&(id, _)| id == arc) else {
            return Err(CertificateError::DisconnectedArc {
                step,
                from: current,
                arc,
            });
        };
        time = graph.ttf(arc).arrival(time);
        current = next;
    }

    if current != target {
        return Err(CertificateError::TargetMismatch {
            expected: target,
            actual: current,
        });
    }

    let tolerance = Duration::from_ms(CERTIFICATE_TOL_MS).expect("допуск сертификата положителен");
    if !route.arrival.approx_eq(time, tolerance) {
        return Err(CertificateError::ArrivalMismatch {
            expected: time,
            actual: route.arrival,
        });
    }

    let expected_travel = time
        .checked_sub(departure)
        .expect("время прибытия не может быть меньше момента отправления");
    if !route.travel_time.approx_eq(expected_travel, tolerance) {
        return Err(CertificateError::TravelTimeMismatch {
            expected: expected_travel,
            actual: route.travel_time,
        });
    }

    Ok(())
}

const CERTIFICATE_TOL_MS: f64 = 1e-6;

pub(crate) fn reconstruct_arcs(
    parent: &road_graph::EpochTable<(NodeId, ArcId)>,
    source: NodeId,
    target: NodeId,
) -> Vec<ArcId> {
    let mut arcs = Vec::new();
    let mut current = target;
    while current != source {
        let (prev, arc) = parent
            .get(current)
            .expect("у каждой достигнутой вершины кроме source задан предок");
        arcs.push(arc);
        current = prev;
    }
    arcs.reverse();
    arcs
}
