//! Sum incoming features once, then reuse the sparse operator across batches.
use nodix::math::kernix::matrix;
use nodix::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let graph = DiGraph::from_edges(4, [(0, 2), (1, 2), (1, 2), (2, 0)])?;
    let messages = graph.message_matrix()?;
    let x = matrix![1.0f32, 2.; 3., 4.; 5., 6.; 7., 8.]?;
    let y = messages.matmul_dense(&x)?;
    assert_eq!(y.storage_slice(), &[5., 6., 0., 0., 7., 10., 0., 0.]);
    println!("{:?}", y.storage_slice());
    Ok(())
}
