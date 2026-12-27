//! Edge-ordered flag reduction over F₂. The first triangle of an edge
//! immediately pairs with that edge. Only further component representatives
//! require sparse column additions.

use crate::columns::{Columns, Pivot};
use crate::diagram::interval_order;
use crate::forest::Forest;
use crate::lune::{Lune, witnesses};
use crate::{
    Edge, Filtration, FlagComplex, Interval, Persistence, PersistentCycle, ReductionStats,
};
use nodix_core::{Betti, Dense};

impl FlagComplex {
    /// Ordinary Betti numbers in degrees 0 and 1 over F₂, filling all triangles.
    pub fn betti(&self) -> Betti {
        self.betti_with_stats().0
    }

    /// As [Self::betti], also reporting how many triangles were needed.
    pub fn betti_with_stats(&self) -> (Betti, ReductionStats) {
        let result = reduce(self, None, false, None);
        (result.betti, result.diagram.stats)
    }
}

impl Filtration {
    /// Compute H₀ and H₁ of the increasing flag filtration over F₂.
    /// No triangles or cliques are materialized as a global list.
    pub fn persistence(&self) -> Persistence {
        reduce(&self.complex, Some(self), false, None).diagram
    }

    /// Also reconstruct cycle supports. The i-th cycle corresponds to `h1()[i]`.
    /// Finite classes use reduced boundaries, essential classes use fundamental
    /// cycles of the Kruskal forest. Total output size can be quadratic.
    pub fn persistence_with_cycles(&self) -> (Persistence, Vec<PersistentCycle>) {
        let result = reduce(&self.complex, Some(self), true, None);
        (result.diagram, result.cycles)
    }
}

struct ResultSet {
    betti: Betti,
    diagram: Persistence,
    cycles: Vec<PersistentCycle>,
}

pub(crate) fn with_h2_births(f: &Filtration) -> (Persistence, Vec<u32>) {
    let mut births = vec![0; f.complex.edge_count()];
    let result = reduce(&f.complex, Some(f), false, Some(&mut births));
    (result.diagram, births)
}

fn reduce(
    complex: &FlagComplex,
    times: Option<&Filtration>,
    cycles: bool,
    mut h2_births: Option<&mut [u32]>,
) -> ResultSet {
    let n = complex.node_count();
    let m = complex.edge_count();
    let id = |r: u32| times.map_or(r, |f| f.order[r as usize]) as usize;
    let edge = |r| complex.edges()[id(r)];
    let time = |r| times.map_or(0.0, |f| f.times[id(r)]);
    let birth = |u: u32| times.map_or(0.0, |f| f.vertices[u as usize]);
    let mut rank = vec![0; m];
    for i in 0..m as u32 {
        rank[id(i)] = i;
    }

    let lexicographic = times.is_none_or(|f| f.order.is_sorted());
    let mut forest = Forest::new(n);
    let mut lune = Lune::default();
    let mut columns = Columns::new(m, cycles);
    let mut diagram = Persistence::<ReductionStats>::default();
    let mut supports = Vec::new();
    let mut betti = Betti {
        b0: n as usize,
        b1: 0,
    };
    for r in 0..m as u32 {
        let (u, v) = edge(r);
        if let Some(lost) = forest.join(u, v, birth) {
            betti.b0 -= 1;
            columns.pivots.push(Pivot::Tree);
            if birth(lost) < time(r) {
                diagram.h0.push(Interval {
                    birth: birth(lost),
                    death: Some(time(r)),
                });
            }
            continue;
        }
        let triangles = lune.components(
            complex,
            &rank,
            r,
            witnesses(complex, u, v, &rank, r, lexicographic),
        );
        diagram.stats.triangles += triangles;
        diagram.stats.retained_triangles += lune.representatives.len() as u64;
        let Some((first, rest)) = lune.representatives.split_first() else {
            betti.b1 += 1;
            columns.pivots.push(Pivot::Open);
            continue;
        };
        columns
            .pivots
            .push(Pivot::Triangle(first.left, first.right));
        let before = betti.b1;
        for other in rest {
            let sides = [first.left, first.right, other.left, other.right];
            if let Some((p, tail)) = columns.insert::<false>(sides, &mut diagram.stats.additions) {
                betti.b1 -= 1;
                if time(p) < time(r) {
                    let interval = Interval {
                        birth: time(p),
                        death: Some(time(r)),
                    };
                    diagram.h1.push(interval);
                    if cycles {
                        let mut edges = Vec::with_capacity(tail.len() + 1);
                        edges.push(edge(p));
                        edges.extend(tail.iter().copied().map(edge));
                        edges.sort_unstable();
                        let mut triangle = [u, v, other.vertex];
                        triangle.sort_unstable();
                        supports.push(PersistentCycle {
                            interval,
                            edges,
                            birth_edge: edge(p),
                            killing_triangle: Some(triangle),
                        });
                    }
                }
            }
        }
        // Each triangle either kills H1 or creates H2. The first pairs
        // immediately with r; each further pivot kills an older H1 class.
        if let Some(births) = h2_births.as_deref_mut() {
            births[r as usize] = triangles as u32 - 1 - (before - betti.b1) as u32;
        }
    }
    if times.is_some() {
        for root in forest.roots() {
            diagram.h0.push(Interval {
                birth: birth(root),
                death: None,
            });
        }
        let paths =
            (cycles && betti.b1 > 0).then(|| TreePaths::new(complex, &rank, &columns.pivots));
        for (r, pivot) in columns.pivots.iter().enumerate() {
            if matches!(pivot, Pivot::Open) {
                let r = r as u32;
                let interval = Interval {
                    birth: time(r),
                    death: None,
                };
                diagram.h1.push(interval);
                if let Some(paths) = paths.as_ref() {
                    supports.push(PersistentCycle {
                        interval,
                        edges: paths.cycle(edge(r)),
                        birth_edge: edge(r),
                        killing_triangle: None,
                    });
                }
            }
        }
        diagram.h0.sort_unstable_by(interval_order);
        diagram.h1.sort_unstable_by(interval_order);
        supports.sort_by(|a, b| interval_order(&a.interval, &b.interval));
    }
    ResultSet {
        betti,
        diagram,
        cycles: supports,
    }
}

struct TreePaths {
    parent: Vec<u32>,
    depth: Vec<u32>,
}

impl TreePaths {
    fn new(complex: &FlagComplex, rank: &[u32], pivots: &[Pivot]) -> Self {
        let mut parent = vec![u32::MAX; complex.node_count() as usize];
        let mut depth = vec![0; parent.len()];
        let mut stack = Vec::new();
        for start in complex.nodes() {
            if parent[start as usize] != u32::MAX {
                continue;
            }
            parent[start as usize] = start;
            stack.push(start);
            while let Some(u) = stack.pop() {
                for link in complex.row(u) {
                    let v = link.to as usize;
                    if parent[v] == u32::MAX
                        && matches!(pivots[rank[link.edge as usize] as usize], Pivot::Tree)
                    {
                        parent[v] = u;
                        depth[v] = depth[u as usize] + 1;
                        stack.push(link.to);
                    }
                }
            }
        }
        Self { parent, depth }
    }

    fn cycle(&self, (mut a, mut b): Edge) -> Vec<Edge> {
        let mut edges = vec![(a, b)];
        while a != b {
            if self.depth[a as usize] < self.depth[b as usize] {
                std::mem::swap(&mut a, &mut b);
            }
            let p = self.parent[a as usize];
            edges.push((a.min(p), a.max(p)));
            a = p;
        }
        edges.sort_unstable();
        edges
    }
}
