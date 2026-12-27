#![cfg(all(feature = "csr", feature = "algo"))]

use nodix::prelude::*;

#[test]
fn empty_graph_and_invalid_inputs() {
    let empty = Graph::from_edges(0, []).unwrap();
    assert_eq!(empty.parts(), (&[0][..], &[][..]));
    assert_eq!(empty.betti().unwrap(), Betti { b0: 0, b1: 0 });
    assert!(empty.bfs(0).is_err());
    assert_eq!(
        DiGraph::from_edges(3, [(3, 0)]).unwrap_err(),
        InvalidNode { node: 3, count: 3 }
    );
    assert!(Graph::from_edges(2, [(0, 2)]).is_err());
    assert!(DiGraph::from_edges(2, [(1, 0), (0, 2)]).is_err());
    assert_eq!(
        indexed(1, |_| [1]).bfs(0).unwrap_err(),
        InvalidNode { node: 1, count: 1 }
    );
    assert!(CsrView::new(&[], &[]).is_err());
    assert!(CsrView::new(&[1, 1], &[0]).is_err());
    assert!(CsrView::new(&[0, 2, 1], &[0]).is_err());
    assert!(CsrView::new(&[0, 0], &[0]).is_err());
    assert!(CsrView::new(&[0, 1], &[1]).is_err());
    assert_eq!(CsrView::new(&[0], &[]).unwrap().node_count(), 0);
}

#[test]
fn directed_rows_keep_input_order_isolates_and_parallel_arcs() {
    let edges = [(2, 1), (0, 3), (2, 1), (0, 0), (2, 0)];
    let (graph, ids) = DiGraph::from_edges_indexed(5, edges).unwrap();
    assert_eq!(ids, [1, 3, 0, 2, 4]);
    assert!(graph.arcs().eq(ids.iter().map(|&i| edges[i])));
    assert_eq!(graph.row(2), [1, 1, 0]);
    assert_eq!(graph.row(4), []);
    let (p, t) = graph.parts();
    let borrowed = CsrView::new(p, t).unwrap();
    assert_eq!(borrowed.bfs(2).unwrap(), [2, 1, 0, 3]);
    assert_eq!(
        borrowed.filter_edges(|u, _| u != 0).bfs(2).unwrap(),
        [2, 1, 0]
    );
}

#[test]
fn stable_attributes_for_loops_and_parallel_edges() {
    struct Label(&'static str);
    let mut b = Graph::builder();
    let x = b.add_node(Label("x"));
    let y = b.add_node(Label("y"));
    let l = b.add_edge(y, y, 4);
    let xy = b.add_edge(x, y, 2);
    b.add_edge(y, x, 3);
    let mut g = b.build().unwrap();
    assert_eq!(g.node_data()[x as usize].0, "x");
    g.weights_mut()[xy] = 9;
    assert!(g.outgoing(y).map(|a| a.id).eq([l, l, xy, 2]));
    assert!(g.weighted_arcs().map(|(_, _, &w)| w).eq([9, 3, 4, 4, 9, 3]));
    assert_eq!(g.betti().unwrap(), Betti { b0: 1, b1: 2 });
}

#[test]
fn triangle_is_a_cycle_and_an_isolate_is_a_component() {
    let g = Graph::from_edges(4, [(0, 1), (1, 2), (2, 0)]).unwrap();
    assert_eq!(g.betti().unwrap(), Betti { b0: 2, b1: 1 });
    assert_eq!(g.bfs(3).unwrap(), [3]);
    assert_eq!(g.edge_count(), 3);
    assert_eq!(g.arcs().count(), 6);
}

#[test]
fn workspace_reuse_on_different_graphs() {
    let mut scratch = Bfs::default();
    let full = indexed(12, |_| 0..12);
    assert_eq!(scratch.run(&full, 8).unwrap().len(), 12);
    assert!(scratch.run(&full, 12).is_err());
    let isolated = indexed(2, |_| []);
    assert_eq!(scratch.run(&isolated, 1).unwrap(), [1]);
    assert_eq!(scratch.run(&full, 0).unwrap(), (0..12).collect::<Vec<_>>());
}

#[test]
fn arbitrary_handles_and_lazy_filtering() {
    struct NameGraph;
    impl Neighbors for NameGraph {
        type Node = &'static str;
        fn neighbors(&self, u: Self::Node) -> impl Iterator<Item = Self::Node> {
            if u == "a" { ["b", "c"] } else { ["a", "c"] }.into_iter()
        }
    }
    assert!(
        NameGraph
            .filter_edges(|_, v| v != "b")
            .walk_bfs("a")
            .eq(["a", "c"])
    );
}

#[test]
fn every_three_node_digraph_matches_petgraph_and_both_build_paths() {
    for mask in 0..512 {
        let edges: Vec<_> = (0..9)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (i / 3, i % 3))
            .collect();
        let sorted = DiGraph::from_edges(3, &edges).unwrap();
        let (general, _) = DiGraph::from_edges_indexed(3, &edges).unwrap();
        assert_eq!(sorted.parts(), general.parts());
        let mut reference = petgraph::csr::Csr::<(), ()>::with_nodes(3);
        for &(u, v) in &edges {
            reference.add_edge(u, v, ());
        }
        for start in 0..3 {
            let mut bfs = petgraph::visit::Bfs::new(&reference, start);
            let expected = std::iter::from_fn(|| bfs.next(&reference));
            assert!(sorted.bfs(start).unwrap().into_iter().eq(expected));
        }
    }
}

#[cfg(feature = "petgraph")]
#[test]
fn petgraph_holes_remain_valid() {
    let mut g = petgraph::stable_graph::StableDiGraph::<(), ()>::new();
    let a = g.add_node(());
    let b = g.add_node(());
    let c = g.add_node(());
    g.remove_node(b);
    g.add_edge(a, c, ());
    assert!(Pet(&g).walk_bfs(a).eq([a, c]));
    let snapshot = Pet(&g).compact().unwrap();
    g.remove_node(c);
    assert_eq!(snapshot.keys(), [a, c]);
    assert_eq!(snapshot.id(c), Some(1));
    assert_eq!(snapshot.id(b), None);
    assert_eq!(snapshot.bfs(0).unwrap(), [0, 1]);
}

#[cfg(feature = "petgraph")]
#[test]
fn petgraph_can_traverse_nodix_storage() {
    use petgraph::algo::has_path_connecting;
    let g = DiGraph::from_edges(3, [(2, 1), (1, 0)]).unwrap();
    assert!(has_path_connecting(&g, 2, 0, None));
    assert!(!has_path_connecting(&g, 0, 2, None));
}

#[test]
fn compact_handles_names_isolates_and_invalid_key_lists() {
    struct Named;
    impl Neighbors for Named {
        type Node = &'static str;
        fn neighbors(&self, u: Self::Node) -> impl Iterator<Item = Self::Node> {
            let row: &[Self::Node] = match u {
                "a" => &["b", "b"],
                "b" => &["a"],
                _ => &[],
            };
            row.iter().copied()
        }
    }
    let dense = CompactGraph::from_graph(&Named, ["b", "isolated", "a"]).unwrap();
    assert_eq!(dense.id("a"), Some(2));
    assert_eq!(dense.topology().row(2), [0, 0]);
    assert_eq!(dense.bfs(1).unwrap(), [1]);
    assert!(matches!(
        CompactGraph::from_graph(&Named, ["b", "a", "b"]),
        Err(CompactError::DuplicateKey(0, 2))
    ));
    assert!(matches!(
        CompactGraph::from_graph(&Named, ["a"]),
        Err(CompactError::MissingTarget(0))
    ));
}

#[test]
fn dense_traversal_checks_partial_word_bounds_and_reused_marks() {
    let mut bfs = Bfs::default();
    for count in [1u32, 63, 64, 65, 129, 17] {
        let path = indexed(count, |u| (u + 1 < count).then_some(u + 1));
        assert!(bfs.run(&path, 0).unwrap().iter().copied().eq(0..count));
        assert_eq!(bfs.run(&path, count - 1).unwrap(), [count - 1]);
        let bad = indexed(count, |_| [count]);
        assert_eq!(bfs.run(&bad, 0), Err(InvalidNode { node: count, count }));
    }
}
