use std::f64::consts::PI;

use road_graph::{Coords, Duration, FifoDirection, Timestamp, Ttf};
use thiserror::Error;

use crate::calibration::{CalibrationError, SLOTS_PER_DAY, SplitMix64, YandexCalibration};
use crate::geo::{midpoint_distance_km, moscow_center, radial_projection_toward_center};
use crate::topology::{CompressedArc, CompressedNetwork};

const SLOT_DURATION_MS: u32 = 1_800_000;
const MIN_DYNAMIC_SPREAD: f64 = 0.05;
const PENDULUM_DEPTH: f64 = 0.45;
const RADIAL_FLOOR: f64 = 0.25;
const RADIAL_AMPLITUDE: f64 = 0.95;
const RADIAL_DECAY_KM: f64 = 22.0;

/// Представление функции времени проезда в целых миллисекундах для бинарного снимка (ADR 0001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscreteTtf {
    Constant(u32),
    Piecewise(Vec<(u32, u32)>),
}

/// Ошибка генерации или преобразования дискретного профиля времени проезда.
#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("ошибка данных калибровки: {0}")]
    Calibration(#[from] CalibrationError),
    #[error("недопустимый профиль времени проезда: {0}")]
    Ttf(#[from] road_graph::TtfError),
    #[error("длительность проезда дуги должна быть конечной и положительной, получено: {0} мс")]
    InvalidDuration(f64),
    #[error("время проезда дуги {0} мс превышает допустимый предел u32")]
    DurationOverflow(u64),
}

impl DiscreteTtf {
    pub fn is_constant(&self) -> bool {
        matches!(self, Self::Constant(_))
    }

    /// Преобразует дискретное представление (целые мс) в строгую FIFO-функцию `road_graph::Ttf`.
    pub fn to_ttf(&self) -> Result<Ttf, ProfileError> {
        match self {
            Self::Constant(ms) => Ok(Ttf::constant(Duration::from_int_ms(u64::from(*ms)))),
            Self::Piecewise(points) => {
                let mut pairs = Vec::with_capacity(points.len());
                for &(at_ms, travel_ms) in points {
                    pairs.push((
                        Timestamp::from_int_ms(u64::from(at_ms)),
                        Duration::from_int_ms(u64::from(travel_ms)),
                    ));
                }
                Ok(Ttf::piecewise(&pairs)?)
            }
        }
    }
}

/// Строит детерминированные FIFO-профили времени проезда для всех дуг сжатой сети Москвы (ADR 0003).
pub fn generate_profiles(
    network: &CompressedNetwork,
    calibration: &YandexCalibration,
    seed: u64,
) -> Result<Vec<DiscreteTtf>, ProfileError> {
    calibration.validate()?;
    let center = moscow_center();
    let mut profiles = Vec::with_capacity(network.arcs.len());
    for (arc_idx, arc) in network.arcs.iter().enumerate() {
        let from = network.coords[arc.from.as_usize()];
        let to = network.coords[arc.to.as_usize()];
        let profile = build_arc_profile(arc, from, to, center, calibration, seed, arc_idx)?;
        profiles.push(profile);
    }
    Ok(profiles)
}

/// Строит FIFO-профиль одной дуги по эмпирической кривой категории, маятниковой и радиальной модуляции.
pub fn build_arc_profile(
    arc: &CompressedArc,
    from: Coords,
    to: Coords,
    center: Coords,
    calibration: &YandexCalibration,
    seed: u64,
    arc_index: usize,
) -> Result<DiscreteTtf, ProfileError> {
    let base_ms = rounded_positive_u32(arc.free_travel_ms)?;
    if arc.road_class.is_local_static() {
        return Ok(DiscreteTtf::Constant(base_ms));
    }

    let curve = calibration.curve(arc.road_class.yandex_category())?;
    let projection = radial_projection_toward_center(from, to, center);
    let dist_km = midpoint_distance_km(from, to, center);
    let radial = RADIAL_FLOOR + RADIAL_AMPLITUDE * (-dist_km / RADIAL_DECAY_KM).exp();
    let stochastic = arc_stochastic_factor(seed, arc_index, curve.inter_segment_cv);

    let mut raw_ms = [0_u32; SLOTS_PER_DAY];
    let mut min_raw = u32::MAX;
    let mut max_raw = 0_u32;
    let mut sum_raw = 0_u64;

    for (slot, &slowdown) in curve.slowdown_48.iter().enumerate() {
        let excess = (slowdown - 1.0).max(0.0);
        let pendulum = pendulum_factor(slot, projection);
        let multiplier = 1.0 + excess * radial * pendulum * stochastic;
        let travel_ms = rounded_positive_u32(arc.free_travel_ms * multiplier)?;
        raw_ms[slot] = travel_ms;
        min_raw = min_raw.min(travel_ms);
        max_raw = max_raw.max(travel_ms);
        sum_raw += u64::from(travel_ms);
    }

    if !exceeds_dynamic_threshold(min_raw, max_raw) {
        let mean_ms = u32::try_from((sum_raw + (SLOTS_PER_DAY as u64 / 2)) / SLOTS_PER_DAY as u64)
            .map_err(|_| ProfileError::DurationOverflow(sum_raw))?;
        return Ok(DiscreteTtf::Constant(mean_ms.max(1)));
    }

    let mut raw_points = Vec::with_capacity(SLOTS_PER_DAY);
    for (slot, &travel_ms) in raw_ms.iter().enumerate() {
        let at_ms = slot_timestamp_ms(slot);
        raw_points.push((
            Timestamp::from_int_ms(u64::from(at_ms)),
            Duration::from_int_ms(u64::from(travel_ms)),
        ));
    }

    let fifo_ttf = Ttf::from_raw_fifoized(&raw_points, FifoDirection::Up)?;
    if fifo_ttf.is_constant() {
        let ms = rounded_positive_u32(fifo_ttf.min_weight().as_ms())?;
        return Ok(DiscreteTtf::Constant(ms));
    }

    let mut fifo_points = Vec::with_capacity(SLOTS_PER_DAY);
    let mut min_fifo = u32::MAX;
    let mut max_fifo = 0_u32;
    for slot in 0..SLOTS_PER_DAY {
        let at_ms = slot_timestamp_ms(slot);
        let evaluated = fifo_ttf
            .eval(Timestamp::from_int_ms(u64::from(at_ms)))
            .as_ms();
        let travel_ms = rounded_positive_u32(evaluated)?;
        min_fifo = min_fifo.min(travel_ms);
        max_fifo = max_fifo.max(travel_ms);
        fifo_points.push((at_ms, travel_ms));
    }

    if !exceeds_dynamic_threshold(min_fifo, max_fifo) {
        return Ok(DiscreteTtf::Constant(min_fifo));
    }

    Ok(DiscreteTtf::Piecewise(fifo_points))
}

fn slot_timestamp_ms(slot: usize) -> u32 {
    let slot_u32 = u32::try_from(slot).expect("индекс 30-минутного слота 0..48 умещается в u32");
    slot_u32 * SLOT_DURATION_MS
}

fn pendulum_factor(slot: usize, radial_projection: f64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "номер слота 0..48 точно представляется в f64"
    )]
    let hour = (slot as f64) * 0.5;
    let morning = raised_cosine(hour, 7.5, 10.5);
    let evening = raised_cosine(hour, 17.0, 20.5);
    (1.0 + PENDULUM_DEPTH * radial_projection * morning
        - PENDULUM_DEPTH * radial_projection * evening)
        .max(0.35)
}

fn raised_cosine(hour: f64, start: f64, end: f64) -> f64 {
    if hour <= start || hour >= end {
        return 0.0;
    }
    let center = f64::midpoint(start, end);
    let half_width = 0.5 * (end - start);
    f64::midpoint(1.0, (PI * (hour - center) / half_width).cos())
}

fn arc_stochastic_factor(seed: u64, arc_index: usize, inter_segment_cv: f64) -> f64 {
    let mixed = seed ^ ((arc_index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mut rng = SplitMix64::new(mixed);
    let u1 = rng.next_unit_f64().max(1e-12);
    let u2 = rng.next_unit_f64();
    let normal = (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos();
    let sigma = inter_segment_cv.clamp(0.02, 0.50);
    (1.0 + sigma * normal).clamp(0.70, 1.35)
}

fn exceeds_dynamic_threshold(min_ms: u32, max_ms: u32) -> bool {
    if min_ms == 0 || max_ms <= min_ms {
        return false;
    }
    f64::from(max_ms - min_ms) / f64::from(min_ms) >= MIN_DYNAMIC_SPREAD
}

fn rounded_positive_u32(ms: f64) -> Result<u32, ProfileError> {
    if !ms.is_finite() || ms <= 0.0 {
        return Err(ProfileError::InvalidDuration(ms));
    }
    let clamped = ms.round().max(1.0);
    if clamped > f64::from(u32::MAX) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "ошибка переполнения форматируется как u64"
        )]
        return Err(ProfileError::DurationOverflow(clamped as u64));
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "значение проверено на диапазон 1..=u32::MAX"
    )]
    Ok(clamped as u32)
}
