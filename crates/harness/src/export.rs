use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::manifest::RunManifest;
use crate::preprocessing::{CacheArtifact, PreprocessingRow};
use crate::shifts::RouteShiftsSummary;
use crate::stats::AlgorithmId;
use crate::verification::VerificationSummary;

/// Строка таблицы стратификации по рангам Дейкстры (`ranks.csv`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankRow {
    pub slice: String,
    pub departure_ms: u64,
    pub rank_exp: u32,
    pub rank: usize,
    pub algorithm: AlgorithmId,
    pub queries: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub mean_ms: f64,
    pub settled_p50: f64,
    pub settled_mean: f64,
    pub relaxed_p50: f64,
    pub relaxed_mean: f64,
    pub ttf_evals_p50: f64,
    pub ttf_evals_mean: f64,
    pub speedup_time_p50: f64,
    pub speedup_time_mean: f64,
    pub speedup_settled_p50: f64,
    pub speedup_settled_mean: f64,
}

/// Строка таблицы парного сравнения по 4 срезам суток (`time_of_day.csv`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeOfDayRow {
    pub slice: String,
    pub slice_label: String,
    pub departure_ms: u64,
    pub algorithm: AlgorithmId,
    pub queries: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub mean_ms: f64,
    pub settled_p50: f64,
    pub settled_mean: f64,
    pub relaxed_p50: f64,
    pub relaxed_mean: f64,
    pub ttf_evals_p50: f64,
    pub ttf_evals_mean: f64,
    pub speedup_time_p50: f64,
    pub speedup_time_mean: f64,
    pub speedup_settled_p50: f64,
    pub speedup_settled_mean: f64,
}

/// Полная сводка результатов прогона (`summary.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkSummary {
    pub manifest: RunManifest,
    pub verification: VerificationSummary,
    pub preprocessing: Vec<PreprocessingRow>,
    pub ranks: Vec<RankRow>,
    pub time_of_day: Vec<TimeOfDayRow>,
    pub route_shifts: RouteShiftsSummary,
    pub caches: Vec<CacheArtifact>,
}

/// Ошибка записи CSV- и JSON-артефактов прогона.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("ошибка ввода-вывода при записи результатов: {0}")]
    Io(#[from] std::io::Error),
    #[error("ошибка сериализации JSON результатов: {0}")]
    Json(#[from] serde_json::Error),
}

/// Записывает полный набор артефактов прогона в каталог `output_dir`:
/// `manifest.json`, `summary.json`, `route_shifts.json`, `preprocessing.csv`,
/// `ranks.csv` и `time_of_day.csv`.
pub(crate) fn write_all_outputs(
    output_dir: &Path,
    summary: &BenchmarkSummary,
) -> Result<(), ExportError> {
    std::fs::create_dir_all(output_dir)?;

    write_json(&output_dir.join("manifest.json"), &summary.manifest)?;
    write_json(&output_dir.join("summary.json"), summary)?;
    write_json(&output_dir.join("route_shifts.json"), &summary.route_shifts)?;

    std::fs::write(
        output_dir.join("preprocessing.csv"),
        format_preprocessing_csv(&summary.preprocessing),
    )?;
    std::fs::write(
        output_dir.join("ranks.csv"),
        format_ranks_csv(&summary.ranks),
    )?;
    std::fs::write(
        output_dir.join("time_of_day.csv"),
        format_tod_csv(&summary.time_of_day),
    )?;

    Ok(())
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), ExportError> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    std::fs::write(path, text)?;
    Ok(())
}

fn format_preprocessing_csv(rows: &[PreprocessingRow]) -> String {
    let mut out = String::from(
        "algorithm,index_name,repeats,median_ms,min_ms,max_ms,mean_ms,memory_bytes,memory_mib,shortcuts,landmarks\n",
    );
    for row in rows {
        let _ = writeln!(
            out,
            "{},{},{},{:.4},{:.4},{:.4},{:.4},{},{:.4},{},{}",
            row.algorithm.as_str(),
            row.index_name,
            row.repeats,
            row.median_ms,
            row.min_ms,
            row.max_ms,
            row.mean_ms,
            row.memory_bytes,
            row.memory_mib,
            row.shortcuts,
            row.landmarks
        );
    }
    out
}

fn format_ranks_csv(rows: &[RankRow]) -> String {
    let mut out = String::from(
        "slice,departure_ms,rank_exp,rank,algorithm,queries,p50_ms,p95_ms,p99_ms,mean_ms,settled_p50,settled_mean,relaxed_p50,relaxed_mean,ttf_evals_p50,ttf_evals_mean,speedup_time_p50,speedup_time_mean,speedup_settled_p50,speedup_settled_mean\n",
    );
    for row in rows {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3},{:.3}",
            row.slice,
            row.departure_ms,
            row.rank_exp,
            row.rank,
            row.algorithm.as_str(),
            row.queries,
            row.p50_ms,
            row.p95_ms,
            row.p99_ms,
            row.mean_ms,
            row.settled_p50,
            row.settled_mean,
            row.relaxed_p50,
            row.relaxed_mean,
            row.ttf_evals_p50,
            row.ttf_evals_mean,
            row.speedup_time_p50,
            row.speedup_time_mean,
            row.speedup_settled_p50,
            row.speedup_settled_mean
        );
    }
    out
}

fn format_tod_csv(rows: &[TimeOfDayRow]) -> String {
    let mut out = String::from(
        "slice,slice_label,departure_ms,algorithm,queries,p50_ms,p95_ms,p99_ms,mean_ms,settled_p50,settled_mean,relaxed_p50,relaxed_mean,ttf_evals_p50,ttf_evals_mean,speedup_time_p50,speedup_time_mean,speedup_settled_p50,speedup_settled_mean\n",
    );
    for row in rows {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3},{:.3}",
            row.slice,
            row.slice_label,
            row.departure_ms,
            row.algorithm.as_str(),
            row.queries,
            row.p50_ms,
            row.p95_ms,
            row.p99_ms,
            row.mean_ms,
            row.settled_p50,
            row.settled_mean,
            row.relaxed_p50,
            row.relaxed_mean,
            row.ttf_evals_p50,
            row.ttf_evals_mean,
            row.speedup_time_p50,
            row.speedup_time_mean,
            row.speedup_settled_p50,
            row.speedup_settled_mean
        );
    }
    out
}
