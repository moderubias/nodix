#![cfg(all(feature = "memory", feature = "csr"))]
use nodix::core::{Dense, Neighbors, Weighted};
use nodix::memory::*;

fn fixture() -> (Journal<i32, u8>, [NodeId; 4], [EdgeId; 4]) {
    let mut g = Journal::new().unwrap();
    let (_, (nodes, edges)) = g
        .commit(|tx| {
            let mut add = |i| {
                tx.insert(
                    i,
                    FeatureRef {
                        key: i as u64,
                        version: 2,
                    },
                    0,
                )
            };
            let [a, b, c, d] = [add(10)?, add(20)?, add(30)?, add(40)?];
            let first = tx.connect(c, a, 1, 0.2)?;
            let second = tx.connect(a, b, 1, 0.7)?;
            let third = tx.connect(c, a, 2, 0.5)?;
            let fourth = tx.connect(b, b, 2, 0.4)?;
            Ok(([a, b, c, d], [first, second, third, fourth]))
        })
        .unwrap();
    (g, nodes, edges)
}

#[test]
fn slot_permutation_keeps_parallel_arc_lineage_and_payloads() {
    let (g, [a, b, c, d], edges) = fixture();
    let p = g.view().pack().unwrap();
    assert_eq!(p.csr().parts(), (&[0, 1, 2, 4, 4][..], &[1, 1, 0, 0][..]));
    for (i, key) in [a, b, c, d].into_iter().enumerate() {
        let row = p.row(key).unwrap();
        assert_eq!(row.index(), i as u32);
        assert_eq!(p.node_id(row).unwrap(), key);
        assert_eq!(p.vertex(row).unwrap().value, (i as i32 + 1) * 10);
        assert_eq!(p.vertex(row).unwrap().feature.key, (i as u64 + 1) * 10);
    }
    for (i, e) in edges.into_iter().enumerate() {
        let slot = p.slot(e).unwrap();
        assert_eq!(slot.index(), [2, 0, 3, 1][i]);
        assert_eq!(p.edge_id(slot).unwrap(), e);
        assert_eq!(p.link(slot).unwrap(), g.view().edge(e).unwrap());
    }
    let q = Search::new(Limits {
        nodes: 10,
        arcs: 30,
        scores: 0,
        depth: 5,
    })
    .traced();
    assert_eq!(q.bfs(g.view(), c, |_| true), q.bfs(&p, c, |_| true));
    assert_eq!(q.bfs(&p, c, |_| true).unwrap().ids(), [c, a, b]);
    assert!(matches!(
        g.view().pack_in(&[a, b, b, d]),
        Err(Error::InvalidOrder)
    ));
    assert!(matches!(
        g.view().pack_in(&[a, b, c]),
        Err(Error::InvalidOrder)
    ));
}

#[test]
fn same_size_never_authorizes_a_foreign_layout() {
    let (mut g, [a, b, c, d], edges) = fixture();
    let p = g.view().pack().unwrap();
    let old = p.row(b).unwrap();
    let old_slot = p.slot(edges[1]).unwrap();
    let again = g.view().pack().unwrap();
    let reverse = g.view().pack_in(&[d, c, b, a]).unwrap();
    assert_eq!(reverse.row(a).unwrap().index(), 3);
    let (other, _, _) = fixture();
    g.commit(|tx| tx.set_edge(edges[0], 3, 0.9)).unwrap();
    for x in [
        again,
        reverse,
        g.view().pack().unwrap(),
        other.view().pack().unwrap(),
    ] {
        assert_eq!(x.node_id(old), Err(Error::WrongLayout));
        assert_eq!(x.edge_id(old_slot), Err(Error::WrongLayout));
    }
}

#[test]
fn projection_checks_loops_duplicates_orientation_and_origin() {
    let (mut g, [a, _, c, _], e) = fixture();
    let (_, back) = g.commit(|tx| tx.connect(a, c, 4, 0.3)).unwrap();
    let p = g.view().pack().unwrap();
    assert!(matches!(
        p.project(Direction::Directed, Loops::Reject, Merge::Sum, |_| true),
        Err(Error::Loop(_))
    ));
    assert!(matches!(
        p.project(Direction::Undirected, Loops::Drop, Merge::Reject, |_| true),
        Err(Error::Parallel(_))
    ));
    let proj = p
        .project(Direction::Undirected, Loops::Drop, Merge::Max, |_| true)
        .unwrap();
    assert_eq!(proj.node_count(), 4);
    assert!(proj.neighbors(2).eq([0]));
    let group = proj.origin(e[0]).unwrap().unwrap();
    assert_eq!(group.ids(), [e[0], e[2], back]);
    assert_eq!(group.weight(), 0.5);
    assert!(proj.origin(e[3]).unwrap().is_none());
    assert_eq!(proj.origin(back).unwrap().unwrap().ids(), group.ids());
    let directed = p
        .project(Direction::Directed, Loops::Keep, Merge::Sum, |l| {
            l.kind != 4
        })
        .unwrap();
    assert_eq!(
        directed
            .weighted_arcs()
            .map(|(u, v, &w)| (u, v, w))
            .collect::<Vec<_>>(),
        [(0, 1, 0.7), (1, 1, 0.4), (2, 0, 0.7)]
    );
    assert!(directed.origin(back).unwrap().is_none());
}

#[cfg(all(feature = "petgraph", feature = "lean", feature = "topology"))]
#[test]
fn legacy_visitors_and_proofs_accept_a_reordered_snapshot() {
    use nodix::prelude::{BfsExt, PathExt};
    let (g, [a, b, c, d], _) = fixture();
    let p = g.view().pack_in(&[d, c, b, a]).unwrap();
    let start = p.row(c).unwrap().index();
    let end = p.row(b).unwrap().index();
    assert!(petgraph::algo::has_path_connecting(
        p.csr(),
        start,
        end,
        None
    ));
    assert!(!petgraph::algo::has_path_connecting(
        p.csr(),
        end,
        start,
        None
    ));
    assert_eq!(p.csr().bfs(start).unwrap(), [1, 3, 2]);
    let cert = nodix::lean::reachability(p.csr(), start).unwrap();
    assert!(cert.contains("def result : List Nat := [1, 3, 2]"));
    let clean = p
        .project(Direction::Directed, Loops::Drop, Merge::Max, |_| true)
        .unwrap();
    assert_eq!(
        clean
            .path_persistence_with_limit(12, |_, _| 1.)
            .unwrap()
            .betti_at(1.)
            .unwrap()
            .b0,
        2
    );
}
