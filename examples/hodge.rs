//! Track a fixed edge flow across scales with Kernix.
//! Run with cargo run --features kernix --example hodge.
use nodix::math::kernix::{gather_axis, matrix};
use nodix::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let f = Filtration::from_edges(
        4,
        [(0, 1, 1.), (1, 2, 1.), (2, 3, 1.), (3, 0, 1.), (0, 2, 3.)],
    )?;
    // Circulation 0→1→2→3→0, oriented by increasing IDs. The diagonal has zero flow.
    assert_eq!(
        f.complex().edges(),
        [(0, 1), (0, 2), (0, 3), (1, 2), (2, 3)]
    );
    let full = matrix![1f64;0.;-1.;1.;1.]?;
    let diagram = f.persistence();
    for t in [1., 3.] {
        let scale = f.sublevel(t)?;
        let flow = gather_axis(&full, 0, scale.edge_ids())?;
        let hodge = scale.complex().hodge_with_limit::<f64>(2)?;
        let q = hodge.rayleigh(&flow)?;
        let b1 = diagram.betti_at(t)?.b1;
        println!("t={t}, β₁={b1}, lower={:.3}, upper={:.3}", q.lower, q.upper);
        assert_eq!(q.lower, 0.);
        let expected = if t < 3. { 0. } else { 2. };
        assert!((q.upper - expected).abs() < 1e-12);
    }
    Ok(())
}
