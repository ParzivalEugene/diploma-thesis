//! Импорт дорожной сети OpenStreetMap, эмпирическая калибровка суточных профилей
//! по датасету Яндекс Карт и бинарный снимок дорожной сети (`NetworkSnapshot`).

mod calibration;
mod geo;
mod osm;
mod profile;
mod remote_parquet;
mod snapshot;
mod snapshot_codec;
mod topology;
mod yandex;

pub use calibration::{
    CalibrationError, CategoryCurve, DEFAULT_SPEED_URL, DEFAULT_STATIC_URL, SLOTS_PER_DAY,
    YANDEX_CATEGORY_COUNT, YandexCalibration, hex_encode, sha256_file,
};
pub use geo::{
    Bbox, MOSCOW_BBOX, MOSCOW_CENTER_LAT, MOSCOW_CENTER_LON, haversine_meters,
    midpoint_distance_km, moscow_center, polyline_length_meters, radial_projection_toward_center,
};
pub use osm::{
    Oneway, OsmError, OsmWay, RawArc, RawRoadNetwork, RoadClass, WayAttributes, build_raw_network,
    parse_maxspeed_kmh, parse_way_tags, read_osm_pbf,
};
pub use profile::{DiscreteTtf, ProfileError, build_arc_profile, generate_profiles};
pub use remote_parquet::{RemoteParquet, RemoteParquetError};
pub use snapshot::{
    ArcGeometry, NetworkSnapshot, SNAPSHOT_MAGIC, SNAPSHOT_VERSION, SnapshotError,
    SnapshotMetadata, SnapshotSource, snapshot_sha256,
};
pub use topology::{CompressedArc, CompressedNetwork, compress_two_valent, extract_largest_scc};
pub use yandex::calibrate_from_yandex;
