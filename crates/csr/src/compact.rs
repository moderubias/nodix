//! Dense topology snapshots with explicit key maps.
use crate::DiGraph;
use nodix_core::{Dense, Neighbors};
use std::collections::{HashMap, hash_map::Entry};
use std::fmt;
use std::hash::Hash;

/// Invalid vertex universe supplied to [CompactGraph::from_graph].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompactError {
    /// A key appears more than once. Contains its first and repeated row IDs.
    DuplicateKey(u32, u32),
    /// A neighbor is missing from the key list. Contains the source row ID.
    MissingTarget(u32),
    /// The number of keys would exceed u32::MAX.
    TooManyNodes,
}

impl fmt::Display for CompactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey(a, b) => write!(f, "the same key occurs in rows {a} and {b}"),
            Self::MissingTarget(i) => write!(f, "a neighbor of row {i} has no key"),
            Self::TooManyNodes => write!(f, "too many keys for dense u32 IDs"),
        }
    }
}

impl std::error::Error for CompactError {}

/// Owned CSR snapshot of arbitrary keys. Only topology and keys are copied.
/// All outgoing arcs retain their direction and multiplicity. A key from the
/// snapshot may no longer be valid in a subsequently mutated source.
#[derive(Clone, Debug)]
pub struct CompactGraph<K> {
    graph: DiGraph,
    keys: Vec<K>,
    ids: HashMap<K, u32>,
}

impl<K: Copy + Eq + Hash> CompactGraph<K> {
    /// Assign dense IDs in the order of `keys`. Include isolates explicitly.
    /// The list must be closed under adjacency. Only listed keys are queried.
    pub fn from_graph<G: Neighbors<Node = K> + ?Sized>(
        graph: &G,
        keys: impl IntoIterator<Item = K>,
    ) -> Result<Self, CompactError> {
        let mut ids = HashMap::new();
        let mut ordered = Vec::new();
        for key in keys {
            if ordered.len() == u32::MAX as usize {
                return Err(CompactError::TooManyNodes);
            }
            let next = ordered.len() as u32;
            match ids.entry(key) {
                Entry::Vacant(slot) => {
                    slot.insert(next);
                }
                Entry::Occupied(slot) => return Err(CompactError::DuplicateKey(*slot.get(), next)),
            }
            ordered.push(key);
        }
        let mut offsets = Vec::with_capacity(ordered.len() + 1);
        let mut targets = Vec::new();
        offsets.push(0);
        for (i, &key) in ordered.iter().enumerate() {
            for target in graph.neighbors(key) {
                targets.push(
                    *ids.get(&target)
                        .ok_or(CompactError::MissingTarget(i as u32))?,
                );
            }
            offsets.push(targets.len());
        }
        Ok(Self {
            graph: DiGraph { offsets, targets },
            keys: ordered,
            ids,
        })
    }

    /// Convert a source key to the dense vertex ID of this snapshot.
    pub fn id(&self, key: K) -> Option<u32> {
        self.ids.get(&key).copied()
    }
    /// Original keys in dense row order.
    pub fn keys(&self) -> &[K] {
        &self.keys
    }
    /// Access the contiguous adjacency rows.
    pub fn topology(&self) -> &DiGraph {
        &self.graph
    }
}

impl<K> Neighbors for CompactGraph<K> {
    type Node = u32;
    #[inline]
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        self.graph.neighbors(from)
    }
}

impl<K> Dense for CompactGraph<K> {
    fn node_count(&self) -> u32 {
        self.graph.node_count()
    }
}
