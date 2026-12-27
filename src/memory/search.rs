use super::{Error, FeatureRef, Link, NodeId, Revision, Snapshot};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet, VecDeque};

/// One stable graph revision. Each successful iterator item is exactly one raw
/// arc. Return rows lazily in deterministic order, before applying query filters.
/// Adapters must reject unavailable revisions and must not hide prefetching.
pub trait SearchGraph {
    /// Copyable relation type, such as a small enum.
    type Kind: Copy;
    /// Constant-time metadata. The view and its membership must not change.
    fn revision(&self) -> Revision;
    /// Validate a live vertex without reading its payload or neighbors.
    fn check(&self, id: NodeId) -> Result<(), Error>;
    /// The feature address for a live vertex at this revision.
    fn feature(&self, id: NodeId) -> Result<FeatureRef, Error>;
    /// Stream one unfiltered row. A source error terminates the query.
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<Self::Kind>, Error>> + '_, Error>;
}

/// Revision-bound compact features, separate from full payloads. Implementors
/// guarantee historical availability of the index, model and normalization.
/// A miss must fail instead of substituting a current value.
pub trait FeatureSource {
    /// Compact representation, for example a slice of floats.
    type Feature: ?Sized;
    /// Revision of the prepared provider.
    fn revision(&self) -> Revision;
    /// Return the actual immutable key/version and the borrowed feature.
    fn get(&self, id: NodeId, expected: FeatureRef) -> Result<(FeatureRef, &Self::Feature), Error>;
}

/// Revision-bound full payload source. Used only after selecting candidates.
pub trait Reader {
    /// Full item, such as a document.
    type Item: ?Sized;
    /// The exact available reader revision.
    fn revision(&self) -> Revision;
    /// Load a single selected item. Return a typed error on a miss.
    fn load(&self, id: NodeId) -> Result<&Self::Item, Error>;
}

impl<T, K: Copy> SearchGraph for Snapshot<T, K> {
    type Kind = K;
    fn revision(&self) -> Revision {
        self.revision()
    }
    fn check(&self, id: NodeId) -> Result<(), Error> {
        self.node(id).map(|_| ())
    }
    fn feature(&self, id: NodeId) -> Result<FeatureRef, Error> {
        Ok(self.node(id)?.feature)
    }
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<K>, Error>> + '_, Error> {
        Ok(self.outgoing(id)?.map(Ok))
    }
}
impl<T, K: Copy> Reader for Snapshot<T, K> {
    type Item = T;
    fn revision(&self) -> Revision {
        self.revision()
    }
    fn load(&self, id: NodeId) -> Result<&T, Error> {
        Ok(&self.node(id)?.value)
    }
}

/// Independent upper bounds. Use `usize::MAX` to leave a bound open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Distinct selected items, including the start.
    pub nodes: usize,
    /// Successful raw arc reads, including rejected and duplicate arcs.
    pub arcs: usize,
    /// Scorer calls. Ignored for BFS.
    pub scores: usize,
    /// Maximum depth of the first discovery path. The start has depth zero.
    pub depth: usize,
}

/// Reason for ending discovery. A budget stop never certifies exhaustion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    /// Selection reached its limit without expanding the final item.
    Nodes,
    /// No more raw reads allowed, including an extra exhaustion probe.
    Arcs,
    /// No more scores allowed. No further arcs are pulled.
    Scores,
    /// At least one row was withheld at the depth bound.
    Depth,
    /// All reachable rows under the filter were exhausted.
    Exhausted,
}

/// Calls visible at the graph, feature, scorer and reader boundaries.
/// Arbitrary internal work inside a callback cannot be metered here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Work {
    /// Number of distinct vertices admitted to the result.
    pub selected: usize,
    /// Number of requested adjacency iterators.
    pub expanded: usize,
    /// Number of raw arcs returned by those iterators.
    pub raw_arcs: usize,
    /// Number of scoring callbacks.
    pub scored: usize,
    /// Number of compact feature lookups.
    pub feature_reads: usize,
    /// Full payload reads, zero until [Selection::read].
    pub text_reads: usize,
}

/// First discovery path to a selected node. The start has no predecessor or score.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step<K> {
    /// Graph and prefix of this step.
    pub revision: Revision,
    /// Selected stable key.
    pub node: NodeId,
    /// Previous selected key on the discovery path.
    pub parent: Option<NodeId>,
    /// Original arc including ID, endpoints, relation and weight.
    pub via: Option<Link<K>>,
    /// First discovery depth. Best-first paths need not be shortest.
    pub depth: usize,
    /// Candidate score, absent for BFS and the start.
    pub score: Option<f64>,
}

/// Ordered bounded result. Enable [Search::traced] to retain a step per selection.
#[derive(Debug, PartialEq)]
pub struct Selection<K> {
    revision: Revision,
    ids: Vec<NodeId>,
    trace: Option<Vec<Step<K>>>,
    work: Work,
    stop: Stop,
}
impl<K> Selection<K> {
    /// Stable keys in selection order.
    pub fn ids(&self) -> &[NodeId] {
        &self.ids
    }
    /// Exact graph revision of this query.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// Discovery cutoff, even when draining the remaining frontier filled the budget.
    pub fn stop(&self) -> Stop {
        self.stop
    }
    /// Visible work consumed.
    pub fn work(&self) -> Work {
        self.work
    }
    /// One record per selected key if enabled.
    pub fn trace(&self) -> Option<&[Step<K>]> {
        self.trace.as_deref()
    }
    /// Materialize only selected items. Consumes the selection, checks the
    /// reader revision and charges one read per successful call.
    pub fn read<P: Reader>(mut self, reader: &P) -> Result<Reading<'_, K, P::Item>, Error> {
        if reader.revision() != self.revision {
            return Err(Error::WrongRevision);
        }
        let mut items = Vec::with_capacity(self.ids.len());
        for &id in &self.ids {
            items.push(reader.load(id)?);
            self.work.text_reads += 1;
        }
        Ok(Reading {
            selection: self,
            items,
        })
    }
}

/// Borrowed full payloads and the accounting from the query that selected them.
#[derive(Debug)]
pub struct Reading<'a, K, T: ?Sized> {
    selection: Selection<K>,
    items: Vec<&'a T>,
}
impl<'a, K, T: ?Sized> Reading<'a, K, T> {
    /// Updated work counters and original query result.
    pub fn selection(&self) -> &Selection<K> {
        &self.selection
    }
    /// Items in exactly the same order as [Selection::ids].
    pub fn items(&self) -> &[&'a T] {
        &self.items
    }
}

struct Candidate<K> {
    id: NodeId,
    depth: usize,
    via: Option<Link<K>>,
    score: Option<f64>,
}
impl<K> Ord for Candidate<K> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Scores have already passed the finite check. Signed zeros tie.
        self.score
            .partial_cmp(&other.score)
            .unwrap()
            .then(self.id.cmp(&other.id))
    }
}
impl<K> PartialOrd for Candidate<K> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<K> PartialEq for Candidate<K> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl<K> Eq for Candidate<K> {}

pub(super) fn resolve<P: FeatureSource>(
    source: &P,
    id: NodeId,
    expected: FeatureRef,
) -> Result<&P::Feature, Error> {
    let (actual, value) = source.get(id, expected)?;
    if actual != expected {
        return Err(Error::WrongFeature(id));
    }
    Ok(value)
}

/// Work-bounded search over any [SearchGraph]. Discovery is final. At an arc
/// or score limit, freeze discovery and drain already discovered candidates up
/// to the node limit, reporting the original cutoff (arcs before scores).
/// Time depends on visited rows and candidates, with no graph-wide reset.
#[derive(Clone, Copy, Debug)]
pub struct Search {
    limits: Limits,
    traced: bool,
}
impl Search {
    /// Configure an untraced query. Reusing the configuration does not cache answers.
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            traced: false,
        }
    }
    /// Keep a discovery record per selected vertex.
    pub fn traced(mut self) -> Self {
        self.traced = true;
        self
    }

    /// Breadth-first selection. Equal-depth discoveries follow raw arc order.
    pub fn bfs<G: SearchGraph>(
        &self,
        graph: &G,
        start: NodeId,
        keep: impl FnMut(&Link<G::Kind>) -> bool,
    ) -> Result<Selection<G::Kind>, Error> {
        self.workspace().bfs(graph, start, keep)
    }

    /// Select from the entire accumulated frontier, highest finite score first.
    /// Ties prefer larger node ordinals. Score every accepted new vertex once
    /// from its compact features. The start is selected without scoring.
    pub fn best_first<G: SearchGraph, P: FeatureSource>(
        &self,
        graph: &G,
        start: NodeId,
        keep: impl FnMut(&Link<G::Kind>) -> bool,
        source: &P,
        score: impl FnMut(NodeId, &P::Feature) -> Result<f64, Error>,
    ) -> Result<Selection<G::Kind>, Error> {
        self.workspace()
            .best_first(graph, start, keep, source, score)
    }

    /// Keep visited-set and frontier allocations between queries. Output IDs
    /// and optional traces are owned by each result.
    pub fn workspace<K: Copy>(&self) -> SearchWorkspace<K> {
        SearchWorkspace {
            search: *self,
            seen: HashSet::new(),
            queue: VecDeque::new(),
            heap: BinaryHeap::new(),
        }
    }
}

/// Scratch storage for repeated queries with the same limits and relation type.
/// Clearing the hash table costs O(peak discovered candidates), never a pass
/// over the graph. Use a fresh workspace for a different workload.
pub struct SearchWorkspace<K: Copy> {
    search: Search,
    seen: HashSet<NodeId>,
    queue: VecDeque<Candidate<K>>,
    heap: BinaryHeap<Candidate<K>>,
}

impl<K: Copy> SearchWorkspace<K> {
    /// Breadth-first selection. Equal-depth discoveries follow raw arc order.
    pub fn bfs<G: SearchGraph<Kind = K>>(
        &mut self,
        graph: &G,
        start: NodeId,
        keep: impl FnMut(&Link<K>) -> bool,
    ) -> Result<Selection<K>, Error> {
        self.run(graph, start, keep, false, |_| Ok(0.))
    }

    /// Select from the entire accumulated frontier, highest finite score first.
    /// Ties prefer larger node ordinals. Score every accepted new vertex once
    /// from its compact features. The start is selected without scoring.
    pub fn best_first<G: SearchGraph<Kind = K>, P: FeatureSource>(
        &mut self,
        graph: &G,
        start: NodeId,
        keep: impl FnMut(&Link<K>) -> bool,
        source: &P,
        mut score: impl FnMut(NodeId, &P::Feature) -> Result<f64, Error>,
    ) -> Result<Selection<K>, Error> {
        if self.search.limits.nodes != 0 && source.revision() != graph.revision() {
            return Err(Error::WrongRevision);
        }
        self.run(graph, start, keep, true, |id| {
            let value = resolve(source, id, graph.feature(id)?)?;
            score(id, value)
        })
    }

    fn run<G: SearchGraph<Kind = K>>(
        &mut self,
        graph: &G,
        start: NodeId,
        mut keep: impl FnMut(&Link<K>) -> bool,
        ranked: bool,
        mut score: impl FnMut(NodeId) -> Result<f64, Error>,
    ) -> Result<Selection<K>, Error> {
        let limits = self.search.limits;
        let revision = graph.revision();
        let mut out = Selection {
            revision,
            ids: Vec::new(),
            trace: self.search.traced.then(Vec::new),
            work: Work::default(),
            stop: Stop::Nodes,
        };
        if limits.nodes == 0 {
            return Ok(out);
        }
        if start.graph() != revision.graph() {
            return Err(Error::ForeignGraph);
        }
        graph.check(start)?;
        let (seen, queue, heap) = (&mut self.seen, &mut self.queue, &mut self.heap);
        seen.clear();
        queue.clear();
        heap.clear();
        seen.insert(start);
        let mut withheld = false;
        let mut cutoff = None;
        let mut current = Candidate::<K> {
            id: start,
            depth: 0,
            via: None,
            score: None,
        };
        loop {
            let id = current.id;
            let work = &mut out.work;
            out.ids.push(id);
            work.selected += 1;
            if let Some(trace) = out.trace.as_mut() {
                trace.push(Step {
                    revision,
                    node: id,
                    parent: current.via.map(|e| e.from),
                    via: current.via,
                    depth: current.depth,
                    score: current.score,
                });
            }
            if work.selected == limits.nodes {
                out.stop = cutoff.unwrap_or(Stop::Nodes);
                break;
            }
            if current.depth == limits.depth {
                withheld = true;
            } else if cutoff.is_none() {
                let mut row = None;
                loop {
                    if work.raw_arcs == limits.arcs {
                        cutoff = Some(Stop::Arcs);
                        break;
                    }
                    if ranked && work.scored == limits.scores {
                        cutoff = Some(Stop::Scores);
                        break;
                    }
                    if row.is_none() {
                        row = Some(graph.raw_edges(id)?);
                        work.expanded += 1;
                    }
                    let Some(edge) = row.as_mut().unwrap().next() else {
                        break;
                    };
                    let edge = edge?;
                    work.raw_arcs += 1;
                    if edge.from != id
                        || edge.to.graph() != revision.graph()
                        || edge.id.graph() != revision.graph()
                    {
                        return Err(Error::InvalidArc(edge.id));
                    }
                    if !edge.weight.is_finite() {
                        return Err(Error::InvalidWeight);
                    }
                    if !keep(&edge) || !seen.insert(edge.to) {
                        continue;
                    }
                    graph.check(edge.to)?;
                    let value = if ranked {
                        // The limit check above immediately precedes this candidate.
                        work.feature_reads += 1;
                        let s = score(edge.to)?;
                        work.scored += 1;
                        if !s.is_finite() {
                            return Err(Error::InvalidScore(edge.to));
                        }
                        Some(s)
                    } else {
                        None
                    };
                    let next = Candidate {
                        id: edge.to,
                        depth: current.depth + 1,
                        via: self.search.traced.then_some(edge),
                        score: value,
                    };
                    if ranked {
                        heap.push(next);
                    } else {
                        queue.push_back(next);
                    }
                }
            }
            let next = if ranked {
                heap.pop()
            } else {
                queue.pop_front()
            };
            let Some(next) = next else {
                out.stop = cutoff.unwrap_or(if withheld {
                    Stop::Depth
                } else {
                    Stop::Exhausted
                });
                break;
            };
            current = next;
        }
        Ok(out)
    }
}
