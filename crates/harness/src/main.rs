#![allow(
    clippy::print_stdout,
    reason = "консольная утилита бенчмарков печатает ход и сводку прогона"
)]

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Parser;
use harness::{
    BenchmarkSummary, DEFAULT_PREP_REPEATS, DEFAULT_RANK_EXPS, DEFAULT_RANK_QUERIES,
    DEFAULT_TOD_QUERIES, DirtyPolicy, ProgressObserver, RunConfig, run_benchmark,
};

#[derive(Parser)]
#[command(
    name = "harness",
    about = "Воспроизводимые замеры и 100% верификация алгоритмов маршрутизации (TD-Dijkstra, TD-ALT, TD-CH-Potentials)"
)]
struct Cli {
    /// Путь к бинарному снимку дорожной сети (`NetworkSnapshot`).
    #[arg(long)]
    snapshot: PathBuf,
    /// Каталог для выгрузки `manifest.json`, `summary.json`, `route_shifts.json` и CSV.
    #[arg(long)]
    output_dir: PathBuf,
    /// Базовый детерминированный `seed` генерации выборок и `ALT-R16`.
    #[arg(long, default_value_t = 42)]
    seed: u64,
    /// Каталог для сохранения бинарных кэшей `AltIndex` (K=16 Farthest) и `ChIndex`.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
    /// Разрешить запуск при незакоммиченных изменениях в git-дереве (по умолчанию запрещено).
    #[arg(long, default_value_t = false)]
    allow_dirty: bool,
    /// Корневой каталог git-репозитория для проверки чистоты дерева и `HEAD`.
    #[arg(long, default_value = ".")]
    repo_dir: PathBuf,
    /// Число повторов предобработки с нуля для каждого индекса.
    #[arg(long, default_value_t = DEFAULT_PREP_REPEATS)]
    prep_repeats: usize,
    /// Число запросов на каждый ранг Дейкстры.
    #[arg(long, default_value_t = DEFAULT_RANK_QUERIES)]
    rank_queries: usize,
    /// Число парных случайных запросов на каждый из 4 срезов суток.
    #[arg(long, default_value_t = DEFAULT_TOD_QUERIES)]
    tod_queries: usize,
    /// Показатели степеней двойки рангов Дейкстры через запятую (например `10,12,14,16,17`).
    #[arg(long, value_delimiter = ',', default_values_t = DEFAULT_RANK_EXPS)]
    ranks: Vec<u32>,
}

struct ConsoleObserver {
    started: Instant,
}

impl ConsoleObserver {
    fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl ProgressObserver for ConsoleObserver {
    fn on_stage(&mut self, message: &str) {
        println!(
            "[{:>6.1} с] {message}",
            self.started.elapsed().as_secs_f64()
        );
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = RunConfig {
        snapshot: cli.snapshot,
        output_dir: cli.output_dir,
        cache_dir: cli.cache_dir,
        repo_dir: cli.repo_dir,
        seed: cli.seed,
        dirty_policy: if cli.allow_dirty {
            DirtyPolicy::Allow
        } else {
            DirtyPolicy::Forbid
        },
        prep_repeats: cli.prep_repeats,
        rank_exps: cli.ranks,
        rank_queries: cli.rank_queries,
        tod_queries: cli.tod_queries,
    };

    let mut observer = ConsoleObserver::new();
    let summary = run_benchmark(&config, &mut observer).context("выполнение прогона замеров")?;
    print_summary(&summary, observer.started.elapsed().as_secs_f64());
    Ok(())
}

fn print_summary(summary: &BenchmarkSummary, total_secs: f64) {
    let m = &summary.manifest;
    let v = &summary.verification;
    println!();
    println!("=== Итоги прогона harness ({total_secs:.1} с) ===");
    println!(
        "  git={} (dirty={}), profile={}, rustc={}",
        &m.git_sha[..m.git_sha.len().min(12)],
        m.git_dirty,
        m.profile,
        m.rustc_version
    );
    println!("  CPU={}, OS={}", m.cpu_model, m.os_version);
    println!(
        "  граф: {} вершин, {} дуг, {} динамических ({:.1}%), seed={}",
        m.node_count, m.arc_count, m.dynamic_arc_count, m.dynamic_arc_share_pct, m.seed
    );
    println!(
        "  верификация: проверено {} ускоренных + {} эталонных запросов, max_diff={:.3e} мс, ошибок={}",
        v.verified_queries, v.baseline_verified_queries, v.max_arrival_diff_ms, v.failed_checks
    );
    println!("  предобработка (медиана / память):");
    for row in &summary.preprocessing {
        println!(
            "    {:<16}: {:>8.1} мс (мин {:.1}, макс {:.1}), {:.2} МиБ, шорткатов={}",
            row.algorithm.as_str(),
            row.median_ms,
            row.min_ms,
            row.max_ms,
            row.memory_mib,
            row.shortcuts
        );
    }
    println!("  4 среза суток (p50 мс / ускорение времени p50 / ускорение раскрытий p50):");
    for row in &summary.time_of_day {
        println!(
            "    {} {:<16}: p50={:>7.3} мс, p95={:>7.3} мс, settled={:>8.1}, x_time={:>6.2}, x_settled={:>6.2}",
            row.slice,
            row.algorithm.as_str(),
            row.p50_ms,
            row.p95_ms,
            row.settled_p50,
            row.speedup_time_p50,
            row.speedup_settled_p50
        );
    }
    println!(
        "  смена маршрутов: в любой пик {:.1}% ({}/{}), утро vs вечер {:.1}% ({}/{})",
        summary.route_shifts.changed_in_any_peak_share_pct,
        summary.route_shifts.changed_in_any_peak_pairs,
        summary.route_shifts.total_pairs,
        summary.route_shifts.changed_morning_vs_evening_share_pct,
        summary.route_shifts.changed_morning_vs_evening_pairs,
        summary.route_shifts.total_pairs
    );
    for cmp in &summary.route_shifts.comparisons {
        println!(
            "    {} -> {}: смена {:.1}%, рост времени ср. +{:.1}% (p95 +{:.1}%), штраф статики на сменившихся {:.1}%",
            cmp.base_slice,
            cmp.target_slice,
            cmp.changed_route_share_pct,
            cmp.travel_time_increase_pct_mean,
            cmp.travel_time_increase_pct_p95,
            cmp.static_route_penalty_changed_pct_mean
        );
    }
    for cache in &summary.caches {
        println!(
            "  кэш {}: {} ({:.2} МиБ)",
            cache.algorithm.as_str(),
            cache.file_name,
            cache.size_mib
        );
    }
}
