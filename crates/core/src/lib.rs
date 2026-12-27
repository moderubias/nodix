//! Read-only graph capabilities. No allocation or required storage format.
#![no_std]
#![forbid(unsafe_code)]

use core::fmt;

/// Outgoing adjacency. Callers must supply a valid node. Repeats are significant.
/// During one computation, repeated reads must describe the same graph.
pub trait Neighbors {
    /// A handle, not necessarily an integer or a dense index.
    type Node: Copy;

    /// Visit targets in the order supplied by this graph.
    fn neighbors(&self, from: Self::Node) -> impl Iterator<Item = Self::Node>;

    /// Lazily select arcs. Both endpoints remain in the node set.
    /// Even on an undirected graph the predicate can break symmetry.
    fn filter_edges<F>(&self, keep: F) -> Filter<'_, Self, F>
    where
        F: Fn(Self::Node, Self::Node) -> bool,
    {
        Filter { graph: self, keep }
    }
}

/// All and only the integers in `0..node_count()` are valid nodes.
pub trait Dense: Neighbors<Node = u32> {
    /// Number of nodes, including isolates.
    fn node_count(&self) -> u32;

    /// Enumerate every node once.
    fn nodes(&self) -> core::ops::Range<u32> {
        0..self.node_count()
    }

    /// Row-major arcs, two per undirected edge (also for loops).
    fn arcs(&self) -> impl Iterator<Item = (u32, u32)> {
        self.nodes()
            .flat_map(|u| self.neighbors(u).map(move |v| (u, v)))
    }
}

/// Every edge contributes two opposite arcs. A loop contributes two equal arcs.
pub trait Undirected: Dense {
    /// Logical edges, counting each loop and parallel edge once.
    fn edge_count(&self) -> usize;
}

/// An endpoint outside the dense node set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidNode {
    /// Invalid endpoint.
    pub node: u32,
    /// Exclusive upper bound.
    pub count: u32,
}

impl fmt::Display for InvalidNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node {} outside 0..{}", self.node, self.count)
    }
}

impl core::error::Error for InvalidNode {}

/// Borrowed edge filter, constructed by [Neighbors::filter_edges].
pub struct Filter<'a, G: ?Sized, F> {
    graph: &'a G,
    keep: F,
}

impl<G, F> Neighbors for Filter<'_, G, F>
where
    G: Neighbors + ?Sized,
    F: Fn(G::Node, G::Node) -> bool,
{
    type Node = G::Node;
    #[inline]
    fn neighbors(&self, from: Self::Node) -> impl Iterator<Item = Self::Node> {
        self.graph
            .neighbors(from)
            .filter(move |&to| (self.keep)(from, to))
    }
}

impl<G: Dense + ?Sized, F: Fn(u32, u32) -> bool> Dense for Filter<'_, G, F> {
    fn node_count(&self) -> u32 {
        self.graph.node_count()
    }
}

/// Adapt a function or existing store without copying edges.
/// Each returned target must be less than `count`.
///
/// ```
/// use nodix_core::{indexed, Dense};
/// let path = indexed(4, |i| (i < 3).then_some(i + 1));
/// assert_eq!(path.arcs().collect::<Vec<_>>(), [(0,1), (1,2), (2,3)]);
/// ```
pub fn indexed<F, I>(count: u32, neighbors: F) -> impl Dense
where
    F: Fn(u32) -> I,
    I: IntoIterator<Item = u32>,
{
    Indexed { count, neighbors }
}

struct Indexed<F> {
    count: u32,
    neighbors: F,
}

impl<F: Fn(u32) -> I, I: IntoIterator<Item = u32>> Neighbors for Indexed<F> {
    type Node = u32;
    #[inline]
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        (self.neighbors)(from).into_iter()
    }
}

impl<F: Fn(u32) -> I, I: IntoIterator<Item = u32>> Dense for Indexed<F> {
    fn node_count(&self) -> u32 {
        self.count
    }
}

/// Outgoing arc attributes in exactly the same order as [Dense::arcs].
pub trait Weighted: Dense {
    /// Domain-specific edge payload.
    type Weight;
    /// Each incidence is emitted separately, even for equal endpoints.
    fn weighted_arcs(&self) -> impl Iterator<Item = (u32, u32, &Self::Weight)>;
}

/// Betti numbers in dimensions zero and one. The choice of complex matters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Betti {
    /// Number of connected components, including isolated vertices.
    pub b0: usize,
    /// Rank of the first homology group for the chosen complex.
    pub b1: usize,
}
