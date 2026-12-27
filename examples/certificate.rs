//! Redirect stdout to Certificate.lean, then run lean Certificate.lean.
use nodix::prelude::*;

fn main() -> Result<(), InvalidNode> {
    let graph = DiGraph::from_edges(6, [(2, 0), (0, 3), (2, 1), (3, 2), (4, 5)])?;
    print!("{}", nodix::lean::reachability(&graph, 2)?);
    Ok(())
}
