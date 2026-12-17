use std::cmp::Reverse;
use std::collections::BinaryHeap;

use road_graph::{Duration, EpochTable, NodeId, RoadGraph};

const WITNESS_MAX_SETTLED: u32 = 40;
const WITNESS_MAX_HOPS: u8 = 5;
const REBUILD_MIN_LAZY_UPDATES: usize = 64;

#[derive(Debug, Clone, Copy)]
pub(crate) struct AdjEdge {
    pub(crate) node: u32,
    pub(crate) weight: Duration,
    is_shortcut: bool,
}

pub(crate) struct ContractedGraph {
    pub(crate) ranks: Vec<u32>,
    pub(crate) up_out: Vec<Vec<AdjEdge>>,
    pub(crate) down_in: Vec<Vec<AdjEdge>>,
    pub(crate) shortcut_count: usize,
}

pub(crate) fn contract_graph(graph: &RoadGraph) -> ContractedGraph {
    ContractionBuilder::new(graph).contract_all()
}

#[derive(Debug, Clone, Copy)]
struct PendingShortcut {
    from: u32,
    to: u32,
    weight: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ContractEntry {
    priority: Reverse<i64>,
    node: Reverse<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct WitnessEntry {
    dist: Reverse<Duration>,
    node: u32,
    hops: u8,
}

struct WitnessSearch {
    dist: EpochTable<f64>,
    target_limit: EpochTable<f64>,
    heap: BinaryHeap<WitnessEntry>,
}

impl WitnessSearch {
    fn new(node_count: usize) -> Self {
        Self {
            dist: EpochTable::new(node_count),
            target_limit: EpochTable::new(node_count),
            heap: BinaryHeap::new(),
        }
    }

    fn run(
        &mut self,
        out_edges: &[Vec<AdjEdge>],
        start: u32,
        forbidden: u32,
        base_weight: f64,
        targets: &[AdjEdge],
    ) {
        self.target_limit.reset();
        self.dist.reset();

        let mut remaining = 0_usize;
        let mut max_limit = 0.0_f64;
        for edge in targets {
            if edge.node == start {
                continue;
            }
            let limit = base_weight + edge.weight.as_ms();
            self.target_limit.set(NodeId::new(edge.node), limit);
            if limit > max_limit {
                max_limit = limit;
            }
            remaining += 1;
        }
        if remaining == 0 {
            return;
        }

        self.heap.clear();
        self.dist.set(NodeId::new(start), 0.0);
        self.heap.push(WitnessEntry {
            dist: Reverse(Duration::ZERO),
            node: start,
            hops: 0,
        });

        let mut settled = 0_u32;
        while let Some(entry) = self.heap.pop() {
            let d = entry.dist.0.as_ms();
            if self
                .dist
                .get(NodeId::new(entry.node))
                .is_some_and(|best| d > best)
            {
                continue;
            }
            if d > max_limit || remaining == 0 {
                break;
            }
            settled += 1;
            if settled > WITNESS_MAX_SETTLED {
                break;
            }
            for edge in &out_edges[entry.node as usize] {
                if edge.node == forbidden {
                    continue;
                }
                let cand = d + edge.weight.as_ms();
                if cand > max_limit {
                    continue;
                }
                let next_node = NodeId::new(edge.node);
                let prev = self.dist.get(next_node).unwrap_or(f64::INFINITY);
                if cand < prev {
                    self.dist.set(next_node, cand);
                    if let Some(limit) = self.target_limit.get(next_node)
                        && prev > limit
                        && cand <= limit
                    {
                        remaining -= 1;
                    }
                    if entry.hops + 1 < WITNESS_MAX_HOPS && remaining > 0 {
                        let cand_dur = Duration::from_ms(cand)
                            .expect("сумма неотрицательных весов дуг конечна");
                        self.heap.push(WitnessEntry {
                            dist: Reverse(cand_dur),
                            node: edge.node,
                            hops: entry.hops + 1,
                        });
                    }
                }
            }
        }
    }

    fn has_witness(&self, target: u32, limit: f64) -> bool {
        self.dist
            .get(NodeId::new(target))
            .is_some_and(|best| best <= limit)
    }
}

struct ContractionBuilder {
    out_edges: Vec<Vec<AdjEdge>>,
    in_edges: Vec<Vec<AdjEdge>>,
    up_out: Vec<Vec<AdjEdge>>,
    down_in: Vec<Vec<AdjEdge>>,
    contracted: Vec<bool>,
    ranks: Vec<u32>,
    levels: Vec<u32>,
    contracted_neighbors: Vec<u32>,
    neighbor_epoch: Vec<u32>,
    pending_shortcuts: Vec<PendingShortcut>,
    shortcut_count: usize,
    witness: WitnessSearch,
}

impl ContractionBuilder {
    fn new(graph: &RoadGraph) -> Self {
        let n = graph.node_count();
        let mut out_edges = vec![Vec::new(); n];
        let mut in_edges = vec![Vec::new(); n];

        for (u, list) in out_edges.iter_mut().enumerate() {
            let u_u32 = u32::try_from(u).expect("число вершин графа умещается в u32");
            for (arc, head) in graph.outgoing(NodeId::new(u_u32)) {
                let to = head.as_u32();
                if to != u_u32 {
                    list.push(AdjEdge {
                        node: to,
                        weight: graph.min_weight(arc),
                        is_shortcut: false,
                    });
                }
            }
            deduplicate_min_edges(list);
            for edge in list.iter() {
                in_edges[edge.node as usize].push(AdjEdge {
                    node: u_u32,
                    weight: edge.weight,
                    is_shortcut: false,
                });
            }
        }

        Self {
            out_edges,
            in_edges,
            up_out: vec![Vec::new(); n],
            down_in: vec![Vec::new(); n],
            contracted: vec![false; n],
            ranks: vec![0; n],
            levels: vec![0; n],
            contracted_neighbors: vec![0; n],
            neighbor_epoch: vec![0; n],
            pending_shortcuts: Vec::new(),
            shortcut_count: 0,
            witness: WitnessSearch::new(n),
        }
    }

    fn contract_all(mut self) -> ContractedGraph {
        let n = self.ranks.len();
        let mut queue = self.build_queue();
        let mut remaining = n;
        let mut next_rank = 0_u32;
        let mut lazy_updates = 0_usize;

        while let Some(entry) = queue.pop() {
            let v = entry.node.0;
            if self.contracted[v as usize] {
                continue;
            }
            let fresh = self.simulate(v);
            while queue
                .peek()
                .is_some_and(|top| self.contracted[top.node.0 as usize])
            {
                let _ = queue.pop();
            }
            if queue.peek().is_some_and(|top| fresh > top.priority.0) {
                queue.push(ContractEntry {
                    priority: Reverse(fresh),
                    node: Reverse(v),
                });
                lazy_updates += 1;
                if lazy_updates >= remaining.max(REBUILD_MIN_LAZY_UPDATES) {
                    queue = self.build_queue();
                    lazy_updates = 0;
                }
                continue;
            }
            self.contract_node(v, next_rank);
            next_rank += 1;
            remaining -= 1;
        }

        ContractedGraph {
            ranks: self.ranks,
            up_out: self.up_out,
            down_in: self.down_in,
            shortcut_count: self.shortcut_count,
        }
    }

    fn build_queue(&mut self) -> BinaryHeap<ContractEntry> {
        let mut entries = Vec::with_capacity(self.ranks.len());
        for v in 0..self.ranks.len() {
            if !self.contracted[v] {
                let v_u32 = u32::try_from(v).expect("число вершин графа умещается в u32");
                let priority = Reverse(self.simulate(v_u32));
                entries.push(ContractEntry {
                    priority,
                    node: Reverse(v_u32),
                });
            }
        }
        BinaryHeap::from(entries)
    }

    fn simulate(&mut self, v: u32) -> i64 {
        let v_idx = v as usize;
        let in_len = self.in_edges[v_idx].len();
        let out_len = self.out_edges[v_idx].len();
        self.pending_shortcuts.clear();
        if in_len > 0 && out_len > 0 {
            for i in 0..in_len {
                let in_edge = self.in_edges[v_idx][i];
                let base = in_edge.weight.as_ms();
                self.witness.run(
                    &self.out_edges,
                    in_edge.node,
                    v,
                    base,
                    &self.out_edges[v_idx],
                );
                for out_edge in &self.out_edges[v_idx] {
                    if out_edge.node == in_edge.node {
                        continue;
                    }
                    let via_v = base + out_edge.weight.as_ms();
                    if !self.witness.has_witness(out_edge.node, via_v) {
                        self.pending_shortcuts.push(PendingShortcut {
                            from: in_edge.node,
                            to: out_edge.node,
                            weight: in_edge.weight + out_edge.weight,
                        });
                    }
                }
            }
        }
        let added = i64::try_from(self.pending_shortcuts.len())
            .expect("число шорткатов вершины умещается в i64");
        let removed = i64::try_from(in_len + out_len).expect("степень вершины умещается в i64");
        let edge_diff = added - removed;
        2 * edge_diff + i64::from(self.contracted_neighbors[v_idx]) + i64::from(self.levels[v_idx])
    }

    fn contract_node(&mut self, v: u32, rank: u32) {
        let v_idx = v as usize;
        let in_list = std::mem::take(&mut self.in_edges[v_idx]);
        let out_list = std::mem::take(&mut self.out_edges[v_idx]);

        self.contracted[v_idx] = true;
        self.ranks[v_idx] = rank;
        let next_level = self.levels[v_idx] + 1;
        let mark = rank + 1;

        for edge in &in_list {
            if edge.is_shortcut {
                self.shortcut_count += 1;
            }
            let u_idx = edge.node as usize;
            remove_edge(&mut self.out_edges[u_idx], v);
            self.mark_neighbor(u_idx, mark, next_level);
        }
        for edge in &out_list {
            if edge.is_shortcut {
                self.shortcut_count += 1;
            }
            let w_idx = edge.node as usize;
            remove_edge(&mut self.in_edges[w_idx], v);
            self.mark_neighbor(w_idx, mark, next_level);
        }

        for shortcut in &self.pending_shortcuts {
            upsert_shortcut(&mut self.out_edges, &mut self.in_edges, *shortcut);
        }

        self.down_in[v_idx] = in_list;
        self.up_out[v_idx] = out_list;
    }

    fn mark_neighbor(&mut self, idx: usize, mark: u32, next_level: u32) {
        if self.neighbor_epoch[idx] != mark {
            self.neighbor_epoch[idx] = mark;
            self.contracted_neighbors[idx] += 1;
            if next_level > self.levels[idx] {
                self.levels[idx] = next_level;
            }
        }
    }
}

fn deduplicate_min_edges(edges: &mut Vec<AdjEdge>) {
    edges.sort_unstable_by(|a, b| a.node.cmp(&b.node).then_with(|| a.weight.cmp(&b.weight)));
    edges.dedup_by_key(|edge| edge.node);
}

fn remove_edge(edges: &mut Vec<AdjEdge>, target: u32) {
    if let Some(pos) = edges.iter().position(|edge| edge.node == target) {
        edges.swap_remove(pos);
    }
}

fn upsert_shortcut(
    out_edges: &mut [Vec<AdjEdge>],
    in_edges: &mut [Vec<AdjEdge>],
    shortcut: PendingShortcut,
) {
    let (u, w, weight) = (shortcut.from, shortcut.to, shortcut.weight);
    let (u_idx, w_idx) = (u as usize, w as usize);
    if let Some(edge) = out_edges[u_idx].iter_mut().find(|edge| edge.node == w) {
        if weight < edge.weight {
            edge.weight = weight;
            edge.is_shortcut = true;
            if let Some(rev) = in_edges[w_idx].iter_mut().find(|edge| edge.node == u) {
                rev.weight = weight;
                rev.is_shortcut = true;
            }
        }
        return;
    }
    let forward = AdjEdge {
        node: w,
        weight,
        is_shortcut: true,
    };
    let backward = AdjEdge {
        node: u,
        weight,
        is_shortcut: true,
    };
    out_edges[u_idx].push(forward);
    in_edges[w_idx].push(backward);
}
