//! Веб-сервер визуализации маршрутов и пространств поиска (`SearchSpace`)
//! на зависящих от времени дорожных графах (`UNI-47`).

mod engine;
mod geometry;
mod http;
mod presets;
mod protocol;
mod worker;

pub use engine::{
    ALT_LANDMARK_COUNT, CacheLoadStatus, EngineError, LoadConfig, LoadedIndexInfo, RoutingEngine,
};
pub use http::{ApiError, AppState, build_router};
pub use presets::{PresetRoute, default_moscow_presets};
pub use protocol::{
    AlgorithmMetricsDto, AlgorithmsDto, BboxDto, CompareRequest, CompareResponse,
    DEFAULT_MAX_SEARCH_POINTS, ErrorBody, GeoJsonLineString, IndexInfoDto, InfoResponse,
    MAX_SEARCH_POINTS_LIMIT, RouteSummaryDto, ShiftRequest, ShiftResponse, ShiftVariantDto,
    SnappedEndpointDto,
};
