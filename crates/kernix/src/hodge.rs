//! Unweighted combinatorial Hodge operators for real edge signals.
//! Numerical kernels and sparse storage are provided by Kernix.
use kernix::{CscView, CsrMatrix, FloatMath, MatmulElement, SparseError, Tensor, TensorInput};
use nodix_core::Dense;
use nodix_topology::FlagComplex;

/// Build reusable, oriented boundary operators for a flag complex.
pub trait HodgeExt {
    /// Build the complete 2-skeleton. Prefer [Self::hodge_with_limit] for
    /// unknown inputs: the number of triangles may grow cubically.
    fn hodge<T: FloatMath + MatmulElement>(&self) -> Result<Hodge<T>, SparseError> {
        self.hodge_with_limit(usize::MAX)
    }

    /// Abort when more than `max_triangles` faces would be stored.
    fn hodge_with_limit<T: FloatMath + MatmulElement>(
        &self,
        max_triangles: usize,
    ) -> Result<Hodge<T>, SparseError>;
}

impl HodgeExt for FlagComplex {
    fn hodge_with_limit<T: FloatMath + MatmulElement>(
        &self,
        max_triangles: usize,
    ) -> Result<Hodge<T>, SparseError> {
        // Store coboundaries. Each row then has fixed size, ordered columns
        // and known signs. A boundary is a zero-copy Kernix transpose view.
        let mut faces = Vec::new();
        for (i, face) in self.triangles().enumerate() {
            if i == max_triangles {
                return Err(SparseError::Invalid("Hodge triangle limit exceeded"));
            }
            faces.try_reserve(3)?;
            faces.extend(face.edges);
        }
        let one = T::one();
        let m = self.edge_count();
        let mut endpoints = Vec::new();
        endpoints.try_reserve_exact(m.checked_mul(2).ok_or(SparseError::SizeOverflow)?)?;
        for &(u, v) in self.edges() {
            endpoints.extend([u as usize, v as usize]);
        }
        let gradient = coboundary(self.node_count() as usize, endpoints, [-one, one])?;
        let curl = coboundary(m, faces, [one, -one, one])?;
        Ok(Hodge { gradient, curl })
    }
}

fn coboundary<T: Copy, const WIDTH: usize>(
    columns: usize,
    indices: Vec<usize>,
    signs: [T; WIDTH],
) -> Result<CsrMatrix<T>, SparseError> {
    let rows = indices.len() / WIDTH;
    let mut offsets = Vec::new();
    offsets.try_reserve_exact(rows + 1)?;
    offsets.extend((0..=rows).map(|i| WIDTH * i));
    let mut values = Vec::new();
    values.try_reserve_exact(indices.len())?;
    for _ in 0..rows {
        values.extend(signs);
    }
    CsrMatrix::from_parts([rows, columns], offsets, indices, values)
}

/// Down and up Rayleigh quotients summed over channels and divided by
/// the squared Frobenius norm of the full input signal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rayleigh<T> {
    /// Squared norm of B₁X divided by the squared norm of X.
    pub lower: T,
    /// Squared norm of B₂ᵀX divided by the squared norm of X.
    pub upper: T,
}

/// Sparse real combinatorial Hodge operators. Input shape is `[edges, channels]`.
/// Each edge is oriented from the smaller to the larger vertex ID. Negate
/// the feature vector if your input uses the opposite orientation.
#[derive(Debug)]
pub struct Hodge<T> {
    gradient: CsrMatrix<T>,
    curl: CsrMatrix<T>,
}

impl<T: FloatMath + MatmulElement> Hodge<T> {
    /// Signed vertex-edge incidence matrix B₁, shape `[vertices, edges]`.
    pub fn boundary_1(&self) -> CscView<'_, T> {
        self.gradient.transpose()
    }

    /// Signed edge-triangle incidence matrix B₂, shape `[edges, triangles]`.
    /// Triangle order agrees with [FlagComplex::triangles].
    pub fn boundary_2(&self) -> CscView<'_, T> {
        self.curl.transpose()
    }

    /// Apply B₁ᵀ B₁ X, the lower part of the edge Laplacian.
    pub fn lower(&self, x: &impl TensorInput<T>) -> Result<Tensor<T>, SparseError> {
        self.gradient
            .matmul_dense(&self.boundary_1().matmul_dense(x)?)
    }

    /// Apply B₂ B₂ᵀ X, the upper part of the edge Laplacian.
    pub fn upper(&self, x: &impl TensorInput<T>) -> Result<Tensor<T>, SparseError> {
        self.boundary_2().matmul_dense(&self.curl.matmul_dense(x)?)
    }

    /// Apply L₁ X without constructing an edge-by-edge matrix.
    pub fn apply(&self, x: &impl TensorInput<T>) -> Result<Tensor<T>, SparseError> {
        let out = kernix::add(&self.lower(x)?, &self.upper(x)?)?;
        if out.storage_slice().iter().any(|&v| !v.is_finite()) {
            return Err(SparseError::NonFinite);
        }
        Ok(out)
    }

    /// Channel-summed Rayleigh quotients for nonzero real edge features.
    /// Rescale first to avoid overflow or underflow from squaring raw norms.
    pub fn rayleigh(&self, x: &impl TensorInput<T>) -> Result<Rayleigh<T>, SparseError> {
        if x.dims().len() != 2 || x.dims()[0] != self.gradient.dims()[0] {
            return Err(SparseError::Invalid("expected an edge-by-channel tensor"));
        }
        let lo = kernix::min_all(x)?.unwrap_or(T::zero()).abs();
        let hi = kernix::max_all(x)?.unwrap_or(T::zero()).abs();
        if !lo.is_finite() || !hi.is_finite() {
            return Err(SparseError::NonFinite);
        }
        let scale = if lo > hi { lo } else { hi };
        if scale == T::zero() {
            return Err(SparseError::Invalid("zero edge signal"));
        }
        let y = kernix::map(x, |v| *v / scale)?;
        let norm = kernix::l2_norm_all(&y)?;
        let down = kernix::l2_norm_all(&self.boundary_1().matmul_dense(&y)?)? / norm;
        let up = kernix::l2_norm_all(&self.curl.matmul_dense(&y)?)? / norm;
        Ok(Rayleigh {
            lower: down * down,
            upper: up * up,
        })
    }
}
