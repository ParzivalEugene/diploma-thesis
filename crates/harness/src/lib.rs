//! Воспроизводимая обвязка бенчмарков и верификации алгоритмов маршрутизации (`TD-Dijkstra`,
//! `TD-ALT`, `TD-CH-Potentials`) с генерацией плоских CSV и JSON для отчёта на Typst.

mod benchmark;
mod export;
mod manifest;
mod preprocessing;
mod sampling;
mod shifts;
mod stats;
mod verification;

use std::path::PathBuf;

use network_import::{NetworkSnapshot, SnapshotError, snapshot_sha256};
use routing::CacheError;
use thiserror::Error;

pub use benchmark::{ProgressObserver, SilentObserver};
pub use export::{BenchmarkSummary, ExportError, RankRow, TimeOfDayRow};
pub use manifest::{
    BUILD_PROFILE, DirtyPolicy, ManifestError, RUSTC_VERSION, RunManifest, format_utc_timestamp,
};
pub use preprocessing::{CacheArtifact, PreprocessingRow};
pub use sampling::{
    QueryPair, RankQuerySet, SamplingError, generate_random_pairs, generate_rank_queries,
};
pub use shifts::{RouteShiftComparison, RouteShiftsSummary};
pub use stats::{
    AlgorithmId, CounterSummary, DistributionSummary, RANK_SLICES, SLICE_DAY, SLICE_EVENING,
    SLICE_MORNING, SLICE_NIGHT, TOD_SLICES, TimeSlice, VERIFICATION_TOL_MS, percentile_sorted,
};
pub use verification::VerificationSummary;

use benchmark::{RouterSuite, run_rank_benchmarks, run_tod_benchmarks};
use export::write_all_outputs;
use manifest::{ManifestInputs, collect_manifest};
use preprocessing::run_preprocessing;
use verification::VerificationTracker;

/// Стандартный набор показателей рангов Дейкстры для графа Москвы (`2^10..2^17`).
pub const DEFAULT_RANK_EXPS: [u32; 5] = [10, 12, 14, 16, 17];

/// Стандартное число повторов построения индексов предобработки.
pub const DEFAULT_PREP_REPEATS: usize = 5;

/// Стандартное число запросов на каждый ранг Дейкстры.
pub const DEFAULT_RANK_QUERIES: usize = 200;

/// Стандартное число парных случайных запросов на каждый срез суток.
pub const DEFAULT_TOD_QUERIES: usize = 500;

/// Конфигурация полного прогона замеров `harness`.
#[derive(Debug, Clone)]
pub struct RunConfig {
    pub snapshot: PathBuf,
    pub output_dir: PathBuf,
    pub cache_dir: Option<PathBuf>,
    pub repo_dir: PathBuf,
    pub seed: u64,
    pub dirty_policy: DirtyPolicy,
    pub prep_repeats: usize,
    pub rank_exps: Vec<u32>,
    pub rank_queries: usize,
    pub tod_queries: usize,
}

/// Ошибка выполнения воспроизводимого прогона замеров.
#[derive(Debug, Error)]
pub enum HarnessError {
    #[error("число повторов предобработки должно быть не меньше 1")]
    ZeroPrepRepeats,
    #[error("ошибка манифеста прогона: {0}")]
    Manifest(#[from] ManifestError),
    #[error("ошибка загрузки снимка дорожной сети: {0}")]
    Snapshot(#[from] SnapshotError),
    #[error("ошибка сохранения кэша индекса: {0}")]
    Cache(#[from] CacheError),
    #[error("ошибка генерации выборок запросов: {0}")]
    Sampling(#[from] SamplingError),
    #[error("ошибка записи артефактов прогона: {0}")]
    Export(#[from] ExportError),
    #[error(
        "верификация маршрутов не пройдена: ошибок={failed_checks}, макс. расхождение arrival={max_arrival_diff_ms:.6e} мс"
    )]
    VerificationFailed {
        failed_checks: u64,
        max_arrival_diff_ms: f64,
    },
}

/// Выполняет полный цикл замеров (манифест, предобработка, ранги Дейкстры, 4 среза суток,
/// смены маршрутов, 100% верификация) и записывает CSV/JSON в `config.output_dir`.
pub fn run_benchmark(
    config: &RunConfig,
    observer: &mut impl ProgressObserver,
) -> Result<BenchmarkSummary, HarnessError> {
    if config.prep_repeats == 0 {
        return Err(HarnessError::ZeroPrepRepeats);
    }

    observer.on_stage("Загрузка снимка дорожной сети (load_graph_only) и сбор манифеста");
    let snap_hash = snapshot_sha256(&config.snapshot)?;
    let (metadata, graph) = NetworkSnapshot::load_graph_only(&config.snapshot)?;

    let manifest = collect_manifest(&ManifestInputs {
        repo_dir: &config.repo_dir,
        dirty_policy: config.dirty_policy,
        snapshot_path: &config.snapshot,
        snapshot_sha256: snap_hash,
        metadata: &metadata,
        seed: config.seed,
        prep_repeats: config.prep_repeats,
        rank_queries_per_rank: config.rank_queries,
        tod_queries_per_slice: config.tod_queries,
    })?;

    let snapshot_stem = config
        .snapshot
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("network");

    let indexes = run_preprocessing(
        &graph,
        config.prep_repeats,
        config.seed,
        config.cache_dir.as_deref(),
        snapshot_stem,
        snap_hash,
        observer,
    )?;

    observer.on_stage("Генерация детерминированных выборок (ранги Дейкстры и 4 среза суток)");
    let rank_sets = generate_rank_queries(
        &graph,
        &config.rank_exps,
        config.rank_queries,
        SLICE_NIGHT.departure(),
        config.seed,
    )?;
    let tod_pairs = generate_random_pairs(&graph, config.tod_queries, config.seed)?;

    let mut suite = RouterSuite::new(&graph, &indexes);
    suite.warmup(&tod_pairs, SLICE_NIGHT.departure());

    let mut verifier = VerificationTracker::new();
    let ranks = run_rank_benchmarks(&graph, &mut suite, &rank_sets, &mut verifier, observer);
    let (time_of_day, route_shifts) =
        run_tod_benchmarks(&graph, &mut suite, &tod_pairs, &mut verifier, observer);

    let verification = verifier.summary();
    let summary = BenchmarkSummary {
        manifest,
        verification,
        preprocessing: indexes.rows,
        ranks,
        time_of_day,
        route_shifts,
        caches: indexes.caches,
    };

    observer.on_stage("Блок 5/5: запись manifest.json, summary.json, route_shifts.json и CSV");
    write_all_outputs(&config.output_dir, &summary)?;

    if verification.failed_checks > 0 {
        return Err(HarnessError::VerificationFailed {
            failed_checks: verification.failed_checks,
            max_arrival_diff_ms: verification.max_arrival_diff_ms,
        });
    }

    Ok(summary)
}
