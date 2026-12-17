//! Дорожный граф и периодические функции времени проезда (TTF) с условием FIFO.

mod epoch;
mod graph;
mod time;
mod ttf;

pub use epoch::EpochTable;
pub use graph::{ArcId, ArcInput, Coords, GraphError, NodeId, RoadGraph};
pub use time::{Duration, PERIOD_MS, PERIOD_MS_U64, TimeError, Timestamp};
pub use ttf::{FifoDirection, Ttf, TtfError};
