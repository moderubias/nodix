//! The same network supports different models. Run with cargo run --example topology.
use nodix::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let square = Graph::from_edges(4, [(0, 1), (1, 2), (2, 3), (3, 0)])?;
    let flag = square.flag_complex()?;
    println!(
        "Square: graph β₁={}, flag β₁={}, discrete β₁={}",
        square.betti()?.b1,
        flag.betti().b1,
        flag.discrete_betti().b1
    );

    // The diagonal closes two triangles at t = 3.
    let f = Filtration::from_edges(
        4,
        [(0, 1, 1.), (1, 2, 1.), (2, 3, 1.), (3, 0, 1.), (0, 2, 3.)],
    )?;
    let (d, cycles) = f.persistence_with_cycles();
    assert_eq!(d.betti_at(1.)?.b1, 1);
    assert_eq!(d.betti_at(3.)?.b1, 0);
    println!("H₁: {:?}, representative {:?}", d.h1(), cycles[0].edges);

    // An octahedron is a complete tripartite graph on three pairs.
    // The late edge (0,1) fills its spherical surface.
    let octahedron = (0..6).flat_map(|u| {
        (0..u)
            .filter(move |v| v / 2 != u / 2)
            .map(move |v| (u, v, 1.))
    });
    let filled = Filtration::from_edges(6, octahedron.chain([(0, 1, 5.)]))?;
    let cavities = filled.persistence_with_h2(16)?;
    assert_eq!(cavities.betti_at(1.)?.b2, 1);
    assert_eq!(cavities.betti_at(5.)?.b2, 0);
    println!("H₂: {:?}", cavities.h2());

    // Motif features are defined on the 1-skeleton.
    let house = FlagComplex::from_edges(5, [(0, 1), (1, 2), (2, 3), (3, 0), (0, 4), (1, 4)])?;
    println!(
        "C₃,C₄,C₅ and extended totals: {:?}",
        house.chordless_cycles().features()
    );

    let directed = DiGraph::from_edges(3, [(0, 1), (1, 2), (2, 0)])?;
    let transitive = DiGraph::from_edges(3, [(0, 1), (1, 2), (0, 2)])?;
    assert_eq!(directed.path_betti()?.b1, 1);
    assert_eq!(transitive.path_betti()?.b1, 0);
    Ok(())
}
