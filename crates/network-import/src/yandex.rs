use std::collections::BTreeMap;
use std::path::Path;

use parqour::{DecodeOptions, ParquetFile, Unbounded};

use crate::calibration::{
    CalibrationError, CategoryCurve, SLOTS_PER_DAY, SplitMix64, YANDEX_CATEGORY_COUNT,
    YandexCalibration, hex_encode, sha256_file,
};
use crate::remote_parquet::RemoteParquet;

const DEFAULT_TIMEZONE_OFFSET_HOURS: i32 = 3;
const MIN_SEGMENT_OBS: usize = 480;
const MIN_VALID_SPEED_KMH: f64 = 1.0;
const MAX_SEGMENT_SLOWDOWN: f64 = 5.0;
const HTTP_WORKERS: usize = 16;

/// Агрегированная суточная сводка замедления по одному сегменту датасета Яндекса.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentSlowdown {
    pub weekday_observations: u64,
    pub v_p90_kmh: f64,
    pub slowdown_48: [f64; SLOTS_PER_DAY],
}

/// Определяет 30-минутный суточный слот (`0..48`) для буднего дня (Пн–Пт)
/// с учётом сдвига часового пояса `tz_offset_hours`. Для выходных (Сб–Вс) возвращает `None`.
pub fn weekday_slot_for_timestamp(ts_ms: i64, tz_offset_hours: i32) -> Option<usize> {
    let tz_offset_ms = i64::from(tz_offset_hours) * 3_600_000;
    let local_secs = (ts_ms + tz_offset_ms).div_euclid(1000);
    let days_since_epoch = local_secs.div_euclid(86_400);
    let weekday = (days_since_epoch + 3).rem_euclid(7);
    if weekday >= 5 {
        return None;
    }
    let sec_of_day = local_secs.rem_euclid(86_400);
    usize::try_from(sec_of_day / 1800).ok()
}

/// Агрегирует 5-минутный ряд скоростей одного сегмента в 48-точечную кривую
/// относительного замедления `r(t) = v_p90 / median(v(t)) >= 1.0`.
pub fn summarize_segment_speeds(
    row_slots: &[Option<usize>],
    speeds: &[Option<f64>],
    min_observations: usize,
) -> Option<SegmentSlowdown> {
    let mut all_valid: Vec<f64> = Vec::new();
    let mut per_slot: Vec<Vec<f64>> = vec![Vec::new(); SLOTS_PER_DAY];

    for (slot_opt, speed_opt) in row_slots.iter().zip(speeds.iter()) {
        let (Some(slot), Some(speed)) = (*slot_opt, *speed_opt) else {
            continue;
        };
        if slot >= SLOTS_PER_DAY || !speed.is_finite() || speed < MIN_VALID_SPEED_KMH {
            continue;
        }
        all_valid.push(speed);
        per_slot[slot].push(speed);
    }

    if all_valid.len() < min_observations {
        return None;
    }
    all_valid.sort_by(f64::total_cmp);
    let v_p90 = quantile_sorted(&all_valid, 0.90);
    if v_p90 < MIN_VALID_SPEED_KMH {
        return None;
    }

    let mut slowdown_48 = [1.0_f64; SLOTS_PER_DAY];
    for (slot, bucket) in per_slot.iter_mut().enumerate() {
        if bucket.is_empty() {
            slowdown_48[slot] = 1.0;
            continue;
        }
        bucket.sort_by(f64::total_cmp);
        let med = quantile_sorted(bucket, 0.50);
        let ratio = (v_p90 / med).clamp(1.0, MAX_SEGMENT_SLOWDOWN);
        slowdown_48[slot] = ratio;
    }

    Some(SegmentSlowdown {
        weekday_observations: all_valid.len() as u64,
        v_p90_kmh: v_p90,
        slowdown_48,
    })
}

/// Строит эмпирическую калибровку по локальному файлу статических признаков
/// и удалённой таблице скоростей `city-traffic-L-raw-speed.parquet` через HTTP Range-запросы.
pub fn calibrate_from_yandex(
    static_features_path: &Path,
    speed_url: &str,
    seed: u64,
    target_segments: usize,
) -> Result<YandexCalibration, CalibrationError> {
    let static_sha256_bytes = sha256_file(static_features_path)?;
    let static_features_sha256 = hex_encode(&static_sha256_bytes);

    let category_nodes = read_static_categories(static_features_path)?;
    let per_cat_sample = sample_stratified(&category_nodes, seed, target_segments);

    let mut sampled_node_ids: Vec<usize> = per_cat_sample
        .values()
        .flat_map(|ids| ids.iter().copied())
        .collect();
    sampled_node_ids.sort_unstable();

    let remote = RemoteParquet::open(speed_url)?;
    let file = remote.file();
    let ts_leaf = file.leaf_index(&["timestamp"])?;

    let mut leaves: Vec<usize> = Vec::with_capacity(sampled_node_ids.len() + 1);
    leaves.push(ts_leaf);
    for &node_id in &sampled_node_ids {
        let col_name = format!("node_{node_id}");
        leaves.push(file.leaf_index(&[col_name.as_str()])?);
    }

    let plan = file.plan(0, &leaves)?.admit(&Unbounded)?;
    let ranges: Vec<_> = plan.ranges().collect();
    let fetched = remote.fetch_ranges_parallel(&ranges, HTTP_WORKERS)?;
    let mut decoded = plan.decode(&fetched, &DecodeOptions::default())?;

    let timestamps = decoded.take_required(ts_leaf)?.into_flat_i64()?;
    let row_slots: Vec<Option<usize>> = timestamps
        .iter()
        .map(|ts_opt| {
            ts_opt.and_then(|ts| weekday_slot_for_timestamp(ts, DEFAULT_TIMEZONE_OFFSET_HOURS))
        })
        .collect();
    let total_weekday_rows = row_slots.iter().filter(|slot| slot.is_some()).count();

    let mut node_category: BTreeMap<usize, u8> = BTreeMap::new();
    for (&cat, ids) in &per_cat_sample {
        for &id in ids {
            node_category.insert(id, cat);
        }
    }

    let mut acc_by_cat: Vec<CategoryAccumulator> = (0..YANDEX_CATEGORY_COUNT)
        .map(|cat| {
            let cat_u8 = u8::try_from(cat).expect("индекс категории Яндекса умещается в u8");
            let sampled = per_cat_sample.get(&cat_u8).map_or(0, Vec::len);
            CategoryAccumulator::new(cat_u8, sampled)
        })
        .collect();

    let mut total_weekday_observations = 0_u64;
    for (offset, &node_id) in sampled_node_ids.iter().enumerate() {
        let leaf = leaves[offset + 1];
        let speeds = decoded.take_required(leaf)?.into_flat_f64()?;
        let cat = node_category[&node_id];
        if let Some(summary) = summarize_segment_speeds(&row_slots, &speeds, MIN_SEGMENT_OBS) {
            total_weekday_observations += summary.weekday_observations;
            acc_by_cat[usize::from(cat)].push(&summary);
        }
    }

    let categories: Vec<CategoryCurve> = acc_by_cat
        .into_iter()
        .map(CategoryAccumulator::finish)
        .collect();
    let (verified_night_free_hour, verified_evening_peak_hour) = verify_diurnal_peaks(&categories);

    let calibration = YandexCalibration {
        version: 1,
        source_dataset: "city-traffic-L (arXiv:2510.02278)".to_owned(),
        seed,
        static_features_sha256,
        speed_file_size_bytes: remote.file_len(),
        timezone_offset_hours: DEFAULT_TIMEZONE_OFFSET_HOURS,
        verified_night_free_hour,
        verified_evening_peak_hour,
        total_weekday_rows,
        total_weekday_observations,
        sampled_node_ids,
        categories,
    };
    calibration.validate()?;
    Ok(calibration)
}

fn read_static_categories(path: &Path) -> Result<BTreeMap<u8, Vec<usize>>, CalibrationError> {
    let bytes = std::fs::read(path)?;
    let file = ParquetFile::from_slice(&bytes)?;
    let cat_idx = file.leaf_index(&["category"])?;

    let mut by_category: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    let mut row_offset = 0_usize;
    for rg in 0..file.num_row_groups() {
        let mut decoded = file.decode_slice(rg, &[cat_idx], &bytes, &DecodeOptions::default())?;
        let values = decoded.take_required(cat_idx)?.into_flat_f64()?;
        for (i, val_opt) in values.iter().enumerate() {
            if let Some(val) = val_opt
                && val.is_finite()
            {
                let rounded = val.round();
                if (0.0..8.0).contains(&rounded) {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "категория дороги проверена на попадание в [0, 8)"
                    )]
                    let cat = rounded as u8;
                    by_category.entry(cat).or_default().push(row_offset + i);
                }
            }
        }
        row_offset += values.len();
    }
    Ok(by_category)
}

fn sample_stratified(
    by_category: &BTreeMap<u8, Vec<usize>>,
    seed: u64,
    target_segments: usize,
) -> BTreeMap<u8, Vec<usize>> {
    let non_empty = by_category.len().max(1);
    let base_quota = target_segments.div_ceil(non_empty);
    let mut selected: BTreeMap<u8, Vec<usize>> = BTreeMap::new();

    for (&cat, nodes) in by_category {
        let take = base_quota.min(nodes.len());
        let mut pool = nodes.clone();
        let mut rng = SplitMix64::new(seed ^ (u64::from(cat).wrapping_mul(0x517c_c1b7_2722_0a95)));
        for i in 0..take {
            let remaining = pool.len() - i;
            let offset = usize::try_from(rng.next_u64() % (remaining as u64))
                .expect("остаток не превышает число сегментов");
            pool.swap(i, i + offset);
        }
        pool.truncate(take);
        pool.sort_unstable();
        selected.insert(cat, pool);
    }
    selected
}

struct CategoryAccumulator {
    category: u8,
    sampled_segments: usize,
    valid_segments: usize,
    weekday_observations: u64,
    v_p90_values: Vec<f64>,
    slot_ratios: Vec<Vec<f64>>,
}

impl CategoryAccumulator {
    fn new(category: u8, sampled_segments: usize) -> Self {
        Self {
            category,
            sampled_segments,
            valid_segments: 0,
            weekday_observations: 0,
            v_p90_values: Vec::new(),
            slot_ratios: vec![Vec::new(); SLOTS_PER_DAY],
        }
    }

    fn push(&mut self, summary: &SegmentSlowdown) {
        self.valid_segments += 1;
        self.weekday_observations += summary.weekday_observations;
        self.v_p90_values.push(summary.v_p90_kmh);
        for (slot, &ratio) in summary.slowdown_48.iter().enumerate() {
            self.slot_ratios[slot].push(ratio);
        }
    }

    fn finish(mut self) -> CategoryCurve {
        self.v_p90_values.sort_by(f64::total_cmp);
        let median_v_p90_kmh = if self.v_p90_values.is_empty() {
            0.0
        } else {
            quantile_sorted(&self.v_p90_values, 0.50)
        };

        let mut slowdown_48 = Vec::with_capacity(SLOTS_PER_DAY);
        let mut peak_cvs: Vec<f64> = Vec::new();
        for (slot, ratios) in self.slot_ratios.iter_mut().enumerate() {
            if ratios.is_empty() {
                slowdown_48.push(1.0);
                continue;
            }
            ratios.sort_by(f64::total_cmp);
            let med = quantile_sorted(ratios, 0.50).max(1.0);
            slowdown_48.push(med);
            if matches!(slot, 16..=20 | 35..=39) {
                let q25 = quantile_sorted(ratios, 0.25);
                let q75 = quantile_sorted(ratios, 0.75);
                let robust_sigma = (q75 - q25) / 1.349;
                peak_cvs.push((robust_sigma / med).clamp(0.01, 1.0));
            }
        }
        peak_cvs.sort_by(f64::total_cmp);
        let inter_segment_cv = if peak_cvs.is_empty() {
            0.0
        } else {
            quantile_sorted(&peak_cvs, 0.50)
        };

        let morning_peak_0830 = slowdown_48[17];
        let evening_peak_1830 = slowdown_48[37];
        CategoryCurve {
            category: self.category,
            sampled_segments: self.sampled_segments,
            valid_segments: self.valid_segments,
            weekday_observations: self.weekday_observations,
            median_v_p90_kmh,
            inter_segment_cv,
            morning_peak_0830,
            evening_peak_1830,
            slowdown_48,
        }
    }
}

fn verify_diurnal_peaks(categories: &[CategoryCurve]) -> (u8, u8) {
    let mut avg_hour = [0.0_f64; 24];
    let mut active = 0_usize;
    for curve in categories {
        if curve.valid_segments > 0 && curve.slowdown_48.len() == SLOTS_PER_DAY {
            active += 1;
            for (h, avg) in avg_hour.iter_mut().enumerate() {
                *avg += f64::midpoint(curve.slowdown_48[2 * h], curve.slowdown_48[2 * h + 1]);
            }
        }
    }
    if active == 0 {
        return (4, 18);
    }

    let mut min_hour = 0_u8;
    let mut min_val = f64::INFINITY;
    let mut max_hour = 0_u8;
    let mut max_val = 0.0_f64;
    for (h, &val) in avg_hour.iter().enumerate() {
        let h_u8 = u8::try_from(h).expect("час суток 0..24 умещается в u8");
        if val < min_val {
            min_val = val;
            min_hour = h_u8;
        }
        if val > max_val {
            max_val = val;
            max_hour = h_u8;
        }
    }
    (min_hour, max_hour)
}

fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    debug_assert_ne!(sorted.len(), 0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "длина выборки наблюдений далека от 2^53"
    )]
    let max_idx = (sorted.len() - 1) as f64;
    let pos = (max_idx * q).clamp(0.0, max_idx);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "целая часть неотрицательного индекса в пределах массива"
    )]
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    #[expect(clippy::cast_precision_loss, reason = "индекс квантиля далёк от 2^53")]
    let frac = pos - (lo as f64);
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}
