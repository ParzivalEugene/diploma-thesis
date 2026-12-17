use thiserror::Error;

use crate::time::Duration;
use crate::ttf::Ttf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[must_use]
pub struct NodeId(u32);

impl NodeId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[must_use]
pub struct ArcId(u32);

impl ArcId {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

/// Географические координаты вершины в WGS-84.
///
/// Инвариант: `lat` в `[-90.0, 90.0]`, `lon` в `[-180.0, 180.0]`, оба конечны.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use]
pub struct Coords {
    lat: f64,
    lon: f64,
}

impl Coords {
    pub fn new(lat: f64, lon: f64) -> Result<Self, GraphError> {
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return Err(GraphError::InvalidCoords { lat, lon });
        }
        Ok(Self {
            lat: if lat == 0.0 { 0.0 } else { lat },
            lon: if lon == 0.0 { 0.0 } else { lon },
        })
    }

    pub const fn lat(self) -> f64 {
        self.lat
    }

    pub const fn lon(self) -> f64 {
        self.lon
    }
}

#[derive(Debug, Clone)]
pub struct ArcInput {
    pub from: NodeId,
    pub to: NodeId,
    pub ttf: Ttf,
}

#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum GraphError {
    #[error("число вершин превышает предел u32")]
    TooManyNodes,
    #[error("число дуг превышает предел u32")]
    TooManyArcs,
    #[error("вершина {node:?} вне диапазона 0..{node_count}")]
    InvalidNode { node: NodeId, node_count: usize },
    #[error("недопустимые координаты WGS-84: lat={lat}, lon={lon}")]
    InvalidCoords { lat: f64, lon: f64 },
}

/// Ориентированный дорожный граф в формате прямого и обратного CSR.
///
/// Идентификатор дуги [`ArcId`] совпадает с её индексом в прямом CSR,
/// а обратный CSR ссылается на тот же `ArcId` без дублирования TTF.
#[derive(Debug, Clone)]
#[must_use]
pub struct RoadGraph {
    coords: Box<[Coords]>,
    first_out: Box<[u32]>,
    head: Box<[NodeId]>,
    ttfs: Box<[Ttf]>,
    min_weights: Box<[Duration]>,
    first_in: Box<[u32]>,
    tail: Box<[NodeId]>,
    in_arc: Box<[ArcId]>,
}

impl RoadGraph {
    pub fn build(nodes: Vec<Coords>, arcs: Vec<ArcInput>) -> Result<Self, GraphError> {
        let node_count = nodes.len();
        if u32::try_from(node_count).is_err() {
            return Err(GraphError::TooManyNodes);
        }
        let arc_count = arcs.len();
        if u32::try_from(arc_count).is_err() {
            return Err(GraphError::TooManyArcs);
        }

        let mut out_deg = vec![0_u32; node_count];
        let mut in_deg = vec![0_u32; node_count];
        for arc in &arcs {
            validate_node(arc.from, node_count)?;
            validate_node(arc.to, node_count)?;
            out_deg[arc.from.as_usize()] += 1;
            in_deg[arc.to.as_usize()] += 1;
        }

        let first_out = prefix_sums(&out_deg);
        let first_in = prefix_sums(&in_deg);

        let mut out_cursor = first_out[..node_count].to_vec();
        let mut head = vec![NodeId::default(); arc_count];
        let mut ttf_slots: Vec<Option<Ttf>> = vec![None; arc_count];
        let mut min_weights = vec![Duration::ZERO; arc_count];

        let mut in_cursor = first_in[..node_count].to_vec();
        let mut tail = vec![NodeId::default(); arc_count];
        let mut in_arc = vec![ArcId::default(); arc_count];

        for arc in arcs {
            let from_idx = arc.from.as_usize();
            let pos = out_cursor[from_idx];
            out_cursor[from_idx] += 1;

            let arc_id = ArcId::new(pos);
            let pos_usize = pos as usize;
            head[pos_usize] = arc.to;
            min_weights[pos_usize] = arc.ttf.min_weight();
            ttf_slots[pos_usize] = Some(arc.ttf);

            let to_idx = arc.to.as_usize();
            let rpos = in_cursor[to_idx] as usize;
            in_cursor[to_idx] += 1;
            tail[rpos] = arc.from;
            in_arc[rpos] = arc_id;
        }

        let ttfs: Vec<Ttf> = ttf_slots
            .into_iter()
            .map(|slot| slot.expect("каждая позиция CSR заполнена ровно один раз"))
            .collect();

        Ok(Self {
            coords: nodes.into_boxed_slice(),
            first_out: first_out.into_boxed_slice(),
            head: head.into_boxed_slice(),
            ttfs: ttfs.into_boxed_slice(),
            min_weights: min_weights.into_boxed_slice(),
            first_in: first_in.into_boxed_slice(),
            tail: tail.into_boxed_slice(),
            in_arc: in_arc.into_boxed_slice(),
        })
    }

    pub fn node_count(&self) -> usize {
        self.coords.len()
    }

    pub fn arc_count(&self) -> usize {
        self.head.len()
    }

    /// # Panics
    /// Паникует, если `node.as_usize() >= self.node_count()`.
    pub fn coords(&self, node: NodeId) -> Coords {
        self.coords[node.as_usize()]
    }

    /// # Panics
    /// Паникует, если `node.as_usize() >= self.node_count()`.
    pub fn outgoing(&self, node: NodeId) -> impl Iterator<Item = (ArcId, NodeId)> + '_ {
        let start = self.first_out[node.as_usize()];
        let end = self.first_out[node.as_usize() + 1];
        (start..end).map(|pos| (ArcId::new(pos), self.head[pos as usize]))
    }

    /// # Panics
    /// Паникует, если `node.as_usize() >= self.node_count()`.
    pub fn incoming(&self, node: NodeId) -> impl Iterator<Item = (ArcId, NodeId)> + '_ {
        let start = self.first_in[node.as_usize()] as usize;
        let end = self.first_in[node.as_usize() + 1] as usize;
        (start..end).map(|pos| (self.in_arc[pos], self.tail[pos]))
    }

    /// # Panics
    /// Паникует, если `arc.as_usize() >= self.arc_count()`.
    pub fn ttf(&self, arc: ArcId) -> &Ttf {
        &self.ttfs[arc.as_usize()]
    }

    /// # Panics
    /// Паникует, если `arc.as_usize() >= self.arc_count()`.
    pub fn min_weight(&self, arc: ArcId) -> Duration {
        self.min_weights[arc.as_usize()]
    }
}

fn validate_node(node: NodeId, node_count: usize) -> Result<(), GraphError> {
    if node.as_usize() >= node_count {
        return Err(GraphError::InvalidNode { node, node_count });
    }
    Ok(())
}

fn prefix_sums(degrees: &[u32]) -> Vec<u32> {
    let mut offsets = Vec::with_capacity(degrees.len() + 1);
    let mut acc = 0_u32;
    offsets.push(acc);
    for &deg in degrees {
        acc += deg;
        offsets.push(acc);
    }
    offsets
}
