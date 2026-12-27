use crate::{Edge, Filtration, TopologyError};
use nodix_core::{Dense, InvalidNode, Neighbors, Undirected, Weighted};
use std::sync::Arc;

/// One triangle with vertex order a < b < c.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Triangle {
    /// The three vertices `[a, b, c]`.
    pub vertices: [u32; 3],
    /// Positions of (a,b), (a,c), (b,c) in [FlagComplex::edges].
    /// The oriented boundary coefficients in this order are +1, -1, +1.
    pub edges: [usize; 3],
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Link {
    pub to: u32,
    pub edge: u32,
}

#[derive(Debug)]
struct Skeleton {
    edges: Vec<Edge>,
    offsets: Vec<usize>,
    links: Vec<Link>,
}

/// Immutable flag (clique) complex. Only the 1-skeleton is stored.
/// Clones share the index. Edge IDs are independent of input order.
#[derive(Clone, Debug)]
pub struct FlagComplex(Arc<Skeleton>);

/// Construct a flag complex from existing undirected adjacency.
pub trait FlagExt: Undirected {
    /// Validate both directions and reject loops and parallel edges.
    fn flag_complex(&self) -> Result<FlagComplex, TopologyError> {
        FlagComplex::from_symmetric(self)
    }

    /// Treat the numeric payload of each undirected edge as its entry time.
    /// Both directions must carry the same time. Vertices appear at zero.
    fn weighted_filtration(&self) -> Result<Filtration, TopologyError>
    where
        Self: Weighted,
        Self::Weight: Copy + Into<f64>,
    {
        Filtration::from_graph(self)
    }
}

impl<G: Undirected + ?Sized> FlagExt for G {}

impl FlagComplex {
    /// Construct from one copy of each undirected edge, in either orientation.
    pub fn from_edges(
        count: u32,
        edges: impl IntoIterator<Item = Edge>,
    ) -> Result<Self, TopologyError> {
        let mut edges: Vec<_> = edges
            .into_iter()
            .map(|(u, v)| (u.min(v), u.max(v)))
            .collect();
        edges.sort_unstable();
        Self::from_sorted(count, edges)
    }

    /// Check a dense foreign graph for symmetry, including multiplicity.
    pub fn from_symmetric(graph: &(impl Dense + ?Sized)) -> Result<Self, TopologyError> {
        let mut edges = Vec::new();
        let mut back = Vec::new();
        let count = graph.node_count();
        for (u, v) in graph.arcs() {
            if u.max(v) >= count {
                return Err(TopologyError::InvalidNode(InvalidNode {
                    node: u.max(v),
                    count,
                }));
            }
            if u == v {
                return Err(TopologyError::Loop(u));
            }
            if u < v {
                edges.push((u, v));
            } else {
                back.push((v, u));
            }
        }
        edges.sort_unstable();
        back.sort_unstable();
        check_directions(&edges, &back)?;
        drop(back);
        Self::from_sorted(count, edges)
    }

    pub(crate) fn from_sorted(count: u32, edges: Vec<Edge>) -> Result<Self, TopologyError> {
        if edges.len() > u32::MAX as usize || edges.len() > usize::MAX / 2 {
            return Err(TopologyError::TooManyEdges);
        }
        let len = (count as usize)
            .checked_add(1)
            .ok_or(TopologyError::SizeOverflow)?;
        let mut offsets = vec![0usize; len];
        for (id, &(u, v)) in edges.iter().enumerate() {
            if v >= count {
                return Err(TopologyError::InvalidNode(InvalidNode { node: v, count }));
            }
            if u == v {
                return Err(TopologyError::Loop(u));
            }
            if id > 0 && edges[id - 1] == (u, v) {
                return Err(TopologyError::Parallel((u, v)));
            }
            offsets[u as usize + 1] += 1;
            offsets[v as usize + 1] += 1;
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut links = vec![Link::default(); 2 * edges.len()];
        // In lexicographic edge order all smaller neighbors precede all larger
        // neighbors in each row, and both groups are individually sorted.
        for (id, &(u, v)) in edges.iter().enumerate() {
            for (from, to) in [(u, v), (v, u)] {
                let cursor = &mut offsets[from as usize];
                links[*cursor] = Link {
                    to,
                    edge: id as u32,
                };
                *cursor += 1;
            }
        }
        offsets.copy_within(..count as usize, 1);
        offsets[0] = 0;
        Ok(Self(Arc::new(Skeleton {
            edges,
            offsets,
            links,
        })))
    }

    /// All edges (a,b), a < b, in lexicographic order. This order also indexes signals.
    pub fn edges(&self) -> &[Edge] {
        &self.0.edges
    }

    /// Number of edges in the 1-skeleton.
    pub fn edge_count(&self) -> usize {
        self.0.edges.len()
    }

    /// Find a column in the canonical edge array, independent of orientation.
    pub fn edge_id(&self, u: u32, v: u32) -> Option<usize> {
        if u >= self.node_count() || v >= self.node_count() {
            return None;
        }
        let row = self.row(u);
        row.binary_search_by_key(&v, |link| link.to)
            .ok()
            .map(|i| row[i].edge as usize)
    }

    #[inline]
    pub(crate) fn row(&self, u: u32) -> &[Link] {
        let i = u as usize;
        &self.0.links[self.0.offsets[i]..self.0.offsets[i + 1]]
    }

    /// Stream triangles in lexicographic order without materializing the complex.
    pub fn triangles(&self) -> impl Iterator<Item = Triangle> + '_ {
        self.edges().iter().enumerate().flat_map(|(ab, &(a, b))| {
            let from_a = self.row(a);
            let from_b = self.row(b);
            let ac = &from_a[from_a.partition_point(|p| p.to <= b)..];
            let bc = &from_b[from_b.partition_point(|p| p.to <= b)..];
            common(ac, bc).map(move |(x, y)| Triangle {
                vertices: [a, b, x.to],
                edges: [ab, x.edge as usize, y.edge as usize],
            })
        })
    }
}

impl Neighbors for FlagComplex {
    type Node = u32;
    #[inline]
    fn neighbors(&self, u: u32) -> impl Iterator<Item = u32> {
        self.row(u).iter().map(|p| p.to)
    }
}

impl Dense for FlagComplex {
    fn node_count(&self) -> u32 {
        (self.0.offsets.len() - 1) as u32
    }
}

fn check_directions(forward: &[Edge], reverse: &[Edge]) -> Result<(), TopologyError> {
    if forward == reverse {
        return Ok(());
    }
    let i = forward
        .iter()
        .zip(reverse)
        .take_while(|(a, b)| a == b)
        .count();
    let edge = forward
        .get(i)
        .into_iter()
        .chain(reverse.get(i))
        .min()
        .unwrap();
    Err(TopologyError::Asymmetric(*edge))
}

/// Sorted intersection. Skip long runs logarithmically for skewed degrees.
pub(crate) fn common<'a>(
    mut a: &'a [Link],
    mut b: &'a [Link],
) -> impl Iterator<Item = (Link, Link)> + 'a {
    std::iter::from_fn(move || {
        loop {
            let (x, y) = (*a.first()?, *b.first()?);
            match x.to.cmp(&y.to) {
                std::cmp::Ordering::Less => a = skip(a, b.len(), y.to),
                std::cmp::Ordering::Greater => b = skip(b, a.len(), x.to),
                std::cmp::Ordering::Equal => {
                    a = &a[1..];
                    b = &b[1..];
                    return Some((x, y));
                }
            }
        }
    })
}

#[inline]
fn skip(row: &[Link], other: usize, target: u32) -> &[Link] {
    if row.len() / 16 > other {
        &row[row.partition_point(|p| p.to < target)..]
    } else {
        &row[1..]
    }
}
