use super::{
    EdgeId, Error, FeatureRef, GraphId, Link, NodeId, Reader, Revision, SearchGraph, Snapshot,
    Vertex,
};
use nodix_core::{Dense, Neighbors, Weighted};
use nodix_csr::DiGraph;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Identity of one materialization. A repack or a new projection always
/// receives a fresh identity, even with identical dimensions and revision.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Layout {
    revision: Revision,
    instance: GraphId,
}
impl Layout {
    fn new(revision: Revision) -> Result<Self, Error> {
        Ok(Self {
            revision,
            instance: GraphId::fresh()?,
        })
    }
    /// Revision from which this layout was constructed.
    pub fn revision(self) -> Revision {
        self.revision
    }
    fn check(self, other: Self) -> Result<(), Error> {
        if self == other {
            Ok(())
        } else {
            Err(Error::WrongLayout)
        }
    }
}

/// Checked vertex row returned by [Packed::row]. Valid only in that packing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct RowId {
    layout: Layout,
    index: u32,
}
impl RowId {
    /// Escape to a raw CSR index. Raw arrays cannot check provenance.
    pub fn index(self) -> u32 {
        self.index
    }
}
/// Checked directed incidence returned by [Packed::slot].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SlotId {
    layout: Layout,
    index: usize,
}
impl SlotId {
    /// Escape to a raw CSR slot, losing the layout check.
    pub fn index(self) -> usize {
        self.index
    }
}

/// Owned directed CSR with two-way key maps and aligned immutable versions.
/// Use [SearchGraph] for stable-key queries and [Packed::csr] for raw analytics.
pub struct Packed<T, K> {
    layout: Layout,
    graph: DiGraph,
    pub(super) nodes: Vec<(NodeId, Arc<Vertex<T>>)>,
    rows: HashMap<NodeId, u32>,
    links: Vec<Link<K>>,
    slots: HashMap<EdgeId, usize>,
}

impl<T, K: Copy> Snapshot<T, K> {
    /// Pack live vertices in allocation order. Payloads are shared by Arc.
    pub fn pack(&self) -> Result<Packed<T, K>, Error> {
        self.pack_in(&self.nodes().collect::<Vec<_>>())
    }
    /// Pack an exact permutation of live keys. Row order is explicit and
    /// outgoing arcs retain their original order, including loops and repeats.
    pub fn pack_in(&self, order: &[NodeId]) -> Result<Packed<T, K>, Error> {
        if order.len() != self.nodes().len() {
            return Err(Error::InvalidOrder);
        }
        let n = u32::try_from(order.len()).map_err(|_| Error::Capacity)?;
        order.len().checked_add(1).ok_or(Error::Capacity)?;
        let mut rows = HashMap::with_capacity(order.len());
        let mut nodes = Vec::with_capacity(order.len());
        for (i, &id) in order.iter().enumerate() {
            if rows.insert(id, i as u32).is_some() {
                return Err(Error::InvalidOrder);
            }
            nodes.push((id, self.shared(id)?));
        }
        let edges = self.edges().collect::<Vec<_>>();
        let pairs = edges
            .iter()
            .map(|e| (rows[&e.from], rows[&e.to]))
            .collect::<Vec<_>>();
        let (graph, ids) = DiGraph::from_edges_indexed(n, pairs).map_err(Error::DenseId)?;
        let links = ids.into_iter().map(|i| edges[i]).collect::<Vec<_>>();
        let slots = links.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        Ok(Packed {
            layout: Layout::new(self.revision())?,
            graph,
            nodes,
            rows,
            links,
            slots,
        })
    }
}
impl<T, K: Copy> Packed<T, K> {
    /// Exact graph revision of this snapshot.
    pub fn revision(&self) -> Revision {
        self.layout.revision
    }
    /// Identity of these rows, slots and immutable attribute versions.
    pub fn layout(&self) -> Layout {
        self.layout
    }
    /// Borrow the legacy dense graph without checked row handles.
    pub fn csr(&self) -> &DiGraph {
        &self.graph
    }
    /// Look up a live vertex. Tombstones are not carried into the packing.
    pub fn row(&self, id: NodeId) -> Result<RowId, Error> {
        if id.graph() != self.revision().graph() {
            return Err(Error::ForeignGraph);
        }
        Ok(RowId {
            layout: self.layout,
            index: *self.rows.get(&id).ok_or(Error::UnknownNode(id))?,
        })
    }
    /// Resolve a checked row to the stable vertex identity.
    pub fn node_id(&self, row: RowId) -> Result<NodeId, Error> {
        self.layout.check(row.layout)?;
        Ok(self.nodes[row.index as usize].0)
    }
    /// Get the attribute and feature version associated with a checked row.
    pub fn vertex(&self, row: RowId) -> Result<&Vertex<T>, Error> {
        self.layout.check(row.layout)?;
        Ok(&self.nodes[row.index as usize].1)
    }
    /// Map an original edge to its unique slot before projection.
    pub fn slot(&self, id: EdgeId) -> Result<SlotId, Error> {
        if id.graph() != self.revision().graph() {
            return Err(Error::ForeignGraph);
        }
        Ok(SlotId {
            layout: self.layout,
            index: *self.slots.get(&id).ok_or(Error::UnknownEdge(id))?,
        })
    }
    /// Resolve a checked slot to its original stable edge identity.
    pub fn edge_id(&self, slot: SlotId) -> Result<EdgeId, Error> {
        Ok(self.link(slot)?.id)
    }
    /// Resolve all attributes of one unmerged edge.
    pub fn link(&self, slot: SlotId) -> Result<Link<K>, Error> {
        self.layout.check(slot.layout)?;
        Ok(self.links[slot.index])
    }
    /// Select individual relations *before* coalescing arcs. Direction, loop
    /// handling and weight reduction must all be specified by the caller.
    pub fn project(
        &self,
        direction: Direction,
        loops: Loops,
        merge: Merge,
        mut keep: impl FnMut(&Link<K>) -> bool,
    ) -> Result<Projection<'_, T, K>, Error> {
        let mut by_pair = BTreeMap::new();
        // Preserve source-independent edge insertion order for folded sums.
        let mut ordered: Vec<_> = self.links.iter().collect();
        ordered.sort_unstable_by_key(|e| e.id);
        for e in ordered {
            if !keep(e) {
                continue;
            }
            if e.from == e.to {
                match loops {
                    Loops::Drop => continue,
                    Loops::Reject => return Err(Error::Loop(e.id)),
                    Loops::Keep => {}
                }
            }
            let (mut u, mut v) = (self.rows[&e.from], self.rows[&e.to]);
            if direction == Direction::Undirected && v < u {
                std::mem::swap(&mut u, &mut v);
            }
            let group = by_pair.entry((u, v)).or_insert_with(|| Group {
                endpoints: (u, v),
                weight: e.weight,
                ids: Vec::new(),
            });
            if !group.ids.is_empty() {
                group.weight = match merge {
                    Merge::Reject => return Err(Error::Parallel(e.id)),
                    Merge::Max => group.weight.max(e.weight),
                    Merge::Sum => group.weight + e.weight,
                };
                if !group.weight.is_finite() {
                    return Err(Error::NonFinite);
                }
            }
            group.ids.push(e.id);
        }
        let groups: Vec<_> = by_pair.into_values().collect();
        let mut reverse = HashMap::new();
        let mut pairs = Vec::new();
        let mut index = Vec::new();
        for (i, g) in groups.iter().enumerate() {
            for &id in &g.ids {
                reverse.insert(id, i);
            }
            let (a, b) = g.endpoints;
            pairs.push((a, b));
            index.push(i);
            if direction == Direction::Undirected && a != b {
                pairs.push((b, a));
                index.push(i);
            }
        }
        let (graph, ids) =
            DiGraph::from_edges_indexed(self.graph.node_count(), pairs).map_err(Error::DenseId)?;
        let group_at = ids.into_iter().map(|i| index[i]).collect();
        Ok(Projection {
            layout: Layout::new(self.revision())?,
            packed: self,
            direction,
            graph,
            groups,
            reverse,
            group_at,
        })
    }
}
impl<T, K: Copy> SearchGraph for Packed<T, K> {
    type Kind = K;
    fn revision(&self) -> Revision {
        self.revision()
    }
    fn check(&self, id: NodeId) -> Result<(), Error> {
        self.row(id).map(|_| ())
    }
    fn feature(&self, id: NodeId) -> Result<FeatureRef, Error> {
        Ok(self.vertex(self.row(id)?)?.feature)
    }
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<K>, Error>> + '_, Error> {
        let row = self.row(id)?.index();
        Ok(self.links[self.graph.slots(row)].iter().copied().map(Ok))
    }
}
impl<T, K: Copy> Reader for Packed<T, K> {
    type Item = T;
    fn revision(&self) -> Revision {
        self.revision()
    }
    fn load(&self, id: NodeId) -> Result<&T, Error> {
        Ok(&self.vertex(self.row(id)?)?.value)
    }
}

/// Identity of endpoint pairs when projecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Keep u → v distinct from v → u.
    Directed,
    /// Merge opposite directions, then expose both orientations of a non-loop.
    Undirected,
}
/// Policy applied to every selected self-loop.
#[derive(Clone, Copy, Debug)]
pub enum Loops {
    /// Reject the projection.
    Reject,
    /// Discard loops.
    Drop,
    /// Keep one incidence per projected diagonal entry.
    Keep,
}
/// Policy for multiple arcs sharing an output pair.
#[derive(Clone, Copy, Debug)]
pub enum Merge {
    /// Treat a duplicate as an error.
    Reject,
    /// Add weights in original edge-ID order, rejecting overflow.
    Sum,
    /// Keep the greatest weight and all source identities.
    Max,
}
/// One coalesced pair. Endpoints are raw rows in the parent packing.
#[derive(Debug)]
pub struct Group {
    endpoints: (u32, u32),
    weight: f64,
    ids: Vec<EdgeId>,
}
impl Group {
    /// Dense endpoints. Undirected pairs use increasing order.
    pub fn endpoints(&self) -> (u32, u32) {
        self.endpoints
    }
    /// Aggregated scalar.
    pub fn weight(&self) -> f64 {
        self.weight
    }
    /// Every contributing edge, in original insertion order.
    pub fn ids(&self) -> &[EdgeId] {
        &self.ids
    }
}

/// One immutable analytical projection. It is not a raw search provider.
/// Construction costs O(E log E + V) time and O(E + V) additional space.
pub struct Projection<'a, T, K> {
    pub(super) layout: Layout,
    pub(super) packed: &'a Packed<T, K>,
    direction: Direction,
    graph: DiGraph,
    groups: Vec<Group>,
    reverse: HashMap<EdgeId, usize>,
    group_at: Vec<usize>,
}
impl<T, K: Copy> Projection<'_, T, K> {
    /// Identity including the exact selection and reduction policy instance.
    pub fn layout(&self) -> Layout {
        self.layout
    }
    /// The chosen orientation.
    pub fn direction(&self) -> Direction {
        self.direction
    }
    /// Coalesced pairs in lexicographic row order, once per undirected pair.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }
    /// Recover the group and lineage, or None for a filtered live edge.
    pub fn origin(&self, id: EdgeId) -> Result<Option<&Group>, Error> {
        self.packed.slot(id)?;
        Ok(self.reverse.get(&id).map(|&i| &self.groups[i]))
    }
}
impl<T, K> Neighbors for Projection<'_, T, K> {
    type Node = u32;
    fn neighbors(&self, from: u32) -> impl Iterator<Item = u32> {
        self.graph.neighbors(from)
    }
}
impl<T, K> Dense for Projection<'_, T, K> {
    fn node_count(&self) -> u32 {
        self.graph.node_count()
    }
}
impl<T, K> Weighted for Projection<'_, T, K> {
    type Weight = f64;
    fn weighted_arcs(&self) -> impl Iterator<Item = (u32, u32, &f64)> {
        self.nodes().flat_map(move |u| {
            self.graph.slots(u).map(move |i| {
                let v = self.graph.parts().1[i];
                (u, v, &self.groups[self.group_at[i]].weight)
            })
        })
    }
}
