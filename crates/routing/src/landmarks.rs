use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::Path;

use road_graph::{ArcId, Duration, NodeId, RoadGraph};

use crate::cache::{CacheError, load_alt_cache, save_alt_cache};

/// Способ выбора вершин-ориентиров для индекса ALT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandmarkSelection {
    /// Жадный выбор максимально удалённых вершин по минимальным весам дуг.
    Farthest,
    /// Детерминированная случайная выборка без повторений.
    Random { seed: u64 },
}

/// Предвычисленные расстояния до/от ориентиров по минимальным весам дуг.
///
/// Раскладка node-major (`[from_l0..from_lk, to_l0..to_lk]` на вершину, `f64::INFINITY`
/// для недостижимых пар) держит строку вершины в 1–2 кэш-линиях во время запроса.
#[derive(Debug, Clone)]
#[must_use]
pub struct AltIndex {
    node_count: usize,
    landmark_count: usize,
    table: Box<[f64]>,
}

impl AltIndex {
    pub fn build(graph: &RoadGraph, landmark_count: usize, selection: LandmarkSelection) -> Self {
        let node_count = graph.node_count();
        let count = landmark_count.min(node_count);
        if count == 0 {
            return Self::empty(node_count);
        }
        match selection {
            LandmarkSelection::Farthest => build_farthest(graph, count),
            LandmarkSelection::Random { seed } => {
                let landmarks = select_random_landmarks(node_count, count, seed);
                Self::from_landmarks(graph, &landmarks)
            }
        }
    }

    /// Строит индекс ALT по явно заданному списку ориентиров.
    ///
    /// # Panics
    /// Паникует, если любой ориентир из `landmarks` вне диапазона вершин графа.
    pub fn from_landmarks(graph: &RoadGraph, landmarks: &[NodeId]) -> Self {
        let node_count = graph.node_count();
        for &landmark in landmarks {
            assert!(
                landmark.as_usize() < node_count,
                "ориентир {landmark:?} вне диапазона 0..{node_count}"
            );
        }
        if landmarks.is_empty() {
            return Self::empty(node_count);
        }
        let mut index = Self::allocated(node_count, landmarks.len());
        let mut scratch = StaticDijkstraScratch::new(node_count);
        for (slot, &landmark) in landmarks.iter().enumerate() {
            index.fill_slot(graph, landmark, slot, &mut scratch);
        }
        index
    }

    /// Допустимая и согласованная нижняя оценка времени проезда от `from` до `target`
    /// по направленному неравенству треугольника (Goldberg, Harrelson, 2005).
    ///
    /// Возвращает `None`, если хотя бы один ориентир доказывает недостижимость `target`
    /// из `from` (`d(l, from) < ∞ ∧ d(l, target) = ∞` либо `d(from, l) = ∞ ∧ d(target, l) < ∞`).
    ///
    /// # Panics
    /// Паникует, если `from` или `target` вне диапазона вершин графа.
    pub fn lower_bound(&self, from: NodeId, target: NodeId) -> Option<Duration> {
        assert!(
            from.as_usize() < self.node_count,
            "from {from:?} вне диапазона 0..{}",
            self.node_count
        );
        assert!(
            target.as_usize() < self.node_count,
            "target {target:?} вне диапазона 0..{}",
            self.node_count
        );
        if self.landmark_count == 0 || from == target {
            return Some(Duration::ZERO);
        }
        let m = self.landmark_count;
        let v_row = self.row(from.as_usize());
        let t_row = self.row(target.as_usize());

        let mut best = 0.0_f64;
        for k in 0..m {
            let d_lt = t_row[k];
            let d_lv = v_row[k];
            if d_lv.is_finite() {
                if !d_lt.is_finite() {
                    return None;
                }
                if d_lt > d_lv {
                    best = best.max(d_lt - d_lv);
                }
            }
            let d_vl = v_row[k + m];
            let d_tl = t_row[k + m];
            if d_tl.is_finite() {
                if !d_vl.is_finite() {
                    return None;
                }
                if d_vl > d_tl {
                    best = best.max(d_vl - d_tl);
                }
            }
        }
        Some(Duration::from_ms(best).expect("нижняя оценка ALT конечна и неотрицательна"))
    }

    pub fn landmark_count(&self) -> usize {
        self.landmark_count
    }

    pub fn memory_bytes(&self) -> usize {
        self.table.len() * std::mem::size_of::<f64>()
    }

    pub fn node_count(&self) -> usize {
        self.node_count
    }

    /// Сохраняет индекс ориентиров в бинарный файл кэша с привязкой к SHA-256 снимка сети.
    pub fn save_cache(
        &self,
        path: impl AsRef<Path>,
        snapshot_hash: [u8; 32],
    ) -> Result<(), CacheError> {
        save_alt_cache(
            path.as_ref(),
            snapshot_hash,
            self.node_count,
            self.landmark_count,
            &self.table,
        )
    }

    /// Загружает индекс ориентиров из кэша, проверяя сигнатуру, версию, `expected_hash` и длину.
    pub fn load_cache(path: impl AsRef<Path>, expected_hash: [u8; 32]) -> Result<Self, CacheError> {
        let (node_count, landmark_count, table) = load_alt_cache(path.as_ref(), expected_hash)?;
        Ok(Self {
            node_count,
            landmark_count,
            table,
        })
    }

    fn empty(node_count: usize) -> Self {
        Self {
            node_count,
            landmark_count: 0,
            table: Box::new([]),
        }
    }

    fn allocated(node_count: usize, landmark_count: usize) -> Self {
        let stride = landmark_count * 2;
        Self {
            node_count,
            landmark_count,
            table: vec![f64::INFINITY; node_count * stride].into_boxed_slice(),
        }
    }

    fn stride(&self) -> usize {
        self.landmark_count * 2
    }

    fn row(&self, node: usize) -> &[f64] {
        let stride = self.stride();
        &self.table[node * stride..(node + 1) * stride]
    }

    fn fill_slot(
        &mut self,
        graph: &RoadGraph,
        landmark: NodeId,
        slot: usize,
        scratch: &mut StaticDijkstraScratch,
    ) {
        let stride = self.stride();
        let m = self.landmark_count;
        let forward = scratch.run(graph, landmark, Direction::Forward);
        for (v, &d) in forward.iter().enumerate() {
            self.table[v * stride + slot] = d;
        }
        let backward = scratch.run(graph, landmark, Direction::Backward);
        for (v, &d) in backward.iter().enumerate() {
            self.table[v * stride + m + slot] = d;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct StaticEntry {
    dist: Reverse<Duration>,
    node: Reverse<NodeId>,
}

#[derive(Clone, Copy)]
enum Direction {
    Forward,
    Backward,
}

struct StaticDijkstraScratch {
    dist: Vec<f64>,
    heap: BinaryHeap<StaticEntry>,
}

impl StaticDijkstraScratch {
    fn new(node_count: usize) -> Self {
        Self {
            dist: vec![f64::INFINITY; node_count],
            heap: BinaryHeap::new(),
        }
    }

    fn run(&mut self, graph: &RoadGraph, start: NodeId, direction: Direction) -> &[f64] {
        self.dist.fill(f64::INFINITY);
        self.heap.clear();
        self.dist[start.as_usize()] = 0.0;
        self.heap.push(StaticEntry {
            dist: Reverse(Duration::ZERO),
            node: Reverse(start),
        });
        while let Some(entry) = self.heap.pop() {
            let dist = entry.dist.0;
            let node = entry.node.0;
            if dist.as_ms() > self.dist[node.as_usize()] {
                continue;
            }
            match direction {
                Direction::Forward => self.relax_neighbors(graph, dist, graph.outgoing(node)),
                Direction::Backward => self.relax_neighbors(graph, dist, graph.incoming(node)),
            }
        }
        &self.dist
    }

    fn relax_neighbors(
        &mut self,
        graph: &RoadGraph,
        dist: Duration,
        neighbors: impl Iterator<Item = (ArcId, NodeId)>,
    ) {
        for (arc, next) in neighbors {
            let cand = dist + graph.min_weight(arc);
            if cand.as_ms() < self.dist[next.as_usize()] {
                self.dist[next.as_usize()] = cand.as_ms();
                self.heap.push(StaticEntry {
                    dist: Reverse(cand),
                    node: Reverse(next),
                });
            }
        }
    }
}

fn to_node_id(index: usize) -> NodeId {
    NodeId::new(u32::try_from(index).expect("число вершин графа умещается в u32"))
}

fn build_farthest(graph: &RoadGraph, count: usize) -> AltIndex {
    let node_count = graph.node_count();
    let mut index = AltIndex::allocated(node_count, count);
    let mut scratch = StaticDijkstraScratch::new(node_count);
    let mut chosen = vec![false; node_count];
    let mut min_dist = vec![f64::INFINITY; node_count];

    let first_landmark = {
        let probe = scratch.run(graph, NodeId::new(0), Direction::Forward);
        probe
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_finite())
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(NodeId::new(0), |(v, _)| to_node_id(v))
    };

    let mut current = first_landmark;
    for slot in 0..count {
        chosen[current.as_usize()] = true;
        index.fill_slot(graph, current, slot, &mut scratch);
        for (v, best) in min_dist.iter_mut().enumerate() {
            let row = index.row(v);
            let near = row[slot].min(row[count + slot]);
            if near < *best {
                *best = near;
            }
        }
        if slot + 1 < count {
            current = next_farthest_node(&chosen, &min_dist);
        }
    }
    index
}

fn next_farthest_node(chosen: &[bool], min_dist: &[f64]) -> NodeId {
    let mut best: Option<(NodeId, f64)> = None;
    for (v, (&is_chosen, &d)) in chosen.iter().zip(min_dist.iter()).enumerate() {
        if is_chosen {
            continue;
        }
        if !d.is_finite() {
            return to_node_id(v);
        }
        if best.is_none_or(|(_, score)| d > score) {
            best = Some((to_node_id(v), d));
        }
    }
    best.expect("число ориентиров не превышает число вершин").0
}

fn select_random_landmarks(node_count: usize, count: usize, seed: u64) -> Vec<NodeId> {
    let mut pool: Vec<u32> = (0..node_count)
        .map(|i| u32::try_from(i).expect("число вершин графа умещается в u32"))
        .collect();
    let mut rng = SplitMix64(seed);
    for i in 0..count {
        let remaining = node_count - i;
        let offset = usize::try_from(rng.next_u64() % (remaining as u64))
            .expect("остаток не превышает node_count");
        pool.swap(i, i + offset);
    }
    pool.into_iter().take(count).map(NodeId::new).collect()
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}
