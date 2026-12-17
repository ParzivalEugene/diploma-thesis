use road_graph::Timestamp;
use serde::{Deserialize, Serialize};

/// Допуск совпадения времени прибытия ускоренных алгоритмов с `TD-Dijkstra` (мс).
pub const VERIFICATION_TOL_MS: f64 = 1e-6;

/// Идентификатор сравниваемого алгоритма маршрутизации.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlgorithmId {
    TdDijkstra,
    TdAltF8,
    TdAltF16,
    TdAltR16,
    TdChPotentials,
}

impl AlgorithmId {
    pub const ALL: [Self; 5] = [
        Self::TdDijkstra,
        Self::TdAltF8,
        Self::TdAltF16,
        Self::TdAltR16,
        Self::TdChPotentials,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TdDijkstra => "td_dijkstra",
            Self::TdAltF8 => "td_alt_f8",
            Self::TdAltF16 => "td_alt_f16",
            Self::TdAltR16 => "td_alt_r16",
            Self::TdChPotentials => "td_ch_potentials",
        }
    }
}

/// Временной срез суток для проведения маршрутных замеров.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeSlice {
    pub name: &'static str,
    pub label: &'static str,
    pub departure_ms: u64,
}

impl TimeSlice {
    pub fn departure(self) -> Timestamp {
        Timestamp::from_int_ms(self.departure_ms)
    }
}

pub const SLICE_NIGHT: TimeSlice = TimeSlice {
    name: "03:00",
    label: "night",
    departure_ms: 3 * 3_600_000,
};

pub const SLICE_MORNING: TimeSlice = TimeSlice {
    name: "08:30",
    label: "morning_peak",
    departure_ms: 8 * 3_600_000 + 1_800_000,
};

pub const SLICE_DAY: TimeSlice = TimeSlice {
    name: "14:00",
    label: "day",
    departure_ms: 14 * 3_600_000,
};

pub const SLICE_EVENING: TimeSlice = TimeSlice {
    name: "18:30",
    label: "evening_peak",
    departure_ms: 18 * 3_600_000 + 1_800_000,
};

/// Два контрастных среза суток для стратификации по рангам Дейкстры.
pub const RANK_SLICES: [TimeSlice; 2] = [SLICE_NIGHT, SLICE_EVENING];

/// Четыре среза суток для парного сравнения алгоритмов на случайных парах вершин.
pub const TOD_SLICES: [TimeSlice; 4] = [SLICE_NIGHT, SLICE_MORNING, SLICE_DAY, SLICE_EVENING];

/// Сводные статистики распределения вещественной метрики.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistributionSummary {
    pub min: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    pub mean: f64,
}

/// Медиана и среднее для целочисленного счётчика операций.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CounterSummary {
    pub p50: f64,
    pub mean: f64,
}

/// Вычисляет квантиль `quantile` из `[0.0, 1.0]` по линейной интерполяции R-7
/// на отсортированном по возрастанию непустом срезе.
pub fn percentile_sorted(sorted: &[f64], quantile: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let clamped = quantile.clamp(0.0, 1.0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "размер выборки замеров далёк от 2^53"
    )]
    let pos = clamped * (sorted.len() - 1) as f64;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "pos лежит в [0, sorted.len() - 1]"
    )]
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    #[expect(
        clippy::cast_precision_loss,
        reason = "индекс выборки замеров далёк от 2^53"
    )]
    let frac = pos - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Вычисляет статистики распределения по копии входного среза.
pub(crate) fn summarize_f64(values: &[f64]) -> DistributionSummary {
    if values.is_empty() {
        return DistributionSummary {
            min: 0.0,
            p50: 0.0,
            p95: 0.0,
            p99: 0.0,
            max: 0.0,
            mean: 0.0,
        };
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    #[expect(
        clippy::cast_precision_loss,
        reason = "размер выборки замеров далёк от 2^53"
    )]
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    DistributionSummary {
        min: sorted[0],
        p50: percentile_sorted(&sorted, 0.50),
        p95: percentile_sorted(&sorted, 0.95),
        p99: percentile_sorted(&sorted, 0.99),
        max: sorted[sorted.len() - 1],
        mean,
    }
}

/// Вычисляет медиану и среднее для массива машинно-независимых счётчиков.
pub(crate) fn summarize_u64(values: &[u64]) -> CounterSummary {
    if values.is_empty() {
        return CounterSummary {
            p50: 0.0,
            mean: 0.0,
        };
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "счётчики операций одного запроса далеки от 2^53"
    )]
    let mut sorted: Vec<f64> = values.iter().map(|&v| v as f64).collect();
    sorted.sort_by(f64::total_cmp);
    #[expect(
        clippy::cast_precision_loss,
        reason = "размер выборки замеров далёк от 2^53"
    )]
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    CounterSummary {
        p50: percentile_sorted(&sorted, 0.50),
        mean,
    }
}

/// Безопасно вычисляет отношение `numerator / denominator`, возвращая `0.0` при нулевом знаменателе.
pub(crate) fn safe_ratio(numerator: f64, denominator: f64) -> f64 {
    if denominator <= 0.0 {
        0.0
    } else {
        numerator / denominator
    }
}

/// Переводит размер в байтах в мебибайты (`МиБ`).
pub(crate) fn bytes_to_mib(bytes: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "объём оперативной памяти индекса далёк от 2^53"
    )]
    let value = bytes as f64;
    value / (1024.0 * 1024.0)
}
