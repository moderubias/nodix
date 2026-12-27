//! Graph traversal, compact CSR storage and computational topology for Rust.
//!
//! Start with `use nodix::prelude::*;`. The default features are `csr`,
//! `algo` and `topology`. The optional `memory` module provides revisioned
//! graphs and bounded search through its own namespaced API.
//!
//! [Graph guide](https://github.com/moderubias/nodix/blob/main/docs/design.md) ·
//! [Topology](https://github.com/moderubias/nodix/blob/main/docs/topology.md) ·
//! [Examples](https://github.com/moderubias/nodix/tree/main/examples)
#![cfg_attr(
    all(doctest, feature = "algo", feature = "topology"),
    doc = include_str!("../README.md")
)]
#![cfg_attr(
    all(doctest, feature = "csr", feature = "algo", feature = "kernix"),
    doc = include_str!("../docs/design.md")
)]
#![forbid(unsafe_code)]

#[cfg(feature = "algo")]
pub use nodix_algo as algo;
pub use nodix_core as core;
#[cfg(feature = "csr")]
pub use nodix_csr as csr;
#[cfg(feature = "kernix")]
pub use nodix_kernix as math;
#[cfg(feature = "topology")]
pub use nodix_topology as topology;

/// Wrap any petgraph neighbor provider (usually a shared reference).
/// The original IDs, holes and iteration order are preserved.
#[cfg(feature = "petgraph")]
#[derive(Debug, Clone, Copy)]
pub struct Pet<G>(pub G);

#[cfg(feature = "petgraph")]
impl<G: petgraph::visit::IntoNeighbors> core::Neighbors for Pet<G> {
    type Node = G::NodeId;
    #[inline]
    fn neighbors(&self, from: Self::Node) -> impl Iterator<Item = Self::Node> {
        self.0.neighbors(from)
    }
}

#[cfg(all(feature = "csr", feature = "petgraph"))]
impl<G> Pet<G>
where
    G: petgraph::visit::IntoNeighbors + petgraph::visit::IntoNodeIdentifiers,
    G::NodeId: Eq + std::hash::Hash,
{
    /// Copy the topology once, numbering the live petgraph nodes densely.
    /// Retains the mapping back to their original handles, including holes.
    pub fn compact(&self) -> Result<csr::CompactGraph<G::NodeId>, csr::CompactError> {
        csr::CompactGraph::from_graph(self, self.0.node_identifiers())
    }
}

/// Common graph types and extension traits, gated by Cargo features.
pub mod prelude {
    #[cfg(feature = "petgraph")]
    pub use crate::Pet;
    #[cfg(feature = "algo")]
    pub use nodix_algo::{Bfs, BfsExt, TopologyExt, WalkExt};
    pub use nodix_core::{Betti, Dense, InvalidNode, Neighbors, Undirected, Weighted, indexed};
    #[cfg(feature = "csr")]
    pub use nodix_csr::{CompactError, CompactGraph, CsrView, DiGraph, Graph, Network};
    #[cfg(all(feature = "kernix", feature = "topology"))]
    pub use nodix_kernix::HodgeExt;
    #[cfg(feature = "kernix")]
    pub use nodix_kernix::{MessagesExt, rows_as_graph};
    #[cfg(feature = "topology")]
    pub use nodix_topology::{
        Betti2, Filtration, FlagComplex, FlagExt, Motif, PathExt, TopologyError,
    };
}

#[cfg(feature = "lean")]
pub mod lean;

#[cfg(feature = "memory")]
pub mod memory;
