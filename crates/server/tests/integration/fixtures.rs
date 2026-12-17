use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use network_import::{
    Bbox, BuiltSnapshot, CompressedArc, CompressedNetwork, DiscreteTtf, NetworkSnapshot, RoadClass,
    SnapshotSource,
};
use road_graph::{Coords, NodeId};
use routing::{AltIndex, ChIndex, LandmarkSelection};
use serde::Serialize;
use serde::de::DeserializeOwned;
use server::{AppState, PresetRoute, RoutingEngine, build_router};
use tempfile::TempDir;
use tower::ServiceExt;

pub(crate) struct MiniServerFixture {
    pub(crate) router: Router,
    pub(crate) _web_dir: TempDir,
}

pub(crate) fn build_mini_snapshot() -> BuiltSnapshot {
    let coords = vec![
        coord(55.70, 37.50),
        coord(55.73, 37.55),
        coord(55.76, 37.60),
        coord(55.79, 37.65),
        coord(55.71, 37.62),
        coord(55.75, 37.68),
        coord(55.82, 37.72),
    ];

    let congested_day = DiscreteTtf::Piecewise(vec![
        (0, 30_000),
        (4 * 3_600_000, 30_000),
        (8 * 3_600_000, 150_000),
        (9 * 3_600_000, 150_000),
        (13 * 3_600_000, 45_000),
        (18 * 3_600_000, 160_000),
        (22 * 3_600_000, 30_000),
    ]);

    let arcs = vec![
        arc_with_mid(&coords, 0, 1, coord(55.715, 37.522), 30_000.0),
        arc_with_mid(&coords, 1, 2, coord(55.745, 37.572), 30_000.0),
        arc_with_mid(&coords, 2, 3, coord(55.775, 37.628), 30_000.0),
        arc_with_mid(&coords, 0, 4, coord(55.702, 37.560), 50_000.0),
        arc_with_mid(&coords, 4, 5, coord(55.730, 37.655), 50_000.0),
        arc_with_mid(&coords, 5, 3, coord(55.772, 37.670), 50_000.0),
        arc_with_mid(&coords, 3, 2, coord(55.775, 37.628), 35_000.0),
        arc_with_mid(&coords, 2, 1, coord(55.745, 37.572), 35_000.0),
        arc_with_mid(&coords, 1, 0, coord(55.715, 37.522), 35_000.0),
        arc_with_mid(&coords, 6, 3, coord(55.805, 37.685), 40_000.0),
    ];

    let profiles = vec![
        congested_day.clone(),
        congested_day.clone(),
        congested_day,
        DiscreteTtf::Constant(50_000),
        DiscreteTtf::Constant(50_000),
        DiscreteTtf::Constant(50_000),
        DiscreteTtf::Constant(35_000),
        DiscreteTtf::Constant(35_000),
        DiscreteTtf::Constant(35_000),
        DiscreteTtf::Constant(40_000),
    ];

    let network = CompressedNetwork { coords, arcs };
    let source = SnapshotSource {
        seed: 7,
        osm_sha256: [1; 32],
        calibration_sha256: [2; 32],
        bbox: Bbox::new(55.65, 55.85, 37.45, 37.75).expect("границы мини-снимка допустимы"),
    };
    NetworkSnapshot::from_compressed(source, &network, profiles)
        .expect("мини-снимок должен собираться без ошибок")
}

pub(crate) fn build_mini_server() -> MiniServerFixture {
    let built = build_mini_snapshot();
    let snapshot = built.into_snapshot();
    let alt = AltIndex::build(snapshot.graph(), 4, LandmarkSelection::Farthest);
    let ch = ChIndex::build(snapshot.graph());
    let presets = vec![PresetRoute {
        id: "mini-shift".to_owned(),
        title: "Мини-маршрут".to_owned(),
        description: "Смена траектории в пик".to_owned(),
        from: [55.70, 37.50],
        to: [55.79, 37.65],
        recommended_departure_min: 510,
        shift_night_min: 180,
        shift_peak_min: 510,
        shifts_route: true,
    }];
    let engine = Arc::new(
        RoutingEngine::from_in_memory(snapshot, [9; 32], alt, ch, &presets)
            .expect("тестовый движок инициализируется без ошибок"),
    );

    let web_dir = TempDir::new().expect("временный каталог для статики создаётся");
    write_stub_index(web_dir.path());
    let router = build_router(AppState::new(engine), web_dir.path());
    MiniServerFixture {
        router,
        _web_dir: web_dir,
    }
}

pub(crate) async fn get_json<T: DeserializeOwned>(router: &Router, uri: &str) -> (StatusCode, T) {
    let request = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Body::empty())
        .expect("корректный GET-запрос");
    let response = router
        .clone()
        .oneshot(request)
        .await
        .expect("роутер Axum не возвращает ошибку сервиса");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("тело ответа читается")
        .to_bytes();
    let parsed = serde_json::from_slice(&bytes).expect("ответ API является корректным JSON");
    (status, parsed)
}

pub(crate) async fn post_json<Req: Serialize, Res: DeserializeOwned>(
    router: &Router,
    uri: &str,
    payload: &Req,
) -> (StatusCode, Res) {
    let body = serde_json::to_vec(payload).expect("тело запроса сериализуется в JSON");
    let request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("корректный POST-запрос");
    let response = router
        .clone()
        .oneshot(request)
        .await
        .expect("роутер Axum не возвращает ошибку сервиса");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("тело ответа читается")
        .to_bytes();
    let parsed = serde_json::from_slice(&bytes).expect("ответ API является корректным JSON");
    (status, parsed)
}

fn coord(lat: f64, lon: f64) -> Coords {
    Coords::new(lat, lon).expect("тестовые координаты лежат в пределах WGS-84")
}

fn arc_with_mid(
    coords: &[Coords],
    from: u32,
    to: u32,
    mid: Coords,
    free_travel_ms: f64,
) -> CompressedArc {
    CompressedArc {
        from: NodeId::new(from),
        to: NodeId::new(to),
        road_class: RoadClass::Primary,
        length_m: 1_000.0,
        free_travel_ms,
        geometry: vec![coords[from as usize], mid, coords[to as usize]],
    }
}

fn write_stub_index(dir: &Path) {
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><body><h1>NIR Visualizer</h1></body></html>",
    )
    .expect("запись тестового index.html");
}
