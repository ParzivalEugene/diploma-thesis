use std::path::{Path, PathBuf};
use std::process::Command;

use harness::{DirtyPolicy, RunConfig};
use network_import::{
    Bbox, CompressedArc, CompressedNetwork, DiscreteTtf, NetworkSnapshot, RoadClass, SnapshotSource,
};
use road_graph::{Coords, NodeId};

const GRID_SIDE: usize = 6;
const HOUR_MS: u32 = 3_600_000;

pub(crate) const TEST_OSM_HASH: [u8; 32] = [0x11; 32];
pub(crate) const TEST_CAL_HASH: [u8; 32] = [0x22; 32];

/// Создаёт синтетический 36-вершинный сильно связный снимок дорожной сети с динамическими
/// FIFO-профилями, где часть маршрутов реально меняется между `03:00`, `08:30` и `18:30`.
pub(crate) fn write_mini_snapshot(dir: &Path) -> PathBuf {
    let mut coords = Vec::with_capacity(GRID_SIDE * GRID_SIDE);
    for r in 0..GRID_SIDE {
        for c in 0..GRID_SIDE {
            let lat = 55.70 + 0.01 * f64::from(u32::try_from(r).expect("индекс строки мал"));
            let lon = 37.55 + 0.01 * f64::from(u32::try_from(c).expect("индекс столбца мал"));
            coords.push(Coords::new(lat, lon).expect("координаты тестовой сетки валидны"));
        }
    }

    let mut arcs = Vec::new();
    let mut profiles = Vec::new();
    for r in 0..GRID_SIDE {
        for c in 0..GRID_SIDE {
            let u = node_at(r, c);
            if c + 1 < GRID_SIDE {
                let v = node_at(r, c + 1);
                push_arc(
                    &coords,
                    &mut arcs,
                    &mut profiles,
                    u,
                    v,
                    corridor_profile(r, true),
                );
                push_arc(
                    &coords,
                    &mut arcs,
                    &mut profiles,
                    v,
                    u,
                    corridor_profile(r, false),
                );
            }
            if r + 1 < GRID_SIDE {
                let v = node_at(r + 1, c);
                push_arc(
                    &coords,
                    &mut arcs,
                    &mut profiles,
                    u,
                    v,
                    DiscreteTtf::Constant(20_000),
                );
                push_arc(
                    &coords,
                    &mut arcs,
                    &mut profiles,
                    v,
                    u,
                    DiscreteTtf::Constant(20_000),
                );
            }
        }
    }

    let network = CompressedNetwork { coords, arcs };
    let source = SnapshotSource {
        seed: 7,
        osm_sha256: TEST_OSM_HASH,
        calibration_sha256: TEST_CAL_HASH,
        bbox: Bbox::new(55.65, 55.80, 37.50, 37.70).expect("тестовый bbox валиден"),
    };
    let built = NetworkSnapshot::from_compressed(source, &network, profiles)
        .expect("сборка тестового снимка успешна");
    let path = dir.join("mini.snapshot");
    built.save(&path).expect("сохранение тестового снимка");
    path
}

/// Инициализирует изолированный чистый git-репозиторий с одним коммитом и возвращает его `HEAD`.
pub(crate) fn init_clean_git_repo(dir: &Path) -> String {
    run_git(dir, &["init", "--quiet"]);
    run_git(dir, &["config", "user.email", "test@example.com"]);
    run_git(dir, &["config", "user.name", "Test"]);
    std::fs::write(dir.join("README.txt"), "seed\n").expect("запись тестового файла");
    run_git(dir, &["add", "README.txt"]);
    run_git(dir, &["commit", "--quiet", "-m", "init"]);
    run_git(dir, &["rev-parse", "HEAD"]).trim().to_owned()
}

/// Строит стандартную тестовую конфигурацию прогона для мини-графа 6×6.
pub(crate) fn check_config(
    snapshot: PathBuf,
    output_dir: PathBuf,
    cache_dir: Option<PathBuf>,
    repo_dir: PathBuf,
    dirty_policy: DirtyPolicy,
) -> RunConfig {
    RunConfig {
        snapshot,
        output_dir,
        cache_dir,
        repo_dir,
        seed: 42,
        dirty_policy,
        prep_repeats: 2,
        rank_exps: vec![2, 3, 4],
        rank_queries: 6,
        tod_queries: 16,
    }
}

fn node_at(row: usize, col: usize) -> NodeId {
    let raw = u32::try_from(row * GRID_SIDE + col).expect("индекс вершины сетки умещается в u32");
    NodeId::new(raw)
}

fn push_arc(
    coords: &[Coords],
    arcs: &mut Vec<CompressedArc>,
    profiles: &mut Vec<DiscreteTtf>,
    from: NodeId,
    to: NodeId,
    profile: DiscreteTtf,
) {
    let free_ms = match &profile {
        DiscreteTtf::Constant(ms) => f64::from(*ms),
        DiscreteTtf::Piecewise(pts) => f64::from(
            pts.iter()
                .map(|&(_, travel)| travel)
                .min()
                .unwrap_or(10_000),
        ),
    };
    arcs.push(CompressedArc {
        from,
        to,
        road_class: RoadClass::Primary,
        length_m: 1_000.0,
        free_travel_ms: free_ms,
        geometry: vec![coords[from.as_usize()], coords[to.as_usize()]],
    });
    profiles.push(profile);
}

fn corridor_profile(row: usize, eastbound: bool) -> DiscreteTtf {
    match (row, eastbound) {
        (2 | 3, true) => DiscreteTtf::Piecewise(vec![
            (0, 10_000),
            (6 * HOUR_MS, 10_000),
            (8 * HOUR_MS + HOUR_MS / 2, 75_000),
            (11 * HOUR_MS, 18_000),
            (14 * HOUR_MS, 25_000),
            (18 * HOUR_MS + HOUR_MS / 2, 55_000),
            (22 * HOUR_MS, 10_000),
        ]),
        (2 | 3, false) => DiscreteTtf::Piecewise(vec![
            (0, 10_000),
            (6 * HOUR_MS, 10_000),
            (8 * HOUR_MS + HOUR_MS / 2, 45_000),
            (11 * HOUR_MS, 18_000),
            (14 * HOUR_MS, 25_000),
            (18 * HOUR_MS + HOUR_MS / 2, 85_000),
            (22 * HOUR_MS, 10_000),
        ]),
        _ => DiscreteTtf::Constant(22_000),
    }
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("запуск git в тестовом каталоге");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}
