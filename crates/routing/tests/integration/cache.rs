use std::fs;

use road_graph::RoadGraph;
use routing::{AltIndex, CacheError, ChIndex, LandmarkSelection};

use crate::ch::{TempCachePath, const_arc};
use crate::fixtures::{grid_graph, sample_coords};

fn saved_ch_bytes(graph: &RoadGraph, hash: [u8; 32], tag: &str) -> Vec<u8> {
    let ch = ChIndex::build(graph);
    let file = TempCachePath::new(tag);
    ch.save_cache(file.path(), hash)
        .expect("кэш CH должен сохраняться");
    fs::read(file.path()).expect("кэш CH должен читаться")
}

fn saved_alt_bytes(graph: &RoadGraph, landmarks: usize, hash: [u8; 32], tag: &str) -> Vec<u8> {
    let alt = AltIndex::build(graph, landmarks, LandmarkSelection::Farthest);
    let file = TempCachePath::new(tag);
    alt.save_cache(file.path(), hash)
        .expect("кэш ALT должен сохраняться");
    fs::read(file.path()).expect("кэш ALT должен читаться")
}

fn load_ch_from_bytes(bytes: &[u8], hash: [u8; 32], tag: &str) -> Result<ChIndex, CacheError> {
    let file = TempCachePath::new(tag);
    fs::write(file.path(), bytes).expect("временный файл кэша CH должен записываться");
    ChIndex::load_cache(file.path(), hash)
}

fn load_alt_from_bytes(bytes: &[u8], hash: [u8; 32], tag: &str) -> Result<AltIndex, CacheError> {
    let file = TempCachePath::new(tag);
    fs::write(file.path(), bytes).expect("временный файл кэша ALT должен записываться");
    AltIndex::load_cache(file.path(), hash)
}

#[test]
fn ch_cache_rejects_invalid_magic() {
    let hash = [0x33; 32];
    let mut bytes = saved_ch_bytes(&grid_graph(3), hash, "ch-magic-src");
    bytes[0] ^= 0xFF;
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-magic"),
        Err(CacheError::InvalidMagic { .. })
    ));
}

#[test]
fn ch_cache_rejects_unsupported_version() {
    let hash = [0x34; 32];
    let mut bytes = saved_ch_bytes(&grid_graph(3), hash, "ch-ver-src");
    bytes[8..12].copy_from_slice(&99_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-ver"),
        Err(CacheError::UnsupportedVersion {
            expected: 1,
            actual: 99
        })
    ));
}

#[test]
fn ch_cache_rejects_truncated_header() {
    let hash = [0x35; 32];
    let bytes = saved_ch_bytes(&grid_graph(3), hash, "ch-trunc-hdr-src");
    assert!(matches!(
        load_ch_from_bytes(&bytes[..20], hash, "ch-trunc-hdr"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_truncated_metadata() {
    let hash = [0x36; 32];
    let bytes = saved_ch_bytes(&grid_graph(3), hash, "ch-trunc-meta-src");
    assert!(matches!(
        load_ch_from_bytes(&bytes[..52], hash, "ch-trunc-meta"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_truncated_body() {
    let hash = [0x37; 32];
    let bytes = saved_ch_bytes(&grid_graph(3), hash, "ch-trunc-body-src");
    assert!(matches!(
        load_ch_from_bytes(&bytes[..bytes.len() - 4], hash, "ch-trunc-body"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_nonzero_arcs_with_zero_nodes() {
    let hash = [0x38; 32];
    let mut bytes = Vec::with_capacity(44 + 32 + 12);
    bytes.extend_from_slice(b"NIRCHIDX");
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&hash);
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&1_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&1_000.0_f64.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-zero-nodes-arcs"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_duplicate_ranks_without_edges() {
    let graph = RoadGraph::build(sample_coords(2), vec![]).unwrap();
    let hash = [0x21; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-dup-rank-src");
    bytes[76..80].copy_from_slice(&0_u32.to_le_bytes());
    bytes[80..84].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-dup-rank"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_out_of_bounds_rank_without_edges() {
    let graph = RoadGraph::build(sample_coords(2), vec![]).unwrap();
    let hash = [0x22; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-oob-rank-src");
    bytes[76..80].copy_from_slice(&5_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-oob-rank"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_nonzero_initial_csr_offset() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let hash = [0x61; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-csr-start-src");
    bytes[84..88].copy_from_slice(&1_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-csr-start"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_mismatched_final_csr_offset() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let hash = [0x62; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-csr-end-src");
    bytes[92..96].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-csr-end"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_non_monotone_csr_offsets() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let hash = [0x63; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-csr-mono-src");
    bytes[88..92].copy_from_slice(&2_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-csr-mono"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_out_of_bounds_csr_target() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let hash = [0x64; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-csr-oob-src");
    bytes[96..100].copy_from_slice(&9_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-csr-oob"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_non_upward_csr_target() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let hash = [0x65; 32];
    let mut bytes = saved_ch_bytes(&graph, hash, "ch-csr-down-src");
    bytes[96..100].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        load_ch_from_bytes(&bytes, hash, "ch-csr-down"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn alt_cache_rejects_truncated_file() {
    let hash = [0x42; 32];
    let bytes = saved_alt_bytes(&grid_graph(3), 2, hash, "alt-trunc-src");
    assert!(matches!(
        load_alt_from_bytes(&bytes[..50], hash, "alt-trunc"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn alt_cache_rejects_landmark_count_exceeding_nodes() {
    let hash = [0x43; 32];
    let mut bytes = saved_alt_bytes(&grid_graph(3), 2, hash, "alt-lm-src");
    bytes[52..60].copy_from_slice(&10_u64.to_le_bytes());
    assert!(matches!(
        load_alt_from_bytes(&bytes, hash, "alt-lm"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn alt_cache_rejects_nan_distance() {
    let hash = [0x44; 32];
    let mut bytes = saved_alt_bytes(&grid_graph(3), 2, hash, "alt-nan-src");
    bytes[60..68].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(matches!(
        load_alt_from_bytes(&bytes, hash, "alt-nan"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn alt_cache_rejects_negative_distance() {
    let hash = [0x45; 32];
    let mut bytes = saved_alt_bytes(&grid_graph(3), 2, hash, "alt-neg-src");
    bytes[60..68].copy_from_slice(&(-1.0_f64).to_le_bytes());
    assert!(matches!(
        load_alt_from_bytes(&bytes, hash, "alt-neg"),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_returns_io_error_for_missing_file() {
    let missing = TempCachePath::new("missing-ch");
    assert!(matches!(
        ChIndex::load_cache(missing.path(), [1; 32]),
        Err(CacheError::Io(_))
    ));
}

#[test]
fn alt_cache_returns_io_error_for_missing_file() {
    let missing = TempCachePath::new("missing-alt");
    assert!(matches!(
        AltIndex::load_cache(missing.path(), [1; 32]),
        Err(CacheError::Io(_))
    ));
}

#[test]
fn cache_save_creates_missing_parent_directory() {
    let dir = std::env::temp_dir().join(format!("nir-routing-nested-{}", std::process::id()));
    let path = dir.join("sub").join("index.ch");
    let ch = ChIndex::build(&grid_graph(2));
    let hash = [0x99; 32];
    ch.save_cache(&path, hash).unwrap();
    assert_eq!(ChIndex::load_cache(&path, hash).unwrap(), ch);
    let _ = fs::remove_dir_all(&dir);
}
