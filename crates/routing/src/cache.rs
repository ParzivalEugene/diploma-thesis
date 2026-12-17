use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use road_graph::{Duration, NodeId};
use thiserror::Error;

const CACHE_VERSION: u32 = 1;
const CACHE_HEADER_BYTES: u64 = 44;
const ALT_CACHE_MAGIC: [u8; 8] = *b"NIRALTIX";
const ALT_META_BYTES: u64 = 16;
const CH_CACHE_MAGIC: [u8; 8] = *b"NIRCHIDX";
const CH_META_BYTES: u64 = 32;

/// Ошибка сохранения или загрузки бинарного кэша маршрутного индекса.
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("ошибка ввода-вывода кэша индекса: {0}")]
    Io(#[from] std::io::Error),
    #[error("некорректная сигнатура файла кэша: получено {actual:?}, ожидалось {expected:?}")]
    InvalidMagic { expected: [u8; 8], actual: [u8; 8] },
    #[error("неподдерживаемая версия кэша индекса: {actual} (ожидалась {expected})")]
    UnsupportedVersion { expected: u32, actual: u32 },
    #[error("хэш снимка сети в кэше не совпадает с ожидаемым")]
    HashMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    #[error("повреждённый файл кэша индекса: {reason}")]
    Corrupted { reason: &'static str },
}

pub(crate) struct ChCacheData {
    pub(crate) ranks: Box<[u32]>,
    pub(crate) up_first_out: Box<[u32]>,
    pub(crate) up_head: Box<[NodeId]>,
    pub(crate) up_weight: Box<[Duration]>,
    pub(crate) down_first_in: Box<[u32]>,
    pub(crate) down_tail: Box<[NodeId]>,
    pub(crate) down_weight: Box<[Duration]>,
    pub(crate) shortcut_count: usize,
}

pub(crate) fn save_alt_cache(
    path: &Path,
    snapshot_hash: [u8; 32],
    node_count: usize,
    landmark_count: usize,
    table: &[f64],
) -> Result<(), CacheError> {
    let mut writer = open_writer(path, ALT_CACHE_MAGIC, snapshot_hash)?;
    writer.write_all(&(node_count as u64).to_le_bytes())?;
    writer.write_all(&(landmark_count as u64).to_le_bytes())?;
    write_slice(&mut writer, table, |&v| v.to_le_bytes())?;
    writer.flush()?;
    Ok(())
}

pub(crate) fn load_alt_cache(
    path: &Path,
    expected_hash: [u8; 32],
) -> Result<(usize, usize, Box<[f64]>), CacheError> {
    let min_bytes = CACHE_HEADER_BYTES + ALT_META_BYTES;
    let (mut reader, file_len) = open_reader(path, ALT_CACHE_MAGIC, expected_hash, min_bytes)?;
    let raw_nodes = read_u64(&mut reader)?;
    let raw_landmarks = read_u64(&mut reader)?;
    let _ = checked_u32(raw_nodes, "число вершин ALT превышает u32")?;
    if raw_landmarks > raw_nodes {
        return Err(corrupted("число ориентиров ALT превышает число вершин"));
    }
    let table_len_u64 = raw_nodes
        .checked_mul(raw_landmarks)
        .and_then(|v| v.checked_mul(2))
        .ok_or_else(|| corrupted("переполнение размера таблицы ALT"))?;
    let expected_len = table_len_u64
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add(CACHE_HEADER_BYTES + ALT_META_BYTES))
        .ok_or_else(|| corrupted("переполнение ожидаемой длины кэша ALT"))?;
    if file_len != expected_len {
        return Err(corrupted(
            "размер файла кэша ALT не соответствует заголовку",
        ));
    }
    let node_count = checked_usize(raw_nodes, "число вершин ALT не умещается в usize")?;
    let landmark_count = checked_usize(raw_landmarks, "число ориентиров ALT не умещается в usize")?;
    let table_len = checked_usize(table_len_u64, "размер таблицы ALT не умещается в usize")?;
    let table = read_box(&mut reader, table_len, read_non_negative_f64_or_inf)?;
    Ok((node_count, landmark_count, table))
}

#[expect(
    clippy::too_many_arguments,
    reason = "прямая передача CSR-срезов ChIndex без копирования"
)]
pub(crate) fn save_ch_cache(
    path: &Path,
    snapshot_hash: [u8; 32],
    ranks: &[u32],
    up_first_out: &[u32],
    up_head: &[NodeId],
    up_weight: &[Duration],
    down_first_in: &[u32],
    down_tail: &[NodeId],
    down_weight: &[Duration],
    shortcut_count: usize,
) -> Result<(), CacheError> {
    let mut writer = open_writer(path, CH_CACHE_MAGIC, snapshot_hash)?;
    for value in [
        ranks.len() as u64,
        up_head.len() as u64,
        down_tail.len() as u64,
        shortcut_count as u64,
    ] {
        writer.write_all(&value.to_le_bytes())?;
    }
    write_slice(&mut writer, ranks, |&v| v.to_le_bytes())?;
    write_slice(&mut writer, up_first_out, |&v| v.to_le_bytes())?;
    write_slice(&mut writer, up_head, |n| n.as_u32().to_le_bytes())?;
    write_slice(&mut writer, up_weight, |d| d.as_ms().to_le_bytes())?;
    write_slice(&mut writer, down_first_in, |&v| v.to_le_bytes())?;
    write_slice(&mut writer, down_tail, |n| n.as_u32().to_le_bytes())?;
    write_slice(&mut writer, down_weight, |d| d.as_ms().to_le_bytes())?;
    writer.flush()?;
    Ok(())
}

pub(crate) fn load_ch_cache(
    path: &Path,
    expected_hash: [u8; 32],
) -> Result<ChCacheData, CacheError> {
    let min_bytes = CACHE_HEADER_BYTES + CH_META_BYTES;
    let (mut reader, file_len) = open_reader(path, CH_CACHE_MAGIC, expected_hash, min_bytes)?;
    let raw_nodes = read_u64(&mut reader)?;
    let raw_up = read_u64(&mut reader)?;
    let raw_down = read_u64(&mut reader)?;
    let raw_shortcuts = read_u64(&mut reader)?;

    let node_count_u32 = checked_u32(raw_nodes, "число вершин CH превышает u32")?;
    let up_count_u32 = checked_u32(raw_up, "число восходящих дуг CH превышает u32")?;
    let down_count_u32 = checked_u32(raw_down, "число нисходящих дуг CH превышает u32")?;
    let total_arcs = raw_up
        .checked_add(raw_down)
        .ok_or_else(|| corrupted("переполнение суммарного числа дуг CH"))?;
    if raw_shortcuts > total_arcs {
        return Err(corrupted("число шорткатов превышает общее число дуг CH"));
    }
    if raw_nodes == 0 && (raw_up != 0 || raw_down != 0 || raw_shortcuts != 0) {
        return Err(corrupted(
            "пустой граф CH не может содержать дуги или шорткаты",
        ));
    }

    let offsets_len_u64 = if raw_nodes == 0 { 0 } else { raw_nodes + 1 };
    let expected_len = expected_ch_file_bytes(raw_nodes, offsets_len_u64, raw_up, raw_down)?;
    if file_len != expected_len {
        return Err(corrupted("размер файла кэша CH не соответствует заголовку"));
    }

    let node_count = checked_usize(raw_nodes, "число вершин CH не умещается в usize")?;
    let offsets_len = checked_usize(offsets_len_u64, "длина смещений CH не умещается в usize")?;
    let up_count = checked_usize(raw_up, "число восходящих дуг не умещается в usize")?;
    let down_count = checked_usize(raw_down, "число нисходящих дуг не умещается в usize")?;
    let shortcut_count = checked_usize(raw_shortcuts, "число шорткатов не умещается в usize")?;

    let ranks = read_box(&mut reader, node_count, read_u32)?;
    let up_first_out = read_box(&mut reader, offsets_len, read_u32)?;
    let up_head = read_box(&mut reader, up_count, read_node)?;
    let up_weight = read_box(&mut reader, up_count, read_duration)?;
    let down_first_in = read_box(&mut reader, offsets_len, read_u32)?;
    let down_tail = read_box(&mut reader, down_count, read_node)?;
    let down_weight = read_box(&mut reader, down_count, read_duration)?;

    validate_ranks(&ranks, node_count_u32)?;
    validate_upward_csr(&ranks, &up_first_out, &up_head, up_count_u32)?;
    validate_upward_csr(&ranks, &down_first_in, &down_tail, down_count_u32)?;

    Ok(ChCacheData {
        ranks,
        up_first_out,
        up_head,
        up_weight,
        down_first_in,
        down_tail,
        down_weight,
        shortcut_count,
    })
}

fn open_writer(
    path: &Path,
    magic: [u8; 8],
    snapshot_hash: [u8; 32],
) -> Result<BufWriter<File>, CacheError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut writer = BufWriter::new(File::create(path)?);
    writer.write_all(&magic)?;
    writer.write_all(&CACHE_VERSION.to_le_bytes())?;
    writer.write_all(&snapshot_hash)?;
    Ok(writer)
}

fn open_reader(
    path: &Path,
    expected_magic: [u8; 8],
    expected_hash: [u8; 32],
    min_bytes: u64,
) -> Result<(BufReader<File>, u64), CacheError> {
    let file = File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < CACHE_HEADER_BYTES {
        return Err(corrupted("файл кэша короче заголовка"));
    }
    let mut reader = BufReader::new(file);
    let mut magic = [0_u8; 8];
    reader.read_exact(&mut magic)?;
    if magic != expected_magic {
        return Err(CacheError::InvalidMagic {
            expected: expected_magic,
            actual: magic,
        });
    }
    let version = read_u32(&mut reader)?;
    if version != CACHE_VERSION {
        return Err(CacheError::UnsupportedVersion {
            expected: CACHE_VERSION,
            actual: version,
        });
    }
    let mut actual_hash = [0_u8; 32];
    reader.read_exact(&mut actual_hash)?;
    if actual_hash != expected_hash {
        return Err(CacheError::HashMismatch {
            expected: expected_hash,
            actual: actual_hash,
        });
    }
    if file_len < min_bytes {
        return Err(corrupted("файл кэша короче метаданных"));
    }
    Ok((reader, file_len))
}

fn expected_ch_file_bytes(
    nodes: u64,
    offsets_len: u64,
    up_arcs: u64,
    down_arcs: u64,
) -> Result<u64, CacheError> {
    let overflow = || corrupted("переполнение размера файла кэша CH");
    let ranks_bytes = nodes.checked_mul(4).ok_or_else(overflow)?;
    let offsets_bytes = offsets_len.checked_mul(8).ok_or_else(overflow)?;
    let arc_bytes = up_arcs
        .checked_add(down_arcs)
        .and_then(|v| v.checked_mul(12))
        .ok_or_else(overflow)?;
    CACHE_HEADER_BYTES
        .checked_add(CH_META_BYTES)
        .and_then(|v| v.checked_add(ranks_bytes))
        .and_then(|v| v.checked_add(offsets_bytes))
        .and_then(|v| v.checked_add(arc_bytes))
        .ok_or_else(overflow)
}

fn validate_ranks(ranks: &[u32], node_count: u32) -> Result<(), CacheError> {
    let mut seen = vec![false; ranks.len()];
    for &rank in ranks {
        if rank >= node_count {
            return Err(corrupted("ранг вершины в кэше CH выходит за пределы графа"));
        }
        let slot = &mut seen[rank as usize];
        if *slot {
            return Err(corrupted("дублирующийся ранг вершины в кэше CH"));
        }
        *slot = true;
    }
    Ok(())
}

fn validate_upward_csr(
    ranks: &[u32],
    first_out: &[u32],
    targets: &[NodeId],
    arc_count: u32,
) -> Result<(), CacheError> {
    if ranks.is_empty() {
        if arc_count != 0 {
            return Err(corrupted("пустой CSR в кэше CH не может содержать дуги"));
        }
        return Ok(());
    }
    if first_out[0] != 0 || first_out[ranks.len()] != arc_count {
        return Err(corrupted("некорректные границы смещений CSR в кэше CH"));
    }
    for u in 0..ranks.len() {
        let start = first_out[u];
        let end = first_out[u + 1];
        if start > end || end > arc_count {
            return Err(corrupted("нарушена монотонность смещений CSR в кэше CH"));
        }
        let rank_u = ranks[u];
        for &target in &targets[start as usize..end as usize] {
            let idx = target.as_usize();
            if idx >= ranks.len() || ranks[idx] <= rank_u {
                return Err(corrupted(
                    "нарушен инвариант строгого роста ранга по дугам кэша CH",
                ));
            }
        }
    }
    Ok(())
}

fn corrupted(reason: &'static str) -> CacheError {
    CacheError::Corrupted { reason }
}

fn checked_usize(value: u64, reason: &'static str) -> Result<usize, CacheError> {
    usize::try_from(value).map_err(|_| corrupted(reason))
}

fn checked_u32(value: u64, reason: &'static str) -> Result<u32, CacheError> {
    u32::try_from(value).map_err(|_| corrupted(reason))
}

fn write_slice<T, const N: usize>(
    writer: &mut impl Write,
    values: &[T],
    encode: impl Fn(&T) -> [u8; N],
) -> Result<(), CacheError> {
    for value in values {
        writer.write_all(&encode(value))?;
    }
    Ok(())
}

fn read_box<T, R: Read>(
    reader: &mut R,
    len: usize,
    decode: impl Fn(&mut R) -> Result<T, CacheError>,
) -> Result<Box<[T]>, CacheError> {
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(decode(reader)?);
    }
    Ok(out.into_boxed_slice())
}

fn read_u32(reader: &mut impl Read) -> Result<u32, CacheError> {
    let mut buf = [0_u8; 4];
    reader.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64(reader: &mut impl Read) -> Result<u64, CacheError> {
    let mut buf = [0_u8; 8];
    reader.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

fn read_node(reader: &mut impl Read) -> Result<NodeId, CacheError> {
    Ok(NodeId::new(read_u32(reader)?))
}

fn read_non_negative_f64_or_inf(reader: &mut impl Read) -> Result<f64, CacheError> {
    let mut buf = [0_u8; 8];
    reader.read_exact(&mut buf)?;
    let value = f64::from_le_bytes(buf);
    if value.is_nan() || value < 0.0 {
        return Err(corrupted("некорректное расстояние в таблице кэша"));
    }
    Ok(if value == 0.0 { 0.0 } else { value })
}

fn read_duration(reader: &mut impl Read) -> Result<Duration, CacheError> {
    let mut buf = [0_u8; 8];
    reader.read_exact(&mut buf)?;
    let value = f64::from_le_bytes(buf);
    Duration::from_ms(value).map_err(|_| corrupted("некорректная длительность дуги в кэше"))
}
