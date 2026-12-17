use std::fs;

use road_graph::RoadGraph;
use routing::{AltIndex, CacheError, ChIndex, LandmarkSelection};

use crate::ch::{TempCachePath, const_arc};
use crate::fixtures::{grid_graph, sample_coords};

fn write_and_load_ch(
    file: &TempCachePath,
    bytes: &[u8],
    hash: [u8; 32],
) -> Result<ChIndex, CacheError> {
    fs::write(file.path(), bytes).expect("временный файл кэша должен записываться");
    ChIndex::load_cache(file.path(), hash)
}

#[test]
fn ch_cache_rejects_bad_magic_version_and_truncations() {
    let ch = ChIndex::build(&grid_graph(4));
    let hash = [0x33; 32];
    let file = TempCachePath::new("ch-header");
    ch.save_cache(file.path(), hash).unwrap();
    let original = fs::read(file.path()).unwrap();

    let mut bad_magic = original.clone();
    bad_magic[0] ^= 0xFF;
    assert!(matches!(
        write_and_load_ch(&file, &bad_magic, hash),
        Err(CacheError::InvalidMagic { .. })
    ));

    let mut bad_version = original.clone();
    bad_version[8..12].copy_from_slice(&99_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &bad_version, hash),
        Err(CacheError::UnsupportedVersion {
            expected: 1,
            actual: 99
        })
    ));

    for truncated_len in [20_usize, 44, 52, original.len() - 4] {
        assert!(matches!(
            write_and_load_ch(&file, &original[..truncated_len], hash),
            Err(CacheError::Corrupted { .. })
        ));
    }
}

#[test]
fn ch_cache_rejects_duplicate_and_out_of_bounds_ranks_without_edges() {
    let graph = RoadGraph::build(sample_coords(2), vec![]).unwrap();
    let ch = ChIndex::build(&graph);
    let hash = [0x21; 32];
    let file = TempCachePath::new("ch-ranks");
    ch.save_cache(file.path(), hash).unwrap();
    let original = fs::read(file.path()).unwrap();

    let mut duplicate_rank = original.clone();
    duplicate_rank[76..80].copy_from_slice(&0_u32.to_le_bytes());
    duplicate_rank[80..84].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &duplicate_rank, hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut oob_rank = original;
    oob_rank[76..80].copy_from_slice(&5_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &oob_rank, hash),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn ch_cache_rejects_corrupt_csr_offsets_and_non_upward_targets() {
    let graph = RoadGraph::build(sample_coords(2), vec![const_arc(0, 1, 1_000)]).unwrap();
    let ch = ChIndex::build(&graph);
    let hash = [0x66; 32];
    let file = TempCachePath::new("ch-csr");
    ch.save_cache(file.path(), hash).unwrap();
    let original = fs::read(file.path()).unwrap();

    let up_offsets = 76 + 8;
    let up_heads = up_offsets + 12;

    let mut bad_start = original.clone();
    bad_start[up_offsets..up_offsets + 4].copy_from_slice(&1_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &bad_start, hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut bad_end = original.clone();
    bad_end[up_offsets + 8..up_offsets + 12].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &bad_end, hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut non_monotone = original.clone();
    non_monotone[up_offsets + 4..up_offsets + 8].copy_from_slice(&2_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &non_monotone, hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut oob_target = original.clone();
    oob_target[up_heads..up_heads + 4].copy_from_slice(&9_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &oob_target, hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut self_or_down_target = original;
    self_or_down_target[up_heads..up_heads + 4].copy_from_slice(&0_u32.to_le_bytes());
    assert!(matches!(
        write_and_load_ch(&file, &self_or_down_target, hash),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn alt_cache_rejects_excess_landmarks_truncation_and_invalid_weights() {
    let alt = AltIndex::build(&grid_graph(3), 2, LandmarkSelection::Farthest);
    let hash = [0x42; 32];
    let file = TempCachePath::new("alt-corrupt");
    alt.save_cache(file.path(), hash).unwrap();
    let original = fs::read(file.path()).unwrap();

    for truncated_len in [20_usize, 44, 50, original.len() - 8] {
        fs::write(file.path(), &original[..truncated_len]).unwrap();
        assert!(matches!(
            AltIndex::load_cache(file.path(), hash),
            Err(CacheError::Corrupted { .. })
        ));
    }

    let mut too_many_landmarks = original.clone();
    too_many_landmarks[52..60].copy_from_slice(&10_u64.to_le_bytes());
    fs::write(file.path(), &too_many_landmarks).unwrap();
    assert!(matches!(
        AltIndex::load_cache(file.path(), hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut with_nan = original.clone();
    with_nan[60..68].copy_from_slice(&f64::NAN.to_le_bytes());
    fs::write(file.path(), &with_nan).unwrap();
    assert!(matches!(
        AltIndex::load_cache(file.path(), hash),
        Err(CacheError::Corrupted { .. })
    ));

    let mut with_negative = original;
    with_negative[60..68].copy_from_slice(&(-1.0_f64).to_le_bytes());
    fs::write(file.path(), &with_negative).unwrap();
    assert!(matches!(
        AltIndex::load_cache(file.path(), hash),
        Err(CacheError::Corrupted { .. })
    ));
}

#[test]
fn loading_missing_cache_file_returns_io_error() {
    let missing = TempCachePath::new("missing");
    assert!(matches!(
        ChIndex::load_cache(missing.path(), [1; 32]),
        Err(CacheError::Io(_))
    ));
    assert!(matches!(
        AltIndex::load_cache(missing.path(), [1; 32]),
        Err(CacheError::Io(_))
    ));
}
