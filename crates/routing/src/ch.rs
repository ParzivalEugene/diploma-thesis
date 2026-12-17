use std::path::Path;

use road_graph::{Duration, NodeId, RoadGraph};

use crate::cache::{CacheError, load_ch_cache, save_ch_cache};
use crate::contraction::{AdjEdge, contract_graph};

/// Статическая иерархия сжатий (Contraction Hierarchy, Geisberger et al., 2008)
/// по минимальным весам дуг `w_min(e)`.
///
/// Хранит два направленных ациклических графа в формате CSR, в обоих дуги ведут
/// строго вверх по рангу сжатия: прямой восходящий граф `up_out` и обращённый
/// нисходящий граф `down_in`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct ChIndex {
    ranks: Box<[u32]>,
    up_first_out: Box<[u32]>,
    up_head: Box<[NodeId]>,
    up_weight: Box<[Duration]>,
    down_first_in: Box<[u32]>,
    down_tail: Box<[NodeId]>,
    down_weight: Box<[Duration]>,
    shortcut_count: usize,
}

impl ChIndex {
    /// Строит иерархию сжатий по минимальным весам дуг графа `graph`.
    pub fn build(graph: &RoadGraph) -> Self {
        if graph.node_count() == 0 {
            return Self::empty();
        }
        let mut contracted = contract_graph(graph);
        let up = pack_csr(&mut contracted.up_out);
        let down = pack_csr(&mut contracted.down_in);
        Self {
            ranks: contracted.ranks.into_boxed_slice(),
            up_first_out: up.offsets,
            up_head: up.targets,
            up_weight: up.weights,
            down_first_in: down.offsets,
            down_tail: down.targets,
            down_weight: down.weights,
            shortcut_count: contracted.shortcut_count,
        }
    }

    pub fn node_count(&self) -> usize {
        self.ranks.len()
    }

    /// Возвращает ранг сжатия вершины `node` в диапазоне `0..self.node_count()`.
    ///
    /// # Panics
    /// Паникует, если `node` вне диапазона вершин графа.
    pub fn rank(&self, node: NodeId) -> u32 {
        let n = self.node_count();
        assert!(node.as_usize() < n, "вершина {node:?} вне диапазона 0..{n}");
        self.ranks[node.as_usize()]
    }

    pub fn shortcut_count(&self) -> usize {
        self.shortcut_count
    }

    pub fn memory_bytes(&self) -> usize {
        std::mem::size_of_val(&*self.ranks)
            + std::mem::size_of_val(&*self.up_first_out)
            + std::mem::size_of_val(&*self.up_head)
            + std::mem::size_of_val(&*self.up_weight)
            + std::mem::size_of_val(&*self.down_first_in)
            + std::mem::size_of_val(&*self.down_tail)
            + std::mem::size_of_val(&*self.down_weight)
    }

    /// Сохраняет иерархию сжатий в бинарный файл кэша с привязкой к SHA-256 снимка сети.
    pub fn save_cache(
        &self,
        path: impl AsRef<Path>,
        snapshot_hash: [u8; 32],
    ) -> Result<(), CacheError> {
        save_ch_cache(
            path.as_ref(),
            snapshot_hash,
            &self.ranks,
            &self.up_first_out,
            &self.up_head,
            &self.up_weight,
            &self.down_first_in,
            &self.down_tail,
            &self.down_weight,
            self.shortcut_count,
        )
    }

    /// Загружает иерархию сжатий из кэша, проверяя сигнатуру, версию, `expected_hash`,
    /// длину файла и ацикличность рангов в обоих CSR-графах.
    pub fn load_cache(path: impl AsRef<Path>, expected_hash: [u8; 32]) -> Result<Self, CacheError> {
        let data = load_ch_cache(path.as_ref(), expected_hash)?;
        Ok(Self {
            ranks: data.ranks,
            up_first_out: data.up_first_out,
            up_head: data.up_head,
            up_weight: data.up_weight,
            down_first_in: data.down_first_in,
            down_tail: data.down_tail,
            down_weight: data.down_weight,
            shortcut_count: data.shortcut_count,
        })
    }

    pub(crate) fn up_outgoing(&self, node: NodeId) -> (&[NodeId], &[Duration]) {
        let idx = node.as_usize();
        let start = self.up_first_out[idx] as usize;
        let end = self.up_first_out[idx + 1] as usize;
        (&self.up_head[start..end], &self.up_weight[start..end])
    }

    pub(crate) fn down_incoming(&self, node: NodeId) -> (&[NodeId], &[Duration]) {
        let idx = node.as_usize();
        let start = self.down_first_in[idx] as usize;
        let end = self.down_first_in[idx + 1] as usize;
        (&self.down_tail[start..end], &self.down_weight[start..end])
    }

    fn empty() -> Self {
        Self {
            ranks: Box::new([]),
            up_first_out: Box::new([]),
            up_head: Box::new([]),
            up_weight: Box::new([]),
            down_first_in: Box::new([]),
            down_tail: Box::new([]),
            down_weight: Box::new([]),
            shortcut_count: 0,
        }
    }
}

struct PackedCsr {
    offsets: Box<[u32]>,
    targets: Box<[NodeId]>,
    weights: Box<[Duration]>,
}

fn pack_csr(lists: &mut [Vec<AdjEdge>]) -> PackedCsr {
    let total: usize = lists.iter().map(Vec::len).sum();
    let mut offsets = Vec::with_capacity(lists.len() + 1);
    let mut targets = Vec::with_capacity(total);
    let mut weights = Vec::with_capacity(total);
    let mut cursor = 0_u32;
    offsets.push(cursor);
    for list in lists.iter_mut() {
        list.sort_unstable_by_key(|edge| edge.node);
        for edge in list.iter() {
            targets.push(NodeId::new(edge.node));
            weights.push(edge.weight);
        }
        let added = u32::try_from(list.len()).expect("число дуг CH умещается в u32");
        cursor = cursor
            .checked_add(added)
            .expect("суммарное число дуг CH умещается в u32");
        offsets.push(cursor);
    }
    PackedCsr {
        offsets: offsets.into_boxed_slice(),
        targets: targets.into_boxed_slice(),
        weights: weights.into_boxed_slice(),
    }
}
