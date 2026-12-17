use road_graph::{ArcId, RoadGraph, Timestamp};
use routing::RouteResult;
use serde::{Deserialize, Serialize};

use crate::stats::{
    SLICE_DAY, SLICE_EVENING, SLICE_MORNING, SLICE_NIGHT, TimeSlice, summarize_f64,
};

/// Сравнение оптимальных маршрутов между двумя срезами суток на парной выборке.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteShiftComparison {
    pub base_slice: String,
    pub target_slice: String,
    pub total_pairs: usize,
    pub changed_route_pairs: usize,
    pub changed_route_share_pct: f64,
    pub travel_time_increase_pct_mean: f64,
    pub travel_time_increase_pct_p50: f64,
    pub travel_time_increase_pct_p95: f64,
    pub travel_time_increase_pct_max: f64,
    pub travel_time_ratio_mean: f64,
    pub travel_time_ratio_p95: f64,
    pub travel_time_delta_sec_mean: f64,
    pub travel_time_delta_sec_p95: f64,
    pub static_route_penalty_pct_mean: f64,
    pub static_route_penalty_pct_p95: f64,
    pub static_route_penalty_changed_pct_mean: f64,
}

/// Сводка смены оптимальных маршрутов между срезами суток (`route_shifts.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteShiftsSummary {
    pub total_pairs: usize,
    pub changed_in_any_peak_pairs: usize,
    pub changed_in_any_peak_share_pct: f64,
    pub changed_morning_vs_evening_pairs: usize,
    pub changed_morning_vs_evening_share_pct: f64,
    pub comparisons: Vec<RouteShiftComparison>,
}

/// Базовые маршруты `TD-Dijkstra` по четырём срезам суток (`03:00`, `08:30`, `14:00`, `18:30`).
pub(crate) struct SliceBaselineRoutes<'a> {
    pub(crate) night: &'a [RouteResult],
    pub(crate) morning: &'a [RouteResult],
    pub(crate) day: &'a [RouteResult],
    pub(crate) evening: &'a [RouteResult],
}

/// Вычисляет статистику смен оптимального маршрута и роста времени в пути между срезами суток.
pub(crate) fn analyze_route_shifts(
    graph: &RoadGraph,
    routes: &SliceBaselineRoutes<'_>,
) -> RouteShiftsSummary {
    let total = routes.night.len();
    assert_eq!(
        routes.morning.len(),
        total,
        "число утренних маршрутов должно совпадать с ночными"
    );
    assert_eq!(
        routes.day.len(),
        total,
        "число дневных маршрутов должно совпадать с ночными"
    );
    assert_eq!(
        routes.evening.len(),
        total,
        "число вечерних маршрутов должно совпадать с ночными"
    );

    let changed_in_any_peak_pairs = (0..total)
        .filter(|&i| {
            routes.night[i].arcs != routes.morning[i].arcs
                || routes.night[i].arcs != routes.evening[i].arcs
        })
        .count();

    let changed_morning_vs_evening_pairs = (0..total)
        .filter(|&i| routes.morning[i].arcs != routes.evening[i].arcs)
        .count();

    let comparisons = vec![
        compare_pair(
            graph,
            SLICE_NIGHT,
            routes.night,
            SLICE_MORNING,
            routes.morning,
        ),
        compare_pair(graph, SLICE_NIGHT, routes.night, SLICE_DAY, routes.day),
        compare_pair(
            graph,
            SLICE_NIGHT,
            routes.night,
            SLICE_EVENING,
            routes.evening,
        ),
        compare_pair(
            graph,
            SLICE_MORNING,
            routes.morning,
            SLICE_EVENING,
            routes.evening,
        ),
    ];

    RouteShiftsSummary {
        total_pairs: total,
        changed_in_any_peak_pairs,
        changed_in_any_peak_share_pct: share_pct(changed_in_any_peak_pairs, total),
        changed_morning_vs_evening_pairs,
        changed_morning_vs_evening_share_pct: share_pct(changed_morning_vs_evening_pairs, total),
        comparisons,
    }
}

fn compare_pair(
    graph: &RoadGraph,
    base_slice: TimeSlice,
    base_routes: &[RouteResult],
    target_slice: TimeSlice,
    target_routes: &[RouteResult],
) -> RouteShiftComparison {
    let total = base_routes.len();
    let target_dep = target_slice.departure();

    let mut changed_route_pairs = 0_usize;
    let mut increase_pct = Vec::with_capacity(total);
    let mut ratios = Vec::with_capacity(total);
    let mut delta_sec = Vec::with_capacity(total);
    let mut penalties_all = Vec::with_capacity(total);
    let mut penalties_changed = Vec::new();

    for (base, target) in base_routes.iter().zip(target_routes.iter()) {
        let changed = base.arcs != target.arcs;
        if changed {
            changed_route_pairs += 1;
        }

        let base_ms = base.travel_time.as_ms();
        let target_ms = target.travel_time.as_ms();
        delta_sec.push((target_ms - base_ms) / 1000.0);

        if base_ms > 0.0 {
            let ratio = target_ms / base_ms;
            ratios.push(ratio);
            increase_pct.push((ratio - 1.0) * 100.0);
        }

        if target_ms > 0.0 {
            let static_at_target_ms = evaluate_arc_sequence_ms(graph, &base.arcs, target_dep);
            let penalty_pct = ((static_at_target_ms - target_ms).max(0.0) / target_ms) * 100.0;
            penalties_all.push(penalty_pct);
            if changed {
                penalties_changed.push(penalty_pct);
            }
        }
    }

    let inc = summarize_f64(&increase_pct);
    let rat = summarize_f64(&ratios);
    let dsec = summarize_f64(&delta_sec);
    let pen_all = summarize_f64(&penalties_all);
    let pen_chg = summarize_f64(&penalties_changed);

    RouteShiftComparison {
        base_slice: base_slice.name.to_owned(),
        target_slice: target_slice.name.to_owned(),
        total_pairs: total,
        changed_route_pairs,
        changed_route_share_pct: share_pct(changed_route_pairs, total),
        travel_time_increase_pct_mean: inc.mean,
        travel_time_increase_pct_p50: inc.p50,
        travel_time_increase_pct_p95: inc.p95,
        travel_time_increase_pct_max: inc.max,
        travel_time_ratio_mean: rat.mean,
        travel_time_ratio_p95: rat.p95,
        travel_time_delta_sec_mean: dsec.mean,
        travel_time_delta_sec_p95: dsec.p95,
        static_route_penalty_pct_mean: pen_all.mean,
        static_route_penalty_pct_p95: pen_all.p95,
        static_route_penalty_changed_pct_mean: pen_chg.mean,
    }
}

fn evaluate_arc_sequence_ms(graph: &RoadGraph, arcs: &[ArcId], departure: Timestamp) -> f64 {
    let mut current = departure;
    for &arc in arcs {
        current = graph.ttf(arc).arrival(current);
    }
    current
        .checked_sub(departure)
        .expect("время прибытия не раньше отправления")
        .as_ms()
}

fn share_pct(part: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "число пар замеров далёко от 2^53"
    )]
    let value = 100.0 * (part as f64) / (total as f64);
    value
}
