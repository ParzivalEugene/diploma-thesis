use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use road_graph::{EpochTable, NodeId, RoadGraph, Timestamp};
use thiserror::Error;

const RANK_SEED_SALT: u64 = 0x517c_c1b7_2722_0a95;
const PAIR_SEED_SALT: u64 = 0x94d0_49bb_1331_11eb;

/// Пара вершин для маршрутного запроса.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryPair {
    pub source: NodeId,
    pub target: NodeId,
}

/// Детерминированный набор пар `(source, target)` для одного ранга Дейкстры `2^rank_exp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankQuerySet {
    pub rank_exp: u32,
    pub rank: usize,
    pub pairs: Vec<QueryPair>,
}

/// Ошибка детерминированной генерации наборов запросов.
#[derive(Debug, Error)]
pub enum SamplingError {
    #[error("список рангов Дейкстры пуст")]
    EmptyRanks,
    #[error("недопустимый показатель ранга 2^{exp} (допустимы значения 1..=30)")]
    InvalidRankExp { exp: u32 },
    #[error("запрошенный ранг 2^{exp} ({rank}) превышает число вершин графа ({node_count})")]
    RankExceedsGraph {
        exp: u32,
        rank: usize,
        node_count: usize,
    },
    #[error("число запросов должно быть положительным")]
    ZeroQueries,
    #[error("граф содержит менее двух вершин ({node_count})")]
    GraphTooSmall { node_count: usize },
    #[error(
        "не удалось собрать {requested} полных выборок до ранга {max_rank}: получено только {collected}"
    )]
    InsufficientRankReachability {
        requested: usize,
        max_rank: usize,
        collected: usize,
    },
    #[error(
        "не удалось найти {requested} достижимых случайных пар вершин: получено только {collected}"
    )]
    InsufficientReachablePairs { requested: usize, collected: usize },
}

/// Детерминированно генерирует запросы для каждого ранга Дейкстры `2^k` по ночному поиску
/// `TD-Dijkstra` из случайных стартовых вершин.
///
/// Порядок раскрытий в точности совпадает с [`routing::TdDijkstra`], поэтому при выезде
/// в `departure` число раскрытых `TD-Dijkstra` вершин для ранга `2^k` равно ровно `2^k`.
pub fn generate_rank_queries(
    graph: &RoadGraph,
    rank_exps: &[u32],
    queries_per_rank: usize,
    departure: Timestamp,
    seed: u64,
) -> Result<Vec<RankQuerySet>, SamplingError> {
    if rank_exps.is_empty() {
        return Err(SamplingError::EmptyRanks);
    }
    if queries_per_rank == 0 {
        return Err(SamplingError::ZeroQueries);
    }

    let node_count = graph.node_count();
    let mut sorted_exps = rank_exps.to_vec();
    sorted_exps.sort_unstable();
    sorted_exps.dedup();

    let mut target_ranks = Vec::with_capacity(sorted_exps.len());
    for &exp in &sorted_exps {
        if exp == 0 || exp > 30 {
            return Err(SamplingError::InvalidRankExp { exp });
        }
        let rank = 1_usize << exp;
        if rank > node_count {
            return Err(SamplingError::RankExceedsGraph {
                exp,
                rank,
                node_count,
            });
        }
        target_ranks.push(rank);
    }

    let max_rank = *target_ranks
        .last()
        .expect("список рангов проверен на непустоту");
    let mut buckets: Vec<Vec<QueryPair>> = target_ranks
        .iter()
        .map(|_| Vec::with_capacity(queries_per_rank))
        .collect();

    let mut rng = SplitMix64::new(seed ^ RANK_SEED_SALT);
    let mut collector = RankCollector::new(node_count);
    let mut captured = Vec::with_capacity(target_ranks.len());

    let mut candidate_sources = shuffled_node_indices(node_count, &mut rng);
    let mut cursor = 0_usize;
    let max_attempts = queries_per_rank.saturating_mul(16).max(node_count);
    let mut attempts = 0_usize;

    while buckets[0].len() < queries_per_rank && attempts < max_attempts {
        if cursor >= candidate_sources.len() {
            candidate_sources = shuffled_node_indices(node_count, &mut rng);
            cursor = 0;
        }
        let source = NodeId::new(candidate_sources[cursor]);
        cursor += 1;
        attempts += 1;

        captured.clear();
        collector.collect(graph, source, departure, &target_ranks, &mut captured);
        if captured.len() == target_ranks.len() {
            for (slot, &target) in captured.iter().enumerate() {
                buckets[slot].push(QueryPair { source, target });
            }
        }
    }

    if buckets[0].len() < queries_per_rank {
        return Err(SamplingError::InsufficientRankReachability {
            requested: queries_per_rank,
            max_rank,
            collected: buckets[0].len(),
        });
    }

    Ok(sorted_exps
        .into_iter()
        .zip(target_ranks)
        .zip(buckets)
        .map(|((rank_exp, rank), pairs)| RankQuerySet {
            rank_exp,
            rank,
            pairs,
        })
        .collect())
}

/// Детерминированно генерирует `count` достижимых случайных пар `(source, target)` с `source != target`.
///
/// Для сильно связного графа (такого как снимок Москвы) достижимость всех пар проверяется
/// за два линейных обхода из вершины `0` без индивидуальных проверок каждой пары.
pub fn generate_random_pairs(
    graph: &RoadGraph,
    count: usize,
    seed: u64,
) -> Result<Vec<QueryPair>, SamplingError> {
    if count == 0 {
        return Err(SamplingError::ZeroQueries);
    }
    let node_count = graph.node_count();
    if node_count < 2 {
        return Err(SamplingError::GraphTooSmall { node_count });
    }

    let strongly_connected = is_single_scc(graph);
    let mut rng = SplitMix64::new(seed ^ PAIR_SEED_SALT);
    let mut pairs = Vec::with_capacity(count);
    let mut reach = (!strongly_connected).then(|| ReachabilityScratch::new(node_count));

    let max_attempts = count.saturating_mul(64).max(1024);
    let mut attempts = 0_usize;
    while pairs.len() < count && attempts < max_attempts {
        attempts += 1;
        let s = random_node(node_count, &mut rng);
        let t = random_node(node_count, &mut rng);
        if s == t {
            continue;
        }
        let reachable = match &mut reach {
            None => true,
            Some(scratch) => scratch.is_reachable(graph, s, t),
        };
        if reachable {
            pairs.push(QueryPair {
                source: s,
                target: t,
            });
        }
    }

    if pairs.len() < count {
        return Err(SamplingError::InsufficientReachablePairs {
            requested: count,
            collected: pairs.len(),
        });
    }
    Ok(pairs)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct RankQueueEntry {
    arrival: Reverse<Timestamp>,
    node: Reverse<NodeId>,
}

struct RankCollector {
    dist: EpochTable<Timestamp>,
    heap: BinaryHeap<RankQueueEntry>,
}

impl RankCollector {
    fn new(node_count: usize) -> Self {
        Self {
            dist: EpochTable::new(node_count),
            heap: BinaryHeap::new(),
        }
    }

    fn collect(
        &mut self,
        graph: &RoadGraph,
        source: NodeId,
        departure: Timestamp,
        target_ranks: &[usize],
        out: &mut Vec<NodeId>,
    ) {
        let max_rank = *target_ranks
            .last()
            .expect("список целевых рангов не должен быть пуст");

        self.dist.reset();
        self.heap.clear();
        self.dist.set(source, departure);
        self.heap.push(RankQueueEntry {
            arrival: Reverse(departure),
            node: Reverse(source),
        });

        let mut settled = 0_usize;
        let mut rank_cursor = 0_usize;
        while let Some(entry) = self.heap.pop() {
            let arrival = entry.arrival.0;
            let node = entry.node.0;
            if self.dist.get(node).is_some_and(|best| arrival > best) {
                continue;
            }
            settled += 1;
            if settled == target_ranks[rank_cursor] {
                out.push(node);
                rank_cursor += 1;
                if rank_cursor == target_ranks.len() || settled >= max_rank {
                    break;
                }
            }
            for (arc, next) in graph.outgoing(node) {
                let candidate = graph.ttf(arc).arrival(arrival);
                if self.dist.get(next).is_none_or(|best| candidate < best) {
                    self.dist.set(next, candidate);
                    self.heap.push(RankQueueEntry {
                        arrival: Reverse(candidate),
                        node: Reverse(next),
                    });
                }
            }
        }
    }
}

struct ReachabilityScratch {
    visited: EpochTable<bool>,
    queue: VecDeque<NodeId>,
}

impl ReachabilityScratch {
    fn new(node_count: usize) -> Self {
        Self {
            visited: EpochTable::new(node_count),
            queue: VecDeque::new(),
        }
    }

    fn is_reachable(&mut self, graph: &RoadGraph, source: NodeId, target: NodeId) -> bool {
        self.visited.reset();
        self.queue.clear();
        self.visited.set(source, true);
        self.queue.push_back(source);
        while let Some(node) = self.queue.pop_front() {
            if node == target {
                return true;
            }
            for (_, next) in graph.outgoing(node) {
                if self.visited.get(next).is_none() {
                    self.visited.set(next, true);
                    self.queue.push_back(next);
                }
            }
        }
        false
    }
}

fn is_single_scc(graph: &RoadGraph) -> bool {
    let n = graph.node_count();
    if n <= 1 {
        return true;
    }
    let start = NodeId::new(0);
    bfs_count(graph, start, true) == n && bfs_count(graph, start, false) == n
}

fn bfs_count(graph: &RoadGraph, start: NodeId, forward: bool) -> usize {
    let mut visited = vec![false; graph.node_count()];
    let mut queue = VecDeque::new();
    visited[start.as_usize()] = true;
    queue.push_back(start);
    let mut count = 1_usize;
    while let Some(node) = queue.pop_front() {
        if forward {
            for (_, next) in graph.outgoing(node) {
                if !visited[next.as_usize()] {
                    visited[next.as_usize()] = true;
                    count += 1;
                    queue.push_back(next);
                }
            }
        } else {
            for (_, prev) in graph.incoming(node) {
                if !visited[prev.as_usize()] {
                    visited[prev.as_usize()] = true;
                    count += 1;
                    queue.push_back(prev);
                }
            }
        }
    }
    count
}

fn shuffled_node_indices(node_count: usize, rng: &mut SplitMix64) -> Vec<u32> {
    let mut pool: Vec<u32> = (0..node_count)
        .map(|i| u32::try_from(i).expect("число вершин графа умещается в u32"))
        .collect();
    for i in 0..pool.len() {
        let remaining = pool.len() - i;
        let offset = usize::try_from(rng.next_u64() % (remaining as u64))
            .expect("смещение меньше длины пула");
        pool.swap(i, i + offset);
    }
    pool
}

fn random_node(node_count: usize, rng: &mut SplitMix64) -> NodeId {
    let raw = u32::try_from(rng.next_u64() % (node_count as u64))
        .expect("индекс вершины умещается в u32");
    NodeId::new(raw)
}

struct SplitMix64(u64);

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}
