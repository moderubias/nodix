//! Experimental revisioned directed graphs and work-bounded queries.
//!
//! Enable `memory` to use the journal without any third-party dependency.
//! Keep handles with their owning graph and compare full revisions, including
//! the graph ID. Event timestamps never decide visibility.
//!
//! ```
//! use nodix::memory::{Error, FeatureRef, Journal};
//! let mut graph = Journal::<_, u8>::new()?;
//! let (revision, node) = graph.commit(|tx| {
//!     tx.insert("first", FeatureRef { key: 3, version: 1 }, 100)
//! })?;
//! assert_eq!(graph.at(revision)?.node(node)?.value, "first");
//! # Ok::<(), Error>(())
//! ```
#![cfg_attr(doctest, doc = include_str!("../../docs/memory.md"))]
#![deny(missing_docs)]

mod journal;
mod search;
pub use search::{
    FeatureSource, Limits, Reader, Reading, Search, SearchGraph, SearchWorkspace, Selection, Step,
    Stop, Work,
};

pub use journal::{Change, Commit, Edit, Incident, Journal, Link, Snapshot, Vertex};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Process-local graph identity. Allocate once per independent history.
/// Replaying that history preserves the identity. Allocation fails on exhaustion.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct GraphId(usize);

impl GraphId {
    /// Allocate an identity for a journal or an independent external backend.
    pub fn fresh() -> Result<Self, Error> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let mut value = NEXT.load(Ordering::Relaxed);
        loop {
            let next = value.checked_add(1).ok_or(Error::Capacity)?;
            match NEXT.compare_exchange_weak(value, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return Ok(Self(value)),
                Err(observed) => value = observed,
            }
        }
    }
}

macro_rules! handle {
    ($name:ident,$doc:literal) => {
        #[doc=$doc]
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
        pub struct $name {
            graph: GraphId,
            number: u64,
        }
        impl $name {
            /// Build an address, for example in an adapter. Access still checks existence and ownership.
            pub const fn new(graph: GraphId, number: u64) -> Self {
                Self { graph, number }
            }
            /// Identity of the owning graph.
            pub const fn graph(self) -> GraphId {
                self.graph
            }
            /// Logical ordinal, never a dense row index.
            pub const fn number(self) -> u64 {
                self.number
            }
        }
    };
}

handle!(
    NodeId,
    "Stable vertex handle, ordered by allocation within a graph. Gaps are allowed."
);
handle!(
    EdgeId,
    "Stable edge handle. Parallel edges have different ordinals."
);
handle!(
    Revision,
    "Committed prefix of one graph. Revision zero is empty."
);

/// Immutable feature address. Resolve the exact pair, never the latest value of a key.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct FeatureRef {
    /// Provider-defined logical feature key.
    pub key: u64,
    /// Provider-defined immutable version of this key.
    pub version: u64,
}

/// Checked journal, adapter and query failures. No partial result is returned on error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The graph, revision or index space cannot represent another item.
    Capacity,
    /// An address belongs to a different graph.
    ForeignGraph,
    /// The requested prefix is newer than the journal.
    Unavailable(Revision),
    /// Change ranges must run forward.
    ReversedRange,
    /// An empty transaction has no publication point.
    EmptyBatch,
    /// The vertex never existed in this prefix.
    UnknownNode(NodeId),
    /// The vertex was removed in this prefix.
    DeletedNode(NodeId),
    /// The edge never existed in this prefix.
    UnknownEdge(EdgeId),
    /// The edge was removed in this prefix.
    DeletedEdge(EdgeId),
    /// Deletion was requested without permission to remove incident edges.
    HasEdges(NodeId),
    /// Edge weights must be finite.
    InvalidWeight,
    /// The provider, operator or query refers to another revision.
    WrongRevision,
    /// A provider returned a different feature key or version.
    WrongFeature(NodeId),
    /// A data source failed. The static label identifies the missing resource.
    Provider(&'static str),
    /// A provider emitted an inconsistent source or handle.
    InvalidArc(EdgeId),
    /// The scorer returned NaN or infinity.
    InvalidScore(NodeId),
    /// The row order is not a permutation of the live vertices.
    InvalidOrder,
    /// CSR construction rejected a dense endpoint.
    DenseId(nodix_core::InvalidNode),
    /// Two handles belong to different packings or projections.
    WrongLayout,
    /// The selected projection rejects this loop.
    Loop(EdgeId),
    /// The selected projection rejects a second edge for a pair.
    Parallel(EdgeId),
    /// This operation needs a different orientation.
    WrongDirection,
    /// Feature rows must have the requested positive width.
    Shape,
    /// Real input or aggregated values were not finite.
    NonFinite,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "memory graph: {self:?}")
    }
}
impl std::error::Error for Error {}

#[cfg(feature = "csr")]
mod packed;
#[cfg(feature = "csr")]
pub use packed::{Direction, Group, Layout, Loops, Merge, Packed, Projection, RowId, SlotId};

#[cfg(all(feature = "csr", feature = "kernix"))]
mod math;
#[cfg(all(feature = "csr", feature = "kernix"))]
pub use math::{BindingError, FeatureRows, MessageOperator};
