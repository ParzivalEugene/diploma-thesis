use std::collections::BTreeSet;

use network_import::{ArcGeometry, polyline_length_meters};
use road_graph::{ArcId, Coords, NodeId, RoadGraph};

use crate::protocol::GeoJsonLineString;

/// Собирает `GeoJSON` `LineString` (в порядке `[lon, lat]`) и длину маршрута в километрах
/// по полным полилиниям дуг из `ArcGeometry`, убирая дублирующиеся стыковые вершины.
pub(crate) fn build_route_geometry(
    graph: &RoadGraph,
    geometry: &ArcGeometry,
    source: NodeId,
    arcs: &[ArcId],
) -> (GeoJsonLineString, f64) {
    if arcs.is_empty() {
        let point = to_geojson_coord(graph.coords(source));
        return (
            GeoJsonLineString {
                kind: "LineString".to_owned(),
                coordinates: vec![point, point],
            },
            0.0,
        );
    }

    let mut coords: Vec<[f64; 2]> = Vec::new();
    let mut distance_m = 0.0_f64;

    for &arc in arcs {
        let line = geometry.points(arc);
        distance_m += polyline_length_meters(line);
        let first_pt = to_geojson_coord(line[0]);
        let skip = usize::from(
            coords
                .last()
                .is_some_and(|&prev| coords_close(prev, first_pt)),
        );
        for &pt in &line[skip..] {
            coords.push(to_geojson_coord(pt));
        }
    }

    if coords.len() == 1 {
        coords.push(coords[0]);
    }

    (
        GeoJsonLineString {
            kind: "LineString".to_owned(),
            coordinates: coords,
        },
        distance_m / 1000.0,
    )
}

/// Равномерно прореживает `search_space` до `max_points` точек в формате `[lon, lat]`,
/// сохраняя начальную и конечную вершину поиска при `max_points >= 2`.
pub(crate) fn sample_search_space(
    graph: &RoadGraph,
    nodes: &[NodeId],
    max_points: usize,
) -> Vec<[f64; 2]> {
    if nodes.is_empty() || max_points == 0 {
        return Vec::new();
    }
    if nodes.len() <= max_points {
        return nodes
            .iter()
            .map(|&node| to_geojson_coord(graph.coords(node)))
            .collect();
    }
    if max_points == 1 {
        return vec![to_geojson_coord(graph.coords(nodes[0]))];
    }

    let last = nodes.len() - 1;
    let denom = max_points - 1;
    let mut sampled = Vec::with_capacity(max_points);
    for slot in 0..max_points {
        let index = slot * last / denom;
        sampled.push(to_geojson_coord(graph.coords(nodes[index])));
    }
    sampled
}

/// Вычисляет коэффициент Жаккара по множеству дуг двух маршрутов (`1.0` — полная идентичность).
pub(crate) fn arc_jaccard_overlap(first: &[ArcId], second: &[ArcId]) -> f64 {
    if first.is_empty() && second.is_empty() {
        return 1.0;
    }
    let set_a: BTreeSet<ArcId> = first.iter().copied().collect();
    let set_b: BTreeSet<ArcId> = second.iter().copied().collect();
    let intersection = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count();
    if union == 0 {
        return 1.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "число дуг в маршруте много меньше 2^53"
    )]
    {
        (intersection as f64) / (union as f64)
    }
}

fn to_geojson_coord(coords: Coords) -> [f64; 2] {
    [coords.lon(), coords.lat()]
}

fn coords_close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-12 && (a[1] - b[1]).abs() <= 1e-12
}
