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
    CalibrationError, CategoryCurve, DEFAULT_SPEED_URL, SLOTS_PER_DAY, YANDEX_CATEGORY_COUNT,
    YandexCalibration, hex_encode, sha256_file,
};
pub use geo::{
    Bbox, BboxError, MOSCOW_BBOX, haversine_meters, moscow_center, polyline_length_meters,
};
pub use osm::{
    Oneway, OsmError, OsmWay, RawArc, RawRoadNetwork, RoadClass, WayAttributes, build_raw_network,
    parse_maxspeed_kmh, parse_way_tags, read_osm_pbf,
};
pub use profile::{DiscreteTtf, ProfileError, build_arc_profile, generate_profiles};
pub use remote_parquet::RemoteParquetError;
pub use snapshot::{
    ArcGeometry, BuiltSnapshot, NetworkSnapshot, SNAPSHOT_MAGIC, SNAPSHOT_VERSION, SnapshotError,
    SnapshotMetadata, SnapshotSource, snapshot_sha256,
};
pub use topology::{CompressedArc, CompressedNetwork, compress_two_valent, extract_largest_scc};
pub use yandex::{
    SegmentSlowdown, calibrate_from_yandex, summarize_segment_speeds, weekday_slot_for_timestamp,
};
