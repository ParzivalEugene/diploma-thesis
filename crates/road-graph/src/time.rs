use std::cmp::Ordering;
use std::ops::Add;

use thiserror::Error;

/// Суточный период периодических функций времени проезда в миллисекундах.
pub const PERIOD_MS_U64: u64 = 86_400_000;

#[expect(
    clippy::cast_precision_loss,
    reason = "86_400_000 < 2^53, представляется в f64 точно"
)]
pub const PERIOD_MS: f64 = PERIOD_MS_U64 as f64;

#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum TimeError {
    #[error("значение времени должно быть конечным числом")]
    NotFinite,
    #[error("значение времени не может быть отрицательным: {0} мс")]
    Negative(f64),
}

/// Неотрицательный конечный момент времени в миллисекундах.
///
/// Инвариант: значение конечно, `>= 0.0` и не равно `-0.0`, поэтому `Ord` через
/// `f64::total_cmp` согласован с `Eq`. При переходе через полночь растёт монотонно;
/// приведение по модулю суток инкапсулировано внутри крейта и используется только в `Ttf::eval`.
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct Timestamp(f64);

impl Timestamp {
    pub const ZERO: Self = Self(0.0);

    pub fn from_ms(ms: f64) -> Result<Self, TimeError> {
        validate_non_negative_ms(ms).map(Self)
    }

    pub fn from_int_ms(ms: u64) -> Self {
        Self(u64_to_ms(ms))
    }

    pub fn as_ms(self) -> f64 {
        self.0
    }

    pub(crate) fn time_of_day_ms(self) -> f64 {
        let wrapped = self.0.rem_euclid(PERIOD_MS);
        if wrapped >= PERIOD_MS { 0.0 } else { wrapped }
    }

    pub fn checked_sub(self, earlier: Self) -> Option<Duration> {
        if self.0 < earlier.0 {
            return None;
        }
        let diff = self.0 - earlier.0;
        Some(Duration(if diff == 0.0 { 0.0 } else { diff }))
    }

    pub fn approx_eq(self, other: Self, tolerance: Duration) -> bool {
        (self.0 - other.0).abs() <= tolerance.0
    }
}

impl PartialEq for Timestamp {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == Ordering::Equal
    }
}

impl Eq for Timestamp {}

impl PartialOrd for Timestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Timestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Add<Duration> for Timestamp {
    type Output = Self;

    fn add(self, rhs: Duration) -> Self::Output {
        let sum = self.0 + rhs.0;
        debug_assert!(sum.is_finite(), "переполнение Timestamp при сложении");
        Self(sum)
    }
}

/// Неотрицательная конечная длительность проезда в миллисекундах.
///
/// Инвариант: значение конечно, `>= 0.0` и не равно `-0.0`, поэтому `Ord` через
/// `f64::total_cmp` согласован с `Eq`.
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct Duration(f64);

impl Duration {
    pub const ZERO: Self = Self(0.0);

    pub fn from_ms(ms: f64) -> Result<Self, TimeError> {
        validate_non_negative_ms(ms).map(Self)
    }

    pub fn from_int_ms(ms: u64) -> Self {
        Self(u64_to_ms(ms))
    }

    pub fn as_ms(self) -> f64 {
        self.0
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        if self.0 <= other.0 {
            Self::ZERO
        } else {
            Self(self.0 - other.0)
        }
    }

    pub fn approx_eq(self, other: Self, tolerance: Self) -> bool {
        (self.0 - other.0).abs() <= tolerance.0
    }
}

impl PartialEq for Duration {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == Ordering::Equal
    }
}

impl Eq for Duration {}

impl PartialOrd for Duration {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Duration {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Add for Duration {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        let sum = self.0 + rhs.0;
        debug_assert!(sum.is_finite(), "переполнение Duration при сложении");
        Self(sum)
    }
}

fn validate_non_negative_ms(ms: f64) -> Result<f64, TimeError> {
    if !ms.is_finite() {
        return Err(TimeError::NotFinite);
    }
    if ms < 0.0 {
        return Err(TimeError::Negative(ms));
    }
    Ok(if ms == 0.0 { 0.0 } else { ms })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "миллисекунды маршрутов и периодов далеки от 2^53 (~285 тыс. лет)"
)]
fn u64_to_ms(ms: u64) -> f64 {
    ms as f64
}
