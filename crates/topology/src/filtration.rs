use crate::{Edge, FlagComplex, TopologyError};
use nodix_core::{Dense, Weighted};

/// Increasing times on simplices of a flag complex. A clique enters when
/// its final edge appears. Equal times are valid, including all-zero input.
#[derive(Clone, Debug)]
pub struct Filtration {
    pub(crate) complex: FlagComplex,
    pub(crate) vertices: Vec<f64>,
    pub(crate) times: Vec<f64>,
    pub(crate) order: Vec<u32>,
}

impl FlagComplex {
    /// Edge times in [Self::edges] order. All vertices appear at zero.
    pub fn filtration(&self, edge_times: &[f64]) -> Result<Filtration, TopologyError> {
        Filtration::new(
            self.clone(),
            vec![0.0; self.node_count() as usize],
            edge_times.to_vec(),
        )
    }

    /// Assign a nonnegative time to each edge, using its ordered endpoints.
    pub fn filtration_by(
        &self,
        mut time: impl FnMut(u32, u32) -> f64,
    ) -> Result<Filtration, TopologyError> {
        let times = self.edges().iter().map(|&(u, v)| time(u, v)).collect();
        Filtration::new(self.clone(), vec![0.0; self.node_count() as usize], times)
    }

    /// Specify vertex and edge times. Negative times are allowed. Each edge
    /// must appear at or after both endpoints.
    pub fn filtration_with_vertices(
        &self,
        vertex_times: &[f64],
        edge_times: &[f64],
    ) -> Result<Filtration, TopologyError> {
        Filtration::new(self.clone(), vertex_times.to_vec(), edge_times.to_vec())
    }

    /// Lower-star filtration: each simplex enters with its latest vertex.
    pub fn lower_star(&self, vertex_times: &[f64]) -> Result<Filtration, TopologyError> {
        check_len("vertices", self.node_count() as usize, vertex_times.len())?;
        let times = self
            .edges()
            .iter()
            .map(|&(u, v)| vertex_times[u as usize].max(vertex_times[v as usize]))
            .collect();
        Filtration::new(self.clone(), vertex_times.to_vec(), times)
    }
}

fn check_len(what: &'static str, expected: usize, actual: usize) -> Result<(), TopologyError> {
    if actual != expected {
        return Err(TopologyError::Length {
            what,
            expected,
            actual,
        });
    }
    Ok(())
}

impl Filtration {
    pub(crate) fn new(
        complex: FlagComplex,
        vertices: Vec<f64>,
        times: Vec<f64>,
    ) -> Result<Self, TopologyError> {
        check_len("vertices", complex.node_count() as usize, vertices.len())?;
        check_len("edges", complex.edge_count(), times.len())?;
        if let Some(i) = vertices.iter().position(|v| !v.is_finite()) {
            return Err(TopologyError::VertexTime(i as u32));
        }
        for (&(u, v), &t) in complex.edges().iter().zip(&times) {
            if !t.is_finite() {
                return Err(TopologyError::EdgeTime((u, v)));
            }
            if t < vertices[u as usize].max(vertices[v as usize]) {
                return Err(TopologyError::BeforeEndpoint((u, v)));
            }
        }
        let mut order: Vec<_> = (0..times.len() as u32).collect();
        // The edge id breaks ties lexicographically, including +0 and -0.
        order.sort_unstable_by(|&a, &b| {
            times[a as usize]
                .partial_cmp(&times[b as usize])
                .unwrap()
                .then(a.cmp(&b))
        });
        Ok(Self {
            complex,
            vertices,
            times,
            order,
        })
    }

    /// Build directly from (u, v, time) records, one per undirected edge.
    /// Vertex times default to zero. Endpoints may be given in either order.
    pub fn from_edges(
        count: u32,
        edges: impl IntoIterator<Item = (u32, u32, f64)>,
    ) -> Result<Self, TopologyError> {
        let mut weighted: Vec<_> = edges
            .into_iter()
            .map(|(u, v, time)| ((u.min(v), u.max(v)), time))
            .collect();
        weighted.sort_unstable_by_key(|&(edge, _)| edge);
        let (pairs, times) = weighted.into_iter().unzip();
        let complex = FlagComplex::from_sorted(count, pairs)?;
        Self::new(complex, vec![0.0; count as usize], times)
    }

    /// Underlying immutable complex. Clones of the complex share its storage.
    pub fn complex(&self) -> &FlagComplex {
        &self.complex
    }

    /// Times in vertex ID order.
    pub fn vertex_times(&self) -> &[f64] {
        &self.vertices
    }

    /// Times in [FlagComplex::edges] order, before sorting by time.
    pub fn edge_times(&self) -> &[f64] {
        &self.times
    }

    pub(crate) fn from_graph<G: Weighted + ?Sized>(graph: &G) -> Result<Self, TopologyError>
    where
        G::Weight: Copy + Into<f64>,
    {
        let complex = FlagComplex::from_symmetric(graph)?;
        let mut times = vec![f64::NAN; complex.edge_count()];
        let mut seen = vec![0u8; complex.edge_count()];
        for (u, v, &weight) in graph.weighted_arcs() {
            let edge: Edge = (u.min(v), u.max(v));
            let id = complex
                .edge_id(u, v)
                .ok_or(TopologyError::Asymmetric(edge))?;
            let time = weight.into();
            if !time.is_finite() {
                return Err(TopologyError::EdgeTime(edge));
            }
            let direction = if u < v { 1 } else { 2 };
            if seen[id] & direction != 0 || (seen[id] != 0 && times[id] != time) {
                return Err(TopologyError::Asymmetric(edge));
            }
            times[id] = time;
            seen[id] |= direction;
        }
        if let Some(i) = seen.iter().position(|&s| s != 3) {
            return Err(TopologyError::Asymmetric(complex.edges()[i]));
        }
        Self::new(complex, vec![0.0; graph.node_count() as usize], times)
    }
}

/// Compact flag complex at a threshold, with local-to-original row maps.
/// Both maps preserve order, and therefore preserve edge orientations.
#[derive(Clone, Debug)]
pub struct Sublevel {
    complex: FlagComplex,
    vertex_ids: Vec<usize>,
    edge_ids: Vec<usize>,
}

impl Sublevel {
    /// Simplices present at this threshold, on compact local vertex IDs.
    pub fn complex(&self) -> &FlagComplex {
        &self.complex
    }

    /// Local vertex ID to original vertex row. Suitable for Kernix gather_axis.
    pub fn vertex_ids(&self) -> &[usize] {
        &self.vertex_ids
    }

    /// Local edge ID to original row in [FlagComplex::edges].
    pub fn edge_ids(&self) -> &[usize] {
        &self.edge_ids
    }
}

impl Filtration {
    /// Extract all simplices present at t, including isolated vertices.
    /// This materializes a compact index in O(V + E). Use
    /// [crate::Persistence::betti_at] if only the ranks are needed.
    pub fn sublevel(&self, t: f64) -> Result<Sublevel, TopologyError> {
        if t.is_nan() {
            return Err(TopologyError::NanThreshold);
        }
        let mut vertex_ids = Vec::new();
        let mut local = vec![0u32; self.vertices.len()];
        for (i, &time) in self.vertices.iter().enumerate() {
            if time <= t {
                local[i] = vertex_ids.len() as u32;
                vertex_ids.push(i);
            }
        }
        let mut edge_ids = Vec::new();
        let mut edges = Vec::new();
        for (i, &time) in self.times.iter().enumerate() {
            if time <= t {
                edge_ids.push(i);
                let (u, v) = self.complex.edges()[i];
                edges.push((local[u as usize], local[v as usize]));
            }
        }
        let complex = FlagComplex::from_sorted(vertex_ids.len() as u32, edges)?;
        Ok(Sublevel {
            complex,
            vertex_ids,
            edge_ids,
        })
    }
}
