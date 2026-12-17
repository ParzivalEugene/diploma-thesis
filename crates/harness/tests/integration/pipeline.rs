use harness::{
    AlgorithmId, BenchmarkSummary, DirtyPolicy, HarnessError, RouteShiftsSummary, SLICE_NIGHT,
    SamplingError, SilentObserver, VERIFICATION_TOL_MS, generate_rank_queries, percentile_sorted,
    run_benchmark,
};
use network_import::{NetworkSnapshot, snapshot_sha256};
use routing::{AltIndex, ChIndex, TdDijkstra, TdRouter};
use tempfile::TempDir;

use crate::fixtures::{check_config, init_clean_git_repo, write_mini_snapshot};

#[test]
fn full_run_exports_valid_artifacts_and_zero_verification_errors() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();
    let cache_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let snap_hash = snapshot_sha256(&snapshot).unwrap();
    let _head = init_clean_git_repo(repo_dir.path());

    let config = check_config(
        snapshot,
        out_dir.path().join("moscow-mini"),
        Some(cache_dir.path().to_path_buf()),
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Forbid,
    );
    let summary = run_benchmark(&config, &mut SilentObserver).unwrap();

    let expected_baseline = (2 * 3 * config.rank_queries + 4 * config.tod_queries) as u64;
    let expected_accelerated = expected_baseline * 4;
    assert_eq!(summary.verification.failed_checks, 0);
    assert_eq!(
        summary.verification.baseline_verified_queries,
        expected_baseline
    );
    assert_eq!(summary.verification.verified_queries, expected_accelerated);
    assert!(summary.verification.max_arrival_diff_ms <= VERIFICATION_TOL_MS);

    let summary_text = std::fs::read_to_string(config.output_dir.join("summary.json")).unwrap();
    let parsed_summary: BenchmarkSummary = serde_json::from_str(&summary_text).unwrap();
    assert_eq!(parsed_summary.verification, summary.verification);

    let shifts_text = std::fs::read_to_string(config.output_dir.join("route_shifts.json")).unwrap();
    let parsed_shifts: RouteShiftsSummary = serde_json::from_str(&shifts_text).unwrap();
    assert_eq!(parsed_shifts, parsed_summary.route_shifts);
    assert_eq!(parsed_shifts.total_pairs, summary.route_shifts.total_pairs);
    assert_eq!(
        parsed_shifts.changed_in_any_peak_pairs,
        summary.route_shifts.changed_in_any_peak_pairs
    );
    assert_eq!(parsed_shifts.comparisons.len(), 4);

    let prep_csv = std::fs::read_to_string(config.output_dir.join("preprocessing.csv")).unwrap();
    let prep_lines: Vec<&str> = prep_csv.lines().collect();
    assert_eq!(prep_lines.len(), 1 + 4);
    assert!(prep_lines[0].starts_with("algorithm,index_name,repeats,median_ms"));

    let ranks_csv = std::fs::read_to_string(config.output_dir.join("ranks.csv")).unwrap();
    let rank_lines: Vec<&str> = ranks_csv.lines().collect();
    assert_eq!(rank_lines.len(), 1 + 2 * 3 * 5);
    assert!(rank_lines[0].starts_with("slice,departure_ms,rank_exp,rank,algorithm"));

    let tod_csv = std::fs::read_to_string(config.output_dir.join("time_of_day.csv")).unwrap();
    let tod_lines: Vec<&str> = tod_csv.lines().collect();
    assert_eq!(tod_lines.len(), 1 + 4 * 5);
    assert!(tod_lines[0].starts_with("slice,slice_label,departure_ms,algorithm"));

    let alt_cache = cache_dir.path().join("mini.alt16.cache");
    let ch_cache = cache_dir.path().join("mini.ch.cache");
    assert!(alt_cache.exists());
    assert!(ch_cache.exists());

    let loaded_alt = AltIndex::load_cache(&alt_cache, snap_hash).unwrap();
    let loaded_ch = ChIndex::load_cache(&ch_cache, snap_hash).unwrap();
    assert_eq!(loaded_alt.node_count(), 36);
    assert_eq!(loaded_alt.landmark_count(), 16);
    assert_eq!(loaded_ch.node_count(), 36);

    let ch_tod_night = summary
        .time_of_day
        .iter()
        .find(|row| row.slice == "03:00" && row.algorithm == AlgorithmId::TdChPotentials)
        .unwrap();
    assert!(
        ch_tod_night.speedup_settled_mean >= 1.0,
        "CH-Potentials не должен раскрывать больше вершин, чем TD-Dijkstra"
    );
}

#[test]
fn rank_generator_produces_exact_night_dijkstra_settled_counts() {
    let data_dir = TempDir::new().unwrap();
    let snapshot = write_mini_snapshot(data_dir.path());
    let (_, graph) = NetworkSnapshot::load_graph_only(&snapshot).unwrap();

    let sets = generate_rank_queries(&graph, &[2, 3, 4], 8, SLICE_NIGHT.departure(), 99).unwrap();
    let mut dijkstra = TdDijkstra::new(&graph);
    for set in &sets {
        assert_eq!(set.pairs.len(), 8);
        for &pair in &set.pairs {
            let route = dijkstra
                .query(pair.source, pair.target, SLICE_NIGHT.departure())
                .unwrap();
            assert_eq!(
                route.stats.settled_nodes, set.rank as u64,
                "для ранга 2^{} TD-Dijkstra должен раскрыть ровно {} вершин",
                set.rank_exp, set.rank
            );
        }
    }
}

#[test]
fn route_shifts_capture_peak_rerouting_and_delay() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let _head = init_clean_git_repo(repo_dir.path());

    let mut config = check_config(
        snapshot,
        out_dir.path().join("shifts"),
        None,
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Forbid,
    );
    config.tod_queries = 48;

    let summary = run_benchmark(&config, &mut SilentObserver).unwrap();
    assert_eq!(summary.route_shifts.total_pairs, 48);
    assert!(
        summary.route_shifts.changed_in_any_peak_pairs > 0,
        "динамическая перегрузка коридора должна вызывать смену оптимального маршрута"
    );
    let evening = summary
        .route_shifts
        .comparisons
        .iter()
        .find(|cmp| cmp.base_slice == "03:00" && cmp.target_slice == "18:30")
        .unwrap();
    assert!(evening.travel_time_increase_pct_mean > 0.0);
    assert!(evening.static_route_penalty_changed_pct_mean > 0.0);
}

#[test]
fn zero_prep_repeats_rejected_before_running() {
    let data_dir = TempDir::new().unwrap();
    let repo_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let snapshot = write_mini_snapshot(data_dir.path());
    let _head = init_clean_git_repo(repo_dir.path());
    let mut config = check_config(
        snapshot,
        out_dir.path().join("bad"),
        None,
        repo_dir.path().to_path_buf(),
        DirtyPolicy::Forbid,
    );
    config.prep_repeats = 0;

    let err = run_benchmark(&config, &mut SilentObserver).unwrap_err();
    assert!(matches!(err, HarnessError::ZeroPrepRepeats));
}

#[test]
fn rank_above_graph_size_returns_sampling_error() {
    let data_dir = TempDir::new().unwrap();
    let snapshot = write_mini_snapshot(data_dir.path());
    let (_, graph) = NetworkSnapshot::load_graph_only(&snapshot).unwrap();

    let err = generate_rank_queries(&graph, &[6], 4, SLICE_NIGHT.departure(), 42).unwrap_err();
    assert!(matches!(
        err,
        SamplingError::RankExceedsGraph {
            exp: 6,
            rank: 64,
            node_count: 36
        }
    ));
}

#[test]
fn percentile_interpolates_r7_quantiles_accurately() {
    let odd = [1.0, 2.0, 3.0, 4.0, 5.0];
    assert!((percentile_sorted(&odd, 0.5) - 3.0).abs() < 1e-12);
    assert!((percentile_sorted(&odd, 0.0) - 1.0).abs() < 1e-12);
    assert!((percentile_sorted(&odd, 1.0) - 5.0).abs() < 1e-12);

    let even = [10.0, 20.0, 30.0, 40.0];
    assert!((percentile_sorted(&even, 0.5) - 25.0).abs() < 1e-12);
    assert!((percentile_sorted(&even, 0.25) - 17.5).abs() < 1e-12);
}
