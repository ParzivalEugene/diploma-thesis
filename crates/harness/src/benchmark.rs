use std::hint::black_box;
use std::time::Instant;

use crate::export::{RankRow, TimeOfDayRow};
use crate::preprocessing::BuiltIndexes;
use crate::sampling::{QueryPair, RankQuerySet};
use crate::shifts::{RouteShiftsSummary, SliceBaselineRoutes, analyze_route_shifts};
use crate::stats::{
    AlgorithmId, RANK_SLICES, TOD_SLICES, TimeSlice, safe_ratio, summarize_f64, summarize_u64,
};
use crate::verification::VerificationTracker;
use road_graph::{RoadGraph, Timestamp};
use routing::{RouteResult, TdAlt, TdChPotentials, TdDijkstra, TdRouter};

const WARMUP_QUERY_LIMIT: usize = 16;

/// Наблюдатель за этапами выполнения бенчмарка.
pub trait ProgressObserver {
    fn on_stage(&mut self, message: &str);
}

/// Тихий наблюдатель по умолчанию для библиотечных вызовов и тестов.
#[derive(Debug, Default, Clone, Copy)]
pub struct SilentObserver;

impl ProgressObserver for SilentObserver {
    fn on_stage(&mut self, _message: &str) {}
}

pub(crate) struct RouterSuite<'a> {
    dijkstra: TdDijkstra<'a>,
    alt_f8: TdAlt<'a>,
    alt_f16: TdAlt<'a>,
    alt_r16: TdAlt<'a>,
    ch_potentials: TdChPotentials<'a>,
}

impl<'a> RouterSuite<'a> {
    pub(crate) fn new(graph: &'a RoadGraph, indexes: &'a BuiltIndexes) -> Self {
        Self {
            dijkstra: TdDijkstra::new(graph),
            alt_f8: TdAlt::new(graph, &indexes.alt_f8),
            alt_f16: TdAlt::new(graph, &indexes.alt_f16),
            alt_r16: TdAlt::new(graph, &indexes.alt_r16),
            ch_potentials: TdChPotentials::new(graph, &indexes.ch),
        }
    }

    pub(crate) fn warmup(&mut self, pairs: &[QueryPair], departure: Timestamp) {
        let count = pairs.len().min(WARMUP_QUERY_LIMIT);
        for &pair in &pairs[..count] {
            let _ = black_box(self.dijkstra.query(pair.source, pair.target, departure));
            let _ = black_box(self.alt_f8.query(pair.source, pair.target, departure));
            let _ = black_box(self.alt_f16.query(pair.source, pair.target, departure));
            let _ = black_box(self.alt_r16.query(pair.source, pair.target, departure));
            let _ = black_box(
                self.ch_potentials
                    .query(pair.source, pair.target, departure),
            );
        }
    }
}

pub(crate) fn run_rank_benchmarks(
    graph: &RoadGraph,
    suite: &mut RouterSuite<'_>,
    rank_sets: &[RankQuerySet],
    verifier: &mut VerificationTracker,
    observer: &mut impl ProgressObserver,
) -> Vec<RankRow> {
    let mut rows = Vec::with_capacity(RANK_SLICES.len() * rank_sets.len() * AlgorithmId::ALL.len());
    for slice in RANK_SLICES {
        let departure = slice.departure();
        for set in rank_sets {
            observer.on_stage(&format!(
                "Блок 2/5: срез {}, ранг 2^{} ({} вершин, {} запросов)",
                slice.name,
                set.rank_exp,
                set.rank,
                set.pairs.len()
            ));
            let (results, _) = run_all_algorithms(graph, suite, &set.pairs, departure, verifier);
            let baseline = results[0].1;
            for (algorithm, metrics) in results {
                rows.push(build_rank_row(slice, set, algorithm, metrics, baseline));
            }
        }
    }
    rows
}

pub(crate) fn run_tod_benchmarks(
    graph: &RoadGraph,
    suite: &mut RouterSuite<'_>,
    pairs: &[QueryPair],
    verifier: &mut VerificationTracker,
    observer: &mut impl ProgressObserver,
) -> (Vec<TimeOfDayRow>, RouteShiftsSummary) {
    let mut rows = Vec::with_capacity(TOD_SLICES.len() * AlgorithmId::ALL.len());
    let mut slice_baselines: Vec<Vec<RouteResult>> = Vec::with_capacity(TOD_SLICES.len());

    for slice in TOD_SLICES {
        observer.on_stage(&format!(
            "Блок 3/5: срез {} ({}, {} пар)",
            slice.name,
            slice.label,
            pairs.len()
        ));
        let (results, baseline_opts) =
            run_all_algorithms(graph, suite, pairs, slice.departure(), verifier);
        let baseline = results[0].1;
        for (algorithm, metrics) in results {
            rows.push(build_tod_row(
                slice,
                pairs.len(),
                algorithm,
                metrics,
                baseline,
            ));
        }
        let routes: Vec<RouteResult> = baseline_opts.into_iter().flatten().collect();
        slice_baselines.push(routes);
    }

    observer.on_stage("Блок 4/5: анализ смены оптимальных маршрутов между срезами суток");
    let shifts = if slice_baselines.iter().all(|v| v.len() == pairs.len()) {
        analyze_route_shifts(
            graph,
            &SliceBaselineRoutes {
                night: &slice_baselines[0],
                morning: &slice_baselines[1],
                day: &slice_baselines[2],
                evening: &slice_baselines[3],
            },
        )
    } else {
        analyze_route_shifts(
            graph,
            &SliceBaselineRoutes {
                night: &[],
                morning: &[],
                day: &[],
                evening: &[],
            },
        )
    };

    (rows, shifts)
}

#[derive(Debug, Clone, Copy)]
struct BatchMetrics {
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    mean_ms: f64,
    settled_p50: f64,
    settled_mean: f64,
    relaxed_p50: f64,
    relaxed_mean: f64,
    ttf_evals_p50: f64,
    ttf_evals_mean: f64,
}

fn run_all_algorithms(
    graph: &RoadGraph,
    suite: &mut RouterSuite<'_>,
    pairs: &[QueryPair],
    departure: Timestamp,
    verifier: &mut VerificationTracker,
) -> ([(AlgorithmId, BatchMetrics); 5], Vec<Option<RouteResult>>) {
    let (m_dijk, baseline_routes) =
        measure_baseline(graph, &mut suite.dijkstra, pairs, departure, verifier);
    let m_f8 = measure_accelerated(
        graph,
        &mut suite.alt_f8,
        pairs,
        departure,
        &baseline_routes,
        verifier,
    );
    let m_f16 = measure_accelerated(
        graph,
        &mut suite.alt_f16,
        pairs,
        departure,
        &baseline_routes,
        verifier,
    );
    let m_r16 = measure_accelerated(
        graph,
        &mut suite.alt_r16,
        pairs,
        departure,
        &baseline_routes,
        verifier,
    );
    let m_ch = measure_accelerated(
        graph,
        &mut suite.ch_potentials,
        pairs,
        departure,
        &baseline_routes,
        verifier,
    );
    (
        [
            (AlgorithmId::TdDijkstra, m_dijk),
            (AlgorithmId::TdAltF8, m_f8),
            (AlgorithmId::TdAltF16, m_f16),
            (AlgorithmId::TdAltR16, m_r16),
            (AlgorithmId::TdChPotentials, m_ch),
        ],
        baseline_routes,
    )
}

fn measure_baseline(
    graph: &RoadGraph,
    router: &mut TdDijkstra<'_>,
    pairs: &[QueryPair],
    departure: Timestamp,
    verifier: &mut VerificationTracker,
) -> (BatchMetrics, Vec<Option<RouteResult>>) {
    let mut times_ms = Vec::with_capacity(pairs.len());
    let mut settled = Vec::with_capacity(pairs.len());
    let mut relaxed = Vec::with_capacity(pairs.len());
    let mut ttf_evals = Vec::with_capacity(pairs.len());
    let mut routes = Vec::with_capacity(pairs.len());

    for &pair in pairs {
        let start = Instant::now();
        let route = black_box(router.query(pair.source, pair.target, departure));
        times_ms.push(start.elapsed().as_secs_f64() * 1000.0);

        verifier.check_baseline(graph, pair, departure, route.as_ref());
        if let Some(found) = &route {
            settled.push(found.stats.settled_nodes);
            relaxed.push(found.stats.relaxed_arcs);
            ttf_evals.push(found.stats.ttf_evals);
        }
        routes.push(route);
    }

    (
        summarize_batch(&times_ms, &settled, &relaxed, &ttf_evals),
        routes,
    )
}

fn measure_accelerated(
    graph: &RoadGraph,
    router: &mut impl TdRouter,
    pairs: &[QueryPair],
    departure: Timestamp,
    baseline_routes: &[Option<RouteResult>],
    verifier: &mut VerificationTracker,
) -> BatchMetrics {
    let mut times_ms = Vec::with_capacity(pairs.len());
    let mut settled = Vec::with_capacity(pairs.len());
    let mut relaxed = Vec::with_capacity(pairs.len());
    let mut ttf_evals = Vec::with_capacity(pairs.len());

    for (&pair, reference) in pairs.iter().zip(baseline_routes.iter()) {
        let start = Instant::now();
        let route = black_box(router.query(pair.source, pair.target, departure));
        times_ms.push(start.elapsed().as_secs_f64() * 1000.0);

        verifier.check_accelerated(graph, pair, departure, reference.as_ref(), route.as_ref());
        if let Some(found) = &route {
            settled.push(found.stats.settled_nodes);
            relaxed.push(found.stats.relaxed_arcs);
            ttf_evals.push(found.stats.ttf_evals);
        }
    }

    summarize_batch(&times_ms, &settled, &relaxed, &ttf_evals)
}

fn summarize_batch(
    times_ms: &[f64],
    settled: &[u64],
    relaxed: &[u64],
    ttf_evals: &[u64],
) -> BatchMetrics {
    let t = summarize_f64(times_ms);
    let s = summarize_u64(settled);
    let r = summarize_u64(relaxed);
    let e = summarize_u64(ttf_evals);
    BatchMetrics {
        p50_ms: t.p50,
        p95_ms: t.p95,
        p99_ms: t.p99,
        mean_ms: t.mean,
        settled_p50: s.p50,
        settled_mean: s.mean,
        relaxed_p50: r.p50,
        relaxed_mean: r.mean,
        ttf_evals_p50: e.p50,
        ttf_evals_mean: e.mean,
    }
}

fn build_rank_row(
    slice: TimeSlice,
    set: &RankQuerySet,
    algorithm: AlgorithmId,
    metrics: BatchMetrics,
    baseline: BatchMetrics,
) -> RankRow {
    RankRow {
        slice: slice.name.to_owned(),
        departure_ms: slice.departure_ms,
        rank_exp: set.rank_exp,
        rank: set.rank,
        algorithm,
        queries: set.pairs.len(),
        p50_ms: metrics.p50_ms,
        p95_ms: metrics.p95_ms,
        p99_ms: metrics.p99_ms,
        mean_ms: metrics.mean_ms,
        settled_p50: metrics.settled_p50,
        settled_mean: metrics.settled_mean,
        relaxed_p50: metrics.relaxed_p50,
        relaxed_mean: metrics.relaxed_mean,
        ttf_evals_p50: metrics.ttf_evals_p50,
        ttf_evals_mean: metrics.ttf_evals_mean,
        speedup_time_p50: safe_ratio(baseline.p50_ms, metrics.p50_ms),
        speedup_time_mean: safe_ratio(baseline.mean_ms, metrics.mean_ms),
        speedup_settled_p50: safe_ratio(baseline.settled_p50, metrics.settled_p50),
        speedup_settled_mean: safe_ratio(baseline.settled_mean, metrics.settled_mean),
    }
}

fn build_tod_row(
    slice: TimeSlice,
    queries: usize,
    algorithm: AlgorithmId,
    metrics: BatchMetrics,
    baseline: BatchMetrics,
) -> TimeOfDayRow {
    TimeOfDayRow {
        slice: slice.name.to_owned(),
        slice_label: slice.label.to_owned(),
        departure_ms: slice.departure_ms,
        algorithm,
        queries,
        p50_ms: metrics.p50_ms,
        p95_ms: metrics.p95_ms,
        p99_ms: metrics.p99_ms,
        mean_ms: metrics.mean_ms,
        settled_p50: metrics.settled_p50,
        settled_mean: metrics.settled_mean,
        relaxed_p50: metrics.relaxed_p50,
        relaxed_mean: metrics.relaxed_mean,
        ttf_evals_p50: metrics.ttf_evals_p50,
        ttf_evals_mean: metrics.ttf_evals_mean,
        speedup_time_p50: safe_ratio(baseline.p50_ms, metrics.p50_ms),
        speedup_time_mean: safe_ratio(baseline.mean_ms, metrics.mean_ms),
        speedup_settled_p50: safe_ratio(baseline.settled_p50, metrics.settled_p50),
        speedup_settled_mean: safe_ratio(baseline.settled_mean, metrics.settled_mean),
    }
}
