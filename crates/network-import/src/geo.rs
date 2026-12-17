use road_graph::Coords;
use serde::{Deserialize, Serialize};

const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Прямоугольная область фильтрации дорог Москвы и ближнего Подмосковья (ADR 0003).
pub const MOSCOW_BBOX: Bbox = Bbox {
    min_lat: 55.45,
    max_lat: 56.05,
    min_lon: 37.20,
    max_lon: 38.00,
};

/// Широта условного центра Москвы (Кремль) для маятниковой и радиальной модуляции.
pub const MOSCOW_CENTER_LAT: f64 = 55.7558;

/// Долгота условного центра Москвы (Кремль) для маятниковой и радиальной модуляции.
pub const MOSCOW_CENTER_LON: f64 = 37.6173;

/// Прямоугольная географическая область отбора дорог в WGS-84.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bbox {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl Bbox {
    pub fn is_valid(&self) -> bool {
        self.min_lat.is_finite()
            && self.max_lat.is_finite()
            && self.min_lon.is_finite()
            && self.max_lon.is_finite()
            && (-90.0..=90.0).contains(&self.min_lat)
            && (-90.0..=90.0).contains(&self.max_lat)
            && (-180.0..=180.0).contains(&self.min_lon)
            && (-180.0..=180.0).contains(&self.max_lon)
            && self.min_lat < self.max_lat
            && self.min_lon < self.max_lon
    }

    pub fn contains(&self, coords: Coords) -> bool {
        (self.min_lat..=self.max_lat).contains(&coords.lat())
            && (self.min_lon..=self.max_lon).contains(&coords.lon())
    }
}

/// Возвращает координаты центра Москвы (Кремль).
pub fn moscow_center() -> Coords {
    Coords::new(MOSCOW_CENTER_LAT, MOSCOW_CENTER_LON)
        .expect("координаты центра Москвы лежат в пределах WGS-84")
}

/// Геодезическое расстояние между двумя точками WGS-84 по формуле гаверсинусов (метры).
pub fn haversine_meters(a: Coords, b: Coords) -> f64 {
    let lat1 = a.lat().to_radians();
    let lat2 = b.lat().to_radians();
    let dlat = lat2 - lat1;
    let dlon = (b.lon() - a.lon()).to_radians();
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let h = (sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon).clamp(0.0, 1.0);
    2.0 * EARTH_RADIUS_M * h.sqrt().asin()
}

/// Суммарная длина ломаной линии по формуле гаверсинусов (метры).
pub fn polyline_length_meters(points: &[Coords]) -> f64 {
    points
        .windows(2)
        .map(|pair| haversine_meters(pair[0], pair[1]))
        .sum()
}

/// Косинус угла между направлением дуги `from -> to` и вектором к `center` в `[-1.0, 1.0]`.
///
/// Значение `+1.0` означает движение строго к центру, `-1.0` — строго от центра,
/// `0.0` — касательное движение (кольцевая магистраль) либо вырожденный отрезок.
pub fn radial_projection_toward_center(from: Coords, to: Coords, center: Coords) -> f64 {
    let mid_lat = f64::midpoint(from.lat(), to.lat());
    let mid_lon = f64::midpoint(from.lon(), to.lon());
    let cos_lat = mid_lat.to_radians().cos();

    let arc_x = (to.lon() - from.lon()) * cos_lat;
    let arc_y = to.lat() - from.lat();
    let arc_norm = arc_x.hypot(arc_y);

    let to_center_x = (center.lon() - mid_lon) * cos_lat;
    let to_center_y = center.lat() - mid_lat;
    let center_norm = to_center_x.hypot(to_center_y);

    if arc_norm <= 1e-12 || center_norm <= 1e-12 {
        return 0.0;
    }
    ((arc_x * to_center_x + arc_y * to_center_y) / (arc_norm * center_norm)).clamp(-1.0, 1.0)
}

/// Расстояние от середины дуги `from -> to` до `center` в километрах.
pub fn midpoint_distance_km(from: Coords, to: Coords, center: Coords) -> f64 {
    let mid_lat = f64::midpoint(from.lat(), to.lat());
    let mid_lon = f64::midpoint(from.lon(), to.lon());
    let midpoint =
        Coords::new(mid_lat, mid_lon).expect("середина двух допустимых координат WGS-84 допустима");
    haversine_meters(midpoint, center) / 1000.0
}
