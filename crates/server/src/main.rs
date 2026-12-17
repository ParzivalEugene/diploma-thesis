#![allow(
    clippy::print_stdout,
    reason = "сервер визуализации выводит сводку загрузки и адрес запуска"
)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Parser;
use network_import::hex_encode;
use server::{
    AppState, CacheLoadStatus, LoadConfig, LoadedIndexInfo, RoutingEngine, build_router,
    default_moscow_presets,
};
use tokio::net::TcpListener;

#[derive(Parser)]
#[command(
    name = "server",
    about = "Веб-визуализатор маршрутов и пространств поиска (TD-Dijkstra, TD-ALT, TD-CH-Potentials)"
)]
struct Cli {
    /// Путь к бинарному снимку дорожной сети (`NetworkSnapshot`).
    #[arg(long)]
    snapshot: PathBuf,
    /// Путь к бинарному кэшу индекса `AltIndex` (K=16 Farthest).
    #[arg(long)]
    alt_cache: PathBuf,
    /// Путь к бинарному кэшу иерархии сжатий `ChIndex`.
    #[arg(long)]
    ch_cache: PathBuf,
    /// Каталог со статическими файлами фронтенда (`index.html`, `styles.css`, `app.js`).
    #[arg(long, default_value = "web")]
    web_dir: PathBuf,
    /// Адрес и порт привязки HTTP-сервера.
    #[arg(long, default_value = "127.0.0.1:3000")]
    bind: SocketAddr,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let started = Instant::now();
    let config = LoadConfig {
        snapshot_path: cli.snapshot.clone(),
        alt_cache_path: cli.alt_cache.clone(),
        ch_cache_path: cli.ch_cache.clone(),
        presets: default_moscow_presets(),
    };

    let engine = Arc::new(
        RoutingEngine::load(&config)
            .with_context(|| format!("инициализация сервера по {}", cli.snapshot.display()))?,
    );

    print_startup_summary(&engine, &cli, started.elapsed().as_secs_f64());

    let app = build_router(AppState::new(engine), &cli.web_dir);
    let listener = TcpListener::bind(cli.bind)
        .await
        .with_context(|| format!("привязка TCP-порта {}", cli.bind))?;

    println!("Сервер готов: http://{}", cli.bind);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("работа HTTP-сервера")?;
    Ok(())
}

fn print_startup_summary(engine: &RoutingEngine, cli: &Cli, total_s: f64) {
    let snap = engine.snapshot();
    let meta = snap.metadata();
    println!(
        "Снимок загружен за {total_s:.2} с: вершин={}, дуг={}, динамических={}, точек геометрии={}",
        snap.graph().node_count(),
        snap.graph().arc_count(),
        meta.dynamic_arc_count,
        snap.geometry().total_points()
    );
    println!("  SHA-256 снимка: {}", hex_encode(&engine.snapshot_hash()));
    print_index_line(
        "AltIndex",
        engine.alt_index().landmark_count(),
        "ориентиров",
        engine.alt_info(),
        &cli.alt_cache,
    );
    print_index_line(
        "ChIndex",
        engine.ch_index().shortcut_count(),
        "шорткатов",
        engine.ch_info(),
        &cli.ch_cache,
    );
    println!(
        "  статика: {}, активных пресетов: {}",
        cli.web_dir.display(),
        engine.presets().len()
    );
}

fn print_index_line(
    name: &str,
    count: usize,
    unit: &str,
    info: LoadedIndexInfo,
    cache_path: &Path,
) {
    let mode = match info.status {
        CacheLoadStatus::LoadedFromCache => "кэш",
        CacheLoadStatus::BuiltAndSaved => "построен и сохранён",
        CacheLoadStatus::BuiltInMemory => "в памяти",
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "объём памяти индекса в байтах много меньше 2^53"
    )]
    let mem_mib = (info.memory_bytes as f64) / (1024.0 * 1024.0);
    println!(
        "  {name}: {count} {unit}, {mem_mib:.1} МиБ, {mode} ({:.2} с, {})",
        info.elapsed.as_secs_f64(),
        cache_path.display()
    );
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            let _ = signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
    println!("Остановка сервера по сигналу завершения.");
}
