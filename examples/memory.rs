//! A revisioned dependency graph. Run with cargo run --features memory --example memory.
use nodix::memory::*;

fn main() -> Result<(), Error> {
    let mut graph = Journal::new()?;
    let (release, app) = graph.commit(|edit| {
        let lib = edit.insert("library", FeatureRef { key: 0, version: 1 }, 10)?;
        let app = edit.insert("application", FeatureRef { key: 1, version: 1 }, 20)?;
        edit.connect(app, lib, "requires", 1.0)?;
        Ok(app)
    })?;
    graph.commit(|edit| edit.replace(app, "renamed", FeatureRef { key: 1, version: 2 }, 9))?;

    let old = graph.at(release)?;
    let query = Search::new(Limits {
        nodes: 2,
        arcs: 4,
        scores: 0,
        depth: 1,
    })
    .traced();
    let result = query
        .bfs(&old, app, |edge| edge.kind == "requires")?
        .read(&old)?;
    assert_eq!(result.items(), [&"application", &"library"]);
    println!("{:?} {:?}", result.items(), result.selection().work());
    Ok(())
}
