//! Analyze a fixed revision without changing query semantics.
use nodix::memory::*;
use nodix::prelude::{Dense, Filtration, FlagComplex, HodgeExt, PathExt};
use std::collections::BTreeMap;

fn cost(similarity: f64) -> Result<f64, Error> {
    if !(0.0..=1.0).contains(&similarity) {
        return Err(Error::InvalidWeight);
    }
    Ok(1.0 - similarity)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut graph = Journal::new()?;
    let (revision, edge) = graph.commit(|tx| {
        let mut insert = |key| tx.insert((), FeatureRef { key, version: 1 }, 100 - key as i64);
        let [a, b, c] = [insert(0)?, insert(1)?, insert(2)?];
        let first = tx.connect(a, b, "observed", 0.9)?;
        tx.connect(a, b, "inferred", 0.3)?;
        tx.connect(b, c, "observed", 0.8)?;
        tx.connect(c, a, "observed", 0.7)?;
        tx.connect(c, c, "inferred", 1.0)?;
        Ok(first)
    })?;
    let view = graph.at(revision)?;
    let packed = view.pack()?;

    // No implicit reversal. Remove loops and keep the strongest observation
    // per ordered pair, then convert similarity to increasing entry time.
    let directed = packed.project(Direction::Directed, Loops::Drop, Merge::Max, |_| true)?;
    let costs = directed
        .groups()
        .iter()
        .map(|pair| Ok((pair.endpoints(), cost(pair.weight())?)))
        .collect::<Result<BTreeMap<_, _>, Error>>()?;
    let paths = directed.path_persistence_with_limit(20, |u, v| costs[&(u, v)])?;
    assert_eq!(paths.betti_at(1.0)?.b1, 1);

    // This second model explicitly forgets direction. Keep provenance for
    // both contributing a→b edges despite the Max reduction.
    let simple = packed.project(Direction::Undirected, Loops::Drop, Merge::Max, |_| true)?;
    assert_eq!(simple.origin(edge)?.unwrap().ids().len(), 2);
    let complex = FlagComplex::from_symmetric(&simple)?;
    let triples = simple
        .groups()
        .iter()
        .map(|g| {
            let (u, v) = g.endpoints();
            Ok((u, v, cost(g.weight())?))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let filtration = Filtration::from_edges(simple.node_count(), triples)?;
    let ranks = filtration.persistence_with_h2(64)?.betti_at(1.0)?;
    assert_eq!(ranks.b1, 0);
    let hodge = complex.hodge_with_limit::<f64>(32)?;
    assert_eq!(hodge.boundary_2().dims(), [3, 1]);
    assert!(cost(f64::NAN).is_err() && cost(-0.1).is_err() && cost(1.1).is_err());
    println!(
        "revision {}: directed H1 = 1, flag ranks over F2 = {ranks:?}",
        revision.number()
    );
    Ok(())
}
