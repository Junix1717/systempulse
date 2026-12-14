//! Ring buffer de los últimos snapshots.

use std::collections::VecDeque;
use std::sync::Arc;

/// Cola de tamaño fijo: al llenarse, cada elemento nuevo desplaza al más viejo.
///
/// Guarda `Arc<T>`: meter un snapshot o devolver una copia de la cola solo
/// incrementa contadores de referencias, no copia las métricas.
#[derive(Debug)]
pub struct Ring<T> {
    items: VecDeque<Arc<T>>,
    capacity: usize,
}

impl<T> Ring<T> {
    /// `capacity` de 0 se trata como 1.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn push(&mut self, item: Arc<T>) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(item);
    }

    /// Del más viejo al más nuevo.
    pub fn to_vec(&self) -> Vec<Arc<T>> {
        self.items.iter().cloned().collect()
    }

    pub fn latest(&self) -> Option<Arc<T>> {
        self.items.back().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(ring: &Ring<u32>) -> Vec<u32> {
        ring.to_vec().iter().map(|v| **v).collect()
    }

    #[test]
    fn keeps_only_the_newest_items() {
        let mut ring = Ring::new(3);
        for n in 1..=5 {
            ring.push(Arc::new(n));
        }
        assert_eq!(values(&ring), [3, 4, 5]);
        assert_eq!(ring.latest().as_deref(), Some(&5));
    }

    #[test]
    fn zero_capacity_keeps_one() {
        let mut ring = Ring::new(0);
        ring.push(Arc::new(1));
        ring.push(Arc::new(2));
        assert_eq!(values(&ring), [2]);
    }

    #[test]
    fn copies_share_the_same_allocation() {
        let mut ring = Ring::new(2);
        let item = Arc::new(7);
        ring.push(Arc::clone(&item));
        let copy = ring.to_vec();
        assert!(Arc::ptr_eq(&copy[0], &item));
    }

    #[test]
    fn empty_ring_has_no_latest() {
        let ring: Ring<u32> = Ring::new(4);
        assert!(ring.latest().is_none());
        assert!(ring.to_vec().is_empty());
    }
}
