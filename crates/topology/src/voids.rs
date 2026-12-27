//! Optional H₂ pass. Triangles are ordered by (maximum edge rank, third
//! vertex). For a triangle uvx with maximal edge uv, possible tetrahedra
//! whose maximal triangle is uvx have the form uvxw with w < x. If two such
//! witnesses are adjacent before uv, their tetrahedron boundaries differ by
//! three earlier tetrahedron boundaries (the other facets of a 4-simplex).
//! Thus only one column per component is needed, again by path transitivity.

use crate::diagram::interval_order;
use crate::lune::{Lune, Witness, witnesses};
use crate::reduction::with_h2_births;
use crate::{Filtration, FlagComplex, Interval, Persistence, TopologyError};
use nodix_core::Dense;
use std::collections::{BinaryHeap, HashMap, hash_map::Entry};

/// Unreduced Betti numbers in degrees 0, 1 and 2 over F₂.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Betti2 {
    /// Connected components.
    pub b0: usize,
    /// Independent cycles modulo triangle boundaries.
    pub b1: usize,
    /// Independent closed surfaces modulo tetrahedron boundaries.
    pub b2: usize,
}

/// Ordinary flag persistence through dimension 2.
#[derive(Clone, Debug, PartialEq)]
pub struct Persistence2 {
    lower: Persistence,
    h2: Vec<Interval>,
    tetrahedra: usize,
    retained: usize,
}

impl Persistence2 {
    /// H₀ and H₁ including their reduction statistics.
    pub fn lower(&self) -> &Persistence {
        &self.lower
    }
    /// Component intervals.
    pub fn h0(&self) -> &[Interval] {
        self.lower.h0()
    }
    /// Cycle intervals.
    pub fn h1(&self) -> &[Interval] {
        self.lower.h1()
    }
    /// Void intervals, ordered by birth then death.
    pub fn h2(&self) -> &[Interval] {
        &self.h2
    }
    /// Number of 4-cliques visited.
    pub fn tetrahedra(&self) -> usize {
        self.tetrahedra
    }
    /// Number of tetrahedron columns after link reduction.
    pub fn retained_tetrahedra(&self) -> usize {
        self.retained
    }

    /// Right-continuous ranks through degree 2 at all finite endpoints.
    pub fn betti_curve(&self) -> Vec<(f64, Betti2)> {
        crate::diagram::curve([self.h0(), self.h1(), self.h2()], |[b0, b1, b2]| Betti2 {
            b0,
            b1,
            b2,
        })
    }

    /// Ranks of the sublevel complex, including all simplices at t.
    pub fn betti_at(&self, t: f64) -> Result<Betti2, TopologyError> {
        let b = self.lower.betti_at(t)?;
        Ok(Betti2 {
            b0: b.b0,
            b1: b.b1,
            b2: self.h2.iter().filter(|bar| bar.contains(t)).count(),
        })
    }
}

impl FlagComplex {
    /// Compute ranks through H₂. The limit covers triangles plus tetrahedra,
    /// before reduction. See [Filtration::persistence_with_h2].
    pub fn betti_with_h2(&self, max_simplices: usize) -> Result<Betti2, TopologyError> {
        self.filtration_by(|_, _| 0.)?
            .persistence_with_h2(max_simplices)?
            .betti_at(f64::INFINITY)
    }
}

/// A row of ∂₃. No hash table of triangle IDs or list of tetrahedra is needed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
struct Face(u32, u32);

fn face(u: u32, x: u32, w: u32, ux: u32, uw: u32, xw: u32) -> Face {
    if ux > uw && ux > xw {
        Face(ux, w)
    } else if uw > xw {
        Face(uw, x)
    } else {
        Face(xw, u)
    }
}

enum Tail {
    Local([Face; 3]),
    Reduced(Box<[Face]>),
}

#[derive(Default)]
struct Columns {
    pivots: HashMap<Face, Tail>,
    heap: BinaryHeap<Face>,
}

impl Columns {
    /// Insert the sum of two tetrahedron boundaries with common leading face.
    fn insert(&mut self, a: [Face; 3], b: [Face; 3]) -> Option<Face> {
        self.heap.extend(a);
        self.heap.extend(b);
        while let Some(p) = next_odd(&mut self.heap) {
            match self.pivots.entry(p) {
                Entry::Occupied(entry) => match entry.get() {
                    Tail::Local(faces) => self.heap.extend(*faces),
                    Tail::Reduced(faces) => self.heap.extend(faces.iter().copied()),
                },
                Entry::Vacant(slot) => {
                    let mut tail = Vec::new();
                    while let Some(q) = next_odd(&mut self.heap) {
                        tail.push(q);
                    }
                    slot.insert(Tail::Reduced(tail.into_boxed_slice()));
                    return Some(p);
                }
            }
        }
        None
    }
}

// Within an edge step, most links fit in one machine word. Build the
// induced graph incrementally and reuse it across the triangles of uv.
// Large links fall back to the same sparse component search as H₁.
struct LinkFaces {
    index: Vec<u32>,
    earlier: Vec<Witness>,
    adjacency: [u64; 64],
    lune: Lune,
}

impl LinkFaces {
    fn new(n: u32) -> Self {
        Self {
            index: vec![u32::MAX; n as usize],
            earlier: Vec::new(),
            adjacency: [0; 64],
            lune: Lune::default(),
        }
    }

    fn clear(&mut self) {
        for w in self.earlier.drain(..) {
            self.index[w.vertex as usize] = u32::MAX;
        }
    }

    fn add(&mut self, c: &FlagComplex, rank: &[u32], r: u32, x: Witness) -> usize {
        let i = self.earlier.len();
        let candidates = c
            .row(x.vertex)
            .iter()
            .take_while(|link| link.to < x.vertex)
            .filter_map(|link| {
                let j = self.index[link.to as usize];
                (j != u32::MAX && rank[link.edge as usize] < r).then_some(j as usize)
            });
        let count = if i < 64 {
            let mut mask = 0;
            for j in candidates {
                mask |= 1u64 << j;
                self.adjacency[j] |= 1u64 << i;
            }
            self.adjacency[i] = mask;
            self.small_components(mask);
            mask.count_ones() as usize
        } else {
            let vertices = candidates.map(|j| self.earlier[j]);
            self.lune.components(c, rank, r, vertices) as usize
        };
        self.index[x.vertex as usize] = i as u32;
        self.earlier.push(x);
        count
    }

    fn small_components(&mut self, mut unseen: u64) {
        let reps = &mut self.lune.representatives;
        reps.clear();
        while unseen != 0 {
            let seed = unseen.trailing_zeros() as usize;
            let mut best = self.earlier[seed];
            let mut frontier = 1u64 << seed;
            while frontier != 0 {
                let i = frontier.trailing_zeros() as usize;
                unseen &= !(1u64 << i);
                frontier = (frontier & (frontier - 1)) | (self.adjacency[i] & unseen);
                let candidate = self.earlier[i];
                if candidate.left.max(candidate.right) < best.left.max(best.right) {
                    best = candidate;
                }
            }
            reps.push(best);
        }
    }
}

impl Filtration {
    /// Compute ordinary H₀, H₁ and H₂ over F₂, counting all 3- and 4-cliques.
    /// Fails without a partial diagram if their combined count exceeds
    /// `max_simplices`. This is a combinatorial limit, not a byte limit:
    /// reduced columns may have substantial fill-in.
    pub fn persistence_with_h2(&self, max_simplices: usize) -> Result<Persistence2, TopologyError> {
        let c = &self.complex;
        let limit = TopologyError::SimplexLimit(max_simplices);
        if c.triangles().nth(max_simplices).is_some() {
            return Err(limit);
        }
        let (lower, mut births) = with_h2_births(self);
        let budget = max_simplices - lower.stats().triangles as usize;
        let mut rank = vec![0; c.edge_count()];
        for (i, &id) in self.order.iter().enumerate() {
            rank[id as usize] = i as u32;
        }
        let time = |r: u32| self.times[self.order[r as usize] as usize];
        let lexicographic = self.order.is_sorted();
        let mut columns = Columns::default();
        let mut h2 = Vec::new();
        let mut link = LinkFaces::new(c.node_count());
        let mut tetrahedra = 0;
        let mut retained = 0;
        for (r, &id) in self.order.iter().enumerate() {
            let r = r as u32;
            let (u, v) = c.edges()[id as usize];
            for x in witnesses(c, u, v, &rank, r, lexicographic) {
                let count = link.add(c, &rank, r, x);
                if count > budget - tetrahedra {
                    return Err(limit);
                }
                tetrahedra += count;
                retained += link.lune.representatives.len();
                let Some((&seed, rest)) = link.lune.representatives.split_first() else {
                    continue;
                };
                let boundary = |w: Witness| {
                    let xw = rank[c.edge_id(x.vertex, w.vertex).unwrap()];
                    [
                        Face(r, w.vertex),
                        face(u, x.vertex, w.vertex, x.left, w.left, xw),
                        face(v, x.vertex, w.vertex, x.right, w.right, xw),
                    ]
                };
                let first = boundary(seed);
                columns.pivots.insert(Face(r, x.vertex), Tail::Local(first));
                // The first tetrahedron cancels a face at the same time.
                births[r as usize] -= 1;
                for &w in rest {
                    if let Some(Face(p, _)) = columns.insert(first, boundary(w)) {
                        births[p as usize] -= 1;
                        if time(p) < time(r) {
                            h2.push(Interval {
                                birth: time(p),
                                death: Some(time(r)),
                            });
                        }
                    }
                }
            }
            link.clear();
        }
        for (i, count) in births.into_iter().enumerate() {
            h2.extend(std::iter::repeat_n(
                Interval {
                    birth: time(i as u32),
                    death: None,
                },
                count as usize,
            ));
        }
        h2.sort_unstable_by(interval_order);
        Ok(Persistence2 {
            lower,
            h2,
            tetrahedra,
            retained,
        })
    }
}

// Sparse symmetric difference. Each substitution produces only smaller
// ranks, so equal entries can be canceled lazily as they leave the heap.
fn next_odd(pending: &mut BinaryHeap<Face>) -> Option<Face> {
    while let Some(p) = pending.pop() {
        if pending.peek() != Some(&p) {
            return Some(p);
        }
        pending.pop();
    }
    None
}
