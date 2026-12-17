use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use parqour::ParquetError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::remote_parquet::RemoteParquetError;

/// Число 30-минутных интервалов в сутках.
pub const SLOTS_PER_DAY: usize = 48;

/// Число категорий дорог в датасете `city-traffic-L` (0..=7).
pub const YANDEX_CATEGORY_COUNT: usize = 8;

/// URL таблицы статических признаков `city-traffic-L` на Kaggle.
pub const DEFAULT_STATIC_URL: &str = "https://www.kaggle.com/api/v1/datasets/download/mightyneghbor/city-traffic-benchmarks/city-traffic-L-raw-static-features.parquet";

/// URL таблицы 5-минутных скоростей `city-traffic-L` на Kaggle.
pub const DEFAULT_SPEED_URL: &str = "https://www.kaggle.com/api/v1/datasets/download/mightyneghbor/city-traffic-benchmarks/city-traffic-L-raw-speed.parquet";

/// Эмпирическая суточная кривая относительного замедления для одной дорожной категории Яндекса.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryCurve {
    pub category: u8,
    pub sampled_segments: usize,
    pub valid_segments: usize,
    pub weekday_observations: u64,
    pub median_v_p90_kmh: f64,
    pub inter_segment_cv: f64,
    pub morning_peak_0830: f64,
    pub evening_peak_1830: f64,
    pub slowdown_48: Vec<f64>,
}

/// Воспроизводимый артефакт эмпирической калибровки по датасету `city-traffic-L` (ADR 0003).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YandexCalibration {
    pub version: u32,
    pub source_dataset: String,
    pub seed: u64,
    pub static_features_sha256: String,
    pub speed_file_size_bytes: u64,
    pub timezone_offset_hours: i32,
    pub verified_night_free_hour: u8,
    pub verified_evening_peak_hour: u8,
    pub total_weekday_rows: usize,
    pub total_weekday_observations: u64,
    pub sampled_node_ids: Vec<usize>,
    pub categories: Vec<CategoryCurve>,
}

/// Ошибка чтения или построения артефакта калибровки Яндекса.
#[derive(Debug, Error)]
pub enum CalibrationError {
    #[error("ошибка ввода-вывода калибровки: {0}")]
    Io(#[from] std::io::Error),
    #[error("ошибка разбора локального Parquet: {0}")]
    Parquet(#[from] ParquetError),
    #[error("ошибка удалённого чтения Parquet: {0}")]
    Remote(#[from] RemoteParquetError),
    #[error("ошибка сериализации JSON калибровки: {0}")]
    Json(#[from] serde_json::Error),
    #[error("некорректная кривая калибровки для категории {category}: {reason}")]
    InvalidCurve { category: u8, reason: String },
    #[error("в калибровке отсутствует категория {0}")]
    MissingCategory(u8),
}

impl YandexCalibration {
    /// Загружает сохранённый JSON-артефакт калибровки для офлайн-сборки снимка сети.
    pub fn load_json(path: &Path) -> Result<Self, CalibrationError> {
        let text = std::fs::read_to_string(path)?;
        let calibration: Self = serde_json::from_str(&text)?;
        calibration.validate()?;
        Ok(calibration)
    }

    /// Сохраняет артефакт калибровки в форматированный JSON.
    pub fn save_json(&self, path: &Path) -> Result<(), CalibrationError> {
        self.validate()?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(path, text)?;
        Ok(())
    }

    /// Проверяет целостность всех 8 кривых замедления (ровно 48 точек, значения `>= 1.0`).
    pub fn validate(&self) -> Result<(), CalibrationError> {
        for cat in 0..YANDEX_CATEGORY_COUNT {
            let cat_u8 = u8::try_from(cat).expect("число категорий Яндекса не превышает u8");
            let curve = self
                .categories
                .iter()
                .find(|entry| entry.category == cat_u8)
                .ok_or(CalibrationError::MissingCategory(cat_u8))?;
            if curve.slowdown_48.len() != SLOTS_PER_DAY {
                return Err(CalibrationError::InvalidCurve {
                    category: cat_u8,
                    reason: format!(
                        "ожидалось {SLOTS_PER_DAY} точек, получено {}",
                        curve.slowdown_48.len()
                    ),
                });
            }
            for &val in &curve.slowdown_48 {
                if !val.is_finite() || val < 1.0 {
                    return Err(CalibrationError::InvalidCurve {
                        category: cat_u8,
                        reason: format!("недопустимый коэффициент замедления {val}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// Возвращает кривую замедления для дорожной категории Яндекса `0..=7`.
    pub fn curve(&self, category: u8) -> Result<&CategoryCurve, CalibrationError> {
        self.categories
            .iter()
            .find(|entry| entry.category == category)
            .ok_or(CalibrationError::MissingCategory(category))
    }
}

/// Вычисляет SHA-256 произвольного файла потоково без загрузки всего файла в память.
pub fn sha256_file(path: &Path) -> Result<[u8; 32], std::io::Error> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().into())
}

/// Кодирует массив байт в шестнадцатеричную строку нижнего регистра.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) struct SplitMix64(u64);

impl SplitMix64 {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub(crate) fn next_unit_f64(&mut self) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "2^53 точно представляется в f64"
        )]
        const SCALE: f64 = 1.0 / ((1_u64 << 53) as f64);
        #[expect(
            clippy::cast_precision_loss,
            reason = "сдвиг >> 11 даёт ровно 53 бита мантиссы f64"
        )]
        let mantissa = (self.next_u64() >> 11) as f64;
        mantissa * SCALE
    }
}
