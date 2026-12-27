//! Support petgraph traversal directly on a borrowed Nodix CSR.
use crate::Csr;
use fixedbitset::FixedBitSet;
use nodix_core::Dense;
use petgraph::visit::{GraphBase, IntoNeighbors, IntoNodeIdentifiers, Visitable};

impl<const D: bool> GraphBase for Csr<D> {
    type NodeId = u32;
    type EdgeId = usize;
}

impl<'a, const D: bool> IntoNeighbors for &'a Csr<D> {
    type Neighbors = std::iter::Copied<std::slice::Iter<'a, u32>>;

    fn neighbors(self, node: u32) -> Self::Neighbors {
        self.row(node).iter().copied()
    }
}

impl<const D: bool> IntoNodeIdentifiers for &Csr<D> {
    type NodeIdentifiers = std::ops::Range<u32>;

    fn node_identifiers(self) -> Self::NodeIdentifiers {
        self.nodes()
    }
}

impl<const D: bool> Visitable for Csr<D> {
    type Map = FixedBitSet;

    fn visit_map(&self) -> Self::Map {
        FixedBitSet::with_capacity(self.node_count() as usize)
    }

    fn reset_map(&self, map: &mut Self::Map) {
        map.clear();
        map.grow(self.node_count() as usize);
    }
}
