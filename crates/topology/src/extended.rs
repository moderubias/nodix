//! Extended H₁ of the edge-weighted graph as a one-dimensional complex.
//! Unlike flag persistence, triangles here are cycles, not faces.
use crate::{Edge, Filtration, dynamic::DynamicTree, forest::Forest};
use nodix_core::Dense;

/// An extended cycle pair. Birth is measured in the increasing filtration,
/// death in the decreasing filtration, so birth > death for a nonzero bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtendedCycle {
    /// Threshold in the increasing edge filtration.
    pub birth: f64,
    /// Threshold in the decreasing edge filtration.
    pub death: f64,
    /// Edge attaining the upper endpoint.
    pub birth_edge: Edge,
    /// Edge attaining the lower endpoint.
    pub death_edge: Edge,
}

impl Filtration {
    /// Nonzero extended H₁ pairs of the 1-skeleton in descending death order.
    /// Uses only the edge times for both directions. Vertex times are ignored.
    /// No clique filling is performed. Amortized O(E log V) after sorting.
    pub fn extended_cycles(&self) -> Vec<ExtendedCycle> {
        let count = self.complex.node_count();
        let mut forest = Forest::new(count);
        let mut tree = DynamicTree::new(count);
        let mut pairs = Vec::new();
        // Sweep high to low. Any later bridge connects separate components
        // and cannot change the path of a pair already processed.
        for (r, &id) in self.order.iter().enumerate().rev() {
            let (u, v) = self.complex.edges()[id as usize];
            let joins = forest.join(u, v, |_| 0.).is_some();
            if let Some(removed) = tree.insert(u, v, r as u32, joins) {
                let old = self.order[removed as usize] as usize;
                let birth = self.times[old];
                let death = self.times[id as usize];
                if birth > death {
                    pairs.push(ExtendedCycle {
                        birth,
                        death,
                        birth_edge: self.complex.edges()[old],
                        death_edge: (u, v),
                    });
                }
            }
        }
        pairs
    }

    /// Sum of birth minus death over [Self::extended_cycles], without computing
    /// individual pairs. Two Kruskal passes take O(E α(V) + V) after sorting.
    pub fn total_extended_h1(&self) -> f64 {
        // Increasing cycle births are the edges outside a minimum spanning
        // forest. Decreasing births exclude a maximum spanning forest.
        // Subtracting cancels the total weight of the graph. Pair the ordered
        // forest weights before summing to avoid subtracting two large totals.
        let mut low = self.forest_weights(self.order.iter().copied());
        let high = self.forest_weights(self.order.iter().rev().copied());
        low.reverse();
        low.into_iter().zip(high).map(|(a, b)| b - a).sum()
    }

    fn forest_weights(&self, ids: impl Iterator<Item = u32>) -> Vec<f64> {
        let mut forest = Forest::new(self.complex.node_count());
        let mut weights = Vec::new();
        for id in ids {
            let (u, v) = self.complex.edges()[id as usize];
            if forest.join(u, v, |_| 0.).is_some() {
                weights.push(self.times[id as usize]);
            }
        }
        weights
    }
}
