use super::{EdgeId, Error, FeatureRef, GraphId, NodeId, Revision};
use nodix_core::Neighbors;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One immutable payload version. Use `Arc<T>` for large shared payloads.
/// Interior mutation of a published payload violates the snapshot contract.
#[derive(Debug)]
pub struct Vertex<T> {
    /// Consumer data at this revision.
    pub value: T,
    /// Address of the matching immutable search features.
    pub feature: FeatureRef,
    /// Application timestamp, independent of commit order.
    pub event_time: i64,
}

/// An individual directed edge. K is a copyable relation label, e.g. an enum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link<K> {
    /// Stable identity of this edge.
    pub id: EdgeId,
    /// Source vertex.
    pub from: NodeId,
    /// Target vertex.
    pub to: NodeId,
    /// Relation at this revision.
    pub kind: K,
    /// Finite weight. Negative weights are allowed in the general graph.
    pub weight: f64,
}

/// Deletion policy for a vertex with incident edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incident {
    /// Fail the transaction if the vertex has any incident edge.
    Reject,
    /// Remove incident edges in stable ID order before the vertex, counting loops once.
    Cascade,
}

/// Reversible journal record. None before means insertion, None after means deletion.
/// Apply edge changes in order to maintain a secondary index.
#[derive(Debug)]
pub enum Change<T, K> {
    /// Payload transition for one vertex.
    Node {
        /// Stable vertex identity.
        id: NodeId,
        /// Previous version.
        before: Option<Arc<Vertex<T>>>,
        /// Replacement version.
        after: Option<Arc<Vertex<T>>>,
    },
    /// Edge transition. Updates preserve identity and endpoints.
    Edge {
        /// Previous edge, including the relation of a deleted edge.
        before: Option<Link<K>>,
        /// Replacement edge.
        after: Option<Link<K>>,
    },
}

/// One nonempty batch. Its changes share one publication revision.
#[derive(Debug)]
pub struct Commit<T, K> {
    revision: Revision,
    changes: Vec<Change<T, K>>,
}
impl<T, K> Commit<T, K> {
    /// The revision at which the whole batch became visible.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// Ordered records, including implicit removals due to cascading deletion.
    pub fn changes(&self) -> &[Change<T, K>] {
        &self.changes
    }
}

#[derive(Debug)]
struct Row<T> {
    vertex: Arc<Vertex<T>>,
    outgoing: BTreeSet<EdgeId>,
    incoming: BTreeSet<EdgeId>,
}

/// Stable read view. Borrow the current state via [Journal::view] or prepare
/// a historical state via [Journal::at]. Lookup is logarithmic. Rows follow
/// increasing edge IDs and never enumerate unrelated vertices.
#[derive(Debug)]
pub struct Snapshot<T, K> {
    revision: Revision,
    nodes: BTreeMap<NodeId, Row<T>>,
    edges: BTreeMap<EdgeId, Link<K>>,
    removed_nodes: BTreeSet<NodeId>,
    removed_edges: BTreeSet<EdgeId>,
}
impl<T, K: Copy> Snapshot<T, K> {
    fn empty(graph: GraphId) -> Self {
        Self {
            revision: Revision::new(graph, 0),
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
            removed_nodes: BTreeSet::new(),
            removed_edges: BTreeSet::new(),
        }
    }

    /// The exact commit boundary represented by this view.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// All live IDs, including isolates, in allocation order.
    pub fn nodes(&self) -> impl ExactSizeIterator<Item = NodeId> + DoubleEndedIterator + '_ {
        self.nodes.keys().copied()
    }
    /// All live edges, in allocation order regardless of source.
    pub fn edges(&self) -> impl ExactSizeIterator<Item = Link<K>> + '_ {
        self.edges.values().copied()
    }
    fn row(&self, id: NodeId) -> Result<&Row<T>, Error> {
        if id.graph() != self.revision.graph() {
            return Err(Error::ForeignGraph);
        }
        self.nodes.get(&id).ok_or_else(|| {
            if self.removed_nodes.contains(&id) {
                Error::DeletedNode(id)
            } else {
                Error::UnknownNode(id)
            }
        })
    }
    /// Access one payload, distinguishing unknown, foreign and deleted keys.
    pub fn node(&self, id: NodeId) -> Result<&Vertex<T>, Error> {
        Ok(&self.row(id)?.vertex)
    }

    /// Access one edge, distinguishing unknown, foreign and deleted keys.
    pub fn edge(&self, id: EdgeId) -> Result<Link<K>, Error> {
        if id.graph() != self.revision.graph() {
            return Err(Error::ForeignGraph);
        }
        self.edges.get(&id).copied().ok_or_else(|| {
            if self.removed_edges.contains(&id) {
                Error::DeletedEdge(id)
            } else {
                Error::UnknownEdge(id)
            }
        })
    }

    /// Borrow an outgoing row. Does not read the row until the iterator advances.
    pub fn outgoing(
        &self,
        id: NodeId,
    ) -> Result<impl ExactSizeIterator<Item = Link<K>> + '_, Error> {
        Ok(self.row(id)?.outgoing.iter().map(|edge| self.edges[edge]))
    }

    // Only validated changes are applied. Undo runs in the exact reverse order.
    fn apply(&mut self, change: &Change<T, K>, undo: bool) {
        match change {
            Change::Node { id, before, after } => {
                let value = if undo { before } else { after };
                if let Some(value) = value {
                    self.removed_nodes.remove(id);
                    if let Some(row) = self.nodes.get_mut(id) {
                        row.vertex = value.clone();
                    } else {
                        self.nodes.insert(
                            *id,
                            Row {
                                vertex: value.clone(),
                                outgoing: BTreeSet::new(),
                                incoming: BTreeSet::new(),
                            },
                        );
                    }
                } else {
                    self.nodes.remove(id);
                    if !undo {
                        self.removed_nodes.insert(*id);
                    }
                }
            }
            Change::Edge { before, after } => {
                let (prior, next) = if undo {
                    (after, before)
                } else {
                    (before, after)
                };
                if let Some(e) = next {
                    self.removed_edges.remove(&e.id);
                    if self.edges.insert(e.id, *e).is_none() {
                        self.nodes.get_mut(&e.from).unwrap().outgoing.insert(e.id);
                        self.nodes.get_mut(&e.to).unwrap().incoming.insert(e.id);
                    }
                } else if let Some(e) = prior {
                    self.edges.remove(&e.id);
                    self.nodes.get_mut(&e.from).unwrap().outgoing.remove(&e.id);
                    self.nodes.get_mut(&e.to).unwrap().incoming.remove(&e.id);
                    if !undo {
                        self.removed_edges.insert(e.id);
                    }
                }
            }
        }
    }
}

impl<T, K: Copy> Neighbors for Snapshot<T, K> {
    type Node = NodeId;
    fn neighbors(&self, from: NodeId) -> impl Iterator<Item = NodeId> {
        self.outgoing(from)
            .expect("Neighbors requires a live node")
            .map(|e| e.to)
    }
}

/// Single-writer in-memory directed multigraph with a retained operation log.
/// Current reads borrow the live index. Historical reads replay a prefix once.
/// The journal never reuses IDs, even if an edit is rolled back.
pub struct Journal<T, K> {
    state: Snapshot<T, K>,
    log: Vec<Commit<T, K>>,
    next_node: u64,
    next_edge: u64,
}
impl<T, K: Copy> Journal<T, K> {
    /// Create an empty, independently addressed history.
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            state: Snapshot::empty(GraphId::fresh()?),
            log: Vec::new(),
            next_node: 0,
            next_edge: 0,
        })
    }
    /// Current commit boundary.
    pub fn revision(&self) -> Revision {
        self.state.revision
    }
    /// Borrow the current view in O(1). A writer needs exclusive access.
    pub fn view(&self) -> &Snapshot<T, K> {
        &self.state
    }
    /// Ordered batches in (from, through]. This is an O(1) borrowed slice.
    pub fn changes(&self, from: Revision, through: Revision) -> Result<&[Commit<T, K>], Error> {
        if from.graph() != self.revision().graph() || through.graph() != self.revision().graph() {
            return Err(Error::ForeignGraph);
        }
        if through.number() > self.revision().number() {
            return Err(Error::Unavailable(through));
        }
        if from.number() > through.number() {
            return Err(Error::ReversedRange);
        }
        Ok(&self.log[from.number() as usize..through.number() as usize])
    }
    /// Rebuild one read-only prefix without cloning payload contents.
    /// Costs O(C log(V + E + 1)) for C records and retains tombstones.
    pub fn at(&self, r: Revision) -> Result<Snapshot<T, K>, Error> {
        let mut state = Snapshot::empty(self.revision().graph());
        for batch in self.changes(state.revision, r)? {
            for op in batch.changes() {
                state.apply(op, false);
            }
            state.revision = batch.revision;
        }
        Ok(state)
    }
    /// Run a batch in program order. Errors, ignored failed edits and unwinding
    /// roll back in reverse order. Reserved ordinals stay consumed.
    pub fn commit<A>(
        &mut self,
        f: impl FnOnce(&mut Edit<'_, T, K>) -> Result<A, Error>,
    ) -> Result<(Revision, A), Error> {
        let current = self.revision();
        let revision = Revision::new(
            current.graph(),
            current.number().checked_add(1).ok_or(Error::Capacity)?,
        );
        self.log.try_reserve(1).map_err(|_| Error::Capacity)?;
        let mut edit = Edit {
            journal: self,
            changes: Vec::new(),
            failure: None,
        };
        let answer = f(&mut edit)?;
        if let Some(err) = edit.failure {
            return Err(err);
        }
        if edit.changes.is_empty() {
            return Err(Error::EmptyBatch);
        }
        let changes = std::mem::take(&mut edit.changes);
        edit.journal.log.push(Commit { revision, changes });
        edit.journal.state.revision = revision;
        Ok((revision, answer))
    }
}

/// Exclusive edit handle supplied by [Journal::commit]. Each point edit
/// touches only its row and indexes. A failed operation poisons the batch.
pub struct Edit<'a, T, K: Copy> {
    journal: &'a mut Journal<T, K>,
    changes: Vec<Change<T, K>>,
    failure: Option<Error>,
}
impl<T, K: Copy> Drop for Edit<'_, T, K> {
    fn drop(&mut self) {
        for change in self.changes.iter().rev() {
            self.journal.state.apply(change, true);
        }
    }
}
impl<T, K: Copy> Edit<'_, T, K> {
    fn checked<A>(&mut self, f: impl FnOnce(&mut Self) -> Result<A, Error>) -> Result<A, Error> {
        if let Some(err) = self.failure {
            return Err(err);
        }
        let result = f(self);
        if let Err(err) = result {
            self.failure = Some(err);
        }
        result
    }
    fn record(&mut self, op: Change<T, K>) {
        self.changes.push(op);
        self.journal
            .state
            .apply(self.changes.last().unwrap(), false);
    }
    /// Insert a vertex with a feature address and independent event timestamp.
    pub fn insert(
        &mut self,
        value: T,
        feature: FeatureRef,
        event_time: i64,
    ) -> Result<NodeId, Error> {
        self.checked(|tx| {
            let id = NodeId::new(tx.journal.revision().graph(), tx.journal.next_node);
            tx.journal.next_node = tx.journal.next_node.checked_add(1).ok_or(Error::Capacity)?;
            tx.record(Change::Node {
                id,
                before: None,
                after: Some(Arc::new(Vertex {
                    value,
                    feature,
                    event_time,
                })),
            });
            Ok(id)
        })
    }
    /// Replace the payload version without changing node identity or adjacency.
    pub fn replace(
        &mut self,
        id: NodeId,
        value: T,
        feature: FeatureRef,
        event_time: i64,
    ) -> Result<(), Error> {
        self.checked(|tx| {
            let before = tx.journal.state.row(id)?.vertex.clone();
            tx.record(Change::Node {
                id,
                before: Some(before),
                after: Some(Arc::new(Vertex {
                    value,
                    feature,
                    event_time,
                })),
            });
            Ok(())
        })
    }
    /// Add a finite-weight arc. Parallel arcs and loops are independent.
    pub fn connect(
        &mut self,
        from: NodeId,
        to: NodeId,
        kind: K,
        weight: f64,
    ) -> Result<EdgeId, Error> {
        self.checked(|tx| {
            tx.journal.state.row(from)?;
            tx.journal.state.row(to)?;
            if !weight.is_finite() {
                return Err(Error::InvalidWeight);
            }
            let id = EdgeId::new(tx.journal.revision().graph(), tx.journal.next_edge);
            tx.journal.next_edge = tx.journal.next_edge.checked_add(1).ok_or(Error::Capacity)?;
            tx.record(Change::Edge {
                before: None,
                after: Some(Link {
                    id,
                    from,
                    to,
                    kind,
                    weight,
                }),
            });
            Ok(id)
        })
    }
    /// Update relation and weight, keeping the endpoints and row order.
    pub fn set_edge(&mut self, id: EdgeId, kind: K, weight: f64) -> Result<(), Error> {
        self.checked(|tx| {
            let edge = tx.journal.state.edge(id)?;
            if !weight.is_finite() {
                return Err(Error::InvalidWeight);
            }
            tx.record(Change::Edge {
                before: Some(edge),
                after: Some(Link {
                    kind,
                    weight,
                    ..edge
                }),
            });
            Ok(())
        })
    }
    /// Delete one live arc.
    pub fn remove_edge(&mut self, id: EdgeId) -> Result<(), Error> {
        self.checked(|tx| {
            let edge = tx.journal.state.edge(id)?;
            tx.record(Change::Edge {
                before: Some(edge),
                after: None,
            });
            Ok(())
        })
    }
    /// Delete a vertex, following the explicit incident-edge policy.
    pub fn remove_node(&mut self, id: NodeId, policy: Incident) -> Result<(), Error> {
        self.checked(|tx| {
            let row = tx.journal.state.row(id)?;
            if policy == Incident::Reject && !(row.outgoing.is_empty() && row.incoming.is_empty()) {
                return Err(Error::HasEdges(id));
            }
            let edges: Vec<_> = row.incoming.union(&row.outgoing).copied().collect();
            let before = row.vertex.clone();
            for e in edges {
                tx.remove_edge(e)?;
            }
            tx.record(Change::Node {
                id,
                before: Some(before),
                after: None,
            });
            Ok(())
        })
    }
}

#[cfg(feature = "csr")]
impl<T, K: Copy> Snapshot<T, K> {
    pub(super) fn shared(&self, id: NodeId) -> Result<Arc<Vertex<T>>, Error> {
        Ok(self.row(id)?.vertex.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhausted_ordinals_never_wrap_or_publish_a_partial_batch() {
        let mut g = Journal::new().unwrap();
        let k = FeatureRef { key: 0, version: 1 };
        let (r, node) = g.commit(|tx| tx.insert("before", k, 0)).unwrap();
        g.next_node = u64::MAX;
        assert_eq!(
            g.commit(|tx| tx.insert("after", k, 0)),
            Err(Error::Capacity)
        );
        g.next_edge = u64::MAX;
        assert_eq!(
            g.commit(|tx| {
                tx.replace(node, "temporary", k, 3)?;
                tx.connect(node, node, (), 1.)
            }),
            Err(Error::Capacity)
        );
        assert_eq!(g.revision(), r);
        assert_eq!(g.view().node(node).unwrap().value, "before");
        assert_eq!(g.view().edges().len(), 0);
        g.state.revision = Revision::new(r.graph(), u64::MAX);
        assert_eq!(
            g.commit(|tx| tx.replace(node, "wrapped", k, 4)),
            Err(Error::Capacity)
        );
    }
}
