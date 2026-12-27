//! Exact topology of finite graphs over F₂. Flag persistence fills cliques,
//! discrete homology fills short cycles, and regular path homology respects
//! arc directions. Extended H₁ uses the edge-weighted one-dimensional graph.
//!
//! ```
//! use nodix_topology::{Filtration,Interval};
//!
//! let f = Filtration::from_edges(4,[
//!     (0,1,1.), (1,2,1.), (2,3,1.), (3,0,1.), (0,2,3.),
//! ])?;
//! assert_eq!(f.persistence().h1(), [Interval {birth:1.,death:Some(3.)}]);
//! assert!(f.discrete_persistence().h1().is_empty());
//! # Ok::<(), nodix_topology::TopologyError>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod columns;
mod complex;
mod diagram;
mod dynamic;
mod extended;
mod filtration;
mod forest;
mod lune;
mod motifs;
mod paths;
mod reduction;
mod voids;

pub use complex::{FlagComplex, FlagExt, Triangle};
pub use diagram::{Interval, Persistence, PersistentCycle, ReductionStats};
pub use extended::ExtendedCycle;
pub use filtration::{Filtration, Sublevel};
pub use motifs::{CycleProfile, EdgeCycles, Motif};
pub use paths::{PathExt, PathPersistence, PathStats};
pub use voids::{Betti2, Persistence2};

use nodix_core::InvalidNode;
use std::fmt;

/// An undirected edge in increasing vertex order.
pub type Edge = (u32, u32);

/// Validation errors. Constructing a complex never silently changes the input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TopologyError {
    /// An endpoint is outside the vertex range.
    InvalidNode(InvalidNode),
    /// A loop cannot be a simplex.
    Loop(u32),
    /// Multiple edges between the same vertices cannot be distinct simplices.
    Parallel(Edge),
    /// A directed arc was supplied more than once.
    ParallelArc(u32, u32),
    /// The two directions of an undirected edge do not agree.
    Asymmetric(Edge),
    /// A time array does not match the complex.
    Length {
        /// Which simplices are being weighted.
        what: &'static str,
        /// Required length.
        expected: usize,
        /// Received length.
        actual: usize,
    },
    /// A vertex has a non-finite entry time.
    VertexTime(u32),
    /// An edge has a non-finite entry time.
    EdgeTime(Edge),
    /// An edge precedes a vertex of its boundary.
    BeforeEndpoint(Edge),
    /// Too many distinct pairs of short-path endpoints.
    EndpointLimit(usize),
    /// The requested computation would exceed the triangle plus tetrahedron budget.
    SimplexLimit(usize),
    /// A query threshold cannot be NaN.
    NanThreshold,
    /// The host cannot address the requested CSR row offsets.
    SizeOverflow,
    /// The compact adjacency index supports at most u32::MAX edges.
    TooManyEdges,
}

impl fmt::Display for TopologyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNode(err) => err.fmt(f),
            Self::Loop(u) => write!(
                f,
                "topology requires a loop-free input, found a loop at {u}"
            ),
            Self::ParallelArc(u, v) => write!(f, "repeated directed arc {u} -> {v}"),
            Self::Parallel(e) => write!(f, "duplicate undirected edge {e:?}"),
            Self::Asymmetric(e) => write!(f, "inconsistent undirected edge {e:?}"),
            Self::Length {
                what,
                expected,
                actual,
            } => write!(f, "expected {expected} times for {what}, got {actual}"),
            Self::VertexTime(v) => write!(f, "non-finite time at vertex {v}"),
            Self::EdgeTime(e) => write!(f, "non-finite time at edge {e:?}"),
            Self::BeforeEndpoint(e) => write!(f, "edge {e:?} appears before an endpoint"),
            Self::EndpointLimit(limit) => write!(f, "more than {limit} endpoint pairs"),
            Self::SimplexLimit(limit) => write!(f, "more than {limit} triangles and tetrahedra"),
            Self::NanThreshold => write!(f, "a filtration threshold cannot be NaN"),
            Self::SizeOverflow => write!(f, "CSR row offset count exceeds usize"),
            Self::TooManyEdges => write!(f, "too many edges for a 32-bit adjacency index"),
        }
    }
}

impl std::error::Error for TopologyError {}
