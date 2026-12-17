#![allow(
    clippy::print_stdout,
    reason = "консольная утилита импорта печатает отчёт"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use network_import::{
    Bbox, DEFAULT_SPEED_URL, MOSCOW_BBOX, NetworkSnapshot, SnapshotSource, YandexCalibration,
    calibrate_from_yandex, compress_two_valent, extract_largest_scc, generate_profiles, hex_encode,
    read_osm_pbf, sha256_file, snapshot_sha256,
};
use road_graph::{ArcId, Timestamp};

#[derive(Parser)]
#[command(
    name = "network-import",
    about = "Импорт дорожной сети OSM, эмпирическая калибровка Яндекса и сборка NetworkSnapshot"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Калибрует суточные кривые замедления по выборке `city-traffic-L` через HTTP Range.
    Calibrate {
        #[arg(long)]
        static_features: PathBuf,
        #[arg(long, default_value = DEFAULT_SPEED_URL)]
        speed_url: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = 960)]
        segments: usize,
    },
    /// Собирает бинарный снимок дорожной сети из `.osm.pbf` и JSON-артефакта калибровки.
    Build {
        #[arg(long)]
        osm: PathBuf,
        #[arg(long)]
        calibration: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        #[arg(long, default_value_t = MOSCOW_BBOX.min_lat)]
        min_lat: f64,
        #[arg(long, default_value_t = MOSCOW_BBOX.max_lat)]
        max_lat: f64,
        #[arg(long, default_value_t = MOSCOW_BBOX.min_lon)]
        min_lon: f64,
        #[arg(long, default_value_t = MOSCOW_BBOX.max_lon)]
        max_lon: f64,
    },
    /// Проверяет сохранённый `NetworkSnapshot` и измеряет время загрузки и пиковые множители.
    Inspect {
        #[arg(long)]
        snapshot: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Calibrate {
            static_features,
            speed_url,
            output,
            seed,
            segments,
        } => run_calibrate(&static_features, &speed_url, &output, seed, segments),
        Command::Build {
            osm,
            calibration,
            output,
            seed,
            min_lat,
            max_lat,
            min_lon,
            max_lon,
        } => {
            let bbox = Bbox {
                min_lat,
                max_lat,
                min_lon,
                max_lon,
            };
            run_build(&osm, &calibration, &output, seed, bbox)
        }
        Command::Inspect { snapshot } => run_inspect(&snapshot),
    }
}

fn run_calibrate(
    static_features: &Path,
    speed_url: &str,
    output: &Path,
    seed: u64,
    segments: usize,
) -> Result<()> {
    let t0 = Instant::now();
    let cal = calibrate_from_yandex(static_features, speed_url, seed, segments)
        .context("калибровка по датасету Яндекс Карт")?;
    cal.save_json(output).context("запись JSON калибровки")?;
    let elapsed = t0.elapsed();

    println!(
        "Калибровка завершена за {:.2} с -> {}",
        elapsed.as_secs_f64(),
        output.display()
    );
    println!("  static SHA-256: {}", cal.static_features_sha256);
    println!(
        "  часовой пояс: UTC+{}; свободный ночной час={:02}:00, вечерний пик={:02}:00",
        cal.timezone_offset_hours, cal.verified_night_free_hour, cal.verified_evening_peak_hour
    );
    println!(
        "  сегментов выбрано={}, будних строк={}, наблюдений={}",
        cal.sampled_node_ids.len(),
        cal.total_weekday_rows,
        cal.total_weekday_observations
    );
    for c in &cal.categories {
        println!(
            "  кат. {}: valid={}/{}, v_p90={:.1} км/ч, cv={:.2}, r(08:30)={:.3}, r(18:30)={:.3}",
            c.category,
            c.valid_segments,
            c.sampled_segments,
            c.median_v_p90_kmh,
            c.inter_segment_cv,
            c.morning_peak_0830,
            c.evening_peak_1830
        );
    }
    Ok(())
}

fn run_build(
    osm: &Path,
    calibration_path: &Path,
    output: &Path,
    seed: u64,
    bbox: Bbox,
) -> Result<()> {
    let t_total = Instant::now();
    let osm_sha256 = sha256_file(osm).context("подсчёт SHA-256 файла OSM")?;
    let calibration_sha256 =
        sha256_file(calibration_path).context("подсчёт SHA-256 файла калибровки")?;
    let calibration =
        YandexCalibration::load_json(calibration_path).context("чтение JSON калибровки")?;

    let t_osm = Instant::now();
    let raw = read_osm_pbf(osm, bbox).context("чтение OSM PBF")?;
    println!(
        "OSM прочитан за {:.2} с: {} узлов, {} направленных сегментов",
        t_osm.elapsed().as_secs_f64(),
        raw.coords.len(),
        raw.arcs.len()
    );

    let t_scc = Instant::now();
    let scc = extract_largest_scc(&raw);
    println!(
        "Наибольшая SCC за {:.2} с: {} узлов, {} сегментов",
        t_scc.elapsed().as_secs_f64(),
        scc.coords.len(),
        scc.arcs.len()
    );

    let t_comp = Instant::now();
    let compressed = compress_two_valent(&scc);
    println!(
        "Сжатие 2-валентных узлов за {:.2} с: {} вершин, {} дуг",
        t_comp.elapsed().as_secs_f64(),
        compressed.coords.len(),
        compressed.arcs.len()
    );

    let mut by_class: BTreeMap<&'static str, usize> = BTreeMap::new();
    for arc in &compressed.arcs {
        *by_class.entry(arc.road_class.as_str()).or_insert(0) += 1;
    }
    for (class_name, count) in &by_class {
        println!("  класс {class_name:<15}: {count}");
    }

    let t_prof = Instant::now();
    let profiles =
        generate_profiles(&compressed, &calibration, seed).context("генерация FIFO-профилей")?;
    println!(
        "Профили сгенерированы за {:.2} с",
        t_prof.elapsed().as_secs_f64()
    );

    let source = SnapshotSource {
        seed,
        osm_sha256,
        calibration_sha256,
        bbox,
    };
    let snapshot = NetworkSnapshot::from_compressed(source, &compressed, profiles)
        .context("сборка NetworkSnapshot")?;
    snapshot.save(output).context("запись NetworkSnapshot")?;

    let snap_hash = snapshot_sha256(output).context("подсчёт SHA-256 снимка")?;
    let file_size = std::fs::metadata(output)?.len();
    let meta = snapshot.metadata();
    let dyn_share = if meta.arc_count > 0 {
        100.0 * f64::from(meta.dynamic_arc_count) / f64::from(meta.arc_count)
    } else {
        0.0
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "размер файла снимка в байтах далёк от 2^53"
    )]
    let size_mib = (file_size as f64) / (1024.0 * 1024.0);
    println!(
        "Снимок сохранён за {:.2} с -> {} ({size_mib:.2} МиБ)",
        t_total.elapsed().as_secs_f64(),
        output.display(),
    );
    println!(
        "  вершин={}, дуг={}, динамических={} ({:.1}%), точек геометрии={}",
        meta.node_count,
        meta.arc_count,
        meta.dynamic_arc_count,
        dyn_share,
        snapshot.geometry().total_points()
    );
    println!(
        "  CRC32={:#010x}, SHA-256={}",
        meta.crc32,
        hex_encode(&snap_hash)
    );
    print_peak_ratios(&snapshot);
    Ok(())
}

fn run_inspect(snapshot_path: &Path) -> Result<()> {
    let t_graph = Instant::now();
    let (meta_only, graph_only) =
        NetworkSnapshot::load_graph_only(snapshot_path).context("загрузка графа без геометрии")?;
    let graph_ms = t_graph.elapsed().as_secs_f64() * 1000.0;

    let t_full = Instant::now();
    let full = NetworkSnapshot::load(snapshot_path).context("полная загрузка снимка")?;
    let full_ms = t_full.elapsed().as_secs_f64() * 1000.0;
    let hash = snapshot_sha256(snapshot_path)?;

    let dyn_share = if meta_only.arc_count > 0 {
        100.0 * f64::from(meta_only.dynamic_arc_count) / f64::from(meta_only.arc_count)
    } else {
        0.0
    };
    println!("Снимок: {}", snapshot_path.display());
    println!(
        "  версия={}, seed={}, CRC32={:#010x}",
        meta_only.version, meta_only.seed, meta_only.crc32
    );
    println!("  SHA-256={}", hex_encode(&hash));
    println!("  OSM SHA-256={}", hex_encode(&meta_only.osm_sha256));
    println!(
        "  calibration SHA-256={}",
        hex_encode(&meta_only.calibration_sha256)
    );
    println!(
        "  вершин={}, дуг={}, динамических={} ({:.1}%), точек геометрии={}",
        graph_only.node_count(),
        graph_only.arc_count(),
        meta_only.dynamic_arc_count,
        dyn_share,
        full.geometry().total_points()
    );
    println!("  загрузка: load_graph_only={graph_ms:.1} мс, load(полный)={full_ms:.1} мс");
    print_peak_ratios(&full);
    Ok(())
}

fn print_peak_ratios(snapshot: &NetworkSnapshot) {
    let graph = snapshot.graph();
    let slices = [
        ("03:00", Timestamp::from_int_ms(3 * 3_600_000)),
        ("08:30", Timestamp::from_int_ms(8 * 3_600_000 + 1_800_000)),
        ("13:00", Timestamp::from_int_ms(13 * 3_600_000)),
        ("18:30", Timestamp::from_int_ms(18 * 3_600_000 + 1_800_000)),
    ];
    let mut sum_ratios = [0.0_f64; 4];
    let mut max_ratios = [0.0_f64; 4];
    let mut dyn_count = 0_u64;
    for idx in 0..graph.arc_count() {
        let arc = ArcId::new(u32::try_from(idx).expect("индекс дуги умещается в u32"));
        let ttf = graph.ttf(arc);
        if ttf.is_constant() {
            continue;
        }
        let min_w = ttf.min_weight().as_ms();
        if min_w <= 0.0 {
            continue;
        }
        dyn_count += 1;
        for (slot, &(_, ts)) in slices.iter().enumerate() {
            let ratio = ttf.eval(ts).as_ms() / min_w;
            sum_ratios[slot] += ratio;
            if ratio > max_ratios[slot] {
                max_ratios[slot] = ratio;
            }
        }
    }
    if dyn_count > 0 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "число динамических дуг в графе не превышает 2^32"
        )]
        let denom = dyn_count as f64;
        for (slot, &(label, _)) in slices.iter().enumerate() {
            println!(
                "  срез {label}: средний множитель динамических дуг={:.3}, макс={:.3}",
                sum_ratios[slot] / denom,
                max_ratios[slot]
            );
        }
    }
}
