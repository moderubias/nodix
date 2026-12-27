//! Sparse message passing via Kernix. Matrices are materialized explicitly.
#![forbid(unsafe_code)]

pub use kernix;
use kernix::{CsrMatrix, SparseError};
use nodix_core::{Dense, Weighted, indexed};
use std::ops::AddAssign;

/// Conversion from any dense-ID graph to a reusable numerical operator.
pub trait MessagesExt: Dense {
    /// Unit message per arc. A loop in an undirected graph sends twice.
    fn message_matrix(&self) -> Result<CsrMatrix<f32>, SparseError> {
        self.message_matrix_by(|_, _| 1.0)
    }

    /// Build M[target, source] for Y = M X. Calls `weight` in arc order;
    /// Parallel contributions are summed in arc order. No self-loops or normalization added.
    fn message_matrix_by<T: AddAssign + Default, F: FnMut(u32, u32) -> T>(
        &self,
        mut weight: F,
    ) -> Result<CsrMatrix<T>, SparseError> {
        assemble(self, self.arcs().map(|(u, v)| (u, v, weight(u, v))))
    }

    /// Use the stored weight of each individual arc, including parallel arcs.
    fn weighted_message_matrix(&self) -> Result<CsrMatrix<Self::Weight>, SparseError>
    where
        Self: Weighted,
        Self::Weight: Copy + AddAssign + Default,
    {
        assemble(self, self.weighted_arcs().map(|(u, v, &w)| (u, v, w)))
    }
}

impl<G: Dense + ?Sized> MessagesExt for G {}

// Count distinct sources per destination. Row-major input makes the transposed
// columns sorted by construction, even when the input rows are unsorted.
fn assemble<T: AddAssign + Default>(
    graph: &(impl Dense + ?Sized),
    entries: impl Iterator<Item = (u32, u32, T)>,
) -> Result<CsrMatrix<T>, SparseError> {
    let n = graph.node_count() as usize;
    let mut last = vec![u32::MAX; n];
    let mut ptr = vec![0usize; n.checked_add(1).ok_or(SparseError::SizeOverflow)?];
    for (u, v) in graph.arcs() {
        let v = v as usize;
        let seen = last.get_mut(v).ok_or(SparseError::Index {
            axis: 0,
            index: v,
            dim: n,
        })?;
        if *seen != u {
            *seen = u;
            ptr[v + 1] += 1;
        }
    }
    for i in 1..=n {
        ptr[i] = ptr[i]
            .checked_add(ptr[i - 1])
            .ok_or(SparseError::SizeOverflow)?;
    }
    let nnz = ptr[n];
    let mut columns = vec![0; nnz];
    let mut values = Vec::new();
    values.try_reserve_exact(nnz)?;
    values.resize_with(nnz, T::default);
    last.fill(u32::MAX);
    for (u, v, w) in entries {
        let v = v as usize;
        let slot = &mut ptr[v];
        if last[v] == u {
            values[*slot - 1] += w;
        } else {
            last[v] = u;
            columns[*slot] = u as usize;
            values[*slot] = w;
            *slot += 1;
        }
    }
    ptr.copy_within(..n, 1);
    ptr[0] = 0;
    CsrMatrix::from_parts([n, n], ptr, columns, values)
}

/// Borrow a square matrix as a graph, interpreting rows as sources.
/// Explicitly stored zeros are arcs. For a message matrix this reverses flow.
pub fn rows_as_graph<T>(matrix: &CsrMatrix<T>) -> Result<impl Dense + '_, SparseError> {
    let [rows, cols] = matrix.dims();
    if rows != cols {
        return Err(SparseError::Invalid("expected a square adjacency matrix"));
    }
    let count = u32::try_from(rows).map_err(|_| SparseError::SizeOverflow)?;
    let ptr = matrix.row_offsets();
    let cols = matrix.column_indices();
    Ok(indexed(count, move |u| {
        let i = u as usize;
        cols[ptr[i]..ptr[i + 1]].iter().map(|&v| v as u32)
    }))
}

#[cfg(feature = "topology")]
mod hodge;
#[cfg(feature = "topology")]
pub use hodge::{Hodge, HodgeExt, Rayleigh};
