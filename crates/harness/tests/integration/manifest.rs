use harness::{
    DirtyPolicy, HarnessError, ManifestError, RunManifest, SilentObserver, format_utc_timestamp,
    run_benchmark,
};
use network_import::{hex_encode, snapshot_sha256};
use tempfile::TempDir;

use crate::fixtures::{
    TEST_CAL_HASH, TEST_OSM_HASH, check_config, init_clean_git_repo, write_mini_snapshot,
};

#[test]
fn dirty_worktree_rejected_by_default() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let _head = init_clean_git_repo(repo_dir.path());
    std::fs::write(repo_dir.path().join("untracked.txt"), "dirty").unwrap();

    let config = check_config(
        snapshot,
        out_dir.path().join("run"),
        None,
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Forbid,
    );
    let err = run_benchmark(&config, &mut SilentObserver).unwrap_err();
    assert!(
        matches!(
            err,
            HarnessError::Manifest(ManifestError::DirtyWorktree { .. })
        ),
        "ожидалась ошибка DirtyWorktree, получено: {err}"
    );
    assert!(
        !config.output_dir.exists(),
        "при отказе по грязному дереву каталог вывода не должен создаваться"
    );
}

#[test]
fn dirty_worktree_allowed_records_dirty_flag() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let head = init_clean_git_repo(repo_dir.path());
    std::fs::write(repo_dir.path().join("untracked.txt"), "dirty").unwrap();

    let config = check_config(
        snapshot,
        out_dir.path().join("run"),
        None,
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Allow,
    );
    let summary = run_benchmark(&config, &mut SilentObserver).unwrap();
    assert!(summary.manifest.git_dirty);
    assert_eq!(summary.manifest.git_sha, head);
}

#[test]
fn clean_worktree_writes_complete_manifest() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let expected_snap_hash = hex_encode(&snapshot_sha256(&snapshot).unwrap());
    let head = init_clean_git_repo(repo_dir.path());

    let config = check_config(
        snapshot,
        out_dir.path().join("run"),
        None,
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Forbid,
    );
    let summary = run_benchmark(&config, &mut SilentObserver).unwrap();
    let raw = std::fs::read_to_string(config.output_dir.join("manifest.json")).unwrap();
    let parsed: RunManifest = serde_json::from_str(&raw).unwrap();

    assert_eq!(parsed, summary.manifest);
    assert!(!parsed.git_dirty);
    assert_eq!(parsed.git_sha, head);
    assert_eq!(parsed.snapshot_name, "mini.snapshot");
    assert_eq!(parsed.snapshot_sha256, expected_snap_hash);
    assert_eq!(parsed.osm_sha256, hex_encode(&TEST_OSM_HASH));
    assert_eq!(parsed.calibration_sha256, hex_encode(&TEST_CAL_HASH));
    assert_eq!(parsed.node_count, 36);
    assert_eq!(parsed.arc_count, 120);
    assert!(parsed.dynamic_arc_count > 0);
    assert_eq!(parsed.seed, 42);
    assert_ne!(parsed.rustc_version, "");
    assert_ne!(parsed.profile, "");
    assert_ne!(parsed.profile, "build");
    assert_ne!(parsed.profile, "unknown");
    assert_ne!(parsed.cpu_model, "");
    assert_ne!(parsed.os_version, "");
    assert!(parsed.timestamp_utc.ends_with('Z'));
    assert_eq!(parsed.timestamp_utc.len(), 20);
}

#[test]
fn utc_timestamp_handles_epoch_and_leap_day() {
    assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc_timestamp(1_709_210_096), "2024-02-29T12:34:56Z");
    assert_eq!(format_utc_timestamp(1_797_523_200), "2026-12-17T16:00:00Z");
}
