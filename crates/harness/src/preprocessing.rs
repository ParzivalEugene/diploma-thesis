use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use road_graph::RoadGraph;
use routing::{AltIndex, CacheError, ChIndex, LandmarkSelection};
use serde::{Deserialize, Serialize};

use crate::benchmark::ProgressObserver;
use crate::stats::{AlgorithmId, bytes_to_mib, summarize_f64};

/// Строка таблицы предобработки и потребления памяти (`preprocessing.csv`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreprocessingRow {
    pub algorithm: AlgorithmId,
    pub index_name: String,
    pub repeats: usize,
    pub median_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub mean_ms: f64,
    pub memory_bytes: usize,
    pub memory_mib: f64,
    pub shortcuts: usize,
    pub landmarks: usize,
}

/// Метаданные сохранённого бинарного кэша маршрутного индекса.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheArtifact {
    pub algorithm: AlgorithmId,
    pub file_name: String,
    pub size_bytes: u64,
    pub size_mib: f64,
}

pub(crate) struct BuiltIndexes {
    pub(crate) alt_f8: AltIndex,
    pub(crate) alt_f16: AltIndex,
    pub(crate) alt_r16: AltIndex,
    pub(crate) ch: ChIndex,
    pub(crate) rows: Vec<PreprocessingRow>,
    pub(crate) caches: Vec<CacheArtifact>,
}

/// Замеряет `repeats` построений с нуля всех индексов (`ALT-F8`, `ALT-F16`, `ALT-R16`, `CH`)
/// и при заданном `cache_dir` сохраняет бинарные кэши `ALT-F16` и `CH`.
pub(crate) fn run_preprocessing(
    graph: &RoadGraph,
    repeats: usize,
    seed: u64,
    cache_dir: Option<&Path>,
    snapshot_stem: &str,
    snapshot_hash: [u8; 32],
    observer: &mut impl ProgressObserver,
) -> Result<BuiltIndexes, CacheError> {
    let mut rows = Vec::with_capacity(4);

    observer.on_stage("Блок 1/5: предобработка ALT (K=8, Farthest)");
    let (alt_f8, row_f8) = bench_alt(
        graph,
        AlgorithmId::TdAltF8,
        "ALT-F8",
        8,
        LandmarkSelection::Farthest,
        repeats,
    );
    rows.push(row_f8);

    observer.on_stage("Блок 1/5: предобработка ALT (K=16, Farthest)");
    let (alt_f16, row_f16) = bench_alt(
        graph,
        AlgorithmId::TdAltF16,
        "ALT-F16",
        16,
        LandmarkSelection::Farthest,
        repeats,
    );
    rows.push(row_f16);

    observer.on_stage("Блок 1/5: предобработка ALT (K=16, Random)");
    let (alt_r16, row_r16) = bench_alt(
        graph,
        AlgorithmId::TdAltR16,
        "ALT-R16",
        16,
        LandmarkSelection::Random { seed },
        repeats,
    );
    rows.push(row_r16);

    observer.on_stage("Блок 1/5: предобработка CH (w_min)");
    let (ch, row_ch) = bench_ch(graph, repeats);
    rows.push(row_ch);

    let mut caches = Vec::new();
    if let Some(dir) = cache_dir {
        observer.on_stage("Сохранение бинарных кэшей AltIndex (K=16 Farthest) и ChIndex");
        let alt_file = format!("{snapshot_stem}.alt16.cache");
        let alt_path = dir.join(&alt_file);
        alt_f16.save_cache(&alt_path, snapshot_hash)?;
        caches.push(cache_artifact(AlgorithmId::TdAltF16, alt_file, &alt_path)?);

        let ch_file = format!("{snapshot_stem}.ch.cache");
        let ch_path = dir.join(&ch_file);
        ch.save_cache(&ch_path, snapshot_hash)?;
        caches.push(cache_artifact(
            AlgorithmId::TdChPotentials,
            ch_file,
            &ch_path,
        )?);
    }

    Ok(BuiltIndexes {
        alt_f8,
        alt_f16,
        alt_r16,
        ch,
        rows,
        caches,
    })
}

fn bench_alt(
    graph: &RoadGraph,
    algorithm: AlgorithmId,
    index_name: &str,
    landmark_count: usize,
    selection: LandmarkSelection,
    repeats: usize,
) -> (AltIndex, PreprocessingRow) {
    let mut times_ms = Vec::with_capacity(repeats);
    let mut last_index = None;
    for _ in 0..repeats {
        let start = Instant::now();
        let index = black_box(AltIndex::build(graph, landmark_count, selection));
        times_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        last_index = Some(index);
    }
    let index = last_index.expect("число повторов предобработки положительно");
    let dist = summarize_f64(&times_ms);
    let memory_bytes = index.memory_bytes();
    let row = PreprocessingRow {
        algorithm,
        index_name: index_name.to_owned(),
        repeats,
        median_ms: dist.p50,
        min_ms: dist.min,
        max_ms: dist.max,
        mean_ms: dist.mean,
        memory_bytes,
        memory_mib: bytes_to_mib(memory_bytes),
        shortcuts: 0,
        landmarks: index.landmark_count(),
    };
    (index, row)
}

fn bench_ch(graph: &RoadGraph, repeats: usize) -> (ChIndex, PreprocessingRow) {
    let mut times_ms = Vec::with_capacity(repeats);
    let mut last_index = None;
    for _ in 0..repeats {
        let start = Instant::now();
        let index = black_box(ChIndex::build(graph));
        times_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        last_index = Some(index);
    }
    let index = last_index.expect("число повторов предобработки положительно");
    let dist = summarize_f64(&times_ms);
    let memory_bytes = index.memory_bytes();
    let row = PreprocessingRow {
        algorithm: AlgorithmId::TdChPotentials,
        index_name: "CH".to_owned(),
        repeats,
        median_ms: dist.p50,
        min_ms: dist.min,
        max_ms: dist.max,
        mean_ms: dist.mean,
        memory_bytes,
        memory_mib: bytes_to_mib(memory_bytes),
        shortcuts: index.shortcut_count(),
        landmarks: 0,
    };
    (index, row)
}

fn cache_artifact(
    algorithm: AlgorithmId,
    file_name: String,
    path: &Path,
) -> Result<CacheArtifact, CacheError> {
    let size_bytes = std::fs::metadata(path)?.len();
    #[expect(
        clippy::cast_precision_loss,
        reason = "размер файла кэша индекса далёк от 2^53"
    )]
    let size_mib = (size_bytes as f64) / (1024.0 * 1024.0);
    Ok(CacheArtifact {
        algorithm,
        file_name,
        size_bytes,
        size_mib,
    })
}
