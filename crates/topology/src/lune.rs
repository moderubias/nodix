//! One triangle per connected component of the earlier common neighbors.
//! For adjacent witnesses x,y, the triangles uvx and uvy differ over F₂
//! by the earlier boundaries uxy and vxy. Follow paths to extend the identity
//! to each component. This only preserves H₀ and H₁.

use crate::complex::{FlagComplex, common};
use nodix_core::Dense;

#[derive(Clone, Copy)]
pub(crate) struct Witness {
    pub vertex: u32,
    pub left: u32,
    pub right: u32,
}

/// Reused across all edges. We never store a list of all triangles.
#[derive(Default)]
pub(crate) struct Lune {
    remaining: Vec<Witness>,
    position: Vec<u32>,
    stack: Vec<u32>,
    pub representatives: Vec<Witness>,
}

impl Lune {
    /// One representative per earlier connected component of a simplex link.
    pub fn components(
        &mut self,
        complex: &FlagComplex,
        rank: &[u32],
        current: u32,
        mut candidates: impl Iterator<Item = Witness>,
    ) -> u64 {
        self.representatives.clear();
        let Some(first) = candidates.next() else {
            return 0;
        };
        let Some(second) = candidates.next() else {
            self.representatives.push(first);
            return 1;
        };
        self.remaining.extend([first, second]);
        self.remaining.extend(candidates);
        let count = self.remaining.len() as u64;

        if self.position.is_empty() {
            self.position
                .resize(complex.node_count() as usize, u32::MAX);
        }
        for (i, p) in self.remaining.iter().enumerate() {
            self.position[p.vertex as usize] = i as u32;
        }
        while let Some(seed) = self.remaining.pop() {
            self.position[seed.vertex as usize] = u32::MAX;
            self.representatives.push(seed);
            self.stack.push(seed.vertex);
            while let Some(w) = self.stack.pop() {
                if self.remaining.is_empty() {
                    self.stack.clear();
                    break;
                }
                let row = complex.row(w);
                if row.len() / 8 > self.remaining.len() {
                    // A very high-degree hub may have just a few candidates.
                    for i in (0..self.remaining.len()).rev() {
                        let other = self.remaining[i].vertex;
                        if complex
                            .edge_id(w, other)
                            .is_some_and(|id| rank[id] < current)
                        {
                            self.discover(i);
                        }
                    }
                } else {
                    for link in row {
                        let i = self.position[link.to as usize];
                        if i != u32::MAX && rank[link.edge as usize] < current {
                            self.discover(i as usize);
                            if self.remaining.is_empty() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if self.representatives.len() > 1 {
            let at = self
                .representatives
                .iter()
                .enumerate()
                .min_by_key(|(_, w)| w.left.max(w.right))
                .unwrap()
                .0;
            self.representatives.swap(0, at);
        }
        count
    }

    fn discover(&mut self, i: usize) {
        // Minimize the largest rank below the pivot to shorten later substitutions.
        let candidate = self.remaining.swap_remove(i);
        let seed = self.representatives.last_mut().unwrap();
        if candidate.left.max(candidate.right) < seed.left.max(seed.right) {
            *seed = candidate;
        }
        let w = candidate.vertex;
        self.position[w as usize] = u32::MAX;
        if let Some(moved) = self.remaining.get(i) {
            self.position[moved.vertex as usize] = i as u32;
        }
        self.stack.push(w);
    }
}

/// Earlier neighbors of u and v, in increasing vertex order.
pub(crate) fn witnesses<'a>(
    complex: &'a FlagComplex,
    u: u32,
    v: u32,
    rank: &'a [u32],
    current: u32,
    lexicographic: bool,
) -> impl Iterator<Item = Witness> + 'a {
    // With lexicographic edges (u < v), the earlier common vertices are
    // exactly those below u. Avoid scanning the suffix on large rows.
    let prefix = |x| {
        let row = complex.row(x);
        if lexicographic && row.len() > 8 {
            &row[..row.partition_point(|p| p.to < u)]
        } else {
            row
        }
    };
    common(prefix(u), prefix(v)).filter_map(move |(a, b)| {
        let (left, right) = (rank[a.edge as usize], rank[b.edge as usize]);
        (left < current && right < current).then_some(Witness {
            vertex: a.to,
            left,
            right,
        })
    })
}
