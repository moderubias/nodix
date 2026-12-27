//! Edge weights from chordless cycles of length 3, 4 and 5.
//! Normalizations follow Ferrà Marcús et al., Nature Communications (2026),
//! including the nonadjacent-neighbor convention in the authors' implementation.
use crate::{Edge, Filtration, FlagComplex, complex::common};
use nodix_core::Dense;

/// Induced cycles counted by [FlagComplex::chordless_cycles].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Motif {
    /// Three vertices.
    Triangle,
    /// Four vertices and neither diagonal.
    Square,
    /// Five vertices and no diagonals.
    Pentagon,
}

/// Cycle incidences and normalized densities for a single edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeCycles {
    /// Number of triangles containing the edge.
    pub triangles: u64,
    /// Number of induced 4-cycles containing the edge.
    pub squares: u64,
    /// Number of induced 5-cycles containing the edge.
    pub pentagons: u64,
    density: [f64; 3],
}

impl EdgeCycles {
    /// Density in `[0,1]`. Zero if no cycle of this kind is possible.
    pub fn density(&self, motif: Motif) -> f64 {
        self.density[motif as usize]
    }
}

/// Edge attributes in the index order of [FlagComplex::edges].
#[derive(Clone, Debug)]
pub struct CycleProfile {
    complex: FlagComplex,
    edges: Vec<EdgeCycles>,
}

impl CycleProfile {
    /// Per-edge statistics in canonical order.
    pub fn edges(&self) -> &[EdgeCycles] {
        &self.edges
    }

    /// Look up statistics by endpoints, in either orientation.
    pub fn get(&self, u: u32, v: u32) -> Option<&EdgeCycles> {
        self.complex.edge_id(u, v).map(|i| &self.edges[i])
    }

    /// Pair each result with its endpoints.
    pub fn iter(&self) -> impl Iterator<Item = (Edge, &EdgeCycles)> {
        self.complex.edges().iter().copied().zip(&self.edges)
    }

    /// Insert edges in increasing order of the selected density.
    pub fn filtration(&self, motif: Motif) -> Filtration {
        let weights = self.edges.iter().map(|edge| edge.density(motif)).collect();
        Filtration::new(
            self.complex.clone(),
            vec![0.; self.complex.node_count() as usize],
            weights,
        )
        .expect("one finite nonnegative density per edge")
    }

    /// Six graph features: first mean edge densities, then total extended H₁,
    /// each in triangle, square, pentagon order. All zeros for an edgeless graph.
    pub fn features(&self) -> [f64; 6] {
        let mut result = [0.; 6];
        if self.edges.is_empty() {
            return result;
        }
        for kind in [Motif::Triangle, Motif::Square, Motif::Pentagon] {
            let i = kind as usize;
            let f = self.filtration(kind);
            result[i] = f.edge_times().iter().sum::<f64>() / self.edges.len() as f64;
            result[i + 3] = f.total_extended_h1();
        }
        result
    }
}

impl FlagComplex {
    /// Count chordless cycles at every edge. Longer paths are counted through
    /// common middle vertices, without enumerating all pentagons explicitly.
    pub fn chordless_cycles(&self) -> CycleProfile {
        let mut work = Workspace::new(self.node_count() as usize);
        CycleProfile {
            complex: self.clone(),
            edges: self
                .edges()
                .iter()
                .map(|&(u, v)| work.count(self, u, v))
                .collect(),
        }
    }
}

struct Workspace {
    mask: Vec<u8>,
    via: Vec<u32>,
    touched: Vec<u32>,
}

fn ratio(count: u64, possible: u128) -> f64 {
    debug_assert!((count as u128) <= possible);
    if possible == 0 {
        0.
    } else {
        count as f64 / possible as f64
    }
}

impl Workspace {
    fn new(n: usize) -> Self {
        Self {
            mask: vec![0; n],
            via: vec![0; n],
            touched: Vec::new(),
        }
    }

    fn count(&mut self, g: &FlagComplex, u: u32, v: u32) -> EdgeCycles {
        let (left, right) = (g.row(u), g.row(v));
        let min = left.len().min(right.len());
        if min < 2 {
            return EdgeCycles::default();
        }
        let triangles = common(left, right).count();
        let mut result = EdgeCycles {
            triangles: triangles as u64,
            density: [triangles as f64 / (min - 1) as f64, 0., 0.],
            ..EdgeCycles::default()
        };
        if min == triangles + 1 {
            return result;
        }
        // A (mask 1) and B (mask 2) are exclusive neighbors of the endpoints.
        for link in left {
            self.mask[link.to as usize] = 1;
        }
        for link in right {
            self.mask[link.to as usize] |= 2;
        }
        self.mask[u as usize] = 3;
        self.mask[v as usize] = 3;

        let mut a_weight = 0u128;
        let mut b_weight = 0u128;
        let mut blocked = 0u128;
        for a in left.iter().filter(|a| self.mask[a.to as usize] == 1) {
            let degree = (g.row(a.to).len() - 1) as u128;
            a_weight += degree;
            for x in g.row(a.to) {
                match self.mask[x.to as usize] {
                    0 => {
                        let count = &mut self.via[x.to as usize];
                        if *count == 0 {
                            self.touched.push(x.to);
                        }
                        *count += 1;
                    }
                    2 => {
                        result.squares += 1;
                        blocked += degree * (g.row(x.to).len() - 1) as u128;
                    }
                    _ => {}
                }
            }
        }
        // For each middle vertex x outside both neighborhoods, count
        // |N(x) ∩ A| × |N(x) ∩ B| candidate pentagons.
        for b in right.iter().filter(|b| self.mask[b.to as usize] == 2) {
            b_weight += (g.row(b.to).len() - 1) as u128;
            for x in g.row(b.to) {
                result.pentagons += u64::from(self.via[x.to as usize]);
            }
        }
        // Remove exactly the candidates with an A-B chord.
        if result.squares != 0 && result.pentagons != 0 {
            for a in left.iter().filter(|a| self.mask[a.to as usize] == 1) {
                for b in g.row(a.to).iter().filter(|b| self.mask[b.to as usize] == 2) {
                    let chords = common(g.row(a.to), g.row(b.to))
                        .filter(|(x, _)| self.mask[x.to as usize] == 0)
                        .count();
                    result.pentagons -= chords as u64;
                }
            }
        }
        for link in left.iter().chain(right) {
            self.mask[link.to as usize] = 0;
        }
        for x in self.touched.drain(..) {
            self.via[x as usize] = 0;
        }
        let na = left.len() - triangles - 1;
        let nb = right.len() - triangles - 1;
        result.density[1] = ratio(result.squares, na as u128 * nb as u128);
        result.density[2] = ratio(result.pentagons, a_weight * b_weight - blocked);
        result
    }
}
