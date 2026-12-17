use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::json;
use server::{
    CacheLoadStatus, CompareRequest, CompareResponse, ErrorBody, InfoResponse, LoadConfig,
    RoutingEngine, ShiftRequest, ShiftResponse,
};
use tempfile::TempDir;
use tower::ServiceExt;

use crate::fixtures::{build_mini_server, build_mini_snapshot, get_json, post_json};

#[tokio::test]
async fn info_reports_graph_metadata() {
    let fixture = build_mini_server();
    let (status, info): (StatusCode, InfoResponse) = get_json(&fixture.router, "/api/info").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(info.node_count, 7);
    assert_eq!(info.arc_count, 10);
    assert_eq!(info.dynamic_arc_count, 3);
    assert_eq!(info.geometry_points, 30);
    assert_eq!(info.presets.len(), 1);
    assert_eq!(info.presets[0].id, "mini-shift");
}

#[tokio::test]
async fn compare_matches_travel_time_across_algorithms() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [55.7001, 37.5001],
        to: [55.7899, 37.6502],
        departure_min: 180,
        max_search_points: None,
    };
    let (status, body): (StatusCode, CompareResponse) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.travel_times_match);
    assert!(body.all_verified);
    assert!((body.route.travel_time_s - 90.0).abs() < 1e-6);
    assert!(
        (body.algorithms.td_dijkstra.travel_time_s - body.algorithms.td_alt.travel_time_s).abs()
            < 1e-6
    );
    assert!(
        (body.algorithms.td_dijkstra.travel_time_s
            - body.algorithms.td_ch_potentials.travel_time_s)
            .abs()
            < 1e-6
    );
    assert!(body.algorithms.td_dijkstra.verified);
    assert!(body.algorithms.td_alt.verified);
    assert!(body.algorithms.td_ch_potentials.verified);
}

#[tokio::test]
async fn compare_returns_geojson_polyline_geometry() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [55.70, 37.50],
        to: [55.79, 37.65],
        departure_min: 180,
        max_search_points: None,
    };
    let (status, body): (StatusCode, CompareResponse) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.route.geometry.kind, "LineString");
    assert_eq!(body.route.arc_count, 3);
    assert_eq!(body.route.geometry.coordinates.len(), 7);
    assert_eq!(body.route.geometry.coordinates[0], [37.50, 55.70]);
    assert_eq!(body.route.geometry.coordinates[6], [37.65, 55.79]);
    assert!(body.route.distance_km > 5.0);
}

#[tokio::test]
async fn compare_respects_search_space_sampling_limit() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [55.70, 37.50],
        to: [55.79, 37.65],
        departure_min: 510,
        max_search_points: Some(2),
    };
    let (status, body): (StatusCode, CompareResponse) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.algorithms.td_dijkstra.settled_nodes >= 4);
    assert_eq!(body.algorithms.td_dijkstra.search_space.len(), 2);
    assert_eq!(body.algorithms.td_dijkstra.search_space_sampled, 2);
}

#[tokio::test]
async fn compare_rejects_out_of_range_coordinates() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [95.0, 37.50],
        to: [55.79, 37.65],
        departure_min: 180,
        max_search_points: None,
    };
    let (status, body): (StatusCode, ErrorBody) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.error.contains("from"));
}

#[tokio::test]
async fn compare_rejects_invalid_departure_minute() {
    let fixture = build_mini_server();
    let req = json!({
        "from": [55.70, 37.50],
        "to": [55.79, 37.65],
        "departure_min": 1440
    });
    let (status, body): (StatusCode, ErrorBody) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.error.contains("departure_min"));
}

#[tokio::test]
async fn compare_rejects_zero_search_space_limit() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [55.70, 37.50],
        to: [55.79, 37.65],
        departure_min: 180,
        max_search_points: Some(0),
    };
    let (status, body): (StatusCode, ErrorBody) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.error.contains("max_search_points"));
}

#[tokio::test]
async fn compare_returns_not_found_for_unreachable_target() {
    let fixture = build_mini_server();
    let req = CompareRequest {
        from: [55.70, 37.50],
        to: [55.82, 37.72],
        departure_min: 180,
        max_search_points: None,
    };
    let (status, body): (StatusCode, ErrorBody) =
        post_json(&fixture.router, "/api/compare", &req).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.error.contains("не найден"));
}

#[tokio::test]
async fn shift_detects_route_change_at_peak_hour() {
    let fixture = build_mini_server();
    let req = ShiftRequest {
        from: [55.70, 37.50],
        to: [55.79, 37.65],
        night_min: Some(180),
        peak_min: Some(510),
    };
    let (status, body): (StatusCode, ShiftResponse) =
        post_json(&fixture.router, "/api/shift", &req).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.route_changed);
    assert!((body.night.travel_time_s - 90.0).abs() < 1e-6);
    assert!((body.peak.travel_time_s - 150.0).abs() < 1e-6);
    assert!((body.time_delta_s - 60.0).abs() < 1e-6);
    assert!(body.arc_overlap_ratio < 0.01);
    assert!(body.night.verified);
    assert!(body.peak.verified);
}

#[test]
fn engine_load_reuses_saved_index_caches() {
    let temp = TempDir::new().unwrap();
    let snap_path = temp.path().join("mini.snapshot");
    let alt_path = temp.path().join("mini.alt.cache");
    let ch_path = temp.path().join("mini.ch.cache");

    build_mini_snapshot().save(&snap_path).unwrap();

    let config = LoadConfig {
        snapshot_path: snap_path,
        alt_cache_path: alt_path,
        ch_cache_path: ch_path,
        presets: Vec::new(),
    };

    let first = RoutingEngine::load(&config).unwrap();
    assert_eq!(first.alt_info().status, CacheLoadStatus::BuiltAndSaved);
    assert_eq!(first.ch_info().status, CacheLoadStatus::BuiltAndSaved);
    drop(first);

    let second = RoutingEngine::load(&config).unwrap();
    assert_eq!(second.alt_info().status, CacheLoadStatus::LoadedFromCache);
    assert_eq!(second.ch_info().status, CacheLoadStatus::LoadedFromCache);
}

#[tokio::test]
async fn static_root_serves_index_html() {
    let fixture = build_mini_server();
    let request = Request::builder()
        .method(Method::GET)
        .uri("/")
        .body(Body::empty())
        .unwrap();
    let response = fixture.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("NIR Visualizer"));
}
