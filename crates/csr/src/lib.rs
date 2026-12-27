//! Compact, immutable adjacency. Construction is stable within each row.
#![forbid(unsafe_code)]

use nodix_core::{Dense, InvalidNode, Neighbors, Undirected};
mod builder;
mod compact;
pub use builder::{ArcRef, Builder, Network};
pub use compact::{CompactError, CompactGraph};

/// Directed multigraph. Each input edge produces one arc.
pub type DiGraph = Csr<true>;
/// Undirected multigraph. Each input edge produces two arcs, including loops.
pub type Graph = Csr<false>;

/// Owned CSR. Prefer the [Graph] and [DiGraph] aliases.
#[derive(Clone, Debug)]
pub struct Csr<const DIRECTED: bool> {
    offsets: Vec<usize>,
    targets: Vec<u32>,
}

impl<const D: bool> Csr<D> {
    /// Build in O(nodes + edges) without sorting or discarding duplicates.
    /// The node count is explicit so trailing isolates survive.
    pub fn from_edges(count: u32, edges: impl AsRef<[(u32, u32)]>) -> Result<Self, InvalidNode> {
        let edges = edges.as_ref();
        // Source-grouped input is already in CSR order. Avoid random writes,
        // zero-initializing targets, and a read-modify-write per edge.
        if D && edges.is_sorted_by_key(|&(u, _)| u) {
            let mut offsets = Vec::with_capacity(count as usize + 1);
            let mut targets = Vec::with_capacity(edges.len());
            for &(u, v) in edges {
                if u >= count || v >= count {
                    return Err(InvalidNode {
                        node: u.max(v),
                        count,
                    });
                }
                if offsets.len() <= u as usize {
                    offsets.resize(u as usize + 1, targets.len());
                }
                targets.push(v);
            }
            offsets.resize(count as usize + 1, targets.len());
            return Ok(Self { offsets, targets });
        }
        Self::build(count, edges, |_, _| {})
    }

    /// Also return the input edge index for each CSR slot. For an undirected
    /// edge both slots refer to the same input value, even on a loop.
    pub fn from_edges_indexed(
        count: u32,
        edges: impl AsRef<[(u32, u32)]>,
    ) -> Result<(Self, Vec<usize>), InvalidNode> {
        let edges = edges.as_ref();
        let mut ids = vec![0; edges.len() * if D { 1 } else { 2 }];
        let graph = Self::build(count, edges, |slot, i| ids[slot] = i)?;
        Ok((graph, ids))
    }

    fn build(
        count: u32,
        edges: &[(u32, u32)],
        mut record: impl FnMut(usize, usize),
    ) -> Result<Self, InvalidNode> {
        let mut offsets = vec![0usize; count as usize + 1];
        for &(u, v) in edges {
            if u >= count || v >= count {
                return Err(InvalidNode {
                    node: u.max(v),
                    count,
                });
            }
            offsets[u as usize + 1] += 1;
            if !D {
                offsets[v as usize + 1] += 1;
            }
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut targets = vec![0; offsets[count as usize]];
        // Reuse row starts as write cursors. After filling they are row ends.
        let mut push = |u: u32, v, id| {
            let slot = &mut offsets[u as usize];
            targets[*slot] = v;
            record(*slot, id);
            *slot += 1;
        };
        for (i, &(u, v)) in edges.iter().enumerate() {
            push(u, v, i);
            if !D {
                push(v, u, i);
            }
        }
        offsets.copy_within(..count as usize, 1);
        offsets[0] = 0;
        Ok(Self { offsets, targets })
    }

    /// Number of original edges.
    pub fn edge_count(&self) -> usize {
        self.targets.len() / if D { 1 } else { 2 }
    }

    /// Access the contiguous adjacency list. Panics on an invalid node.
    #[inline]
    pub fn row(&self, node: u32) -> &[u32] {
        &self.targets[self.slots(node)]
    }

    /// Positions in the flat target and optional attribute arrays.
    #[inline]
    pub fn slots(&self, node: u32) -> core::ops::Range<usize> {
        let i = node as usize;
        self.offsets[i]..self.offsets[i + 1]
    }

    /// Borrow row offsets and target IDs.
    pub fn parts(&self) -> (&[usize], &[u32]) {
        (&self.offsets, &self.targets)
    }
}

impl<const D: bool> Neighbors for Csr<D> {
    type Node = u32;
    #[inline]
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        self.row(from).iter().copied()
    }
}

impl<const D: bool> Dense for Csr<D> {
    #[inline]
    fn node_count(&self) -> u32 {
        (self.offsets.len() - 1) as u32
    }
}

impl Undirected for Graph {
    fn edge_count(&self) -> usize {
        self.edge_count()
    }
}

/// A checked, borrowed CSR, without a symmetry assumption.
#[derive(Clone, Copy, Debug)]
pub struct CsrView<'a> {
    offsets: &'a [usize],
    targets: &'a [u32],
}

impl<'a> CsrView<'a> {
    /// Validate external buffers once in O(nodes + arcs), without allocation.
    pub fn new(offsets: &'a [usize], targets: &'a [u32]) -> Result<Self, &'static str> {
        if offsets.first() != Some(&0)
            || offsets.last() != Some(&targets.len())
            || offsets.windows(2).any(|p| p[0] > p[1])
        {
            return Err("invalid CSR offsets");
        }
        let count = u32::try_from(offsets.len() - 1).map_err(|_| "too many nodes")?;
        if targets.iter().any(|&v| v >= count) {
            return Err("invalid CSR target");
        }
        Ok(Self { offsets, targets })
    }
}

impl Neighbors for CsrView<'_> {
    type Node = u32;
    #[inline]
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        let i = from as usize;
        self.targets[self.offsets[i]..self.offsets[i + 1]]
            .iter()
            .copied()
    }
}

impl Dense for CsrView<'_> {
    fn node_count(&self) -> u32 {
        (self.offsets.len() - 1) as u32
    }
}

#[cfg(feature = "petgraph")]
mod visit;
