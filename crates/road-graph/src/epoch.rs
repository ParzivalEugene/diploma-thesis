use crate::graph::NodeId;

/// Таблица вершинных меток со сбросом за O(1) между запросами (ADR 0001).
///
/// Раздельное хранение `epochs` (`u32`) и `values` (`T`) исключает выравнивающий
/// padding: 12 байт на вершину для `Timestamp` и 8 байт для `NodeId`.
#[derive(Debug, Clone)]
#[must_use]
pub struct EpochTable<T> {
    current_epoch: u32,
    epochs: Box<[u32]>,
    values: Box<[T]>,
}

impl<T: Copy + Default> EpochTable<T> {
    pub fn new(node_count: usize) -> Self {
        Self {
            current_epoch: 1,
            epochs: vec![0_u32; node_count].into_boxed_slice(),
            values: vec![T::default(); node_count].into_boxed_slice(),
        }
    }

    pub fn reset(&mut self) {
        if self.current_epoch == u32::MAX {
            self.epochs.fill(0);
            self.current_epoch = 1;
        } else {
            self.current_epoch += 1;
        }
    }

    /// # Panics
    /// Паникует, если `node.as_usize()` не меньше размера таблицы.
    pub fn get(&self, node: NodeId) -> Option<T> {
        let idx = node.as_usize();
        (self.epochs[idx] == self.current_epoch).then(|| self.values[idx])
    }

    /// # Panics
    /// Паникует, если `node.as_usize()` не меньше размера таблицы.
    pub fn set(&mut self, node: NodeId, value: T) {
        let idx = node.as_usize();
        self.epochs[idx] = self.current_epoch;
        self.values[idx] = value;
    }
}
