use network_import::{CategoryCurve, SLOTS_PER_DAY, YANDEX_CATEGORY_COUNT, YandexCalibration};

pub(crate) fn synthetic_calibration(peak_slowdown: f64) -> YandexCalibration {
    let mut categories = Vec::with_capacity(YANDEX_CATEGORY_COUNT);
    for cat in 0..YANDEX_CATEGORY_COUNT {
        let cat_u8 = u8::try_from(cat).expect("индекс категории в пределах u8");
        let mut slowdown_48 = vec![1.0_f64; SLOTS_PER_DAY];
        for (slot, val) in slowdown_48.iter_mut().enumerate() {
            let slot_f64 =
                f64::from(u16::try_from(slot).expect("индекс слота 0..48 умещается в u16"));
            if (15..=21).contains(&slot) {
                let dist = (slot_f64 - 17.5).abs() / 3.5;
                *val = 1.0 + (peak_slowdown - 1.0) * (1.0 - dist).max(0.0);
            } else if (34..=40).contains(&slot) {
                let dist = (slot_f64 - 37.0).abs() / 3.5;
                *val = 1.0 + (peak_slowdown - 1.0) * (1.0 - dist).max(0.0);
            }
        }
        categories.push(CategoryCurve {
            category: cat_u8,
            sampled_segments: 100,
            valid_segments: 100,
            weekday_observations: 10_000,
            median_v_p90_kmh: 60.0,
            inter_segment_cv: 0.10,
            morning_peak_0830: slowdown_48[17],
            evening_peak_1830: slowdown_48[37],
            slowdown_48,
        });
    }
    YandexCalibration {
        version: 1,
        source_dataset: "synthetic-test".to_owned(),
        seed: 7,
        static_features_sha256: "0".repeat(64),
        speed_file_size_bytes: 0,
        timezone_offset_hours: 3,
        verified_night_free_hour: 4,
        verified_evening_peak_hour: 18,
        total_weekday_rows: 1000,
        total_weekday_observations: 80_000,
        sampled_node_ids: vec![0, 1, 2],
        categories,
    }
}
