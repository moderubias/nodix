#![cfg(all(feature = "kernix", feature = "csr"))]

use nodix::math::kernix::{CsrMatrix, matrix};
use nodix::prelude::*;

#[test]
fn asymmetric_messages_sum_parallel_edges_and_keep_isolates() {
    let g = DiGraph::from_edges(4, [(1, 2), (0, 2), (1, 2), (2, 0)]).unwrap();
    let m = g.message_matrix().unwrap();
    let x = matrix![1.0f32, 2.; 3., 4.; 5., 6.; 7., 8.].unwrap();
    assert_eq!(
        m.matmul_dense(&x).unwrap().storage_slice(),
        &[5., 6., 0., 0., 7., 10., 0., 0.]
    );
    let reversed = rows_as_graph(&m).unwrap();
    assert!(reversed.arcs().eq([(0, 2), (2, 0), (2, 1)]));
    let rect = CsrMatrix::<f32>::from_triplets([1, 2], vec![]).unwrap();
    assert!(rows_as_graph(&rect).is_err());
}

#[test]
fn weighted_assembly_matches_kernix_triplets() {
    let mut builder = DiGraph::builder();
    for u in 0..8 {
        builder.add_node(u);
    }
    for i in 0..120 {
        builder.add_edge(i % 7, (i * 3 + i / 7) % 6, i as f64 - 70.);
    }
    let g = builder.build().unwrap();
    let weights = g
        .weighted_arcs()
        .map(|(u, v, &w)| (v as usize, u as usize, w))
        .collect();
    let reference = CsrMatrix::from_triplets([8, 8], weights).unwrap();
    assert_eq!(
        g.weighted_message_matrix().unwrap().into_parts(),
        reference.into_parts()
    );
}

#[test]
fn loop_semantics_and_boundary_conditions() {
    let empty = DiGraph::from_edges(0, []).unwrap();
    assert_eq!(empty.message_matrix().unwrap().dims(), [0, 0]);
    let loop_graph = Graph::from_edges(1, [(0, 0)]).unwrap();
    let matrix = loop_graph.message_matrix_by(|_, _| 3.0f64).unwrap();
    assert_eq!(matrix.values(), &[6.0]);
    assert!(indexed(1, |_| [1]).message_matrix().is_err());
}
