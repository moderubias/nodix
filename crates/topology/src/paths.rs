//! Filtration-compatible presentations by short paths. Undirected discrete
//! homology fills triangles and quadrangles. Regular directed path homology
//! fills bigons, transitive triangles and pairs of directed two-step paths.
//! For each endpoint pair all differences are spanned by differences to
//! the earliest path, even in the presence of ties.

use crate::columns::{Columns, Pivot};
use crate::diagram::interval_order;
use crate::forest::Forest;
use crate::{Filtration, FlagComplex, Interval, Persistence, TopologyError};
use nodix_core::{Betti, Dense, InvalidNode, Weighted};
use std::collections::{HashMap, hash_map::Entry};

/// Work counters for short-path reductions. These are counts of generated
/// relations, not counts of distinct induced subgraphs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PathStats {
    /// Number of endpoint pairs stored, including the input edges.
    pub endpoint_pairs: usize,
    /// Directed reciprocal pairs.
    pub bigons: u64,
    /// Relations between a direct and a two-step path.
    pub triangles: u64,
    /// Relations between two different two-step paths.
    pub quadrangles: u64,
    /// Pivot substitutions made by the sparse reducer.
    pub additions: u64,
}

/// H₀ and H₁ with short-path reduction counters.
pub type PathPersistence = Persistence<PathStats>;

/// Regular directed path homology of a simple digraph over F₂. Each
/// adjacency entry is one ordered arc, so opposite directions are distinct.
pub trait PathExt: Dense {
    /// H₀ counts weak components. H₁ uses the regular path boundary.
    fn path_betti(&self) -> Result<Betti, TopologyError> {
        self.path_persistence_by(|_, _| 0.)?.betti_at(0.)
    }

    /// Build an increasing filtration of directed arcs. Vertex times are zero.
    /// No shortest-path completion or metric symmetrization is performed.
    fn path_persistence_by(
        &self,
        time: impl FnMut(u32, u32) -> f64,
    ) -> Result<PathPersistence, TopologyError> {
        self.path_persistence_with_limit(usize::MAX, time)
    }

    /// Like [Self::path_persistence_by], with a bound on the number of
    /// distinct ordered endpoint pairs retained, including the arcs.
    fn path_persistence_with_limit(
        &self,
        max_pairs: usize,
        mut time: impl FnMut(u32, u32) -> f64,
    ) -> Result<PathPersistence, TopologyError> {
        directed(
            self.node_count(),
            self.arcs().map(|(u, v)| (u, v, ())),
            max_pairs,
            |u, v, ()| time(u, v),
        )
    }

    /// Use the numeric weight of each directed arc as its nonnegative time.
    fn weighted_path_persistence(&self) -> Result<PathPersistence, TopologyError>
    where
        Self: Weighted,
        Self::Weight: Copy + Into<f64>,
    {
        self.weighted_path_persistence_with_limit(usize::MAX)
    }

    /// Like [Self::weighted_path_persistence], with an ordered-pair budget.
    fn weighted_path_persistence_with_limit(
        &self,
        max_pairs: usize,
    ) -> Result<PathPersistence, TopologyError>
    where
        Self: Weighted,
        Self::Weight: Copy + Into<f64>,
    {
        directed(
            self.node_count(),
            self.weighted_arcs(),
            max_pairs,
            |_, _, &t| t.into(),
        )
    }
}
impl<G: Dense + ?Sized> PathExt for G {}

impl FlagComplex {
    /// First discrete Betti numbers of the undirected graph. Attach 2-cells
    /// along all 3- and 4-cycles, including non-induced cycles.
    pub fn discrete_betti(&self) -> Betti {
        let steps: Vec<_> = self.edges().iter().map(|&(u, v)| (u, v, 0.)).collect();
        run::<false>(&vec![0.; self.node_count() as usize], &steps, usize::MAX)
            .expect("unbounded endpoint pairs")
            .betti_at(0.)
            .unwrap()
    }
}

impl Filtration {
    /// Discrete H₀ and H₁, filling triangles and squares at their final edge.
    /// Unlike flag persistence, an untriangulated square does not survive.
    pub fn discrete_persistence(&self) -> PathPersistence {
        self.discrete_persistence_with_limit(usize::MAX)
            .expect("unbounded endpoint pairs")
    }

    /// Limit the number of unordered endpoint pairs, including input edges.
    pub fn discrete_persistence_with_limit(
        &self,
        max_pairs: usize,
    ) -> Result<PathPersistence, TopologyError> {
        let steps: Vec<_> = self
            .order
            .iter()
            .map(|&id| {
                let (u, v) = self.complex.edges()[id as usize];
                (u, v, self.times[id as usize])
            })
            .collect();
        run::<false>(&self.vertices, &steps, max_pairs)
    }
}

type Step = (u32, u32, f64);
const NONE: u32 = u32::MAX;

fn directed<T>(
    count: u32,
    arcs: impl Iterator<Item = (u32, u32, T)>,
    max_pairs: usize,
    mut time: impl FnMut(u32, u32, T) -> f64,
) -> Result<PathPersistence, TopologyError> {
    let mut steps = Vec::new();
    for (u, v, weight) in arcs {
        if u.max(v) >= count {
            return Err(TopologyError::InvalidNode(InvalidNode {
                node: u.max(v),
                count,
            }));
        }
        if u == v {
            return Err(TopologyError::Loop(u));
        }
        if steps.len() >= max_pairs {
            return Err(TopologyError::EndpointLimit(max_pairs));
        }
        if steps.len() == u32::MAX as usize {
            return Err(TopologyError::TooManyEdges);
        }
        steps.push((u, v, time(u, v, weight)));
    }
    steps.sort_unstable_by_key(|&(u, v, _)| (u, v));
    let mut last = None;
    for &(u, v, t) in &steps {
        if last == Some((u, v)) {
            return Err(TopologyError::ParallelArc(u, v));
        }
        if !t.is_finite() {
            return Err(TopologyError::EdgeTime((u, v)));
        }
        if t < 0. {
            return Err(TopologyError::BeforeEndpoint((u, v)));
        }
        last = Some((u, v));
    }
    steps.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
    run::<true>(&vec![0.; count as usize], &steps, max_pairs)
}

struct Routes {
    first: [u32; 2],
    direct: u32,
}

struct Reducer<'a> {
    steps: &'a [Step],
    routes: HashMap<(u32, u32), Routes>,
    columns: Columns,
    diagram: PathPersistence,
    live: usize,
    cleared: u32,
    max_pairs: usize,
}

impl Reducer<'_> {
    fn boundary(&mut self, r: u32, terms: impl IntoIterator<Item = u32>) {
        // Whenever H₁ is zero, every cycle in the prefix is a boundary
        // forever. Project away the entire prefix in subsequent relations.
        if self.live == 0 {
            return;
        }
        let terms = terms.into_iter().filter(|&p| p >= self.cleared);
        if let Some((p, _)) = self
            .columns
            .insert::<true>(terms, &mut self.diagram.stats.additions)
        {
            self.live -= 1;
            if self.live == 0 {
                self.cleared = r + 1;
            }
            let (birth, death) = (self.steps[p as usize].2, self.steps[r as usize].2);
            if birth < death {
                self.diagram.h1.push(Interval {
                    birth,
                    death: Some(death),
                });
            }
        }
    }

    fn register(&mut self, pair: (u32, u32), r: u32, prior: u32) -> Result<(), TopologyError> {
        let full = self.routes.len() == self.max_pairs;
        let direct = if prior == NONE { r } else { NONE };
        match self.routes.entry(pair) {
            Entry::Vacant(slot) => {
                if full {
                    return Err(TopologyError::EndpointLimit(self.max_pairs));
                }
                slot.insert(Routes {
                    first: [r, prior],
                    direct,
                });
            }
            Entry::Occupied(mut found) => {
                let group = found.get_mut();
                if direct != NONE {
                    group.direct = r;
                }
                let [a, b] = group.first;
                if b == NONE || prior == NONE {
                    self.diagram.stats.triangles += 1;
                } else {
                    self.diagram.stats.quadrangles += 1;
                }
                self.boundary(r, [r, prior, a, b].into_iter().filter(|&p| p != NONE));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Adjacency {
    // For undirected graphs: earlier neighbors above/below this vertex in
    // degree order. For digraphs: eligible incoming/outgoing neighbors.
    first: Vec<(u32, u32)>,
    second: Vec<(u32, u32)>,
}

fn run<const DIRECTED: bool>(
    vertices: &[f64],
    steps: &[Step],
    max_pairs: usize,
) -> Result<PathPersistence, TopologyError> {
    if steps.len() > max_pairs {
        return Err(TopologyError::EndpointLimit(max_pairs));
    }
    let n = vertices.len();
    let mut forest = Forest::new(n as u32);
    let mut degree = vec![[0u32; 2]; n];
    let mut past = vec![Adjacency::default(); n];
    for &(u, v, _) in steps {
        degree[u as usize][0] += 1;
        degree[v as usize][usize::from(DIRECTED)] += 1;
    }
    let priority = |u: u32| (degree[u as usize][0], u);
    let mut reducer = Reducer {
        steps,
        routes: HashMap::with_capacity(steps.len()),
        columns: Columns::new(steps.len(), false),
        diagram: PathPersistence::default(),
        live: 0,
        cleared: 0,
        max_pairs,
    };

    for (r, &(u, v, t)) in steps.iter().enumerate() {
        let r = r as u32;
        let lost = forest.join(u, v, |i| vertices[i as usize]);
        reducer.columns.pivots.push(if lost.is_some() {
            Pivot::Tree
        } else {
            Pivot::Open
        });
        if let Some(i) = lost {
            let birth = vertices[i as usize];
            if birth < t {
                reducer.diagram.h0.push(Interval {
                    birth,
                    death: Some(t),
                });
            }
        }
        if lost.is_none() {
            reducer.live += 1;
        }
        reducer.register((u, v), r, NONE)?;
        if DIRECTED {
            // A regular two-step path returning to its source has no diagonal
            // term. The reciprocal pair itself is a boundary.
            if let Some(back) = reducer
                .routes
                .get(&(v, u))
                .map(|p| p.direct)
                .filter(|&id| id != NONE)
            {
                reducer.diagram.stats.bigons += 1;
                reducer.boundary(r, [back, r]);
            }
            // Distinct short paths require two outgoing choices at the source
            // and two incoming choices at the target.
            if degree[v as usize][1] >= 2 {
                for &(s, p) in &past[u as usize].first {
                    if s != v {
                        reducer.register((s, v), r, p)?;
                    }
                }
                past[u as usize].second.push((v, r));
            }
            if degree[u as usize][0] >= 2 {
                for &(t, p) in &past[v as usize].second {
                    if u != t {
                        reducer.register((u, t), r, p)?;
                    }
                }
                past[v as usize].first.push((u, r));
            }
        } else {
            // Each triangle/square has a unique highest-priority vertex.
            // Retain the paths with that vertex at an endpoint. This avoids
            // generating all pairs of leaves of a high-degree star.
            for (end, center) in [(u, v), (v, u)] {
                let row = &mut past[center as usize];
                let high = priority(end) > priority(center);
                let extra = if high { row.second.as_slice() } else { &[] };
                for &(x, p) in row.first.iter().chain(extra) {
                    reducer.register((x.min(end), x.max(end)), r, p)?;
                }
                if high {
                    row.first.push((end, r));
                } else {
                    row.second.push((end, r));
                }
            }
        }
    }
    let mut d = reducer.diagram;
    d.stats.endpoint_pairs = reducer.routes.len();
    for i in forest.roots() {
        d.h0.push(Interval {
            birth: vertices[i as usize],
            death: None,
        });
    }
    for (r, pivot) in reducer.columns.pivots.iter().enumerate() {
        if matches!(pivot, Pivot::Open) {
            d.h1.push(Interval {
                birth: steps[r].2,
                death: None,
            });
        }
    }
    d.h0.sort_unstable_by(interval_order);
    d.h1.sort_unstable_by(interval_order);
    Ok(d)
}
