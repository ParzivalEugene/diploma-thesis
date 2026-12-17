use std::cmp::Reverse;
use std::collections::BinaryHeap;

use road_graph::{ArcId, Duration, EpochTable, NodeId, RoadGraph, Timestamp};

use crate::ch::ChIndex;
use crate::query::{
    AStarEntry, NoopSink, QueryStats, RouteResult, SearchSpaceSink, TdRouter, TracedTdRouter,
    VecSink, reconstruct_arcs,
};

/// Точный допустимый и согласованный потенциал на основе статической иерархии сжатий
/// (Strasser, Wagner, Zeitz, 2021).
///
/// [`ChPotential::init`] выполняет обратный поиск вверх по `down_in` от `target`,
/// а [`ChPotential::lower_bound`] лениво вычисляет и кэширует точное статическое
/// расстояние `d_min(from, target)` вверх по `up_out` в [`EpochTable`].
#[derive(Debug)]
#[must_use]
pub struct ChPotential<'a> {
    index: &'a ChIndex,
    target: Option<NodeId>,
    back_dist: EpochTable<Duration>,
    potentials: EpochTable<f64>,
    back_heap: BinaryHeap<BackEntry>,
    stack: Vec<DfsFrame>,
}

impl<'a> ChPotential<'a> {
    pub fn new(index: &'a ChIndex) -> Self {
        let n = index.node_count();
        Self {
            index,
            target: None,
            back_dist: EpochTable::new(n),
            potentials: EpochTable::new(n),
            back_heap: BinaryHeap::new(),
            stack: Vec::new(),
        }
    }

    /// Подготавливает потенциал к запросам с целевой вершиной `target`,
    /// выполняя обратный поиск вверх по обращённому нисходящему графу `ChIndex`.
    ///
    /// # Panics
    /// Паникует, если `target` вне диапазона вершин графа.
    pub fn init(&mut self, target: NodeId) {
        let n = self.index.node_count();
        assert!(
            target.as_usize() < n,
            "target {target:?} вне диапазона 0..{n}"
        );

        self.target = Some(target);
        self.back_dist.reset();
        self.potentials.reset();
        self.back_heap.clear();

        self.back_dist.set(target, Duration::ZERO);
        self.potentials.set(target, 0.0);
        self.back_heap.push(BackEntry {
            dist: Reverse(Duration::ZERO),
            node: Reverse(target),
        });

        while let Some(entry) = self.back_heap.pop() {
            let dist = entry.dist.0;
            let node = entry.node.0;
            if self.back_dist.get(node).is_some_and(|best| dist > best) {
                continue;
            }
            let (tails, weights) = self.index.down_incoming(node);
            for (&prev, &weight) in tails.iter().zip(weights.iter()) {
                let cand = dist + weight;
                if self.back_dist.get(prev).is_none_or(|best| cand < best) {
                    self.back_dist.set(prev, cand);
                    self.back_heap.push(BackEntry {
                        dist: Reverse(cand),
                        node: Reverse(prev),
                    });
                }
            }
        }
    }

    /// Возвращает точное статическое расстояние `d_min(from, target)` по минимальным
    /// весам дуг либо `None`, если цель недостижима из `from`.
    ///
    /// # Panics
    /// Паникует, если не был вызван [`ChPotential::init`] либо `from` вне диапазона графа.
    pub fn lower_bound(&mut self, from: NodeId) -> Option<Duration> {
        assert!(
            self.target.is_some(),
            "перед вызовом lower_bound необходимо вызвать init(target)"
        );
        let n = self.index.node_count();
        assert!(from.as_usize() < n, "from {from:?} вне диапазона 0..{n}");

        if let Some(cached) = self.potentials.get(from) {
            return finite_duration(cached);
        }

        self.stack.clear();
        self.stack.push(DfsFrame::Expand(from));
        while let Some(frame) = self.stack.pop() {
            match frame {
                DfsFrame::Expand(node) => {
                    if self.potentials.get(node).is_some() {
                        continue;
                    }
                    self.stack.push(DfsFrame::Evaluate(node));
                    let (heads, _) = self.index.up_outgoing(node);
                    for &next in heads {
                        if self.potentials.get(next).is_none() {
                            self.stack.push(DfsFrame::Expand(next));
                        }
                    }
                }
                DfsFrame::Evaluate(node) => {
                    let mut best = self
                        .back_dist
                        .get(node)
                        .map_or(f64::INFINITY, Duration::as_ms);
                    let (heads, weights) = self.index.up_outgoing(node);
                    for (&next, &weight) in heads.iter().zip(weights.iter()) {
                        let next_pot = self
                            .potentials
                            .get(next)
                            .expect("верхний сосед вычислен раньше текущей вершины");
                        if next_pot.is_finite() {
                            best = best.min(weight.as_ms() + next_pot);
                        }
                    }
                    self.potentials.set(node, best);
                }
            }
        }

        let value = self
            .potentials
            .get(from)
            .expect("потенциал исходной вершины вычислен");
        finite_duration(value)
    }
}

/// Зависящий от времени алгоритм A* с точными потенциалами иерархии сжатий ([`ChPotential`]).
#[derive(Debug)]
#[must_use]
pub struct TdChPotentials<'a> {
    graph: &'a RoadGraph,
    potential: ChPotential<'a>,
    dist: EpochTable<Timestamp>,
    parent: EpochTable<(NodeId, ArcId)>,
    heap: BinaryHeap<AStarEntry>,
}

impl<'a> TdChPotentials<'a> {
    /// # Panics
    /// Паникует, если `index` построен для графа с другим числом вершин.
    pub fn new(graph: &'a RoadGraph, index: &'a ChIndex) -> Self {
        let n = graph.node_count();
        assert_eq!(
            n,
            index.node_count(),
            "число вершин графа ({n}) не совпадает с ChIndex ({})",
            index.node_count()
        );
        Self {
            graph,
            potential: ChPotential::new(index),
            dist: EpochTable::new(n),
            parent: EpochTable::new(n),
            heap: BinaryHeap::new(),
        }
    }

    fn run_query(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
        sink: &mut impl SearchSpaceSink,
    ) -> Option<RouteResult> {
        let node_count = self.graph.node_count();
        assert!(
            source.as_usize() < node_count,
            "source {source:?} вне диапазона 0..{node_count}"
        );
        assert!(
            target.as_usize() < node_count,
            "target {target:?} вне диапазона 0..{node_count}"
        );

        self.potential.init(target);
        let initial_h = self.potential.lower_bound(source)?;

        self.dist.reset();
        self.parent.reset();
        self.heap.clear();

        self.dist.set(source, departure);
        self.heap.push(AStarEntry {
            f_score: Reverse(departure + initial_h),
            arrival: departure,
            node: Reverse(source),
        });

        let mut stats = QueryStats::default();
        while let Some(entry) = self.heap.pop() {
            let arrival = entry.arrival;
            let node = entry.node.0;
            if self.dist.get(node).is_some_and(|best| arrival > best) {
                continue;
            }
            stats.settled_nodes += 1;
            sink.record_settled(node);
            if node == target {
                let travel_time = arrival
                    .checked_sub(departure)
                    .expect("прибытие в TD-CH-Potentials не раньше отправления");
                let arcs = reconstruct_arcs(&self.parent, source, target);
                return Some(RouteResult {
                    arrival,
                    travel_time,
                    arcs,
                    stats,
                });
            }
            for (arc, next) in self.graph.outgoing(node) {
                stats.relaxed_arcs += 1;
                let Some(h) = self.potential.lower_bound(next) else {
                    continue;
                };
                stats.ttf_evals += 1;
                let candidate = self.graph.ttf(arc).arrival(arrival);
                let improves = self.dist.get(next).is_none_or(|best| candidate < best);
                if improves {
                    self.dist.set(next, candidate);
                    self.parent.set(next, (node, arc));
                    self.heap.push(AStarEntry {
                        f_score: Reverse(candidate + h),
                        arrival: candidate,
                        node: Reverse(next),
                    });
                }
            }
        }
        None
    }
}

impl TdRouter for TdChPotentials<'_> {
    fn query(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<RouteResult> {
        self.run_query(source, target, departure, &mut NoopSink)
    }
}

impl TracedTdRouter for TdChPotentials<'_> {
    fn query_with_search_space(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<(RouteResult, Vec<NodeId>)> {
        let mut sink = VecSink(Vec::new());
        let route = self.run_query(source, target, departure, &mut sink)?;
        Some((route, sink.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct BackEntry {
    dist: Reverse<Duration>,
    node: Reverse<NodeId>,
}

#[derive(Debug, Clone, Copy)]
enum DfsFrame {
    Expand(NodeId),
    Evaluate(NodeId),
}

fn finite_duration(ms: f64) -> Option<Duration> {
    ms.is_finite()
        .then(|| Duration::from_ms(ms).expect("потенциал CH конечен и неотрицателен"))
}
