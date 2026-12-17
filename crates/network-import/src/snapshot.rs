use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use crc32fast::Hasher;
use road_graph::{ArcId, ArcInput, Coords, GraphError, RoadGraph};
use thiserror::Error;

use crate::calibration::sha256_file;
use crate::geo::{Bbox, BboxError};
use crate::profile::{DiscreteTtf, ProfileError};
use crate::snapshot_codec::{
    LoadMode, load_internal, write_header, write_header_prefix, write_payload,
};
use crate::topology::CompressedNetwork;

/// Магические байты заголовка бинарного снимка дорожной сети (`NetworkSnapshot`).
pub const SNAPSHOT_MAGIC: [u8; 8] = *b"NIRSNAP\0";

/// Текущая версия бинарного формата `NetworkSnapshot`.
pub const SNAPSHOT_VERSION: u32 = 1;

/// Исходные параметры происхождения снимка, передаваемые при его сборке.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotSource {
    pub seed: u64,
    pub osm_sha256: [u8; 32],
    pub calibration_sha256: [u8; 32],
    pub bbox: Bbox,
}

/// Метаданные бинарного снимка дорожной сети (ADR 0002).
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotMetadata {
    pub magic: [u8; 8],
    pub version: u32,
    pub seed: u64,
    pub osm_sha256: [u8; 32],
    pub calibration_sha256: [u8; 32],
    pub bbox: Bbox,
    pub node_count: u32,
    pub arc_count: u32,
    pub dynamic_arc_count: u32,
    pub crc32: u32,
}

/// Отдельный слой полных полилиний дуг в формате CSR (`offsets` + плоский массив `Coords`).
///
/// Инвариант: полилиния каждой дуги содержит не менее 2 точек (`points(arc).len() >= 2`).
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct ArcGeometry {
    offsets: Box<[u32]>,
    points: Box<[Coords]>,
}

impl ArcGeometry {
    /// Строит слой геометрии из полилиний дуг в порядке `ArcId` (`0..arc_count`).
    pub fn build(polylines: &[Vec<Coords>]) -> Result<Self, SnapshotError> {
        let mut offsets = Vec::with_capacity(polylines.len() + 1);
        let total_points: usize = polylines.iter().map(Vec::len).sum();
        if u32::try_from(total_points).is_err() {
            return Err(SnapshotError::TooManyGeometryPoints);
        }
        let mut points = Vec::with_capacity(total_points);
        let mut cursor = 0_u32;
        offsets.push(cursor);
        for line in polylines {
            if line.len() < 2 {
                return Err(SnapshotError::CorruptPayload(
                    "полилиния дуги должна содержать не менее 2 точек".to_owned(),
                ));
            }
            points.extend_from_slice(line);
            cursor += u32::try_from(line.len()).expect("число точек проверено на u32");
            offsets.push(cursor);
        }
        Ok(Self {
            offsets: offsets.into_boxed_slice(),
            points: points.into_boxed_slice(),
        })
    }

    pub(crate) fn from_validated_raw(offsets: Box<[u32]>, points: Box<[Coords]>) -> Self {
        Self { offsets, points }
    }

    pub(crate) fn raw_offsets(&self) -> &[u32] {
        &self.offsets
    }

    pub(crate) fn raw_points(&self) -> &[Coords] {
        &self.points
    }

    pub fn arc_count(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn total_points(&self) -> usize {
        self.points.len()
    }

    /// Возвращает полную полилинию координат дуги от начальной до конечной вершины.
    ///
    /// # Panics
    /// Паникует, если `arc.as_usize() >= self.arc_count()`.
    pub fn points(&self, arc: ArcId) -> &[Coords] {
        let idx = arc.as_usize();
        let start = self.offsets[idx] as usize;
        let end = self.offsets[idx + 1] as usize;
        &self.points[start..end]
    }
}

/// Загруженный снимок дорожной сети: граф, слой геометрии дуг и метаданные (ADR 0002).
///
/// Не хранит дубликат дискретных профилей в памяти после загрузки с диска.
#[derive(Debug, Clone)]
#[must_use]
pub struct NetworkSnapshot {
    metadata: SnapshotMetadata,
    graph: RoadGraph,
    geometry: ArcGeometry,
}

/// Собранный снимок дорожной сети с целочисленными профилями, готовый к записи на диск.
#[derive(Debug, Clone)]
#[must_use]
pub struct BuiltSnapshot {
    snapshot: NetworkSnapshot,
    profiles: Box<[DiscreteTtf]>,
}

/// Ошибка записи, загрузки или проверки целостности `NetworkSnapshot`.
#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("ошибка ввода-вывода снимка: {0}")]
    Io(#[from] std::io::Error),
    #[error("недопустимая сигнатура файла снимка (ожидалось NIRSNAP)")]
    InvalidMagic,
    #[error("неподдерживаемая версия формата снимка: {0}")]
    UnsupportedVersion(u32),
    #[error(
        "контрольная сумма CRC32 не совпала: ожидалось {expected:#010x}, вычислено {actual:#010x}"
    )]
    ChecksumMismatch { expected: u32, actual: u32 },
    #[error("повреждённые данные снимка: {0}")]
    CorruptPayload(String),
    #[error("некорректная область Bbox в заголовке снимка: {0}")]
    InvalidBbox(#[from] BboxError),
    #[error("число точек геометрии превышает предел u32")]
    TooManyGeometryPoints,
    #[error("ошибка построения дорожного графа: {0}")]
    Graph(#[from] GraphError),
    #[error("ошибка профиля времени проезда: {0}")]
    Profile(#[from] ProfileError),
}

impl NetworkSnapshot {
    /// Собирает снимок дорожной сети из сжатой топологии и сгенерированных дискретных профилей.
    pub fn from_compressed(
        source: SnapshotSource,
        network: &CompressedNetwork,
        profiles: Vec<DiscreteTtf>,
    ) -> Result<BuiltSnapshot, SnapshotError> {
        BuiltSnapshot::from_compressed(source, network, profiles)
    }

    pub fn metadata(&self) -> &SnapshotMetadata {
        &self.metadata
    }

    pub fn graph(&self) -> &RoadGraph {
        &self.graph
    }

    pub fn geometry(&self) -> &ArcGeometry {
        &self.geometry
    }

    pub fn into_parts(self) -> (SnapshotMetadata, RoadGraph, ArcGeometry) {
        (self.metadata, self.graph, self.geometry)
    }

    /// Загружает полный снимок (граф и слой геометрии дуг) с проверкой CRC32 заголовка и тела.
    pub fn load(path: &Path) -> Result<Self, SnapshotError> {
        let file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let reader = BufReader::with_capacity(256 * 1024, file);
        let (metadata, graph, geometry) = load_internal(reader, file_len, LoadMode::Full)?;
        let geometry = geometry.expect("полная загрузка всегда возвращает слой геометрии");
        Ok(Self {
            metadata,
            graph,
            geometry,
        })
    }

    /// Загружает только метаданные и `RoadGraph` без выделения памяти под геометрию дуг.
    ///
    /// Контрольная сумма CRC32 проверяется для заголовка и всего файла целиком.
    pub fn load_graph_only(path: &Path) -> Result<(SnapshotMetadata, RoadGraph), SnapshotError> {
        let file = File::open(path)?;
        let file_len = file.metadata()?.len();
        let reader = BufReader::with_capacity(256 * 1024, file);
        let (metadata, graph, _) = load_internal(reader, file_len, LoadMode::GraphOnly)?;
        Ok((metadata, graph))
    }
}

impl BuiltSnapshot {
    /// Собирает снимок из сжатой топологии и целочисленных профилей, вычисляя CRC32
    /// по полям заголовка `0..132` и всей бинарной полезной нагрузке.
    pub fn from_compressed(
        source: SnapshotSource,
        network: &CompressedNetwork,
        profiles: Vec<DiscreteTtf>,
    ) -> Result<Self, SnapshotError> {
        if network.arcs.len() != profiles.len() {
            return Err(SnapshotError::CorruptPayload(
                "число дуг не совпадает с числом профилей".to_owned(),
            ));
        }
        let node_count =
            u32::try_from(network.coords.len()).map_err(|_| GraphError::TooManyNodes)?;
        let arc_count = u32::try_from(network.arcs.len()).map_err(|_| GraphError::TooManyArcs)?;

        let mut order: Vec<usize> = (0..network.arcs.len()).collect();
        order.sort_by_key(|&idx| network.arcs[idx].from);

        let mut slots: Vec<Option<DiscreteTtf>> = profiles.into_iter().map(Some).collect();
        let mut arc_inputs = Vec::with_capacity(network.arcs.len());
        let mut polylines = Vec::with_capacity(network.arcs.len());
        let mut ordered_profiles = Vec::with_capacity(network.arcs.len());
        let mut dynamic_arc_count = 0_u32;

        for idx in order {
            let arc = &network.arcs[idx];
            let profile = slots[idx]
                .take()
                .expect("каждый индекс перестановки встречается ровно один раз");
            if !profile.is_constant() {
                dynamic_arc_count += 1;
            }
            let ttf = profile.to_ttf()?;
            arc_inputs.push(ArcInput {
                from: arc.from,
                to: arc.to,
                ttf,
            });
            polylines.push(arc.geometry.clone());
            ordered_profiles.push(profile);
        }

        let graph = RoadGraph::build(network.coords.clone(), arc_inputs)?;
        let geometry = ArcGeometry::build(&polylines)?;
        let geom_points = u32::try_from(geometry.total_points())
            .map_err(|_| SnapshotError::TooManyGeometryPoints)?;
        let profiles_box = ordered_profiles.into_boxed_slice();

        let mut metadata = SnapshotMetadata {
            magic: SNAPSHOT_MAGIC,
            version: SNAPSHOT_VERSION,
            seed: source.seed,
            osm_sha256: source.osm_sha256,
            calibration_sha256: source.calibration_sha256,
            bbox: source.bbox,
            node_count,
            arc_count,
            dynamic_arc_count,
            crc32: 0,
        };

        let mut crc_sink = CrcSink::new(Hasher::new());
        write_header_prefix(&mut crc_sink, &metadata, geom_points)?;
        write_payload(&mut crc_sink, &graph, &profiles_box, &geometry)?;
        metadata.crc32 = crc_sink.finalize();

        Ok(Self {
            snapshot: NetworkSnapshot {
                metadata,
                graph,
                geometry,
            },
            profiles: profiles_box,
        })
    }

    pub fn metadata(&self) -> &SnapshotMetadata {
        self.snapshot.metadata()
    }

    pub fn graph(&self) -> &RoadGraph {
        self.snapshot.graph()
    }

    pub fn geometry(&self) -> &ArcGeometry {
        self.snapshot.geometry()
    }

    pub fn into_snapshot(self) -> NetworkSnapshot {
        self.snapshot
    }

    /// Сохраняет снимок дорожной сети на диск в бинарном формате `NetworkSnapshot`.
    pub fn save(&self, path: &Path) -> Result<(), SnapshotError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let file = File::create(path)?;
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        let geom_points = u32::try_from(self.snapshot.geometry.total_points())
            .map_err(|_| SnapshotError::TooManyGeometryPoints)?;
        write_header(&mut writer, &self.snapshot.metadata, geom_points)?;
        write_payload(
            &mut writer,
            &self.snapshot.graph,
            &self.profiles,
            &self.snapshot.geometry,
        )?;
        writer.flush()?;
        Ok(())
    }
}

/// Вычисляет SHA-256 файла бинарного снимка для привязки кэша индексов и манифеста замеров.
pub fn snapshot_sha256(path: &Path) -> Result<[u8; 32], SnapshotError> {
    Ok(sha256_file(path)?)
}

struct CrcSink(Hasher);

impl CrcSink {
    fn new(hasher: Hasher) -> Self {
        Self(hasher)
    }

    fn finalize(self) -> u32 {
        self.0.finalize()
    }
}

impl Write for CrcSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
