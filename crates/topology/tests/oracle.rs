//! Independent, deliberately small reference. Enumerates every vertex triple,
//! builds complete boundary matrices as u128 masks and reduces them directly.
//! No shared union-find, triangle iterator, edge order or sparse elimination.
use nodix_core::Dense;
use nodix_topology::{Filtration, FlagComplex, Interval};

fn reduce(basis: &mut [u128], mut col: u128) -> Option<usize> {
    while col != 0 {
        let p = col.ilog2() as usize;
        if basis[p] == 0 {
            basis[p] = col;
            return Some(p);
        }
        col ^= basis[p];
    }
    None
}

fn sort(bars: &mut [Interval]) {
    bars.sort_by(|a, b| {
        let key = |x: &Interval| (x.birth, x.death.unwrap_or(f64::INFINITY));
        key(a).partial_cmp(&key(b)).unwrap()
    });
}

fn check(f: &Filtration) {
    let c = f.complex();
    let n = c.node_count() as usize;
    let m = c.edge_count();
    assert!(m <= 128 && n <= 128);
    let mut vertices: Vec<_> = (0..n).collect();
    vertices.sort_by(|&a, &b| {
        f.vertex_times()[a]
            .partial_cmp(&f.vertex_times()[b])
            .unwrap()
    });
    let mut position = vec![0; n];
    for (i, &v) in vertices.iter().enumerate() {
        position[v] = i;
    }
    let mut rows: Vec<_> = c
        .edges()
        .iter()
        .copied()
        .zip(f.edge_times().iter().copied())
        .collect();
    // Use the opposite lexicographic tie-break from the production algorithm.
    rows.reverse();
    rows.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let mut bits = vec![vec![0u128; n]; n];
    let mut h0: Vec<_> = vertices
        .iter()
        .map(|&u| Interval {
            birth: f.vertex_times()[u],
            death: None,
        })
        .collect();
    let mut h1 = vec![None; m];
    let mut d1 = vec![0; n];
    for (i, &((a, b), time)) in rows.iter().enumerate() {
        let (a, b) = (a as usize, b as usize);
        bits[a][b] = 1u128 << i;
        let edge = (1 << position[a]) | (1 << position[b]);
        if let Some(p) = reduce(&mut d1, edge) {
            h0[p].death = Some(time);
        } else {
            h1[i] = Some(Interval {
                birth: time,
                death: None,
            });
        }
    }
    let mut faces = Vec::new();
    for a in 0..n {
        for b in a + 1..n {
            for z in b + 1..n {
                let t = bits[a][b] | bits[b][z] | bits[a][z];
                if t.count_ones() == 3 {
                    faces.push(t);
                }
            }
        }
    }
    faces.sort_unstable();
    let mut d2 = vec![0; m];
    let face_time = |i: usize| rows[faces[i].ilog2() as usize].1;
    let mut h2 = vec![None; faces.len()];
    for (i, &face) in faces.iter().enumerate() {
        if let Some(p) = reduce(&mut d2, face) {
            h1[p].as_mut().unwrap().death = Some(face_time(i));
        } else {
            h2[i] = Some(Interval {
                birth: face_time(i),
                death: None,
            });
        }
    }
    if faces.len() <= 128 {
        let mut volumes = Vec::new();
        for a in 0..n {
            for b in a + 1..n {
                for c in b + 1..n {
                    for d in c + 1..n {
                        let volume = bits[a][b]
                            | bits[a][c]
                            | bits[a][d]
                            | bits[b][c]
                            | bits[b][d]
                            | bits[c][d];
                        if volume.count_ones() != 6 {
                            continue;
                        }
                        let mut boundary = 0u128;
                        for (i, &tri) in faces.iter().enumerate() {
                            if volume & tri == tri {
                                boundary |= 1 << i;
                            }
                        }
                        assert_eq!(boundary.count_ones(), 4);
                        volumes.push(boundary);
                    }
                }
            }
        }
        volumes.sort_unstable();
        let mut d3 = vec![0; faces.len()];
        for &tetra in &volumes {
            if let Some(p) = reduce(&mut d3, tetra) {
                h2[p].as_mut().unwrap().death = Some(face_time(tetra.ilog2() as usize));
            }
        }
        let mut h2: Vec<_> = h2
            .into_iter()
            .flatten()
            .filter(|bar| bar.death != Some(bar.birth))
            .collect();
        sort(&mut h2);
        let full = f.persistence_with_h2(faces.len() + volumes.len()).unwrap();
        assert_eq!(full.h2(), h2);
        assert_eq!(full.tetrahedra(), volumes.len());
    }
    let pivot_intervals = h1.clone();
    let positive = |bar: &Interval| bar.death != Some(bar.birth);
    h0.retain(positive);
    let mut h1: Vec<_> = h1.into_iter().flatten().filter(positive).collect();
    sort(&mut h0);
    sort(&mut h1);
    let (d, cycles) = f.persistence_with_cycles();
    let extended = f.extended_cycles();
    let total: f64 = extended.iter().map(|p| p.birth - p.death).sum();
    assert_eq!(total, f.total_extended_h1());
    assert_eq!(f.persistence(), d);
    assert_eq!(d.h0(), h0, "{rows:?}");
    assert_eq!(d.h1(), h1, "{rows:?}");
    assert_eq!(d.stats().triangles as usize, faces.len());
    assert_eq!(d.betti_at(f64::INFINITY).unwrap(), c.betti());
    assert_eq!(cycles.len(), h1.len());
    for (bar, cycle) in h1.iter().zip(cycles) {
        assert_eq!(*bar, cycle.interval);
        assert!(cycle.edges.contains(&cycle.birth_edge));
        let mut boundary = 0u128;
        let mut support = 0u128;
        for (u, v) in cycle.edges {
            boundary ^= (1 << u) | (1 << v);
            let bit = bits[u as usize][v as usize];
            assert_ne!(bit, 0);
            assert_eq!(support & bit, 0);
            support |= bit;
        }
        assert_eq!(boundary, 0, "representative must be a cycle");
        assert_eq!(rows[support.ilog2() as usize].1, bar.birth);
        // Follow the witness through a full (unpruned) reduction. The last
        // required face must enter at exactly the asserted death time.
        let mut dies = Some(f64::NEG_INFINITY);
        while support != 0 {
            let p = support.ilog2() as usize;
            if d2[p] == 0 {
                dies = None;
                break;
            }
            let t = pivot_intervals[p].unwrap().death.unwrap();
            dies = dies.map(|x| x.max(t));
            support ^= d2[p];
        }
        assert_eq!(bar.death, dies);
        assert_eq!(cycle.killing_triangle.is_some(), bar.death.is_some());
    }
}

#[test]
fn all_labelled_graphs_on_six_vertices() {
    let edges: Vec<_> = (0..6).flat_map(|u| (0..u).map(move |v| (v, u))).collect();
    for mask in 0..(1 << edges.len()) {
        let graph = FlagComplex::from_edges(
            6,
            edges
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &e)| e),
        )
        .unwrap();
        check(
            &graph
                .filtration_by(|u, v| ((7 * u + 11 * v + mask) % 5) as f64)
                .unwrap(),
        );
        if mask < 1024 {
            check(&graph.lower_star(&[2., -3., -4., 5., 1., 0.]).unwrap());
        }
    }
}

#[test]
fn dense_sparse_and_tied_filtrations() {
    let mut state = 0x7780_87a3u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for trial in 0..320 {
        let n = 6 + next() % 11;
        let mut edges = Vec::new();
        for u in 0..n {
            for v in 0..u {
                if next() % 100 < trial % 101 {
                    edges.push((u, v, (next() % (1 + trial)) as f64));
                }
            }
        }
        check(&Filtration::from_edges(n, edges).unwrap());
    }
}
