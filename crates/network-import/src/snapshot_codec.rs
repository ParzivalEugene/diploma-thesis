use std::io::{Cursor, Read, Write};

use crc32fast::Hasher;
use road_graph::{ArcInput, Coords, NodeId, RoadGraph};

use crate::geo::Bbox;
use crate::profile::DiscreteTtf;
use crate::snapshot::{
    ArcGeometry, SNAPSHOT_MAGIC, SNAPSHOT_VERSION, SnapshotError, SnapshotMetadata,
};

const HEADER_PREFIX_BYTES: usize = 132;
const HEADER_BYTES: u64 = 136;
const TAG_CONSTANT: u8 = 0;
const TAG_PIECEWISE: u8 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadMode {
    Full,
    GraphOnly,
}

pub(crate) type LoadedParts = (SnapshotMetadata, RoadGraph, Option<ArcGeometry>);

pub(crate) fn load_internal<R: Read>(
    mut raw_reader: R,
    file_len: u64,
    mode: LoadMode,
) -> Result<LoadedParts, SnapshotError> {
    if file_len < HEADER_BYTES {
        return Err(SnapshotError::CorruptPayload(
            "размер файла меньше заголовка снимка".to_owned(),
        ));
    }

    let (metadata, geom_point_count, header_hasher) = read_header(&mut raw_reader)?;
    let payload_len = file_len - HEADER_BYTES;
    validate_header_bounds(&metadata, geom_point_count, payload_len)?;

    let mut reader = CrcReader::new(raw_reader, header_hasher);
    let node_count = metadata.node_count as usize;
    let arc_count = metadata.arc_count as usize;

    let coords = read_vec(&mut reader, node_count, read_coords)?;
    let first_out = read_vec(&mut reader, node_count + 1, read_u32)?;
    validate_offsets(&first_out, metadata.arc_count, "first_out")?;
    let heads = read_vec(&mut reader, arc_count, read_u32)?;
    for &head in &heads {
        if head >= metadata.node_count {
            return Err(SnapshotError::CorruptPayload(format!(
                "конечная вершина дуги {head} вне диапазона 0..{node_count}"
            )));
        }
    }

    let mut arc_inputs = Vec::with_capacity(arc_count);
    let mut dynamic_seen = 0_u32;

    for from_idx in 0..node_count {
        let start = first_out[from_idx] as usize;
        let end = first_out[from_idx + 1] as usize;
        let from_id = NodeId::new(u32::try_from(from_idx).expect("индекс вершины умещается в u32"));
        for &head in &heads[start..end] {
            let profile = read_profile(&mut reader)?;
            if !profile.is_constant() {
                dynamic_seen += 1;
            }
            let ttf = profile.to_ttf()?;
            arc_inputs.push(ArcInput {
                from: from_id,
                to: NodeId::new(head),
                ttf,
            });
        }
    }

    if dynamic_seen != metadata.dynamic_arc_count {
        return Err(SnapshotError::CorruptPayload(format!(
            "число динамических дуг {dynamic_seen} не совпадает с заголовком {}",
            metadata.dynamic_arc_count
        )));
    }

    let geometry = match mode {
        LoadMode::Full => Some(read_geometry(&mut reader, arc_count, geom_point_count)?),
        LoadMode::GraphOnly => {
            let geom_bytes =
                (u64::from(metadata.arc_count) + 1) * 4 + u64::from(geom_point_count) * 16;
            drain_exact(&mut reader, geom_bytes)?;
            None
        }
    };

    let mut trailing = [0_u8; 1];
    if reader.read(&mut trailing)? != 0 {
        return Err(SnapshotError::CorruptPayload(
            "обнаружены лишние байты в конце файла снимка".to_owned(),
        ));
    }

    let actual_crc = reader.finalize();
    if actual_crc != metadata.crc32 {
        return Err(SnapshotError::ChecksumMismatch {
            expected: metadata.crc32,
            actual: actual_crc,
        });
    }

    let graph = RoadGraph::build(coords, arc_inputs)?;
    Ok((metadata, graph, geometry))
}

pub(crate) fn write_header_prefix<W: Write>(
    writer: &mut W,
    meta: &SnapshotMetadata,
    geom_point_count: u32,
) -> Result<(), SnapshotError> {
    writer.write_all(&meta.magic)?;
    writer.write_all(&meta.version.to_le_bytes())?;
    writer.write_all(&meta.seed.to_le_bytes())?;
    writer.write_all(&meta.osm_sha256)?;
    writer.write_all(&meta.calibration_sha256)?;
    writer.write_all(&meta.bbox.min_lat().to_le_bytes())?;
    writer.write_all(&meta.bbox.max_lat().to_le_bytes())?;
    writer.write_all(&meta.bbox.min_lon().to_le_bytes())?;
    writer.write_all(&meta.bbox.max_lon().to_le_bytes())?;
    writer.write_all(&meta.node_count.to_le_bytes())?;
    writer.write_all(&meta.arc_count.to_le_bytes())?;
    writer.write_all(&meta.dynamic_arc_count.to_le_bytes())?;
    writer.write_all(&geom_point_count.to_le_bytes())?;
    Ok(())
}

pub(crate) fn write_header<W: Write>(
    writer: &mut W,
    meta: &SnapshotMetadata,
    geom_point_count: u32,
) -> Result<(), SnapshotError> {
    write_header_prefix(writer, meta, geom_point_count)?;
    writer.write_all(&meta.crc32.to_le_bytes())?;
    Ok(())
}

pub(crate) fn write_payload<W: Write>(
    writer: &mut W,
    graph: &RoadGraph,
    profiles: &[DiscreteTtf],
    geometry: &ArcGeometry,
) -> Result<(), SnapshotError> {
    let node_count = graph.node_count();
    for v in 0..node_count {
        let coords = graph.coords(NodeId::new(
            u32::try_from(v).expect("индекс вершины умещается в u32"),
        ));
        writer.write_all(&coords.lat().to_le_bytes())?;
        writer.write_all(&coords.lon().to_le_bytes())?;
    }

    let mut first_out_cursor = 0_u32;
    writer.write_all(&first_out_cursor.to_le_bytes())?;
    for v in 0..node_count {
        let node = NodeId::new(u32::try_from(v).expect("индекс вершины умещается в u32"));
        let deg = u32::try_from(graph.outgoing(node).count()).expect("степень умещается в u32");
        first_out_cursor += deg;
        writer.write_all(&first_out_cursor.to_le_bytes())?;
    }

    for v in 0..node_count {
        let node = NodeId::new(u32::try_from(v).expect("индекс вершины умещается в u32"));
        for (_, head) in graph.outgoing(node) {
            writer.write_all(&head.as_u32().to_le_bytes())?;
        }
    }

    for profile in profiles {
        match profile {
            DiscreteTtf::Constant(ms) => {
                writer.write_all(&[TAG_CONSTANT])?;
                writer.write_all(&ms.to_le_bytes())?;
            }
            DiscreteTtf::Piecewise(points) => {
                let count = u16::try_from(points.len()).map_err(|_| {
                    SnapshotError::CorruptPayload(
                        "число опорных точек TTF превышает u16".to_owned(),
                    )
                })?;
                writer.write_all(&[TAG_PIECEWISE])?;
                writer.write_all(&count.to_le_bytes())?;
                for &(at_ms, travel_ms) in points {
                    writer.write_all(&at_ms.to_le_bytes())?;
                    writer.write_all(&travel_ms.to_le_bytes())?;
                }
            }
        }
    }

    for &offset in geometry.raw_offsets() {
        writer.write_all(&offset.to_le_bytes())?;
    }
    for &point in geometry.raw_points() {
        writer.write_all(&point.lat().to_le_bytes())?;
        writer.write_all(&point.lon().to_le_bytes())?;
    }
    Ok(())
}

fn read_header<R: Read>(reader: &mut R) -> Result<(SnapshotMetadata, u32, Hasher), SnapshotError> {
    let prefix = read_array::<_, HEADER_PREFIX_BYTES>(reader)?;
    let crc32 = read_u32(reader)?;

    let mut hasher = Hasher::new();
    hasher.update(&prefix);

    let mut cursor = Cursor::new(prefix);
    let magic = read_array::<_, 8>(&mut cursor)?;
    if magic != SNAPSHOT_MAGIC {
        return Err(SnapshotError::InvalidMagic);
    }
    let version = read_u32(&mut cursor)?;
    if version != SNAPSHOT_VERSION {
        return Err(SnapshotError::UnsupportedVersion(version));
    }
    let seed = read_u64(&mut cursor)?;
    let osm_sha256 = read_array::<_, 32>(&mut cursor)?;
    let calibration_sha256 = read_array::<_, 32>(&mut cursor)?;
    let bbox = Bbox::new(
        read_f64(&mut cursor)?,
        read_f64(&mut cursor)?,
        read_f64(&mut cursor)?,
        read_f64(&mut cursor)?,
    )?;
    let node_count = read_u32(&mut cursor)?;
    let arc_count = read_u32(&mut cursor)?;
    let dynamic_arc_count = read_u32(&mut cursor)?;
    let geom_point_count = read_u32(&mut cursor)?;

    let meta = SnapshotMetadata {
        magic,
        version,
        seed,
        osm_sha256,
        calibration_sha256,
        bbox,
        node_count,
        arc_count,
        dynamic_arc_count,
        crc32,
    };
    Ok((meta, geom_point_count, hasher))
}

fn validate_header_bounds(
    meta: &SnapshotMetadata,
    geom_point_count: u32,
    payload_len: u64,
) -> Result<(), SnapshotError> {
    let min_nodes_bytes = u64::from(meta.node_count) * 16;
    let min_csr_bytes = (u64::from(meta.node_count) + 1) * 4 + u64::from(meta.arc_count) * 4;
    let min_geom_bytes = (u64::from(meta.arc_count) + 1) * 4 + u64::from(geom_point_count) * 16;
    let min_total = min_nodes_bytes
        .saturating_add(min_csr_bytes)
        .saturating_add(min_geom_bytes);
    if min_total > payload_len || meta.dynamic_arc_count > meta.arc_count {
        return Err(SnapshotError::CorruptPayload(
            "счётчики в заголовке превышают размер файла снимка".to_owned(),
        ));
    }
    Ok(())
}

fn read_profile<R: Read>(reader: &mut R) -> Result<DiscreteTtf, SnapshotError> {
    let [tag] = read_array(reader)?;
    match tag {
        TAG_CONSTANT => Ok(DiscreteTtf::Constant(read_u32(reader)?)),
        TAG_PIECEWISE => {
            let count = usize::from(read_u16(reader)?);
            let points = read_vec(reader, count, |r| Ok((read_u32(r)?, read_u32(r)?)))?;
            Ok(DiscreteTtf::Piecewise(points))
        }
        other => Err(SnapshotError::CorruptPayload(format!(
            "неизвестный тип профиля TTF: {other}"
        ))),
    }
}

fn read_geometry<R: Read>(
    reader: &mut R,
    arc_count: usize,
    point_count: u32,
) -> Result<ArcGeometry, SnapshotError> {
    let offsets = read_vec(reader, arc_count + 1, read_u32)?;
    validate_offsets(&offsets, point_count, "geometry.offsets")?;
    for pair in offsets.windows(2) {
        if pair[1] - pair[0] < 2 {
            return Err(SnapshotError::CorruptPayload(
                "полилиния дуги в снимке содержит менее 2 точек".to_owned(),
            ));
        }
    }
    let points = read_vec(reader, point_count as usize, read_coords)?;
    Ok(ArcGeometry::from_validated_raw(
        offsets.into_boxed_slice(),
        points.into_boxed_slice(),
    ))
}

fn read_vec<R: Read, T>(
    reader: &mut R,
    count: usize,
    mut read_item: impl FnMut(&mut R) -> Result<T, SnapshotError>,
) -> Result<Vec<T>, SnapshotError> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(read_item(reader)?);
    }
    Ok(out)
}

fn validate_offsets(offsets: &[u32], expected_end: u32, name: &str) -> Result<(), SnapshotError> {
    if offsets.first().copied() != Some(0) || offsets.last().copied() != Some(expected_end) {
        return Err(SnapshotError::CorruptPayload(format!(
            "некорректные границы массива {name}"
        )));
    }
    for pair in offsets.windows(2) {
        if pair[0] > pair[1] {
            return Err(SnapshotError::CorruptPayload(format!(
                "нарушена монотонность массива {name}"
            )));
        }
    }
    Ok(())
}

fn drain_exact<R: Read>(reader: &mut R, mut remaining: u64) -> Result<(), SnapshotError> {
    let mut scratch = [0_u8; 8192];
    while remaining > 0 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "длина буфера не превышает 8 КБ"
        )]
        let want = remaining.min(scratch.len() as u64) as usize;
        reader.read_exact(&mut scratch[..want])?;
        remaining -= want as u64;
    }
    Ok(())
}

fn read_array<R: Read, const N: usize>(reader: &mut R) -> Result<[u8; N], SnapshotError> {
    let mut buf = [0_u8; N];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

fn read_coords<R: Read>(reader: &mut R) -> Result<Coords, SnapshotError> {
    Ok(Coords::new(read_f64(reader)?, read_f64(reader)?)?)
}

fn read_u16<R: Read>(reader: &mut R) -> Result<u16, SnapshotError> {
    Ok(u16::from_le_bytes(read_array(reader)?))
}

fn read_u32<R: Read>(reader: &mut R) -> Result<u32, SnapshotError> {
    Ok(u32::from_le_bytes(read_array(reader)?))
}

fn read_u64<R: Read>(reader: &mut R) -> Result<u64, SnapshotError> {
    Ok(u64::from_le_bytes(read_array(reader)?))
}

fn read_f64<R: Read>(reader: &mut R) -> Result<f64, SnapshotError> {
    Ok(f64::from_le_bytes(read_array(reader)?))
}

struct CrcReader<R> {
    inner: R,
    hasher: Hasher,
}

impl<R> CrcReader<R> {
    fn new(inner: R, hasher: Hasher) -> Self {
        Self { inner, hasher }
    }

    fn finalize(self) -> u32 {
        self.hasher.finalize()
    }
}

impl<R: Read> Read for CrcReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
        }
        Ok(n)
    }
}
