use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use network_import::{SnapshotMetadata, hex_encode};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Профиль Cargo, которым собран бинарник `harness`.
pub const BUILD_PROFILE: &str = env!("HARNESS_BUILD_PROFILE");

/// Версия компилятора `rustc`, которой собран бинарник `harness`.
pub const RUSTC_VERSION: &str = env!("HARNESS_RUSTC_VERSION");

/// Политика допуска незакоммиченных изменений в git-дереве перед запуском замеров.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirtyPolicy {
    /// Запретить замер при наличии любых незакоммиченных или неотслеживаемых файлов.
    Forbid,
    /// Разрешить замер на грязном дереве, зафиксировав `git_dirty: true` в манифесте.
    Allow,
}

/// Ошибка сбора метаданных или проверки чистоты git-дерева для манифеста прогона.
#[derive(Debug, Error)]
pub enum ManifestError {
    #[error(
        "рабочее дерево git содержит незакоммиченные изменения (передайте --allow-dirty для отладочного прогона):\n{status}"
    )]
    DirtyWorktree { status: String },
    #[error("не удалось выполнить команду `{command}`: {source}")]
    CommandSpawn {
        command: String,
        #[source]
        source: std::io::Error,
    },
    #[error("команда `{command}` завершилась с ошибкой: {stderr}")]
    CommandFailed { command: String, stderr: String },
}

/// Входные параметры для формирования воспроизводимого манифеста прогона.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ManifestInputs<'a> {
    pub(crate) repo_dir: &'a Path,
    pub(crate) dirty_policy: DirtyPolicy,
    pub(crate) snapshot_path: &'a Path,
    pub(crate) snapshot_sha256: [u8; 32],
    pub(crate) metadata: &'a SnapshotMetadata,
    pub(crate) seed: u64,
    pub(crate) prep_repeats: usize,
    pub(crate) rank_queries_per_rank: usize,
    pub(crate) tod_queries_per_slice: usize,
}

/// Воспроизводимый манифест прогона замеров (`manifest.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunManifest {
    pub git_sha: String,
    pub git_dirty: bool,
    pub rustc_version: String,
    pub profile: String,
    pub cpu_model: String,
    pub os_version: String,
    pub snapshot_name: String,
    pub snapshot_sha256: String,
    pub calibration_sha256: String,
    pub osm_sha256: String,
    pub snapshot_seed: u64,
    pub snapshot_crc32: String,
    pub node_count: u32,
    pub arc_count: u32,
    pub dynamic_arc_count: u32,
    pub dynamic_arc_share_pct: f64,
    pub seed: u64,
    pub prep_repeats: usize,
    pub rank_queries_per_rank: usize,
    pub tod_queries_per_slice: usize,
    pub timestamp_utc: String,
}

/// Проверяет состояние git-репозитория и собирает полный манифест прогона.
pub(crate) fn collect_manifest(inputs: &ManifestInputs<'_>) -> Result<RunManifest, ManifestError> {
    let status = run_git(inputs.repo_dir, &["status", "--porcelain"])?;
    let git_dirty = !status.trim().is_empty();
    if git_dirty && inputs.dirty_policy == DirtyPolicy::Forbid {
        return Err(ManifestError::DirtyWorktree {
            status: status.trim_end().to_owned(),
        });
    }
    let git_sha = run_git(inputs.repo_dir, &["rev-parse", "HEAD"])?
        .trim()
        .to_owned();

    let snapshot_name = inputs
        .snapshot_path
        .file_name()
        .and_then(|name| name.to_str())
        .map_or_else(
            || inputs.snapshot_path.display().to_string(),
            ToOwned::to_owned,
        );
    let dynamic_arc_share_pct = if inputs.metadata.arc_count > 0 {
        100.0 * f64::from(inputs.metadata.dynamic_arc_count) / f64::from(inputs.metadata.arc_count)
    } else {
        0.0
    };

    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs());

    Ok(RunManifest {
        git_sha,
        git_dirty,
        rustc_version: RUSTC_VERSION.to_owned(),
        profile: BUILD_PROFILE.to_owned(),
        cpu_model: detect_cpu_model(),
        os_version: detect_os_version(),
        snapshot_name,
        snapshot_sha256: hex_encode(&inputs.snapshot_sha256),
        calibration_sha256: hex_encode(&inputs.metadata.calibration_sha256),
        osm_sha256: hex_encode(&inputs.metadata.osm_sha256),
        snapshot_seed: inputs.metadata.seed,
        snapshot_crc32: format!("{:#010x}", inputs.metadata.crc32),
        node_count: inputs.metadata.node_count,
        arc_count: inputs.metadata.arc_count,
        dynamic_arc_count: inputs.metadata.dynamic_arc_count,
        dynamic_arc_share_pct,
        seed: inputs.seed,
        prep_repeats: inputs.prep_repeats,
        rank_queries_per_rank: inputs.rank_queries_per_rank,
        tod_queries_per_slice: inputs.tod_queries_per_slice,
        timestamp_utc: format_utc_timestamp(unix_secs),
    })
}

/// Форматирует число секунд от эпохи Unix в ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_utc_timestamp(unix_secs: u64) -> String {
    let days = i64::try_from(unix_secs / 86_400).expect("число дней с эпохи Unix умещается в i64");
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z - era * 146_097).expect("день эры неотрицателен");
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).expect("год эры умещается в i64") + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    let month = u32::try_from(m).expect("номер месяца лежит в 1..=12");
    let day = u32::try_from(d).expect("день месяца лежит в 1..=31");
    (year, month, day)
}

fn run_git(repo_dir: &Path, args: &[&str]) -> Result<String, ManifestError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .output()
        .map_err(|source| ManifestError::CommandSpawn {
            command: format!("git {}", args.join(" ")),
            source,
        })?;
    if !output.status.success() {
        return Err(ManifestError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn detect_cpu_model() -> String {
    if let Some(brand) = command_stdout("sysctl", &["-n", "machdep.cpu.brand_string"]) {
        return brand;
    }
    if let Some(brand) = command_stdout("sysctl", &["-n", "hw.model"]) {
        return brand;
    }
    std::env::consts::ARCH.to_owned()
}

fn detect_os_version() -> String {
    let arch =
        command_stdout("uname", &["-m"]).unwrap_or_else(|| std::env::consts::ARCH.to_owned());
    if let (Some(name), Some(version)) = (
        command_stdout("sw_vers", &["-productName"]),
        command_stdout("sw_vers", &["-productVersion"]),
    ) {
        return format!("{name} {version} ({arch})");
    }
    if let Some(uname) = command_stdout("uname", &["-srm"]) {
        return uname;
    }
    format!("{} ({arch})", std::env::consts::OS)
}

fn command_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}
