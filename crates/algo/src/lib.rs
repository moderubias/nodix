//! Algorithms depend only on capabilities in nodix-core.
#![forbid(unsafe_code)]

use nodix_core::{Dense, InvalidNode, Neighbors, Undirected};
use std::collections::{HashSet, VecDeque};
use std::hash::Hash;

/// Traversals for arbitrary node handles, including sparse and implicit graphs.
pub trait WalkExt: Neighbors {
    /// Lazy BFS with hashed visitation. The start must be a valid node.
    fn walk_bfs(&self, start: Self::Node) -> impl Iterator<Item = Self::Node>
    where
        Self::Node: Eq + Hash,
    {
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        std::iter::from_fn(move || {
            let node = queue.pop_front()?;
            queue.extend(self.neighbors(node).filter(|&v| seen.insert(v)));
            Some(node)
        })
    }
}

impl<G: Neighbors + ?Sized> WalkExt for G {}

/// Scratch space for repeated dense traversals. No allocation after warm-up
/// if the node count does not increase.
#[derive(Default, Debug)]
pub struct Bfs {
    seen: Vec<u8>,
    order: Vec<u32>,
}

impl Bfs {
    /// Return the reachable nodes in discovery order. The slice lasts until
    /// the workspace is reused. Invalid targets from external adapters fail.
    pub fn run<G: Dense + ?Sized>(&mut self, graph: &G, start: u32) -> Result<&[u32], InvalidNode> {
        let count = graph.node_count();
        if start >= count {
            return Err(InvalidNode { node: start, count });
        }
        self.reset(count);
        self.visit(graph, start)?;
        Ok(&self.order)
    }

    fn reset(&mut self, count: u32) {
        self.seen.clear();
        self.seen.resize(count as usize, 0);
        self.order.clear();
        self.order.reserve(count as usize);
    }

    fn visit<G: Dense + ?Sized>(&mut self, graph: &G, start: u32) -> Result<(), InvalidNode> {
        let mut head = self.order.len();
        self.seen[start as usize] = 1;
        self.order.push(start);
        while head < self.order.len() {
            let u = self.order[head];
            head += 1;
            for v in graph.neighbors(u) {
                let Some(mark) = self.seen.get_mut(v as usize) else {
                    return Err(InvalidNode {
                        node: v,
                        count: graph.node_count(),
                    });
                };
                if *mark == 0 {
                    *mark = 1;
                    self.order.push(v);
                }
            }
        }
        Ok(())
    }
}

/// Dense traversals with byte-per-node visitation.
pub trait BfsExt: Dense {
    /// Return all reachable nodes, starting with `start`. For repeated calls see [Bfs].
    fn bfs(&self, start: u32) -> Result<Vec<u32>, InvalidNode> {
        let mut scratch = Bfs::default();
        scratch.run(self, start)?;
        Ok(scratch.order)
    }
}

impl<G: Dense + ?Sized> BfsExt for G {}

pub use nodix_core::Betti;

/// Topological invariants for undirected multigraphs.
pub trait TopologyExt: Undirected {
    /// Compute both ranks in linear time by counting spanning forest edges.
    fn betti(&self) -> Result<Betti, InvalidNode> {
        let mut search = Bfs::default();
        search.reset(self.node_count());
        let mut b0 = 0;
        for node in self.nodes() {
            if search.seen[node as usize] == 0 {
                search.visit(self, node)?;
                b0 += 1;
            }
        }
        let forest_edges = self.node_count() as usize - b0;
        Ok(Betti {
            b0,
            b1: self.edge_count() - forest_edges,
        })
    }
}

impl<G: Undirected + ?Sized> TopologyExt for G {}
