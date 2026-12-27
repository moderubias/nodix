use nodix_topology::{Filtration, FlagComplex, Motif};

#[test]
fn shared_edge_has_different_cycle_densities_and_persistence() {
    // Triangle and square sharing edge 0--1.
    let g = FlagComplex::from_edges(5, [(0, 1), (1, 2), (2, 3), (3, 0), (0, 4), (1, 4)]).unwrap();
    let p = g.chordless_cycles();
    assert_eq!(p.get(0, 1), p.get(1, 0));
    let shared = p.get(0, 1).unwrap();
    assert_eq!(
        (shared.triangles, shared.squares, shared.pentagons),
        (1, 1, 0)
    );
    assert_eq!(shared.density(Motif::Triangle), 0.5);
    assert_eq!(shared.density(Motif::Square), 1.);
    assert_eq!(p.features(), [5. / 12., 0.5, 0., 1., 1.5, 0.]);
    let edges: Vec<_> = p.iter().map(|(e, _)| e).collect();
    assert_eq!(edges, g.edges());
    assert_eq!(p.filtration(Motif::Triangle).extended_cycles().len(), 2);
}

#[test]
fn chords_and_dangling_edges_change_counts_and_denominators() {
    let ring = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 0)];
    let g = FlagComplex::from_edges(6, ring.into_iter().chain([(4, 5)])).unwrap();
    let p = g.chordless_cycles();
    assert_eq!(p.get(0, 1).unwrap().density(Motif::Pentagon), 0.5);
    assert_eq!(p.get(4, 5).unwrap().density(Motif::Pentagon), 0.);
    assert!(p.get(0, 5).is_none());
    let chord = FlagComplex::from_edges(5, ring.into_iter().chain([(2, 4)])).unwrap();
    let p = chord.chordless_cycles();
    assert_eq!(p.get(0, 1).unwrap().pentagons, 0);
    assert_eq!(p.get(0, 1).unwrap().squares, 1);
    assert_eq!(
        FlagComplex::from_edges(4, [])
            .unwrap()
            .chordless_cycles()
            .features(),
        [0.; 6]
    );
}

#[test]
fn induced_subsets_agree_for_every_graph_on_five_vertices() {
    let edges: Vec<_> = (0..5).flat_map(|u| (0..u).map(move |v| (v, u))).collect();
    for mask in 0..1024 {
        let c = FlagComplex::from_edges(
            5,
            edges
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &e)| e),
        )
        .unwrap();
        let stats = c.chordless_cycles();
        let mut counts = vec![[0u64; 3]; c.edge_count()];
        // Up to 5 vertices, a simple 2-regular subgraph must be a single cycle.
        for vertices in 0u32..32 {
            let k = vertices.count_ones() as usize;
            if k < 3 {
                continue;
            }
            let inside = |u: u32| vertices & (1 << u) != 0;
            let mut degrees = [0; 5];
            for &(u, v) in c.edges() {
                if inside(u) && inside(v) {
                    degrees[u as usize] += 1;
                    degrees[v as usize] += 1;
                }
            }
            if (0..5).all(|u| !inside(u) || degrees[u as usize] == 2) {
                for (i, &(u, v)) in c.edges().iter().enumerate() {
                    if inside(u) && inside(v) {
                        counts[i][k - 3] += 1;
                    }
                }
            }
        }
        for (i, &(u, v)) in c.edges().iter().enumerate() {
            let stats = &stats.edges()[i];
            assert_eq!(counts[i], [stats.triangles, stats.squares, stats.pentagons]);
            // Independent enumeration of all eligible pentagon flanks.
            let has = |x, y| c.edge_id(x, y).is_some();
            let degree = |x| (0..5).filter(|&y| has(x, y)).count();
            let mut denom = 0;
            for a in 0..5 {
                for b in 0..5 {
                    if a != v
                        && b != u
                        && has(u, a)
                        && has(v, b)
                        && !has(v, a)
                        && !has(u, b)
                        && !has(a, b)
                    {
                        denom += (degree(a) - 1) * (degree(b) - 1);
                    }
                }
            }
            let expected = counts[i][2] as f64 / denom.max(1) as f64;
            assert_eq!(stats.density(Motif::Pentagon), expected);
        }
    }
}

#[test]
fn extended_pairs_do_not_fill_triangles_or_mix_components() {
    let f = Filtration::from_edges(
        8,
        [
            (0, 1, 0.),
            (1, 2, 2.),
            (2, 0, 4.),
            (3, 4, 3.),
            (4, 5, 4.),
            (5, 3, 7.),
            (6, 7, 100.),
        ],
    )
    .unwrap();
    assert!(f.persistence().h1().is_empty());
    let pairs = f.extended_cycles();
    assert_eq!(
        pairs.iter().map(|p| (p.birth, p.death)).collect::<Vec<_>>(),
        [(7., 3.), (4., 0.)]
    );
    assert_eq!(pairs[0].birth_edge, (3, 5));
    assert_eq!(pairs[0].death_edge, (3, 4));
    assert_eq!(f.total_extended_h1(), 8.);
}

#[test]
fn one_huge_common_offset_does_not_destroy_short_bars() {
    let x = 1e15;
    let f =
        Filtration::from_edges(4, [(0, 1, x), (1, 2, x + 0.125), (2, 3, x), (3, 0, x)]).unwrap();
    assert_eq!(f.total_extended_h1(), 0.125);
    let g = f.complex().filtration_by(|_, _| 1.).unwrap();
    assert_eq!(g.total_extended_h1(), 0.);
    assert!(g.extended_cycles().is_empty());
}
