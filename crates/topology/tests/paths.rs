use nodix_core::indexed;
use nodix_topology::{FlagComplex, Interval, PathExt, TopologyError};

fn insert(pivots: &mut [u128], mut bits: u128) -> Option<usize> {
    while bits != 0 {
        let i = bits.ilog2() as usize;
        if pivots[i] == 0 {
            pivots[i] = bits;
            return Some(i);
        }
        bits ^= pivots[i];
    }
    None
}

// Build every possible regular boundary from its definition. A non-allowed
// shortcut must cancel between two paths with the same endpoints.
fn direct<const N: usize>(mut arcs: Vec<(usize, usize, u32)>) -> Vec<Interval> {
    arcs.sort_unstable_by_key(|&(u, v, t)| (t, v, u));
    let mut id = [[0u128; N]; N];
    let mut alive = vec![None; arcs.len()];
    let mut vertices = [0u128; N];
    for (i, &(u, v, t)) in arcs.iter().enumerate() {
        id[u][v] = 1 << i;
        if insert(&mut vertices, (1 << u) | (1 << v)).is_none() {
            alive[i] = Some(Interval {
                birth: t as f64,
                death: None,
            });
        }
    }
    let mut faces = Vec::new();
    for a in 0..N {
        for b in 0..N {
            for c in 0..N {
                if id[a][b] == 0 || id[b][c] == 0 {
                    continue;
                }
                let path = id[a][b] ^ id[b][c];
                if a == c || id[a][c] != 0 {
                    faces.push(path ^ id[a][c]);
                }
                for (d, row) in id.iter().enumerate() {
                    if a != c && b != d && id[a][d] != 0 && row[c] != 0 {
                        faces.push(path ^ id[a][d] ^ row[c]);
                    }
                }
            }
        }
    }
    faces.sort_unstable();
    let mut edges = vec![0u128; arcs.len()];
    for col in faces {
        if let Some(i) = insert(&mut edges, col) {
            alive[i].as_mut().unwrap().death = Some(arcs[col.ilog2() as usize].2 as f64);
        }
    }
    let mut bars: Vec<_> = alive
        .into_iter()
        .flatten()
        .filter(|x| x.death != Some(x.birth))
        .collect();
    let key = |i: &Interval| (i.birth, i.death.unwrap_or(f64::INFINITY));
    bars.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
    bars
}

#[test]
fn all_4096_four_vertex_digraphs_match_the_uncompressed_boundaries() {
    let pairs: Vec<_> = (0..4)
        .flat_map(|u| (0..4).filter(move |&v| u != v).map(move |v| (u, v)))
        .collect();
    for mask in 0u32..4096 {
        let mut rows = vec![Vec::new(); 4];
        let time = |u, v| (mask + 5 * u + 7 * v) % 4;
        let mut arcs = Vec::new();
        for (i, &(u, v)) in pairs.iter().enumerate() {
            if mask & (1 << i) != 0 {
                rows[u as usize].push(v);
                arcs.push((u as usize, v as usize, time(u, v)));
            }
        }
        let g = indexed(4, |u| rows[u as usize].iter().copied());
        let d = g.path_persistence_by(|u, v| time(u, v) as f64).unwrap();
        assert_eq!(d.h1(), direct::<4>(arcs), "digraph mask {mask}");
    }
}

#[test]
fn reciprocal_arcs_and_transitive_triangles_are_boundaries() {
    let pair = indexed(2, |v| [1 - v]);
    assert_eq!(pair.path_betti().unwrap().b1, 0);
    let loop_graph = indexed(3, |u| [(u + 1) % 3]);
    assert_eq!(loop_graph.path_betti().unwrap().b1, 1);
    let transitive = indexed(3, |u| u + 1..3);
    assert_eq!(transitive.path_betti().unwrap().b1, 0);
    let diamond = indexed(4, |u| match u {
        0 => 1..3,
        1 | 2 => 3..4,
        _ => 4..4,
    });
    assert_eq!(diamond.path_betti().unwrap().b1, 0);
    assert_eq!(indexed(4, |u| [(u + 1) % 4]).path_betti().unwrap().b1, 1);
    assert!(matches!(
        indexed(1, |_| [0]).path_betti(),
        Err(TopologyError::Loop(0))
    ));
    assert!(matches!(
        indexed(2, |u| [1 - u; 2]).path_betti(),
        Err(TopologyError::ParallelArc(0, 1))
    ));
}

#[test]
fn triangle_square_and_pentagon_have_distinct_interpretations() {
    let square = FlagComplex::from_edges(4, [(0, 1), (1, 2), (2, 3), (3, 0)]).unwrap();
    assert_eq!(square.betti().b1, 1);
    assert_eq!(square.discrete_betti().b1, 0);
    let g = FlagComplex::from_edges(5, [(0, 1), (1, 2), (2, 3), (3, 4), (4, 0), (0, 2)]).unwrap();
    let f = g
        .filtration_by(|u, v| if (u, v) == (0, 2) { 4. } else { 1. })
        .unwrap();
    assert_eq!(
        f.persistence().h1(),
        [Interval {
            birth: 1.,
            death: None
        }]
    );
    assert_eq!(
        f.discrete_persistence().h1(),
        [Interval {
            birth: 1.,
            death: Some(4.)
        }]
    );
}

#[test]
fn symmetric_regular_paths_agree_with_discrete_graphs() {
    let pairs: Vec<_> = (0..5).flat_map(|u| (0..u).map(move |v| (u, v))).collect();
    for mask in 0u32..1024 {
        let c = FlagComplex::from_edges(
            5,
            pairs
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &e)| e),
        )
        .unwrap();
        let weight = |u: u32, v: u32| ((u.max(v) * 7 + u.min(v) * 9 + mask) % 5) as f64;
        let simple = c.filtration_by(weight).unwrap().discrete_persistence();
        let directed = c.path_persistence_by(weight).unwrap();
        assert_eq!(simple.h0(), directed.h0());
        assert_eq!(simple.h1(), directed.h1());
    }
}

#[test]
fn high_degree_star_does_not_materialize_all_leaf_pairs() {
    let c = FlagComplex::from_edges(20_001, (1..=20_000).map(|v| (0, v))).unwrap();
    assert_eq!(c.discrete_betti().b1, 0);
    assert_eq!(c.path_betti().unwrap().b1, 0);
}

#[test]
fn budgets_include_indirect_pairs_and_errors_precede_user_callbacks() {
    let diamond = indexed(4, |u| match u {
        0 => 1..3,
        1 | 2 => 3..4,
        _ => 4..4,
    });
    assert_eq!(
        diamond.path_persistence_with_limit(4, |_, _| 1.),
        Err(TopologyError::EndpointLimit(4))
    );
    let diagram = diamond.path_persistence_with_limit(5, |_, _| 1.).unwrap();
    assert_eq!(diagram.stats().endpoint_pairs, 5);
    assert_eq!(diagram, diamond.path_persistence_by(|_, _| 1.).unwrap());
    let invalid = indexed(1, |_| [1]);
    assert!(matches!(
        invalid.path_persistence_by(|_, _| panic!("invalid vertex")),
        Err(TopologyError::InvalidNode(_))
    ));
    let square = FlagComplex::from_edges(4, [(0, 1), (1, 2), (2, 3), (3, 0)]).unwrap();
    let f = square.filtration_by(|_, _| 0.).unwrap();
    assert_eq!(
        f.discrete_persistence_with_limit(4),
        Err(TopologyError::EndpointLimit(4))
    );
    assert_eq!(
        f.discrete_persistence_with_limit(6).unwrap(),
        f.discrete_persistence()
    );
}

#[test]
fn random_directed_graphs_across_multiple_support_words() {
    let mut state = 0x9fe5_1447u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state >> 8
    };
    for trial in 0..150 {
        let mut rows = vec![Vec::new(); 11];
        let mut weights = [[0u32; 11]; 11];
        let mut arcs = Vec::new();
        for (u, row) in rows.iter_mut().enumerate() {
            for (v, w) in weights[u].iter_mut().enumerate() {
                if u != v && next() % 100 < 30 + trial % 71 {
                    row.push(v as u32);
                    *w = next() % 13;
                    arcs.push((u, v, *w));
                }
            }
        }
        let g = indexed(11, |u| rows[u as usize].iter().copied());
        let d = g
            .path_persistence_by(|u, v| weights[u as usize][v as usize] as f64)
            .unwrap();
        assert_eq!(d.h1(), direct::<11>(arcs), "trial {trial}");
    }
}
