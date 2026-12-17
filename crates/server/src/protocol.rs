use road_graph::{Coords, Timestamp};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::presets::PresetRoute;

/// Число точек облака `SearchSpace` по умолчанию, отправляемое в браузер.
pub const DEFAULT_MAX_SEARCH_POINTS: usize = 15_000;

/// Верхний предел числа точек `SearchSpace` в одном HTTP-ответе.
pub const MAX_SEARCH_POINTS_LIMIT: usize = 50_000;

/// Число минут в сутках (`0..1440`).
pub(crate) const MINUTES_PER_DAY: u32 = 1_440;

const DEFAULT_NIGHT_MIN: u32 = 180;
const DEFAULT_PEAK_MIN: u32 = 510;

/// Ошибка валидации параметров HTTP-запроса.
#[derive(Debug, Clone, PartialEq, Error)]
pub(crate) enum ValidationError {
    #[error("некорректные координаты точки `{field}`: [{lat}, {lon}]")]
    Coords {
        field: &'static str,
        lat: f64,
        lon: f64,
    },
    #[error("некорректное время отправления `{field}`: {minutes} мин (допустимо 0..1439)")]
    Departure { field: &'static str, minutes: u32 },
    #[error("параметр `max_search_points` должен быть в диапазоне 1..={MAX_SEARCH_POINTS_LIMIT}")]
    MaxSearchPoints,
}

/// JSON-тело ответа об ошибке API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

/// Границы загруженной дорожной сети (WGS-84).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BboxDto {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

/// Сводка по предвычисленному индексу (`AltIndex` или `ChIndex`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexInfoDto {
    pub detail_label: String,
    pub detail_count: usize,
    pub memory_bytes: usize,
    pub cache_bytes: u64,
    pub from_cache: bool,
}

/// Ответ `GET /api/info`: метаданные графа, индексов и пресетов.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfoResponse {
    pub bbox: BboxDto,
    pub center: [f64; 2],
    pub node_count: usize,
    pub arc_count: usize,
    pub dynamic_arc_count: u32,
    pub geometry_points: usize,
    pub snapshot_sha256: String,
    pub alt_index: IndexInfoDto,
    pub ch_index: IndexInfoDto,
    pub presets: Vec<PresetRoute>,
}

/// Запрос `POST /api/compare`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompareRequest {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub departure_min: u32,
    pub max_search_points: Option<usize>,
}

/// Привязанная к графу конечная точка маршрута.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnappedEndpointDto {
    pub requested: [f64; 2],
    pub snapped: [f64; 2],
    pub node_id: u32,
    pub snap_distance_m: f64,
}

/// Геометрия маршрута в стандарте `GeoJSON` `LineString` (координаты `[lon, lat]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoJsonLineString {
    #[serde(rename = "type")]
    pub kind: String,
    pub coordinates: Vec<[f64; 2]>,
}

/// Сводные характеристики найденного оптимального маршрута.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteSummaryDto {
    pub geometry: GeoJsonLineString,
    pub travel_time_s: f64,
    pub distance_km: f64,
    pub arc_count: usize,
    pub geometry_points: usize,
}

/// Метрики и прореженное облако `SearchSpace` одного алгоритма.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlgorithmMetricsDto {
    pub name: String,
    pub query_time_ms: f64,
    pub travel_time_s: f64,
    pub settled_nodes: u64,
    pub relaxed_arcs: u64,
    pub ttf_evals: u64,
    pub speedup_time: f64,
    pub speedup_settled: f64,
    pub verified: bool,
    pub search_space_sampled: usize,
    pub search_space: Vec<[f64; 2]>,
}

/// Группировка результатов всех трёх алгоритмов сравнения.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlgorithmsDto {
    pub td_dijkstra: AlgorithmMetricsDto,
    pub td_alt: AlgorithmMetricsDto,
    pub td_ch_potentials: AlgorithmMetricsDto,
}

/// Ответ `POST /api/compare`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareResponse {
    pub departure_min: u32,
    pub from: SnappedEndpointDto,
    pub to: SnappedEndpointDto,
    pub route: RouteSummaryDto,
    pub travel_times_match: bool,
    pub all_verified: bool,
    pub max_search_points: usize,
    pub algorithms: AlgorithmsDto,
}

/// Запрос `POST /api/shift` для сопоставления маршрута ночью и в час пик.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ShiftRequest {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub night_min: Option<u32>,
    #[serde(alias = "morning_min")]
    pub peak_min: Option<u32>,
}

/// Один из вариантов маршрута в ответе `POST /api/shift`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftVariantDto {
    pub departure_min: u32,
    pub travel_time_s: f64,
    pub distance_km: f64,
    pub arc_count: usize,
    pub verified: bool,
    pub geometry: GeoJsonLineString,
}

/// Ответ `POST /api/shift`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftResponse {
    pub from: SnappedEndpointDto,
    pub to: SnappedEndpointDto,
    pub night: ShiftVariantDto,
    pub peak: ShiftVariantDto,
    pub time_delta_s: f64,
    pub time_ratio: f64,
    pub distance_delta_km: f64,
    pub route_changed: bool,
    pub arc_overlap_ratio: f64,
}

pub(crate) struct ValidatedCompare {
    pub(crate) from: Coords,
    pub(crate) to: Coords,
    pub(crate) departure_min: u32,
    pub(crate) departure: Timestamp,
    pub(crate) max_search_points: usize,
}

pub(crate) struct ValidatedShift {
    pub(crate) from: Coords,
    pub(crate) to: Coords,
    pub(crate) night_min: u32,
    pub(crate) night_departure: Timestamp,
    pub(crate) peak_min: u32,
    pub(crate) peak_departure: Timestamp,
}

impl CompareRequest {
    pub(crate) fn validate(&self) -> Result<ValidatedCompare, ValidationError> {
        let from = parse_coords("from", self.from)?;
        let to = parse_coords("to", self.to)?;
        let departure = parse_departure_min("departure_min", self.departure_min)?;
        let max_search_points = self.max_search_points.unwrap_or(DEFAULT_MAX_SEARCH_POINTS);
        if max_search_points == 0 || max_search_points > MAX_SEARCH_POINTS_LIMIT {
            return Err(ValidationError::MaxSearchPoints);
        }
        Ok(ValidatedCompare {
            from,
            to,
            departure_min: self.departure_min,
            departure,
            max_search_points,
        })
    }
}

impl ShiftRequest {
    pub(crate) fn validate(&self) -> Result<ValidatedShift, ValidationError> {
        let from = parse_coords("from", self.from)?;
        let to = parse_coords("to", self.to)?;
        let night_min = self.night_min.unwrap_or(DEFAULT_NIGHT_MIN);
        let peak_min = self.peak_min.unwrap_or(DEFAULT_PEAK_MIN);
        let night_departure = parse_departure_min("night_min", night_min)?;
        let peak_departure = parse_departure_min("peak_min", peak_min)?;
        Ok(ValidatedShift {
            from,
            to,
            night_min,
            night_departure,
            peak_min,
            peak_departure,
        })
    }
}

fn parse_coords(field: &'static str, pair: [f64; 2]) -> Result<Coords, ValidationError> {
    Coords::new(pair[0], pair[1]).map_err(|_| ValidationError::Coords {
        field,
        lat: pair[0],
        lon: pair[1],
    })
}

fn parse_departure_min(field: &'static str, minutes: u32) -> Result<Timestamp, ValidationError> {
    if minutes >= MINUTES_PER_DAY {
        return Err(ValidationError::Departure { field, minutes });
    }
    Ok(Timestamp::from_int_ms(u64::from(minutes) * 60_000))
}
