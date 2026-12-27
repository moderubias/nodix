use nodix_core::{Betti, Dense, indexed};
use nodix_topology::{Filtration, FlagComplex, Interval, TopologyError, Triangle};

const SQUARE: [(u32, u32); 4] = [(0, 1), (1, 2), (2, 3), (3, 0)];

#[test]
fn square_is_born_then_killed_by_the_diagonal() {
    let f = Filtration::from_edges(
        5,
        [(1, 0, 1.), (3, 2, 1.), (3, 0, 2.), (1, 2, 1.), (2, 0, 4.)],
    )
    .unwrap();
    let (d, cycles) = f.persistence_with_cycles();
    assert_eq!(d, f.persistence());
    assert_eq!(d.h0().len(), 5);
    assert_eq!(
        d.h1(),
        [Interval {
            birth: 2.,
            death: Some(4.)
        }]
    );
    assert_eq!(
        d.betti_curve(),
        [
            (0., Betti { b0: 5, b1: 0 }),
            (1., Betti { b0: 2, b1: 0 }),
            (2., Betti { b0: 2, b1: 1 }),
            (4., Betti { b0: 2, b1: 0 }),
        ]
    );
    assert_eq!(d.betti_at(3.).unwrap().b1, 1);
    assert_eq!(d.betti_at(4.).unwrap().b1, 0);
    assert_eq!(d.betti_at(f64::INFINITY).unwrap(), f.complex().betti());
    assert_eq!(
        d.betti_at(f64::NEG_INFINITY).unwrap(),
        Betti { b0: 0, b1: 0 }
    );
    assert_eq!(d.betti_at(f64::NAN), Err(TopologyError::NanThreshold));
    assert_eq!(cycles[0].edges, [(0, 1), (0, 3), (1, 2), (2, 3)]);
    assert_eq!(cycles[0].birth_edge, (0, 3));
    assert!(cycles[0].killing_triangle.is_some());
    assert_eq!(d.stats().triangles, 2);
    // Both triangle representatives matter: the link of (0, 2) is disconnected.
    assert_eq!(d.stats().retained_triangles, 2);
}

#[test]
fn complete_graph_skips_redundant_triangles() {
    let n = 20;
    let c = FlagComplex::from_edges(n, (0..n).flat_map(|u| (0..u).map(move |v| (u, v)))).unwrap();
    let (betti, stats) = c.betti_with_stats();
    assert_eq!(betti, Betti { b0: 1, b1: 0 });
    assert_eq!(stats.triangles, 1140);
    assert_eq!(stats.retained_triangles, 171);
    assert_eq!(stats.additions, 0);
    let list: Vec<_> = c.triangles().collect();
    assert_eq!(list.len(), 1140);
    assert_eq!(
        list[0],
        Triangle {
            vertices: [0, 1, 2],
            edges: [0, 1, 19]
        }
    );
    for triangle in list {
        let [a, b, c0] = triangle.vertices;
        assert_eq!(
            triangle.edges.map(|i| c.edges()[i]),
            [(a, b), (a, c0), (b, c0)]
        );
    }
    assert!(
        c.filtration_by(|_, _| 1.)
            .unwrap()
            .persistence()
            .h1()
            .is_empty()
    );
}

#[test]
fn lower_star_keeps_the_older_component_and_accepts_negative_times() {
    let c = FlagComplex::from_edges(5, SQUARE).unwrap();
    let f = c.lower_star(&[-1., 5., -4., 7., 8.]).unwrap();
    let (d, cycles) = f.persistence_with_cycles();
    assert_eq!(
        d.h0(),
        [
            Interval {
                birth: -4.,
                death: None
            },
            Interval {
                birth: -1.,
                death: Some(5.)
            },
            Interval {
                birth: 8.,
                death: None
            },
        ]
    );
    assert_eq!(
        d.h1(),
        [Interval {
            birth: 7.,
            death: None
        }]
    );
    assert_eq!(cycles[0].killing_triangle, None);
    assert_eq!(cycles[0].edges, [(0, 1), (0, 3), (1, 2), (2, 3)]);
    assert_eq!(c.betti(), Betti { b0: 2, b1: 1 });
}

#[test]
fn empty_graph_ties_and_relabelled_edges() {
    let empty = FlagComplex::from_edges(0, []).unwrap();
    assert_eq!(empty.node_count(), 0);
    assert_eq!(empty.betti(), Betti { b0: 0, b1: 0 });
    assert!(
        empty
            .filtration(&[])
            .unwrap()
            .persistence()
            .betti_curve()
            .is_empty()
    );
    let isolates = FlagComplex::from_edges(4, []).unwrap();
    assert_eq!(isolates.betti(), Betti { b0: 4, b1: 0 });
    let a = FlagComplex::from_edges(4, SQUARE).unwrap();
    let b = FlagComplex::from_edges(4, SQUARE.into_iter().rev().map(|(x, y)| (y, x))).unwrap();
    assert_eq!(a.edges(), b.edges());
    assert_eq!(a.edge_id(1, 0), Some(0));
    assert_eq!(a.edge_id(123, 1), None);
    let first = a
        .filtration(&[-0., 0., 0., 0.])
        .unwrap()
        .persistence_with_cycles();
    let second = b
        .filtration_by(|_, _| 0.)
        .unwrap()
        .persistence_with_cycles();
    assert_eq!(first, second);
    assert_eq!(first.0.h0().len(), 1);
    assert_eq!(first.0.h1().len(), 1);
}

#[test]
fn reject_ambiguous_models_and_invalid_filtrations() {
    assert!(matches!(
        FlagComplex::from_edges(1, [(0, 1)]),
        Err(TopologyError::InvalidNode(_))
    ));
    assert!(matches!(
        FlagComplex::from_edges(2, [(0, 1), (1, 0)]),
        Err(TopologyError::Parallel((0, 1)))
    ));
    assert!(matches!(
        FlagComplex::from_edges(1, [(0, 0)]),
        Err(TopologyError::Loop(0))
    ));
    let asymmetric = indexed(2, |u| (u == 0).then_some(1));
    assert!(matches!(
        FlagComplex::from_symmetric(&asymmetric),
        Err(TopologyError::Asymmetric((0, 1)))
    ));
    let g = FlagComplex::from_edges(2, [(0, 1)]).unwrap();
    assert!(matches!(
        g.filtration(&[]),
        Err(TopologyError::Length { .. })
    ));
    assert!(matches!(
        g.lower_star(&[1.]),
        Err(TopologyError::Length { .. })
    ));
    assert!(matches!(
        g.lower_star(&[1., f64::NAN]),
        Err(TopologyError::VertexTime(1))
    ));
    assert!(matches!(
        g.filtration(&[f64::INFINITY]),
        Err(TopologyError::EdgeTime(_))
    ));
    assert!(matches!(
        g.filtration_with_vertices(&[1., 2.], &[1.]),
        Err(TopologyError::BeforeEndpoint(_))
    ));
}

#[test]
fn sublevel_rows_are_gather_indices_with_stable_orientation() {
    let c = FlagComplex::from_edges(6, [(0, 2), (0, 3), (1, 3), (1, 4), (2, 5), (3, 4)]).unwrap();
    let f = c.lower_star(&[3., 0., 4., 1., 1., 0.]).unwrap();
    let sub = f.sublevel(1.).unwrap();
    assert_eq!(sub.vertex_ids(), [1, 3, 4, 5]);
    assert_eq!(sub.edge_ids(), [2, 3, 5]);
    assert_eq!(sub.complex().edges(), [(0, 1), (0, 2), (1, 2)]);
    let d = f.persistence();
    for t in [f64::NEG_INFINITY, 0., 1., 2., 3., 4., f64::INFINITY] {
        assert_eq!(
            f.sublevel(t).unwrap().complex().betti(),
            d.betti_at(t).unwrap()
        );
    }
    assert!(matches!(
        f.sublevel(f64::NAN),
        Err(TopologyError::NanThreshold)
    ));
}
