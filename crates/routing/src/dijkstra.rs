use std::cmp::Reverse;
use std::collections::BinaryHeap;

use road_graph::{ArcId, EpochTable, NodeId, RoadGraph, Timestamp};

use crate::query::{
    NoopSink, QueryStats, RouteResult, SearchSpaceSink, TdRouter, TracedTdRouter, VecSink,
    reconstruct_arcs,
};

/// Эталонный однонаправленный TD-Dijkstra без ускорений (теорема Орды–Рома при FIFO).
#[derive(Debug)]
#[must_use]
pub struct TdDijkstra<'a> {
    graph: &'a RoadGraph,
    dist: EpochTable<Timestamp>,
    parent: EpochTable<(NodeId, ArcId)>,
    heap: BinaryHeap<QueueEntry>,
}

impl<'a> TdDijkstra<'a> {
    pub fn new(graph: &'a RoadGraph) -> Self {
        let n = graph.node_count();
        Self {
            graph,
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

        self.dist.reset();
        self.parent.reset();
        self.heap.clear();

        self.dist.set(source, departure);
        self.heap.push(QueueEntry {
            arrival: Reverse(departure),
            node: Reverse(source),
        });

        let mut stats = QueryStats::default();
        while let Some(entry) = self.heap.pop() {
            let arrival = entry.arrival.0;
            let node = entry.node.0;
            if self.dist.get(node).is_some_and(|best| arrival > best) {
                continue;
            }
            stats.settled_nodes += 1;
            sink.record_settled(node);
            if node == target {
                let travel_time = arrival
                    .checked_sub(departure)
                    .expect("прибытие в TD-Dijkstra не раньше отправления");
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
                stats.ttf_evals += 1;
                let candidate = self.graph.ttf(arc).arrival(arrival);
                let improves = self.dist.get(next).is_none_or(|best| candidate < best);
                if improves {
                    self.dist.set(next, candidate);
                    self.parent.set(next, (node, arc));
                    self.heap.push(QueueEntry {
                        arrival: Reverse(candidate),
                        node: Reverse(next),
                    });
                }
            }
        }
        None
    }
}

impl TdRouter for TdDijkstra<'_> {
    fn query(
        &mut self,
        source: NodeId,
        target: NodeId,
        departure: Timestamp,
    ) -> Option<RouteResult> {
        self.run_query(source, target, departure, &mut NoopSink)
    }
}

impl TracedTdRouter for TdDijkstra<'_> {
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
struct QueueEntry {
    arrival: Reverse<Timestamp>,
    node: Reverse<NodeId>,
}
