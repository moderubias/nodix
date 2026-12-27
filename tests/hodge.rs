#![cfg(all(feature = "kernix", feature = "topology"))]

use nodix::math::{
    Rayleigh,
    kernix::{SparseError, Tensor, matrix},
};
use nodix::prelude::*;

#[test]
fn boundary_of_boundary_is_zero_and_face_cap_is_enforced() {
    let c = FlagComplex::from_edges(5, [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]).unwrap();
    assert!(c.hodge_with_limit::<f64>(3).is_err());
    let h = c.hodge_with_limit::<f64>(4).unwrap();
    let (b1, b2) = (h.boundary_1(), h.boundary_2());
    assert_eq!(b1.dims(), [5, 6]);
    assert_eq!(b2.dims(), [6, 4]);
    assert_eq!(b1.values().len(), 12);
    assert_eq!(b2.values().len(), 12);
    assert_eq!(b2.transpose().matmul(b1.transpose()).unwrap().nnz(), 0);
}

#[test]
fn square_circulation_is_harmonic() {
    let g = FlagComplex::from_edges(4, [(0, 1), (1, 2), (2, 3), (3, 0)]).unwrap();
    let h = g.hodge_with_limit::<f32>(0).unwrap();
    let flow = matrix![1f32; -1.; 1.; 1.].unwrap();
    assert_eq!(h.apply(&flow).unwrap().storage_slice(), &[0.; 4]);
    assert_eq!(
        h.rayleigh(&flow).unwrap(),
        Rayleigh {
            lower: 0.,
            upper: 0.
        }
    );
}

#[test]
fn triangle_distinguishes_gradient_and_circulation() {
    let g = FlagComplex::from_edges(3, [(2, 0), (1, 2), (0, 1)]).unwrap();
    let h = g.hodge::<f64>().unwrap();
    let flow = matrix![1f64,1.; -1.,2.; 1.,1.].unwrap();
    assert_eq!(
        h.lower(&flow).unwrap().storage_slice(),
        &[0., 3., 0., 6., 0., 3.]
    );
    assert_eq!(
        h.upper(&flow).unwrap().storage_slice(),
        &[3., 0., -3., 0., 3., 0.]
    );
    assert_eq!(
        h.apply(&flow).unwrap().storage_slice(),
        &[3., 3., -3., 6., 3., 3.]
    );
    let q = h.rayleigh(&flow).unwrap();
    assert!((q.lower - 2.).abs() < 1e-12 && (q.upper - 1.).abs() < 1e-12);
    for a in [1., 1e308, 1e-310] {
        let circulation = matrix![a; -a; a].unwrap();
        let q = h.rayleigh(&circulation).unwrap();
        assert_eq!(q.lower, 0.);
        assert!((q.upper - 3.).abs() < 1e-12);
    }
}

#[test]
fn empty_and_invalid_signals_are_checked() {
    let c = FlagComplex::from_edges(2, []).unwrap();
    let h = c.hodge::<f64>().unwrap();
    let empty = Tensor::<f64>::zeros([0, 2]).unwrap();
    assert!(h.apply(&empty).unwrap().storage_slice().is_empty());
    assert!(h.rayleigh(&empty).is_err());
    let c = FlagComplex::from_edges(2, [(0, 1)]).unwrap();
    let h = c.hodge::<f64>().unwrap();
    assert!(h.lower(&empty).is_err());
    assert!(h.upper(&empty).is_err());
    let nan = matrix![f64::NAN].unwrap();
    assert!(matches!(h.rayleigh(&nan), Err(SparseError::NonFinite)));
    assert!(h.rayleigh(&matrix![0f64].unwrap()).is_err());
}

#[test]
fn real_hodge_kernel_and_mod_two_homology_can_differ() {
    use nodix::math::kernix::linalg::{SymmetricEigen, eye};
    // Barycentric subdivision of the six-vertex projective plane.
    // The vertices of the order complex are nonempty faces; adjacency is
    // strict inclusion, so every clique is precisely a chain.
    let faces = [
        [0, 1, 2],
        [0, 1, 3],
        [0, 2, 4],
        [0, 3, 5],
        [0, 4, 5],
        [1, 2, 5],
        [1, 3, 4],
        [1, 4, 5],
        [2, 3, 4],
        [2, 3, 5],
    ];
    let facets = faces.map(|[a, b, c]| (1u32 << a) | (1 << b) | (1 << c));
    let cells: Vec<u32> = (1..64)
        .filter(|s| facets.iter().any(|f| f & s == *s))
        .collect();
    let mut edges = Vec::new();
    for (i, &upper) in cells.iter().enumerate() {
        for (j, &lower) in cells[..i].iter().enumerate() {
            if upper & lower == lower {
                edges.push((j as u32, i as u32));
            }
        }
    }
    let g = FlagComplex::from_edges(cells.len() as u32, edges).unwrap();
    assert_eq!(
        (g.node_count(), g.edge_count(), g.triangles().count()),
        (31, 90, 60)
    );
    assert_eq!(
        g.betti_with_h2(60).unwrap(),
        Betti2 {
            b0: 1,
            b1: 1,
            b2: 1
        }
    );
    let laplacian = g
        .hodge::<f64>()
        .unwrap()
        .apply(&eye(g.edge_count()).unwrap())
        .unwrap();
    let spectrum = SymmetricEigen::factor(&laplacian).unwrap();
    assert!(spectrum.values().storage_slice().iter().all(|&x| x > 1e-8));
}
