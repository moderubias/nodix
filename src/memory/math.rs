//! Checked CPU operators over immutable projected arcs.
use super::{Direction, Error, FeatureSource, Layout, Projection, search::resolve};
use nodix_kernix::{
    MessagesExt,
    kernix::{CsrMatrix, SparseError, Tensor},
};

/// Graph compatibility or Kernix construction and multiplication failure.
#[derive(Debug)]
pub enum BindingError {
    /// An invalid feature, revision, layout, direction or width.
    Graph(Error),
    /// The underlying Kernix error, including shape or allocation failures.
    Kernel(SparseError),
}
impl From<Error> for BindingError {
    fn from(value: Error) -> Self {
        Self::Graph(value)
    }
}
impl From<SparseError> for BindingError {
    fn from(value: SparseError) -> Self {
        Self::Kernel(value)
    }
}
impl std::fmt::Display for BindingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Graph(e) => e.fmt(f),
            Self::Kernel(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for BindingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Graph(e) => Some(e),
            Self::Kernel(e) => Some(e),
        }
    }
}

/// Dense node-by-channel tensor with a private immutable layout binding.
/// Construct with [Projection::bind]. Rebinding is required after repacking.
#[derive(Debug)]
pub struct FeatureRows {
    layout: Layout,
    tensor: Tensor<f64>,
}
impl FeatureRows {
    /// Exact materialization that owns these rows.
    pub fn layout(&self) -> Layout {
        self.layout
    }
    /// Borrow raw numerical output. Kernix operations outside this API do not
    /// retain the layout guarantee.
    pub fn tensor(&self) -> &Tensor<f64> {
        &self.tensor
    }
}

/// Cacheable sparse send operator M[target, source] for one projection.
/// It cannot be used with a different projection, even at the same revision.
#[derive(Debug)]
pub struct MessageOperator {
    layout: Layout,
    matrix: CsrMatrix<f64>,
}
impl MessageOperator {
    /// Identity checked by both [Projection::send] and [Projection::gather_references].
    pub fn layout(&self) -> Layout {
        self.layout
    }
}

impl<T, K: Copy> Projection<'_, T, K> {
    /// Assemble M[target, source] once in two passes over this frozen projection.
    /// No implicit loops, normalization or direction changes.
    pub fn operator(&self) -> Result<MessageOperator, BindingError> {
        if self.direction() != Direction::Directed {
            return Err(Error::WrongDirection.into());
        }
        Ok(MessageOperator {
            layout: self.layout,
            matrix: self.weighted_message_matrix()?,
        })
    }

    /// Fetch each exact feature version once and copy it to a checked
    /// node-by-channel tensor in the packing's row order. O(V × channels).
    pub fn bind<P: FeatureSource>(
        &self,
        channels: usize,
        features: &P,
    ) -> Result<FeatureRows, BindingError>
    where
        P::Feature: AsRef<[f64]>,
    {
        if self.layout.revision() != features.revision() {
            return Err(Error::WrongRevision.into());
        }
        if channels == 0 {
            return Err(Error::Shape.into());
        }
        let mut tensor =
            Tensor::<f64>::zeros([self.packed.nodes.len(), channels]).map_err(SparseError::from)?;
        for ((id, node), out) in self
            .packed
            .nodes
            .iter()
            .zip(tensor.storage_slice_mut().chunks_exact_mut(channels))
        {
            let values = resolve(features, *id, node.feature)?.as_ref();
            if values.len() != channels {
                return Err(Error::Shape.into());
            }
            if !values.iter().all(|v| v.is_finite()) {
                return Err(Error::NonFinite.into());
            }
            out.copy_from_slice(values);
        }
        Ok(FeatureRows {
            layout: self.layout,
            tensor,
        })
    }

    /// Sum incoming messages with M X. Requires checked rows from this projection.
    pub fn send(&self, op: &MessageOperator, x: &FeatureRows) -> Result<FeatureRows, BindingError> {
        self.apply(op, x, false)
    }

    /// Sum features of outgoing targets using the zero-copy Kernix transpose
    /// view Mᵀ X. A vertex pointing to older vertices reads from them.
    pub fn gather_references(
        &self,
        op: &MessageOperator,
        x: &FeatureRows,
    ) -> Result<FeatureRows, BindingError> {
        self.apply(op, x, true)
    }

    fn apply(
        &self,
        op: &MessageOperator,
        x: &FeatureRows,
        gather: bool,
    ) -> Result<FeatureRows, BindingError> {
        if self.layout != op.layout || self.layout != x.layout {
            return Err(Error::WrongLayout.into());
        }
        let tensor = if gather {
            op.matrix.transpose().matmul_dense(&x.tensor)?
        } else {
            op.matrix.matmul_dense(&x.tensor)?
        };
        Ok(FeatureRows {
            layout: self.layout,
            tensor,
        })
    }
}
