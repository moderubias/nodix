# Revisioned graphs and bounded search

The experimental `memory` feature adds a single-writer directed multigraph, historical reads and small-budget traversal to the Nodix facade. It needs only `std` and `nodix-core`. Available since Nodix 0.1.2.

```toml
[dependencies]
nodix = { version = "0.1.2", default-features = false, features = ["memory"] }
```

Run the example from the repository root.

```sh
cargo run --locked --no-default-features --features memory --example memory
```

## Write once and read an earlier state

```rust
use nodix::memory::*;

fn main() -> Result<(), Error> {
    let mut graph = Journal::new()?;
    let (release, app) = graph.commit(|edit| {
        let lib = edit.insert("library", FeatureRef { key: 0, version: 1 }, 10)?;
        let app = edit.insert("client", FeatureRef { key: 1, version: 1 }, 20)?;
        edit.connect(app, lib, "requires", 1.0)?;
        Ok(app)
    })?;
    graph.commit(|edit| edit.replace(app, "renamed", FeatureRef { key: 1, version: 2 }, 9))?;

    let old = graph.at(release)?;
    let limits = Limits { nodes: 2, arcs: 4, scores: 0, depth: 1 };
    let selection = Search::new(limits).traced().bfs(&old, app, |_| true)?;
    let result = selection.read(&old)?;
    assert_eq!(result.items(), [&"client", &"library"]);
    assert_eq!(result.selection().work().text_reads, 2);
    Ok(())
}
```

`Journal::commit` applies operations in program order under an exclusive borrow. The return value contains the revision and the closure's result. The revision is published only on success. A failed operation poisons the batch even if its error is caught. An error or unwinding rolls back changes in reverse order. Process termination and panics in application destructors are outside this guarantee.

- A `GraphId` is an opaque process-local namespace. A `NodeId`, `EdgeId` or `Revision` combines that namespace with a checked ordinal. Constructors used by adapters cannot establish membership. Access checks it. Reserved IDs survive rollback as gaps and are never reused. Treat numeric ordinals as addresses within one history, never as dense row offsets or cross-process keys.
- Commit order controls availability. `Vertex::event_time` is application data. Late observations do not rewrite older revisions. To direct arcs toward older records, choose only earlier committed IDs at insertion time. The general graph also permits loops and parallel arcs.
- `Incident::Reject` refuses to remove a vertex with any incident arc. `Incident::Cascade` logs each such removal in ID order, counting a loop once. Isolates survive unless explicitly removed.
- `Vertex<T>` is shared across states by Arc. For large tensors, use immutable values, an Arc or an exact external `FeatureRef`. Interior mutation, reassigning an existing feature version or reusing an external namespace breaks reproducibility.

## Reuse a historical view

`view()` borrows the live index in O(1). `at(r)` rebuilds an immutable `Snapshot` from the start in O(C log N) time for C change records in the prefix and N total allocated objects. Retain the snapshot for repeated queries. It can coexist with further writes. The journal stores O(C) records, retained payload versions, live adjacency and tombstones. There is no eviction, concurrent mutation protocol or on-disk recovery engine.

Point edits update the touched B-tree entries and both incidence indexes in O(log N) amortized time, plus payload work. Cascading a vertex of incidence degree d takes O((d + 1) log N). A callback that aborts pays for undoing its writes. `changes(from, through)?` returns the ordered commit slice for (from, through] in O(1). For a relation-count index, decrement the old source and kind on `Change::Edge { before: Some(..), .. }`, then increment the new pair if present. The [independent replay test](../tests/revision_oracle.rs) checks this index after every edit. Rebuild dense maps, projected weights, matrix operators and topology when their inputs change.

## Rank from a global frontier

```rust
use nodix::memory::*;
use std::collections::BTreeMap;

struct Table(Revision, BTreeMap<FeatureRef, f64>);
impl FeatureSource for Table {
    type Feature = f64;
    fn revision(&self) -> Revision { self.0 }
    fn get(&self, _: NodeId, key: FeatureRef) -> Result<(FeatureRef, &f64), Error> {
        let (&actual, value) = self.1.get_key_value(&key).ok_or(Error::Provider("missing version"))?;
        Ok((actual, value))
    }
}

fn main() -> Result<(), Error> {
    let key = FeatureRef { key: 5, version: 2 };
    let mut graph = Journal::new()?;
    let (r, start) = graph.commit(|edit| {
        let target = edit.insert("dependency", key, 0)?;
        let start = edit.insert("client", FeatureRef { key: 6, version: 1 }, 1)?;
        edit.connect(start, target, 1, 0.8)?;
        Ok(start)
    })?;
    let table = Table(r, BTreeMap::from([(key, 3.5)]));
    let mut query = Search::new(Limits { nodes: 2, arcs: 8, scores: 4, depth: 2 }).workspace();
    let result = query.best_first(graph.view(), start, |arc| arc.kind == 1, &table, |_, x| Ok(*x))?;
    assert_eq!(result.work().scored, 1);
    Ok(())
}
```

Both modes expand only selected vertices. BFS uses a queue. Best-first search keeps **every** discovered unselected candidate in one heap. The highest finite score wins, with larger stable ordinals first on ties, including signed zeros. The first accepted discovery fixes the parent and depth. Rediscovery cannot reparent, shorten or rescore it. Best-first paths need not be shortest.

| Limit | Charge and boundary |
| --- | --- |
| B, `nodes` | Distinct selections. The start costs one and is never scored. At B = 0 only revision metadata is read. The last selection is never expanded. |
| A, `arcs` | Successful raw iterator items. Charge before filtering, including rejected links, repeats, loops and visited targets. No extra exhaustion probe. |
| S, `scores` | One compact lookup and score per accepted unseen candidate. Checked before any further ranked pull. BFS ignores S. |
| H, `depth` | The start is at zero. Rows at depth H are withheld. Other eligible frontier entries may still expand. |

**Stopping rule.** Reaching A or S freezes discovery and drains the already known frontier up to B. The original cutoff is retained, with A first if both bind. A cutoff can coincide with the last actual edge because no extra probe is allowed. Only `Stop::Exhausted` certifies complete discovery under the predicate. A depth stop means at least one row was withheld. With B = 1 or H = 0 no adjacency iterator is opened for a valid start.

`Selection::ids()` returns stable IDs. `traced()` adds a `Step` per selected ID with its first parent, original `Link` including edge ID, type and weight, depth, score and revision. Untraced queries keep only the output, visited set and frontier. `read(reader)` consumes the result, checks the revision and returns a borrowed `Reading`. `Work` counts full loads separately. A failed provider, invalid weight or nonfinite score fails the query.

**Cost boundary.** Implement `SearchGraph` for custom storage. Return a deterministic unfiltered row lazily, validate membership without loading full items, and report errors as iterator items. The [vector-backed example](../tests/revision_oracle.rs) compares an external backend with the journal and CSR. Costs hidden inside an iterator, provider, filter or scorer are not bounded. A prefiltered backend measures visible arcs only. If a scorer fetches full payloads itself, separately account for them and do not claim a B-read comparison.

The default search allocates by observed work. For D discoveries and A observed arcs, expected queue work is O(A + D), or O(A + D log(D + 1)) with the heap, plus backend lookup and callback costs. Scratch space is O(D + 1). A `SearchWorkspace` reuses the set and frontier, retaining peak capacity for that configuration. Resetting that set scales with its capacity, independent of graph size at fixed budgets. Output storage remains owned.

## Pack, project and aggregate

Enable `memory,csr`. `snapshot.pack()?` uses live ID order. `pack_in(&order)?` requires an exact permutation. Each `Packed` owns its CSR and shares immutable payload versions. Building the maps and CSR takes expected O(V + E) time plus O(V log N) vertex record lookups, and O(V + E) space. The packed view preserves row order and isolates.

| Handle or operation | Scope and failure |
| --- | --- |
| `RowId` and `SlotId` | `row(id)` and `slot(id)` map stable IDs to checked locations. `node_id` and `edge_id` invert them. A different packing fails with `WrongLayout`. Missing tombstones in a packing are reported as unknown. |
| `Layout` | Fresh identity per packing and per projection. Equal shapes, matching revisions or an identical repack do not authorize reuse. `index()`, `csr()` and raw tensors explicitly leave the checked interface. |
| `Direction`, `Loops`, `Merge` | First select original edges by predicate, then choose oriented or unordered pairs, reject/drop/keep loops, and reject/sum/max parallel contributions. Reject nonfinite sums. |
| `Projection` and `Group` | Groups are sorted by dense endpoints. `origin(edge)?` returns all contributing IDs, including nonwinning weights for Max, or None for a filtered live edge. Each undirected pair contributes two orientations except a kept loop. Cost O(E log E + V) time and O(E + V) space. |
| `FeatureRows`, `MessageOperator` | With `kernix`, bind an exact revision and feature address per row. `bind` copies O(V × channels) finite values. `operator()` assembles an immutable directed operator in two passes over the same projection. Cache only for the identical layout. |
| `Error`, `BindingError` | Errors distinguish graph, revision, deleted or missing handles, size limits, feature versions, invalid shapes and stale layouts. The numerical wrapper retains the underlying Kernix error. |

For a directed projection p and a feature source whose rows implement `AsRef<[f64]>`, build `let x = p.bind(channels, &source)?;` and `let op = p.operator()?;`. Each original u → v contributes to M[v,u] under the selected merge policy. `p.send(&op, &x)?` applies MX. `p.gather_references(&op, &x)?` applies MᵀX, reading the targets of each source using the borrowed Kernix transpose. Neither operation adds loops or normalizes. Both use O((V + K) × channels) work for K projected pairs. Project relations separately before mixing them. See the [independent sums](../tests/memory_math.rs).

External providers must declare a single available revision. Freeze vocabulary, search index, normalization and scorer parameters at that prefix. An unavailable historical index must fail. Filtering current nearest neighbors by timestamp cannot recover omitted older candidates. The library checks declared identities and versions, not the truthfulness of application code.

The [optional analysis example](../examples/memory_topology.rs) keeps directions for path homology, explicitly folds a separate undirected complex by maximum similarity, drops loops and maps similarity in [0,1] to increasing cost 1 − similarity. This threshold is independent of commit and event time. The example caps endpoint pairs, H₂ simplices and Hodge triangles. Homology ranks use F₂. Kernix operates over the reals. None of these projections run during search.
