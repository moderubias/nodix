use nodix_topology::{Betti2, Filtration, FlagComplex, Interval, TopologyError};

fn partite(n: u32, parts: u32) -> Vec<(u32, u32)> {
    (0..n)
        .flat_map(|u| {
            (0..u)
                .filter(move |&v| u % parts != v % parts)
                .map(move |v| (v, u))
        })
        .collect()
}

#[test]
fn octahedral_sphere_and_its_filling() {
    let c = FlagComplex::from_edges(6, partite(6, 3)).unwrap();
    assert_eq!(
        c.betti_with_h2(8).unwrap(),
        Betti2 {
            b0: 1,
            b1: 0,
            b2: 1
        }
    );
    let f = Filtration::from_edges(
        6,
        c.edges()
            .iter()
            .map(|&(u, v)| (u, v, 1.))
            .chain([(0, 3, 7.)]),
    )
    .unwrap();
    let d = f.persistence_with_h2(16).unwrap();
    assert_eq!(
        d.h2(),
        [Interval {
            birth: 1.,
            death: Some(7.)
        }]
    );
    assert_eq!(d.betti_at(1.).unwrap().b2, 1);
    assert_eq!(d.betti_at(7.).unwrap().b2, 0);
    assert_eq!(
        d.betti_curve(),
        [
            (
                0.,
                Betti2 {
                    b0: 6,
                    b1: 0,
                    b2: 0
                }
            ),
            (
                1.,
                Betti2 {
                    b0: 1,
                    b1: 0,
                    b2: 1
                }
            ),
            (
                7.,
                Betti2 {
                    b0: 1,
                    b1: 0,
                    b2: 0
                }
            ),
        ]
    );
    assert_eq!(d.tetrahedra(), 4);
    assert_eq!(d.lower().stats().triangles, 12);
    assert_eq!(
        f.persistence_with_h2(15),
        Err(TopologyError::SimplexLimit(15))
    );
}

#[test]
fn complete_flag_complex_has_no_voids_even_when_many_triangles_are_skipped() {
    let c = FlagComplex::from_edges(10, partite(10, 10)).unwrap();
    let f = c.filtration_by(|_, _| 0.).unwrap();
    let d = f.persistence_with_h2(usize::MAX).unwrap();
    assert_eq!(d.tetrahedra(), 210);
    assert_eq!(d.retained_tetrahedra(), 84);
    assert_eq!(d.lower().stats().triangles, 120);
    assert!(d.h2().is_empty());
    assert_eq!(
        f.persistence_with_h2(119),
        Err(TopologyError::SimplexLimit(119))
    );
    assert_eq!(
        f.persistence_with_h2(329),
        Err(TopologyError::SimplexLimit(329))
    );
    assert!(f.persistence_with_h2(330).is_ok());
}

#[test]
fn turan_family_matches_expected_ranks() {
    for size in 1..=7 {
        let c = FlagComplex::from_edges(size * 3, partite(size * 3, 3)).unwrap();
        let b = c.betti_with_h2(1000).unwrap();
        assert_eq!(
            b,
            Betti2 {
                b0: 1,
                b1: 0,
                b2: ((size - 1) as usize).pow(3)
            }
        );
        let c = FlagComplex::from_edges(size * 2, partite(size * 2, 2)).unwrap();
        let b = c.betti_with_h2(0).unwrap();
        assert_eq!(
            b,
            Betti2 {
                b0: 1,
                b1: ((size - 1) as usize).pow(2),
                b2: 0
            }
        );
    }
}

#[test]
fn suspended_rings_cross_machine_word_and_sparse_link_boundaries() {
    // The suspension of a polygon is a sphere. Joining its two apices fills
    // the sphere, irrespective of how the local adjacency set is represented.
    for n in [7, 63, 64, 65, 66, 130, 513] {
        let edges = (0..n)
            .flat_map(|i| [(0, i + 2, 1.), (1, i + 2, 1.), (i + 2, (i + 1) % n + 2, 1.)])
            .chain([(0, 1, 3.)]);
        let f = Filtration::from_edges(n + 2, edges).unwrap();
        let d = f.persistence_with_h2(4 * n as usize).unwrap();
        assert_eq!(
            d.h2(),
            [Interval {
                birth: 1.,
                death: Some(3.)
            }]
        );
        assert_eq!(d.tetrahedra(), n as usize);
    }
}
