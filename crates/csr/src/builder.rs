use super::Csr;
use nodix_core::{Dense, InvalidNode, Neighbors, Undirected};

/// Append vertices and weighted edges, then freeze into an attributed CSR.
/// Node and edge IDs are insertion indices. No payload needs to implement Clone.
#[derive(Debug)]
pub struct Builder<N, E, const DIRECTED: bool> {
    nodes: Vec<N>,
    edges: Vec<(u32, u32)>,
    weights: Vec<E>,
}

impl<const D: bool> Csr<D> {
    /// Start an attributed graph. Use `()` for unwanted payloads.
    pub fn builder<N, E>() -> Builder<N, E, D> {
        Builder {
            nodes: Vec::new(),
            edges: Vec::new(),
            weights: Vec::new(),
        }
    }
}

impl<N, E, const D: bool> Builder<N, E, D> {
    /// Append a vertex. Panics if the vertex count would exceed u32::MAX.
    pub fn add_node(&mut self, data: N) -> u32 {
        assert!(self.nodes.len() < u32::MAX as usize, "too many nodes");
        let id = self.nodes.len() as u32;
        self.nodes.push(data);
        id
    }

    /// Append an edge and return its ID. Endpoints are checked at build time.
    pub fn add_edge(&mut self, u: u32, v: u32, weight: E) -> usize {
        let id = self.edges.len();
        self.edges.push((u, v));
        self.weights.push(weight);
        id
    }

    /// Freeze connectivity while keeping payloads editable.
    pub fn build(self) -> Result<Network<N, E, D>, InvalidNode> {
        let (graph, ids) = Csr::from_edges_indexed(self.nodes.len() as u32, self.edges)?;
        Ok(Network {
            graph,
            ids,
            nodes: self.nodes,
            weights: self.weights,
        })
    }
}

/// Frozen topology with separate vertex and edge columns in insertion order.
#[derive(Debug)]
pub struct Network<N, E, const DIRECTED: bool> {
    graph: Csr<DIRECTED>,
    ids: Vec<usize>,
    nodes: Vec<N>,
    weights: Vec<E>,
}

/// One outgoing incidence. Opposite arcs share an ID and payload.
#[derive(Debug)]
pub struct ArcRef<'a, E> {
    /// Original edge ID.
    pub id: usize,
    /// Adjacent node.
    pub target: u32,
    /// Borrowed edge payload.
    pub weight: &'a E,
}

impl<N, E, const D: bool> Network<N, E, D> {
    /// Borrow just the topology.
    pub fn topology(&self) -> &Csr<D> {
        &self.graph
    }
    /// Vertex attributes in node ID order.
    pub fn node_data(&self) -> &[N] {
        &self.nodes
    }
    /// Mutable vertex attributes in node ID order.
    pub fn node_data_mut(&mut self) -> &mut [N] {
        &mut self.nodes
    }
    /// Edge weights in edge ID order.
    pub fn weights(&self) -> &[E] {
        &self.weights
    }
    /// Mutable edge weights in edge ID order.
    pub fn weights_mut(&mut self) -> &mut [E] {
        &mut self.weights
    }

    /// Weighted outgoing arcs in the same order as [Neighbors::neighbors].
    pub fn outgoing(&self, u: u32) -> impl Iterator<Item = ArcRef<'_, E>> {
        let ids = &self.ids[self.graph.slots(u)];
        self.neighbors(u).zip(ids).map(|(target, &id)| ArcRef {
            id,
            target,
            weight: &self.weights[id],
        })
    }
}

impl<N, E, const D: bool> Neighbors for Network<N, E, D> {
    type Node = u32;
    #[inline]
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        self.graph.neighbors(from)
    }
}

impl<N, E, const D: bool> Dense for Network<N, E, D> {
    fn node_count(&self) -> u32 {
        self.graph.node_count()
    }
}

impl<N, E> Undirected for Network<N, E, false> {
    fn edge_count(&self) -> usize {
        self.graph.edge_count()
    }
}

impl<N, E, const D: bool> nodix_core::Weighted for Network<N, E, D> {
    type Weight = E;
    fn weighted_arcs(&self) -> impl Iterator<Item = (u32, u32, &E)> {
        self.nodes()
            .flat_map(|u| self.outgoing(u).map(move |a| (u, a.target, a.weight)))
    }
}
