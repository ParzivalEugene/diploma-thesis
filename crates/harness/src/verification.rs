use road_graph::{RoadGraph, Timestamp};
use routing::{RouteResult, verify_route};
use serde::{Deserialize, Serialize};

use crate::sampling::QueryPair;
use crate::stats::VERIFICATION_TOL_MS;

/// Сводка полной верификации маршрутов (`verify_route` + точное совпадение `arrival`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VerificationSummary {
    pub tolerance_ms: f64,
    pub baseline_verified_queries: u64,
    pub verified_queries: u64,
    pub max_arrival_diff_ms: f64,
    pub failed_checks: u64,
}

/// Накопитель проверок сертификата пути и совпадения времени прибытия с `TD-Dijkstra`.
pub(crate) struct VerificationTracker {
    baseline_verified_queries: u64,
    verified_queries: u64,
    max_arrival_diff_ms: f64,
    failed_checks: u64,
}

impl VerificationTracker {
    pub(crate) fn new() -> Self {
        Self {
            baseline_verified_queries: 0,
            verified_queries: 0,
            max_arrival_diff_ms: 0.0,
            failed_checks: 0,
        }
    }

    pub(crate) fn summary(&self) -> VerificationSummary {
        VerificationSummary {
            tolerance_ms: VERIFICATION_TOL_MS,
            baseline_verified_queries: self.baseline_verified_queries,
            verified_queries: self.verified_queries,
            max_arrival_diff_ms: self.max_arrival_diff_ms,
            failed_checks: self.failed_checks,
        }
    }

    pub(crate) fn check_baseline(
        &mut self,
        graph: &RoadGraph,
        pair: QueryPair,
        departure: Timestamp,
        route: Option<&RouteResult>,
    ) {
        self.baseline_verified_queries += 1;
        let Some(found) = route else {
            self.failed_checks += 1;
            return;
        };
        if verify_route(graph, pair.source, pair.target, departure, found).is_err() {
            self.failed_checks += 1;
        }
    }

    pub(crate) fn check_accelerated(
        &mut self,
        graph: &RoadGraph,
        pair: QueryPair,
        departure: Timestamp,
        reference: Option<&RouteResult>,
        candidate: Option<&RouteResult>,
    ) {
        self.verified_queries += 1;
        match (reference, candidate) {
            (Some(expected), Some(actual)) => {
                if verify_route(graph, pair.source, pair.target, departure, actual).is_err() {
                    self.failed_checks += 1;
                    return;
                }
                let diff_ms = (actual.arrival.as_ms() - expected.arrival.as_ms()).abs();
                if diff_ms > self.max_arrival_diff_ms {
                    self.max_arrival_diff_ms = diff_ms;
                }
                if diff_ms > VERIFICATION_TOL_MS {
                    self.failed_checks += 1;
                }
            }
            (None, None) => {}
            _ => {
                self.failed_checks += 1;
            }
        }
    }
}
