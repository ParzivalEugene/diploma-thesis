use std::path::Path;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use network_import::{hex_encode, moscow_center};
use road_graph::{Coords, Duration, NodeId};
use thiserror::Error;
use tower_http::services::{ServeDir, ServeFile};

use crate::engine::{CacheLoadStatus, RoutingEngine};
use crate::geometry::{arc_jaccard_overlap, build_route_geometry, sample_search_space};
use crate::protocol::{
    AlgorithmMetricsDto, AlgorithmsDto, BboxDto, CompareRequest, CompareResponse, ErrorBody,
    IndexInfoDto, InfoResponse, RouteSummaryDto, ShiftRequest, ShiftResponse, ShiftVariantDto,
    SnappedEndpointDto, ValidationError,
};
use crate::worker::TracedRun;

const TRAVEL_TIME_MATCH_TOL_MS: f64 = 1e-6;

/// Разделяемое состояние HTTP-обработчиков сервера визуализации.
#[derive(Clone)]
pub struct AppState {
    engine: Arc<RoutingEngine>,
}

impl AppState {
    pub fn new(engine: Arc<RoutingEngine>) -> Self {
        Self { engine }
    }

    pub fn engine(&self) -> &RoutingEngine {
        &self.engine
    }
}

/// Ошибки HTTP API, преобразуемые в JSON-ответ с соответствующим статусом.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("маршрут между выбранными точками не найден")]
    RouteNotFound,
    #[error("внутренний поток маршрутизации недоступен")]
    WorkerUnavailable,
}

impl From<ValidationError> for ApiError {
    fn from(value: ValidationError) -> Self {
        Self::BadRequest(value.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::RouteNotFound => StatusCode::NOT_FOUND,
            Self::WorkerUnavailable => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = Json(ErrorBody {
            error: self.to_string(),
        });
        (status, body).into_response()
    }
}

/// Собирает роутер Axum: эндпоинты `/api/info`, `/api/compare`, `/api/shift`
/// и раздачу статичного фронтенда из каталога `web_dir`.
pub fn build_router(state: AppState, web_dir: &Path) -> Router {
    let index_file = web_dir.join("index.html");
    let static_service = ServeDir::new(web_dir).not_found_service(ServeFile::new(index_file));

    Router::new()
        .route("/api/info", get(handle_info))
        .route("/api/compare", post(handle_compare))
        .route("/api/shift", post(handle_shift))
        .with_state(state)
        .fallback_service(static_service)
}

async fn handle_info(State(state): State<AppState>) -> Json<InfoResponse> {
    let engine = state.engine();
    let snapshot = engine.snapshot();
    let meta = snapshot.metadata();
    let bbox = meta.bbox;
    let center_coords = if bbox.contains(moscow_center()) {
        moscow_center()
    } else {
        Coords::new(
            f64::midpoint(bbox.min_lat(), bbox.max_lat()),
            f64::midpoint(bbox.min_lon(), bbox.max_lon()),
        )
        .expect("середина допустимого Bbox лежит в пределах WGS-84")
    };
    let alt_info = engine.alt_info();
    let ch_info = engine.ch_info();

    Json(InfoResponse {
        bbox: BboxDto {
            min_lat: bbox.min_lat(),
            max_lat: bbox.max_lat(),
            min_lon: bbox.min_lon(),
            max_lon: bbox.max_lon(),
        },
        center: [center_coords.lat(), center_coords.lon()],
        node_count: snapshot.graph().node_count(),
        arc_count: snapshot.graph().arc_count(),
        dynamic_arc_count: meta.dynamic_arc_count,
        geometry_points: snapshot.geometry().total_points(),
        snapshot_sha256: hex_encode(&engine.snapshot_hash()),
        alt_index: IndexInfoDto {
            detail_label: "ориентиров".to_owned(),
            detail_count: engine.alt_index().landmark_count(),
            memory_bytes: alt_info.memory_bytes,
            cache_bytes: alt_info.cache_bytes,
            from_cache: alt_info.status == CacheLoadStatus::LoadedFromCache,
        },
        ch_index: IndexInfoDto {
            detail_label: "шорткатов".to_owned(),
            detail_count: engine.ch_index().shortcut_count(),
            memory_bytes: ch_info.memory_bytes,
            cache_bytes: ch_info.cache_bytes,
            from_cache: ch_info.status == CacheLoadStatus::LoadedFromCache,
        },
        presets: engine.presets().to_vec(),
    })
}

async fn handle_compare(
    State(state): State<AppState>,
    Json(payload): Json<CompareRequest>,
) -> Result<Json<CompareResponse>, ApiError> {
    let valid = payload.validate()?;
    let engine = state.engine();
    let (source, from_dto) = snap_endpoint(engine, valid.from);
    let (target, to_dto) = snap_endpoint(engine, valid.to);

    let outcome = engine
        .run_compare(source, target, valid.departure)
        .await
        .map_err(|_| ApiError::WorkerUnavailable)?
        .ok_or(ApiError::RouteNotFound)?;

    let snapshot = engine.snapshot();
    let graph = snapshot.graph();
    let (route_geom, distance_km) = build_route_geometry(
        graph,
        snapshot.geometry(),
        source,
        &outcome.ch_potentials.route.arcs,
    );
    let geometry_points = route_geom.coordinates.len();
    let arc_count = outcome.ch_potentials.route.arcs.len();
    let travel_time_s = outcome.ch_potentials.route.travel_time.as_ms() / 1000.0;

    let tolerance = Duration::from_ms(TRAVEL_TIME_MATCH_TOL_MS).expect("допуск положителен");
    let ref_time = outcome.dijkstra.route.travel_time;
    let travel_times_match = outcome.alt.route.travel_time.approx_eq(ref_time, tolerance)
        && outcome
            .ch_potentials
            .route
            .travel_time
            .approx_eq(ref_time, tolerance);

    let all_verified =
        outcome.dijkstra.verified && outcome.alt.verified && outcome.ch_potentials.verified;

    let base_ms = outcome.dijkstra.query_time_ms;
    let base_settled = outcome.dijkstra.route.stats.settled_nodes;

    let td_dijkstra = build_algo_dto(
        graph,
        "TD-Dijkstra",
        &outcome.dijkstra,
        base_ms,
        base_settled,
        valid.max_search_points,
    );
    let td_alt = build_algo_dto(
        graph,
        "TD-ALT (K=16)",
        &outcome.alt,
        base_ms,
        base_settled,
        valid.max_search_points,
    );
    let td_ch_potentials = build_algo_dto(
        graph,
        "TD-CH-Potentials",
        &outcome.ch_potentials,
        base_ms,
        base_settled,
        valid.max_search_points,
    );

    Ok(Json(CompareResponse {
        departure_min: valid.departure_min,
        from: from_dto,
        to: to_dto,
        route: RouteSummaryDto {
            geometry: route_geom,
            travel_time_s,
            distance_km,
            arc_count,
            geometry_points,
        },
        travel_times_match,
        all_verified,
        max_search_points: valid.max_search_points,
        algorithms: AlgorithmsDto {
            td_dijkstra,
            td_alt,
            td_ch_potentials,
        },
    }))
}

async fn handle_shift(
    State(state): State<AppState>,
    Json(payload): Json<ShiftRequest>,
) -> Result<Json<ShiftResponse>, ApiError> {
    let valid = payload.validate()?;
    let engine = state.engine();
    let (source, from_dto) = snap_endpoint(engine, valid.from);
    let (target, to_dto) = snap_endpoint(engine, valid.to);

    let outcome = engine
        .run_shift(source, target, valid.night_departure, valid.peak_departure)
        .await
        .map_err(|_| ApiError::WorkerUnavailable)?
        .ok_or(ApiError::RouteNotFound)?;

    let snapshot = engine.snapshot();
    let graph = snapshot.graph();
    let (night_geom, night_km) = build_route_geometry(
        graph,
        snapshot.geometry(),
        source,
        &outcome.night.route.arcs,
    );
    let (peak_geom, peak_km) =
        build_route_geometry(graph, snapshot.geometry(), source, &outcome.peak.route.arcs);

    let night_s = outcome.night.route.travel_time.as_ms() / 1000.0;
    let peak_s = outcome.peak.route.travel_time.as_ms() / 1000.0;
    let time_delta_s = peak_s - night_s;
    let time_ratio = if night_s > 0.0 { peak_s / night_s } else { 1.0 };
    let distance_delta_km = peak_km - night_km;
    let route_changed = outcome.night.route.arcs != outcome.peak.route.arcs;
    let arc_overlap_ratio =
        arc_jaccard_overlap(&outcome.night.route.arcs, &outcome.peak.route.arcs);

    Ok(Json(ShiftResponse {
        from: from_dto,
        to: to_dto,
        night: ShiftVariantDto {
            departure_min: valid.night_min,
            travel_time_s: night_s,
            distance_km: night_km,
            arc_count: outcome.night.route.arcs.len(),
            verified: outcome.night.verified,
            geometry: night_geom,
        },
        peak: ShiftVariantDto {
            departure_min: valid.peak_min,
            travel_time_s: peak_s,
            distance_km: peak_km,
            arc_count: outcome.peak.route.arcs.len(),
            verified: outcome.peak.verified,
            geometry: peak_geom,
        },
        time_delta_s,
        time_ratio,
        distance_delta_km,
        route_changed,
        arc_overlap_ratio,
    }))
}

fn snap_endpoint(engine: &RoutingEngine, requested: Coords) -> (NodeId, SnappedEndpointDto) {
    let (node, snap_distance_m) = engine.nearest_node(requested);
    let snapped = engine.snapshot().graph().coords(node);
    (
        node,
        SnappedEndpointDto {
            requested: [requested.lat(), requested.lon()],
            snapped: [snapped.lat(), snapped.lon()],
            node_id: node.as_u32(),
            snap_distance_m,
        },
    )
}

fn build_algo_dto(
    graph: &road_graph::RoadGraph,
    name: &str,
    run: &TracedRun,
    base_ms: f64,
    base_settled: u64,
    max_search_points: usize,
) -> AlgorithmMetricsDto {
    let settled = run.route.stats.settled_nodes;
    let speedup_time = if run.query_time_ms > 0.0 {
        base_ms / run.query_time_ms
    } else {
        1.0
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "число раскрытых вершин в графе не превышает 2^32"
    )]
    let speedup_settled = if settled > 0 {
        (base_settled as f64) / (settled as f64)
    } else {
        1.0
    };
    let search_space = sample_search_space(graph, &run.search_space, max_search_points);
    let search_space_sampled = search_space.len();
    AlgorithmMetricsDto {
        name: name.to_owned(),
        query_time_ms: run.query_time_ms,
        travel_time_s: run.route.travel_time.as_ms() / 1000.0,
        settled_nodes: settled,
        relaxed_arcs: run.route.stats.relaxed_arcs,
        ttf_evals: run.route.stats.ttf_evals,
        speedup_time,
        speedup_settled,
        verified: run.verified,
        search_space_sampled,
        search_space,
    }
}
