use std::collections::{HashMap, HashSet};
use std::path::Path;

use osmpbf::{Element, ElementReader};
use road_graph::Coords;
use thiserror::Error;

use crate::geo::{Bbox, haversine_meters};

const MIN_SPEED_KMH: f64 = 5.0;
const MAX_SPEED_KMH: f64 = 150.0;
const MPH_TO_KMH: f64 = 1.609_344;

/// Класс автомобильной дороги OpenStreetMap, включённый в маршрутный граф.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoadClass {
    Motorway,
    MotorwayLink,
    Trunk,
    TrunkLink,
    Primary,
    PrimaryLink,
    Secondary,
    SecondaryLink,
    Tertiary,
    TertiaryLink,
    Unclassified,
    Residential,
    LivingStreet,
    Service,
}

impl RoadClass {
    /// Распознаёт допустимый автомобильный тег `highway` из OSM.
    pub fn from_highway_tag(tag: &str) -> Option<Self> {
        match tag {
            "motorway" => Some(Self::Motorway),
            "motorway_link" => Some(Self::MotorwayLink),
            "trunk" => Some(Self::Trunk),
            "trunk_link" => Some(Self::TrunkLink),
            "primary" => Some(Self::Primary),
            "primary_link" => Some(Self::PrimaryLink),
            "secondary" => Some(Self::Secondary),
            "secondary_link" => Some(Self::SecondaryLink),
            "tertiary" => Some(Self::Tertiary),
            "tertiary_link" => Some(Self::TertiaryLink),
            "unclassified" => Some(Self::Unclassified),
            "residential" => Some(Self::Residential),
            "living_street" => Some(Self::LivingStreet),
            "service" => Some(Self::Service),
            _ => None,
        }
    }

    /// Свободная скорость по умолчанию (км/ч) согласно ПДД РФ.
    pub const fn default_speed_kmh(self) -> f64 {
        match self {
            Self::Motorway => 110.0,
            Self::Trunk => 90.0,
            Self::MotorwayLink | Self::TrunkLink | Self::Primary | Self::Secondary => 60.0,
            Self::PrimaryLink | Self::SecondaryLink | Self::Tertiary => 50.0,
            Self::TertiaryLink | Self::Unclassified => 40.0,
            Self::Residential => 30.0,
            Self::LivingStreet | Self::Service => 20.0,
        }
    }

    /// Возвращает `true` для дворовых проездов и жилых зон, хранимых как `Ttf::Constant`.
    pub const fn is_local_static(self) -> bool {
        matches!(self, Self::LivingStreet | Self::Service)
    }

    /// Соответствующая категория дороги (0..=7) в датасете `city-traffic-L` Яндекс Карт.
    pub const fn yandex_category(self) -> u8 {
        match self {
            Self::Motorway | Self::MotorwayLink => 0,
            Self::Trunk => 1,
            Self::TrunkLink => 2,
            Self::Primary | Self::PrimaryLink => 3,
            Self::Secondary | Self::SecondaryLink => 4,
            Self::Tertiary | Self::TertiaryLink => 5,
            Self::Unclassified | Self::Residential => 6,
            Self::LivingStreet | Self::Service => 7,
        }
    }

    /// Короткое строковое имя класса для отчётов и статистики.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Motorway => "motorway",
            Self::MotorwayLink => "motorway_link",
            Self::Trunk => "trunk",
            Self::TrunkLink => "trunk_link",
            Self::Primary => "primary",
            Self::PrimaryLink => "primary_link",
            Self::Secondary => "secondary",
            Self::SecondaryLink => "secondary_link",
            Self::Tertiary => "tertiary",
            Self::TertiaryLink => "tertiary_link",
            Self::Unclassified => "unclassified",
            Self::Residential => "residential",
            Self::LivingStreet => "living_street",
            Self::Service => "service",
        }
    }
}

/// Направленность движения по линии OSM (`oneway` и круговые перекрёстки).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oneway {
    Forward,
    Reverse,
    Bidirectional,
}

/// Разобранные дорожные атрибуты одного OSM way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WayAttributes {
    pub road_class: RoadClass,
    pub oneway: Oneway,
    pub free_speed_kmh: f64,
}

/// Описатель одной линии OSM для построения сырого дорожного графа.
#[derive(Debug, Clone)]
pub struct OsmWay {
    pub node_refs: Vec<i64>,
    pub attributes: WayAttributes,
}

/// Направленный элементарный сегмент между двумя узлами OSM до сжатия 2-валентных вершин.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawArc {
    pub from: u32,
    pub to: u32,
    pub road_class: RoadClass,
    pub length_m: f64,
    pub free_travel_ms: f64,
}

/// Сырой ориентированный граф из OSM после фильтрации по тегам и `Bbox`, до SCC и сжатия.
#[derive(Debug, Clone)]
pub struct RawRoadNetwork {
    pub coords: Vec<Coords>,
    pub arcs: Vec<RawArc>,
}

/// Ошибка чтения или разбора выгрузки OpenStreetMap `.osm.pbf`.
#[derive(Debug, Error)]
pub enum OsmError {
    #[error("некорректная область фильтрации Bbox: {0:?}")]
    InvalidBbox(Bbox),
    #[error("ошибка чтения файла OSM PBF: {0}")]
    Pbf(#[from] osmpbf::Error),
    #[error("в файле OSM не найдено ни одной автомобильной дуги в заданной области")]
    EmptyNetwork,
    #[error("число узлов OSM превышает предел u32")]
    TooManyNodes,
}

/// Разбирает тег `maxspeed` (км/ч, `mph` и пресеты ПДД РФ `RU:*`).
pub fn parse_maxspeed_kmh(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    match trimmed {
        "RU:urban" => return Some(60.0),
        "RU:rural" => return Some(90.0),
        "RU:motorway" => return Some(110.0),
        "RU:living_street" => return Some(20.0),
        _ => {}
    }

    let lower = trimmed.to_ascii_lowercase();
    let (num_part, factor) = if let Some(prefix) = lower.strip_suffix("mph") {
        (prefix.trim(), MPH_TO_KMH)
    } else if let Some(prefix) = lower
        .strip_suffix("km/h")
        .or_else(|| lower.strip_suffix("kph"))
        .or_else(|| lower.strip_suffix("kmh"))
    {
        (prefix.trim(), 1.0)
    } else {
        (lower.as_str(), 1.0)
    };

    let parsed = num_part.parse::<f64>().ok()?;
    let kmh = parsed * factor;
    if kmh.is_finite() && (MIN_SPEED_KMH..=MAX_SPEED_KMH).contains(&kmh) {
        Some(kmh)
    } else {
        None
    }
}

/// Извлекает дорожные атрибуты из набора тегов OSM way.
///
/// Возвращает `None`, если линия не относится к автомобильным дорогам или проезд запрещён.
pub fn parse_way_tags<'a>(
    tags: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<WayAttributes> {
    let mut road_class: Option<RoadClass> = None;
    let mut service_subtag: Option<&str> = None;
    let mut oneway_tag: Option<&str> = None;
    let mut junction_tag: Option<&str> = None;
    let mut maxspeed_tag: Option<&str> = None;
    let mut forbidden = false;

    for (key, value) in tags {
        match key {
            "highway" => road_class = RoadClass::from_highway_tag(value),
            "service" => service_subtag = Some(value),
            "oneway" => oneway_tag = Some(value),
            "junction" => junction_tag = Some(value),
            "maxspeed" => maxspeed_tag = Some(value),
            "access" | "motor_vehicle" | "vehicle" => {
                if matches!(value, "no" | "private") {
                    forbidden = true;
                }
            }
            _ => {}
        }
    }

    if forbidden {
        return None;
    }
    let road_class = road_class?;
    if road_class == RoadClass::Service
        && matches!(
            service_subtag,
            Some("parking_aisle" | "driveway" | "emergency_access")
        )
    {
        return None;
    }
    let oneway = resolve_oneway(road_class, oneway_tag, junction_tag);
    let free_speed_kmh = maxspeed_tag
        .and_then(parse_maxspeed_kmh)
        .unwrap_or_else(|| road_class.default_speed_kmh());

    Some(WayAttributes {
        road_class,
        oneway,
        free_speed_kmh,
    })
}

/// Собирает сырой ориентированный граф из набора дорог и координат узлов с отсечением по `bbox`.
pub fn build_raw_network(
    ways: &[OsmWay],
    node_coords: &HashMap<i64, Coords>,
    bbox: Bbox,
) -> Result<RawRoadNetwork, OsmError> {
    if !bbox.is_valid() {
        return Err(OsmError::InvalidBbox(bbox));
    }

    let mut osm_to_dense: HashMap<i64, u32> = HashMap::new();
    let mut coords: Vec<Coords> = Vec::new();
    let mut arcs: Vec<RawArc> = Vec::new();

    for way in ways {
        if way.node_refs.len() < 2 {
            continue;
        }
        let mut dense_refs: Vec<Option<u32>> = Vec::with_capacity(way.node_refs.len());
        for &osm_id in &way.node_refs {
            if let Some(&dense_id) = osm_to_dense.get(&osm_id) {
                dense_refs.push(Some(dense_id));
                continue;
            }
            if let Some(&coord) = node_coords.get(&osm_id)
                && bbox.contains(coord)
            {
                let dense_id = u32::try_from(coords.len()).map_err(|_| OsmError::TooManyNodes)?;
                coords.push(coord);
                osm_to_dense.insert(osm_id, dense_id);
                dense_refs.push(Some(dense_id));
            } else {
                dense_refs.push(None);
            }
        }

        for pair in dense_refs.windows(2) {
            let (Some(u), Some(v)) = (pair[0], pair[1]) else {
                continue;
            };
            if u == v {
                continue;
            }
            let length_m = haversine_meters(coords[u as usize], coords[v as usize]);
            let free_travel_ms = travel_time_ms(length_m, way.attributes.free_speed_kmh);
            let road_class = way.attributes.road_class;
            let push_arc = |arcs: &mut Vec<RawArc>, from: u32, to: u32| {
                arcs.push(RawArc {
                    from,
                    to,
                    road_class,
                    length_m,
                    free_travel_ms,
                });
            };
            match way.attributes.oneway {
                Oneway::Forward => push_arc(&mut arcs, u, v),
                Oneway::Reverse => push_arc(&mut arcs, v, u),
                Oneway::Bidirectional => {
                    push_arc(&mut arcs, u, v);
                    push_arc(&mut arcs, v, u);
                }
            }
        }
    }

    if arcs.is_empty() {
        return Err(OsmError::EmptyNetwork);
    }

    Ok(RawRoadNetwork { coords, arcs })
}

/// Читает файл `.osm.pbf` в два прохода, отбирая автомобильные дороги внутри `bbox`.
pub fn read_osm_pbf(path: &Path, bbox: Bbox) -> Result<RawRoadNetwork, OsmError> {
    if !bbox.is_valid() {
        return Err(OsmError::InvalidBbox(bbox));
    }

    let mut ways: Vec<OsmWay> = Vec::new();
    let mut referenced_nodes: HashSet<i64> = HashSet::new();

    let way_reader = ElementReader::from_path(path)?;
    way_reader.for_each(|element| {
        if let Element::Way(way) = element
            && let Some(attributes) = parse_way_tags(way.tags())
        {
            let node_refs: Vec<i64> = way.refs().collect();
            if node_refs.len() >= 2 {
                referenced_nodes.extend(node_refs.iter().copied());
                ways.push(OsmWay {
                    node_refs,
                    attributes,
                });
            }
        }
    })?;

    let mut node_coords: HashMap<i64, Coords> = HashMap::with_capacity(referenced_nodes.len());
    let node_reader = ElementReader::from_path(path)?;
    node_reader.for_each(|element| {
        let maybe_node = match element {
            Element::Node(node) => Some((node.id(), node.lat(), node.lon())),
            Element::DenseNode(node) => Some((node.id(), node.lat(), node.lon())),
            Element::Way(_) | Element::Relation(_) => None,
        };
        if let Some((id, lat, lon)) = maybe_node
            && referenced_nodes.contains(&id)
            && let Ok(coord) = Coords::new(lat, lon)
            && bbox.contains(coord)
        {
            node_coords.insert(id, coord);
        }
    })?;

    build_raw_network(&ways, &node_coords, bbox)
}

fn resolve_oneway(
    road_class: RoadClass,
    oneway_tag: Option<&str>,
    junction_tag: Option<&str>,
) -> Oneway {
    if let Some(tag) = oneway_tag {
        match tag {
            "yes" | "true" | "1" => return Oneway::Forward,
            "-1" | "reverse" => return Oneway::Reverse,
            "no" | "false" | "0" => return Oneway::Bidirectional,
            _ => {}
        }
    }
    if matches!(junction_tag, Some("roundabout" | "circular")) {
        return Oneway::Forward;
    }
    if matches!(road_class, RoadClass::Motorway | RoadClass::MotorwayLink) {
        return Oneway::Forward;
    }
    Oneway::Bidirectional
}

fn travel_time_ms(length_m: f64, speed_kmh: f64) -> f64 {
    let speed_mps = speed_kmh / 3.6;
    ((length_m / speed_mps) * 1000.0).max(1.0)
}
