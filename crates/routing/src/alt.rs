use std::cmp::Reverse;
use std::collections::BinaryHeap;

use road_graph::{ArcId, EpochTable, NodeId, RoadGraph, Timestamp};

use crate::landmarks::AltIndex;
use crate::query::{
    AStarEntry, NoopSink, QueryStats, RouteResult, SearchSpaceSink, TdRouter, TracedTdRouter,
    VecSink, reconstruct_arcs,
};

/// Зависящий от времени алгоритм A* с допустимой эвристикой ориентиров ([`AltIndex`]).
#[derive(Debug)]
#[must_use]
pub struct TdAlt<'a> {
    graph: &'a RoadGraph,
    index: &'a AltIndex,
    dist: EpochTable<Timestamp>,
    parent: EpochTable<(NodeId, ArcId)>,
    heap: BinaryHeap<AStarEntry>,
}

impl<'a> TdAlt<'a> {
    /// # Panics
    /// Паникует, если `index` построен для графа с другим числом вершин.
    pub fn new(graph: &'a RoadGraph, index: &'a AltIndex) -> Self {
        let n = graph.node_count();
        assert_eq!(
            n,
            index.node_count(),
            "число вершин графа ({n}) не совпадает с AltIndex ({})",
            index.node_count()
        );
        Self {
            graph,
            index,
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

        let initial_h = self.index.lower_bound(source, target)?;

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
                    .expect("прибытие в TD-ALT не раньше отправления");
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
                let Some(h) = self.index.lower_bound(next, target) else {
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

impl TdRouter for TdAlt<'_> {
    fn query(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<RouteResult> {
        self.run_query(source, target, departure, &mut NoopSink)
    }
}

impl TracedTdRouter for TdAlt<'_> {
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
