//! Extend both an implicit graph and an existing graph with sparse handles.
use nodix::prelude::*;
use petgraph::stable_graph::StableDiGraph;

trait TwoHop: Neighbors {
    // Counts walks, including repeated destinations.
    fn two_hop_walks(&self, u: Self::Node) -> usize {
        self.neighbors(u).map(|v| self.neighbors(v).count()).sum()
    }
}
impl<G: Neighbors> TwoHop for G {}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = indexed(4, |i| (i < 3).then_some(i + 1));
    assert_eq!(path.two_hop_walks(0), 1);
    assert_eq!(path.filter_edges(|u, _| u != 1).bfs(0)?, [0, 1]);

    let mut existing = StableDiGraph::new();
    let a = existing.add_node("a");
    let gap = existing.add_node("removed");
    let b = existing.add_node("b");
    existing.add_edge(a, b, 0.5);
    existing.add_edge(b, a, 0.2);
    existing.remove_node(gap);
    let view = Pet(&existing);
    assert_eq!(view.two_hop_walks(a), 1);
    assert!(view.walk_bfs(a).eq([a, b]));
    #[cfg(all(feature = "csr", feature = "topology"))]
    {
        let snapshot = view.compact()?;
        assert_eq!(snapshot.keys(), &[a, b]);
        assert_eq!(snapshot.id(gap), None);
        let complex = FlagComplex::from_symmetric(&snapshot)?;
        assert_eq!(complex.betti(), Betti { b0: 1, b1: 0 });
    }
    Ok(())
}
