use crate::{Edge, TopologyError};
use nodix_core::Betti;

/// A nonempty half-open interval [birth, death). None denotes an essential class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    /// Threshold at which the class appears.
    pub birth: f64,
    /// Threshold at which it disappears, or None if it survives.
    pub death: Option<f64>,
}

impl Interval {
    /// True for a live class, including the birth threshold.
    pub fn contains(self, threshold: f64) -> bool {
        self.birth <= threshold && self.death.is_none_or(|t| threshold < t)
    }
}

/// A representative 1-cycle over F₂. The support may be disconnected.
/// No minimality or geometric optimality is implied.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistentCycle {
    /// Corresponding positive-length or essential interval.
    pub interval: Interval,
    /// Canonical edge pairs of odd multiplicity, in lexicographic order.
    pub edges: Vec<Edge>,
    /// Last edge of this cycle in the refined filtration.
    pub birth_edge: Edge,
    /// The triangle whose reduced boundary kills the class, if finite.
    pub killing_triangle: Option<[u32; 3]>,
}

/// Work counters for degree-1 flag persistence.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct ReductionStats {
    /// Number of 3-cliques in the graph.
    pub triangles: u64,
    /// Number of triangles after common-neighborhood reduction.
    pub retained_triangles: u64,
    /// Pivot substitutions made when reducing the remaining columns.
    pub additions: u64,
}

/// Ordinary H₀ and H₁ over F₂. The type parameter selects the work counters.
/// Zero-length intervals are omitted, so ties never create artificial bars.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Persistence<S = ReductionStats> {
    pub(crate) h0: Vec<Interval>,
    pub(crate) h1: Vec<Interval>,
    pub(crate) stats: S,
}

impl<S: Copy> Persistence<S> {
    /// Component intervals, ordered by birth then death.
    pub fn h0(&self) -> &[Interval] {
        &self.h0
    }
    /// Cycle intervals, ordered by birth then death.
    pub fn h1(&self) -> &[Interval] {
        &self.h1
    }
    /// Work counters from this reduction.
    pub fn stats(&self) -> S {
        self.stats
    }

    /// Betti numbers after inserting everything at or below the threshold.
    /// Negative and positive infinity select the empty and final complex.
    pub fn betti_at(&self, t: f64) -> Result<Betti, TopologyError> {
        if t.is_nan() {
            return Err(TopologyError::NanThreshold);
        }
        Ok(Betti {
            b0: self.h0.iter().filter(|bar| bar.contains(t)).count(),
            b1: self.h1.iter().filter(|bar| bar.contains(t)).count(),
        })
    }

    /// Right-continuous Betti numbers at every finite interval endpoint.
    /// Coincident events are processed together, independent of tie breaking.
    pub fn betti_curve(&self) -> Vec<(f64, Betti)> {
        curve([self.h0(), self.h1()], |[b0, b1]| Betti { b0, b1 })
    }
}

pub(crate) fn curve<const N: usize, B>(
    dimensions: [&[Interval]; N],
    ranks: impl Fn([usize; N]) -> B,
) -> Vec<(f64, B)> {
    let mut events = Vec::new();
    for (dim, bars) in dimensions.into_iter().enumerate() {
        for bar in bars {
            events.push((bar.birth, dim, true));
            if let Some(t) = bar.death {
                events.push((t, dim, false));
            }
        }
    }
    events.sort_unstable_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut curve = Vec::new();
    let mut live = [0usize; N];
    for group in events.chunk_by(|a, b| a.0 == b.0) {
        for &(_, dim, birth) in group {
            if birth {
                live[dim] += 1;
            } else {
                live[dim] -= 1;
            }
        }
        curve.push((group[0].0, ranks(live)));
    }
    curve
}

pub(crate) fn interval_order(a: &Interval, b: &Interval) -> std::cmp::Ordering {
    (a.birth, a.death.unwrap_or(f64::INFINITY))
        .partial_cmp(&(b.birth, b.death.unwrap_or(f64::INFINITY)))
        .unwrap()
}
