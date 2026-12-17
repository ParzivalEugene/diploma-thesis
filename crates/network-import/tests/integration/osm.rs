use std::collections::HashMap;
use std::path::Path;

use network_import::{
    Bbox, MOSCOW_BBOX, Oneway, OsmWay, RoadClass, WayAttributes, build_raw_network,
    parse_maxspeed_kmh, parse_way_tags, read_osm_pbf,
};
use road_graph::{Coords, NodeId};

#[test]
fn non_car_highways_are_rejected() {
    for tag in [
        "footway",
        "cycleway",
        "path",
        "pedestrian",
        "steps",
        "track",
        "construction",
    ] {
        assert!(
            parse_way_tags([("highway", tag)]).is_none(),
            "неавтомобильный класс {tag} должен отбрасываться"
        );
    }
}

#[test]
fn restricted_service_subtypes_are_rejected() {
    for sub in ["parking_aisle", "driveway", "emergency_access"] {
        assert!(parse_way_tags([("highway", "service"), ("service", sub)]).is_none());
    }
}

#[test]
fn public_service_way_is_accepted_as_static_class() {
    let public_courtyard = parse_way_tags([("highway", "service")]).unwrap();
    assert_eq!(public_courtyard.road_class, RoadClass::Service);
    assert!(public_courtyard.road_class.is_local_static());
}

#[test]
fn all_thirteen_drivable_highway_classes_are_accepted() {
    for tag in [
        "motorway",
        "motorway_link",
        "trunk",
        "trunk_link",
        "primary",
        "primary_link",
        "secondary",
        "secondary_link",
        "tertiary",
        "tertiary_link",
        "unclassified",
        "residential",
        "living_street",
    ] {
        assert!(
            parse_way_tags([("highway", tag)]).is_some(),
            "автомобильный класс {tag} должен приниматься"
        );
    }
}

#[test]
fn restricted_access_way_is_excluded() {
    assert!(parse_way_tags([("highway", "residential"), ("access", "no")]).is_none());
    assert!(parse_way_tags([("highway", "primary"), ("motor_vehicle", "no")]).is_none());
    assert!(parse_way_tags([("highway", "residential"), ("access", "private")]).is_none());
}

#[test]
fn explicit_oneway_tag_sets_arc_direction() {
    let fwd = parse_way_tags([("highway", "primary"), ("oneway", "yes")]).unwrap();
    assert_eq!(fwd.oneway, Oneway::Forward);

    let rev = parse_way_tags([("highway", "primary"), ("oneway", "-1")]).unwrap();
    assert_eq!(rev.oneway, Oneway::Reverse);

    let bi = parse_way_tags([("highway", "secondary")]).unwrap();
    assert_eq!(bi.oneway, Oneway::Bidirectional);
}

#[test]
fn roundabout_defaults_to_forward_direction() {
    let ring = parse_way_tags([("highway", "secondary"), ("junction", "roundabout")]).unwrap();
    assert_eq!(ring.oneway, Oneway::Forward);
}

#[test]
fn motorway_defaults_to_forward_direction() {
    let motorway = parse_way_tags([("highway", "motorway")]).unwrap();
    assert_eq!(motorway.oneway, Oneway::Forward);
}

#[test]
fn maxspeed_parses_numeric_units() {
    assert_eq!(parse_maxspeed_kmh("60"), Some(60.0));
    assert_eq!(parse_maxspeed_kmh("80 km/h"), Some(80.0));
    let mph = parse_maxspeed_kmh("50 mph").unwrap();
    assert!((mph - 80.4672).abs() < 1e-3);
    assert_eq!(parse_maxspeed_kmh("signals"), None);
    assert_eq!(parse_maxspeed_kmh("500"), None);
}

#[test]
fn maxspeed_parses_russian_presets() {
    assert_eq!(parse_maxspeed_kmh("RU:urban"), Some(60.0));
    assert_eq!(parse_maxspeed_kmh("RU:rural"), Some(90.0));
    assert_eq!(parse_maxspeed_kmh("RU:motorway"), Some(110.0));
    assert_eq!(parse_maxspeed_kmh("RU:living_street"), Some(20.0));
}

#[test]
fn oneway_reverse_emits_only_backward_arc_in_raw_network() {
    let mut coords = HashMap::new();
    coords.insert(1, Coords::new(55.75, 37.60).unwrap());
    coords.insert(2, Coords::new(55.76, 37.60).unwrap());

    let ways = vec![OsmWay {
        node_refs: vec![1, 2],
        attributes: WayAttributes {
            road_class: RoadClass::Primary,
            oneway: Oneway::Reverse,
            free_speed_kmh: 60.0,
        },
    }];

    let raw = build_raw_network(&ways, &coords, MOSCOW_BBOX).unwrap();
    assert_eq!(raw.coords.len(), 2);
    assert_eq!(raw.arcs.len(), 1);
    assert_eq!(raw.arcs[0].from, NodeId::new(1));
    assert_eq!(raw.arcs[0].to, NodeId::new(0));
}

#[test]
fn nodes_outside_bbox_are_clipped_from_raw_network() {
    let mut coords = HashMap::new();
    coords.insert(1, Coords::new(55.75, 37.60).unwrap());
    coords.insert(2, Coords::new(55.76, 37.60).unwrap());
    coords.insert(3, Coords::new(59.93, 30.33).unwrap());

    let ways = vec![OsmWay {
        node_refs: vec![1, 2, 3],
        attributes: WayAttributes {
            road_class: RoadClass::Trunk,
            oneway: Oneway::Bidirectional,
            free_speed_kmh: 90.0,
        },
    }];

    let raw = build_raw_network(&ways, &coords, MOSCOW_BBOX).unwrap();
    assert_eq!(raw.coords.len(), 2);
    assert_eq!(raw.arcs.len(), 2);
}

#[test]
fn inverted_bbox_is_rejected_by_constructor() {
    assert!(Bbox::new(56.0, 55.0, 37.0, 38.0).is_err());
    assert!(Bbox::new(f64::NAN, 56.0, 37.0, 38.0).is_err());
    assert!(Bbox::new(-91.0, 56.0, 37.0, 38.0).is_err());
}

#[test]
fn pbf_reader_extracts_in_bbox_car_arcs_from_fixture() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini.osm.pbf");
    let raw = read_osm_pbf(&fixture, MOSCOW_BBOX).unwrap();
    assert_eq!(raw.coords.len(), 3);
    assert_eq!(raw.arcs.len(), 2);
    assert_eq!(raw.arcs[0].road_class, RoadClass::Primary);
    assert_eq!(raw.arcs[0].from, NodeId::new(0));
    assert_eq!(raw.arcs[0].to, NodeId::new(1));
    assert_eq!(raw.arcs[1].from, NodeId::new(1));
    assert_eq!(raw.arcs[1].to, NodeId::new(2));
}
