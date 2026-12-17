use thiserror::Error;

use crate::time::{Duration, PERIOD_MS, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FifoDirection {
    /// Сдвиг вниз (`f' <= f`), сохраняет допустимость нижней оценки.
    Down,
    /// Сдвиг вверх (`f' >= f`), сохраняет верхнюю границу.
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TtfError {
    #[error("список опорных точек функции времени проезда пуст")]
    Empty,
    #[error("время опорной точки должно лежать строго в полуинтервале [0, PERIOD_MS)")]
    OutOfPeriod,
    #[error("времена опорных точек должны строго возрастать")]
    NotStrictlyIncreasing,
    #[error("функция нарушает свойство FIFO")]
    FifoViolated,
}

/// Периодическая функция времени проезда по дуге с периодом [`PERIOD_MS`] и свойством FIFO.
///
/// Размер типа 16 байт: статическая дуга хранится встроенно без выделения памяти,
/// кусочно-линейная вынесена в `Box` вместе с кэшем `min_weight` и `max_weight`.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct Ttf(TtfRepr);

impl Ttf {
    pub fn constant(duration: Duration) -> Self {
        Self(TtfRepr::Constant(duration))
    }

    /// Строит периодическую кусочно-линейную TTF, проверяя строгое возрастание
    /// времён в `[0, PERIOD_MS)` и строгое свойство FIFO (включая переход через полночь).
    pub fn piecewise(points: &[(Timestamp, Duration)]) -> Result<Self, TtfError> {
        let breakpoints = validate_domain(points)?;
        validate_fifo(&breakpoints)?;
        Ok(from_validated_breakpoints(breakpoints))
    }

    /// Строит FIFO-функцию из произвольных опорных точек, корректируя значения
    /// в указанном направлении (`Down`: `f' <= f`, `Up`: `f' >= f`).
    pub fn from_raw_fifoized(
        points: &[(Timestamp, Duration)],
        direction: FifoDirection,
    ) -> Result<Self, TtfError> {
        let mut breakpoints = validate_domain(points)?;
        match direction {
            FifoDirection::Down => enforce_fifo_down(&mut breakpoints),
            FifoDirection::Up => enforce_fifo_up(&mut breakpoints),
        }
        Ok(from_validated_breakpoints(breakpoints))
    }

    /// Вычисляет время проезда при въезде в момент `at`.
    /// Гарантирует `self.min_weight() <= result <= self.max_weight()`.
    pub fn eval(&self, at: Timestamp) -> Duration {
        match &self.0 {
            TtfRepr::Constant(duration) => *duration,
            TtfRepr::Piecewise(data) => {
                let t = at.time_of_day_ms();
                let idx = data.points.partition_point(|bp| bp.at_ms <= t);
                let (left, right) = segment_endpoints(&data.points, idx);
                let ratio = (t - left.at_ms) / (right.at_ms - left.at_ms);
                let lo = left.travel_ms.min(right.travel_ms);
                let hi = left.travel_ms.max(right.travel_ms);
                let interpolated =
                    (left.travel_ms + (right.travel_ms - left.travel_ms) * ratio).clamp(lo, hi);
                Duration::from_ms(interpolated)
                    .expect("интерполяция внутри [lo, hi] конечна и неотрицательна")
            }
        }
    }

    pub fn arrival(&self, at: Timestamp) -> Timestamp {
        at + self.eval(at)
    }

    pub fn min_weight(&self) -> Duration {
        match &self.0 {
            TtfRepr::Constant(duration) => *duration,
            TtfRepr::Piecewise(data) => data.min_weight,
        }
    }

    pub fn max_weight(&self) -> Duration {
        match &self.0 {
            TtfRepr::Constant(duration) => *duration,
            TtfRepr::Piecewise(data) => data.max_weight,
        }
    }

    pub fn is_constant(&self) -> bool {
        matches!(self.0, TtfRepr::Constant(_))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum TtfRepr {
    Constant(Duration),
    Piecewise(Box<PiecewiseData>),
}

#[derive(Debug, Clone, PartialEq)]
struct PiecewiseData {
    points: Box<[Breakpoint]>,
    min_weight: Duration,
    max_weight: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Breakpoint {
    at_ms: f64,
    travel_ms: f64,
}

fn validate_domain(points: &[(Timestamp, Duration)]) -> Result<Vec<Breakpoint>, TtfError> {
    if points.is_empty() {
        return Err(TtfError::Empty);
    }
    let mut out = Vec::with_capacity(points.len());
    let mut prev_x: Option<f64> = None;
    for &(at, travel) in points {
        let x = at.as_ms();
        if x >= PERIOD_MS {
            return Err(TtfError::OutOfPeriod);
        }
        if let Some(prev) = prev_x
            && x <= prev
        {
            return Err(TtfError::NotStrictlyIncreasing);
        }
        prev_x = Some(x);
        out.push(Breakpoint {
            at_ms: x,
            travel_ms: travel.as_ms(),
        });
    }
    Ok(out)
}

fn validate_fifo(points: &[Breakpoint]) -> Result<(), TtfError> {
    for i in 0..points.len() {
        let curr = points[i];
        let next = next_shifted(points, i);
        if next.at_ms + next.travel_ms < curr.at_ms + curr.travel_ms {
            return Err(TtfError::FifoViolated);
        }
    }
    Ok(())
}

fn enforce_fifo_up(points: &mut [Breakpoint]) {
    let n = points.len();
    if n < 2 {
        return;
    }
    for _ in 0..2 {
        for i in 0..n {
            let curr = points[i];
            let next = next_shifted(points, i);
            let curr_arrival = curr.at_ms + curr.travel_ms;
            if next.at_ms + next.travel_ms < curr_arrival {
                let mut raised = curr_arrival - next.at_ms;
                if next.at_ms + raised < curr_arrival {
                    raised = raised.next_up();
                }
                points[(i + 1) % n].travel_ms = raised;
            }
        }
    }
}

fn enforce_fifo_down(points: &mut [Breakpoint]) {
    let n = points.len();
    if n < 2 {
        return;
    }
    for _ in 0..2 {
        for i in (0..n).rev() {
            let curr = points[i];
            let next = next_shifted(points, i);
            let next_arrival = next.at_ms + next.travel_ms;
            if curr.at_ms + curr.travel_ms > next_arrival {
                let mut lowered = (next_arrival - curr.at_ms).max(0.0);
                if curr.at_ms + lowered > next_arrival && lowered > 0.0 {
                    lowered = lowered.next_down();
                }
                points[i].travel_ms = lowered;
            }
        }
    }
}

fn from_validated_breakpoints(points: Vec<Breakpoint>) -> Ttf {
    let mut min_ms = f64::INFINITY;
    let mut max_ms = 0.0_f64;
    for bp in &points {
        min_ms = min_ms.min(bp.travel_ms);
        max_ms = max_ms.max(bp.travel_ms);
    }
    let min_weight = Duration::from_ms(min_ms).expect("минимум из конечных длительностей конечен");
    let max_weight = Duration::from_ms(max_ms).expect("максимум из конечных длительностей конечен");
    if points.len() == 1 || min_weight == max_weight {
        return Ttf::constant(min_weight);
    }
    Ttf(TtfRepr::Piecewise(Box::new(PiecewiseData {
        points: points.into_boxed_slice(),
        min_weight,
        max_weight,
    })))
}

fn next_shifted(points: &[Breakpoint], index: usize) -> Breakpoint {
    if index + 1 < points.len() {
        points[index + 1]
    } else {
        Breakpoint {
            at_ms: points[0].at_ms + PERIOD_MS,
            travel_ms: points[0].travel_ms,
        }
    }
}

fn segment_endpoints(points: &[Breakpoint], idx: usize) -> (Breakpoint, Breakpoint) {
    if idx == 0 {
        let last = points[points.len() - 1];
        (
            Breakpoint {
                at_ms: last.at_ms - PERIOD_MS,
                travel_ms: last.travel_ms,
            },
            points[0],
        )
    } else if idx == points.len() {
        let last = points[points.len() - 1];
        (
            last,
            Breakpoint {
                at_ms: points[0].at_ms + PERIOD_MS,
                travel_ms: points[0].travel_ms,
            },
        )
    } else {
        (points[idx - 1], points[idx])
    }
}
