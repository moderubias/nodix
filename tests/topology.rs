#![cfg(all(feature = "csr", feature = "topology"))]

use nodix::prelude::*;

#[test]
fn graph_and_flag_complex_have_distinct_topologies() {
    let g = Graph::from_edges(4, [(1, 0), (1, 2), (0, 2)]).unwrap();
    #[cfg(feature = "algo")]
    assert_eq!(g.betti().unwrap(), Betti { b0: 2, b1: 1 });
    let complex = g.flag_complex().unwrap();
    assert_eq!(complex.betti(), Betti { b0: 2, b1: 0 });
    assert_eq!(complex.edges(), [(0, 1), (0, 2), (1, 2)]);
    let subgraph = g.filter_edges(|u, v| u.min(v) != 0);
    assert_eq!(
        FlagComplex::from_symmetric(&subgraph).unwrap().edges(),
        [(1, 2)]
    );
    let broken = g.filter_edges(|u, v| u < v);
    assert!(matches!(
        FlagComplex::from_symmetric(&broken),
        Err(TopologyError::Asymmetric(_))
    ));
}

#[test]
fn stable_numeric_weight_mapping_and_snapshot() {
    let mut b = Graph::builder();
    for x in ["v0", "v1", "v2", "v3"] {
        b.add_node(x);
    }
    let diag = b.add_edge(2, 0, 4f32);
    b.add_edge(0, 1, 1.);
    b.add_edge(1, 2, 1.);
    b.add_edge(3, 0, 1.);
    b.add_edge(3, 2, 1.);
    let mut g = b.build().unwrap();
    let f = g.weighted_filtration().unwrap();
    assert_eq!(f.edge_times(), [1., 4., 1., 1., 1.]);
    g.weights_mut()[diag] = 1.;
    assert_eq!(f.persistence().h1()[0].death, Some(4.));
    assert!(
        g.weighted_filtration()
            .unwrap()
            .persistence()
            .h1()
            .is_empty()
    );
}

#[test]
fn multigraph_requires_explicit_simplification() {
    assert!(matches!(
        Graph::from_edges(1, [(0, 0)]).unwrap().flag_complex(),
        Err(TopologyError::Loop(0))
    ));
    let g = Graph::from_edges(2, [(0, 1), (1, 0)]).unwrap();
    assert!(matches!(
        g.flag_complex(),
        Err(TopologyError::Parallel((0, 1)))
    ));
    #[cfg(feature = "algo")]
    assert_eq!(g.betti().unwrap().b1, 1);
}

#[test]
fn directed_shortcut_kills_cycle_with_its_own_time() {
    let mut b = DiGraph::builder();
    for v in 0..3 {
        b.add_node(v);
    }
    b.add_edge(0, 1, 1.);
    b.add_edge(1, 2, 1.);
    b.add_edge(2, 0, 1.);
    b.add_edge(0, 2, 3.);
    let d = b.build().unwrap().weighted_path_persistence().unwrap();
    assert_eq!(
        d.h1(),
        [nodix::topology::Interval {
            birth: 1.,
            death: Some(3.)
        }]
    );
}
