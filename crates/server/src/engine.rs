use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use network_import::{NetworkSnapshot, SnapshotError, haversine_meters, snapshot_sha256};
use road_graph::{Coords, NodeId, RoadGraph, Timestamp};
use routing::{AltIndex, CacheError, ChIndex, LandmarkSelection};
use thiserror::Error;

use crate::presets::{PresetRoute, filter_presets_for_bbox};
use crate::worker::{ComparisonOutcome, RoutingWorker, ShiftOutcome, WorkerClosed};

/// Число ориентиров Farthest-выборки для индекса ALT на сервере визуализации.
pub const ALT_LANDMARK_COUNT: usize = 16;

/// Параметры загрузки снимка дорожной сети и кэшей ускоряющих индексов.
#[derive(Debug, Clone)]
pub struct LoadConfig {
    pub snapshot_path: PathBuf,
    pub alt_cache_path: PathBuf,
    pub ch_cache_path: PathBuf,
    pub presets: Vec<PresetRoute>,
}

/// Источник получения индекса при запуске сервера.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheLoadStatus {
    LoadedFromCache,
    BuiltAndSaved,
    BuiltInMemory,
}

/// Диагностическая сводка загруженного или построенного индекса.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadedIndexInfo {
    pub status: CacheLoadStatus,
    pub elapsed: Duration,
    pub memory_bytes: usize,
    pub cache_bytes: u64,
}

/// Ошибки инициализации маршрутного движка сервера.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("не удалось загрузить снимок дорожной сети: {0}")]
    Snapshot(#[from] SnapshotError),
    #[error("не удалось сохранить кэш индекса: {0}")]
    CacheSave(#[from] CacheError),
    #[error("снимок дорожной сети не содержит вершин")]
    EmptyGraph,
    #[error("не удалось запустить рабочий поток маршрутизации: {0}")]
    WorkerSpawn(std::io::Error),
}

/// Загруженные данные сети, ускоряющие индексы и выделенный поток исполнения запросов.
pub struct RoutingEngine {
    data: Arc<EngineData>,
    worker: RoutingWorker,
}

pub(crate) struct EngineData {
    pub(crate) snapshot: NetworkSnapshot,
    pub(crate) snapshot_hash: [u8; 32],
    pub(crate) alt_index: AltIndex,
    pub(crate) ch_index: ChIndex,
    pub(crate) alt_info: LoadedIndexInfo,
    pub(crate) ch_info: LoadedIndexInfo,
    pub(crate) unit_coords: Box<[[f64; 3]]>,
    pub(crate) presets: Vec<PresetRoute>,
}

impl RoutingEngine {
    /// Загружает снимок дорожной сети с полной геометрией дуг, поднимает или строит
    /// `AltIndex` (K=16 Farthest) и `ChIndex`, а также запускает поток маршрутизации.
    pub fn load(config: &LoadConfig) -> Result<Self, EngineError> {
        let snapshot = NetworkSnapshot::load(&config.snapshot_path)?;
        if snapshot.graph().node_count() == 0 {
            return Err(EngineError::EmptyGraph);
        }
        let hash = snapshot_sha256(&config.snapshot_path)?;

        let (alt_index, alt_info) =
            load_or_build_alt(snapshot.graph(), hash, &config.alt_cache_path)?;
        let (ch_index, ch_info) = load_or_build_ch(snapshot.graph(), hash, &config.ch_cache_path)?;

        Self::from_parts(
            snapshot,
            hash,
            alt_index,
            alt_info,
            ch_index,
            ch_info,
            &config.presets,
        )
    }

    /// Создаёт движок из уже собранных в памяти снимка и индексов (удобно для тестов).
    pub fn from_in_memory(
        snapshot: NetworkSnapshot,
        snapshot_hash: [u8; 32],
        alt_index: AltIndex,
        ch_index: ChIndex,
        presets: &[PresetRoute],
    ) -> Result<Self, EngineError> {
        if snapshot.graph().node_count() == 0 {
            return Err(EngineError::EmptyGraph);
        }
        let alt_info = LoadedIndexInfo {
            status: CacheLoadStatus::BuiltInMemory,
            elapsed: Duration::ZERO,
            memory_bytes: alt_index.memory_bytes(),
            cache_bytes: 0,
        };
        let ch_info = LoadedIndexInfo {
            status: CacheLoadStatus::BuiltInMemory,
            elapsed: Duration::ZERO,
            memory_bytes: ch_index.memory_bytes(),
            cache_bytes: 0,
        };
        Self::from_parts(
            snapshot,
            snapshot_hash,
            alt_index,
            alt_info,
            ch_index,
            ch_info,
            presets,
        )
    }

    fn from_parts(
        snapshot: NetworkSnapshot,
        snapshot_hash: [u8; 32],
        alt_index: AltIndex,
        alt_info: LoadedIndexInfo,
        ch_index: ChIndex,
        ch_info: LoadedIndexInfo,
        presets: &[PresetRoute],
    ) -> Result<Self, EngineError> {
        let unit_coords = build_unit_coords(snapshot.graph());
        let bbox = snapshot.metadata().bbox;
        let filtered_presets = filter_presets_for_bbox(presets, bbox);
        let data = Arc::new(EngineData {
            snapshot,
            snapshot_hash,
            alt_index,
            ch_index,
            alt_info,
            ch_info,
            unit_coords,
            presets: filtered_presets,
        });
        let worker = RoutingWorker::spawn(Arc::clone(&data))?;
        Ok(Self { data, worker })
    }

    pub fn snapshot(&self) -> &NetworkSnapshot {
        &self.data.snapshot
    }

    pub fn snapshot_hash(&self) -> [u8; 32] {
        self.data.snapshot_hash
    }

    pub fn alt_index(&self) -> &AltIndex {
        &self.data.alt_index
    }

    pub fn ch_index(&self) -> &ChIndex {
        &self.data.ch_index
    }

    pub fn alt_info(&self) -> LoadedIndexInfo {
        self.data.alt_info
    }

    pub fn ch_info(&self) -> LoadedIndexInfo {
        self.data.ch_info
    }

    pub fn presets(&self) -> &[PresetRoute] {
        &self.data.presets
    }

    /// Находит ближайшую вершину графа к точке `target` по точному геодезическому расстоянию
    /// (максимум скалярного произведения на единичной сфере) и возвращает `(NodeId, метры)`.
    pub fn nearest_node(&self, target: Coords) -> (NodeId, f64) {
        let query = to_unit_sphere(target);
        let mut best_idx = 0_usize;
        let mut best_dot = f64::NEG_INFINITY;
        for (idx, &[x, y, z]) in self.data.unit_coords.iter().enumerate() {
            let dot = x * query[0] + y * query[1] + z * query[2];
            if dot > best_dot {
                best_dot = dot;
                best_idx = idx;
            }
        }
        let node =
            NodeId::new(u32::try_from(best_idx).expect("число вершин графа умещается в u32"));
        let dist_m = haversine_meters(target, self.data.snapshot.graph().coords(node));
        (node, dist_m)
    }

    pub(crate) async fn run_compare(
        &self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Result<Option<ComparisonOutcome>, WorkerClosed> {
        self.worker.compare(source, target, departure).await
    }

    pub(crate) async fn run_shift(
        &self,
        source: NodeId,
        target: NodeId,
        night_departure: Timestamp,
        peak_departure: Timestamp,
    ) -> Result<Option<ShiftOutcome>, WorkerClosed> {
        self.worker
            .shift(source, target, night_departure, peak_departure)
            .await
    }
}

fn load_or_build_alt(
    graph: &RoadGraph,
    snapshot_hash: [u8; 32],
    cache_path: &Path,
) -> Result<(AltIndex, LoadedIndexInfo), EngineError> {
    let started = Instant::now();
    if let Ok(index) = AltIndex::load_cache(cache_path, snapshot_hash) {
        let info = LoadedIndexInfo {
            status: CacheLoadStatus::LoadedFromCache,
            elapsed: started.elapsed(),
            memory_bytes: index.memory_bytes(),
            cache_bytes: file_len_or_zero(cache_path),
        };
        return Ok((index, info));
    }
    let index = AltIndex::build(graph, ALT_LANDMARK_COUNT, LandmarkSelection::Farthest);
    index.save_cache(cache_path, snapshot_hash)?;
    let info = LoadedIndexInfo {
        status: CacheLoadStatus::BuiltAndSaved,
        elapsed: started.elapsed(),
        memory_bytes: index.memory_bytes(),
        cache_bytes: file_len_or_zero(cache_path),
    };
    Ok((index, info))
}

fn load_or_build_ch(
    graph: &RoadGraph,
    snapshot_hash: [u8; 32],
    cache_path: &Path,
) -> Result<(ChIndex, LoadedIndexInfo), EngineError> {
    let started = Instant::now();
    if let Ok(index) = ChIndex::load_cache(cache_path, snapshot_hash) {
        let info = LoadedIndexInfo {
            status: CacheLoadStatus::LoadedFromCache,
            elapsed: started.elapsed(),
            memory_bytes: index.memory_bytes(),
            cache_bytes: file_len_or_zero(cache_path),
        };
        return Ok((index, info));
    }
    let index = ChIndex::build(graph);
    index.save_cache(cache_path, snapshot_hash)?;
    let info = LoadedIndexInfo {
        status: CacheLoadStatus::BuiltAndSaved,
        elapsed: started.elapsed(),
        memory_bytes: index.memory_bytes(),
        cache_bytes: file_len_or_zero(cache_path),
    };
    Ok((index, info))
}

fn file_len_or_zero(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

fn build_unit_coords(graph: &RoadGraph) -> Box<[[f64; 3]]> {
    (0..graph.node_count())
        .map(|idx| {
            let node = NodeId::new(u32::try_from(idx).expect("индекс вершины умещается в u32"));
            to_unit_sphere(graph.coords(node))
        })
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

fn to_unit_sphere(coords: Coords) -> [f64; 3] {
    let lat = coords.lat().to_radians();
    let lon = coords.lon().to_radians();
    let cos_lat = lat.cos();
    [cos_lat * lon.cos(), cos_lat * lon.sin(), lat.sin()]
}
