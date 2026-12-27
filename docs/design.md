# Working with graphs

Nodix separates graph storage from the capabilities an algorithm needs.
Start with `use nodix::prelude::*;` and choose the least expensive representation
that fits your data.

## Choose a representation

| Input | Entry point | Storage cost |
| --- | --- | --- |
| Undirected or directed edge pairs | `Graph::from_edges(n, edges)` or `DiGraph::from_edges(n, edges)` | Build an owned CSR |
| Vertex and edge attributes | `Graph::builder()` or `DiGraph::builder()` | Store attributes in separate columns |
| CSR arrays | `CsrView::new(&offsets, &targets)` | Validate once and borrow |
| Implicit adjacency, dense IDs | `indexed(n, neighbors)` | Evaluate the neighbor function on demand |
| Custom handles | Implement `Neighbors` | Read the existing graph directly |
| A petgraph graph | `Pet(&graph)` | Borrow with original handles |
| Sparse keys needed by dense algorithms | `CompactGraph::from_graph(&graph, keys)` or `Pet(&graph).compact()` | Copy topology and keep a two-way key map |
| A square Kernix CSR matrix | `rows_as_graph(&matrix)` | Borrow rows as outgoing adjacency |

CSR means compressed sparse row. On a 64-bit target the owned topology uses
8(V + 1) + 4A bytes of payload, excluding spare capacity and container headers.
V is the vertex count and A the number of stored arcs. In an undirected graph,
A = 2E, including two incidences per loop. Construction takes O(V + A) time.

## Traverse a graph

Pass the vertex count explicitly so that isolated vertices survive construction.
Here vertex 4 is isolated and the triangle is a cycle in the one-dimensional graph.

```rust
use nodix::prelude::*;

fn main() -> Result<(), InvalidNode> {
    let graph = Graph::from_edges(5, [(0, 1), (1, 2), (2, 0), (2, 3)])?;
    assert_eq!(graph.betti()?, Betti { b0: 2, b1: 1 });

    let view = graph.filter_edges(|_, v| v != 3);
    assert_eq!(view.bfs(0)?, [0, 1, 2]);
    Ok(())
}
```

- `walk_bfs(start)` visits vertices lazily, using a hash set. Supply a valid start.
- `bfs(start)?` returns discovery order for dense IDs. It reserves space for all vertices.
- For repeated traversals, create `let mut bfs = Bfs::default();` and call
  `bfs.run(&graph, start)?`. The workspace resets the visit marks in O(V).
  Consume the returned slice before reusing the workspace.

A filter keeps the original vertex set. Its predicate can remove one direction of
an edge, so the resulting view does not implement `Undirected`. Use
`FlagComplex::from_symmetric(&view)?` to validate a symmetric view before analysis.

## Keep attributes separate

```rust
use nodix::prelude::*;

fn main() -> Result<(), InvalidNode> {
    let mut builder = DiGraph::builder();
    let a = builder.add_node("A");
    let b = builder.add_node("B");
    let edge = builder.add_edge(a, b, 0.25f32);
    builder.add_edge(a, b, 0.75);

    let mut graph = builder.build()?;
    graph.weights_mut()[edge] = 0.5;
    assert_eq!(graph.outgoing(a).map(|arc| *arc.weight).sum::<f32>(), 1.25);
    assert_eq!(graph.bfs(a)?, [a, b]);
    Ok(())
}
```

Connectivity is fixed after construction. Node and edge IDs follow insertion order.
The two incidences of an undirected edge share a weight. The attributed `Network`
stores an additional index per arc, 8A bytes on a 64-bit target. For external
columns, `from_edges_indexed` returns the input edge index for each CSR slot.

Dense IDs belong to one snapshot. If the source graph changes, its old handles
may no longer be valid. A compact snapshot retains the original keys, arc
directions, and multiplicities. Read weights from the source before mutating it.

## Extend an existing graph

```rust
use nodix::prelude::*;

fn two_hop_walks<G: Neighbors>(graph: &G, start: G::Node) -> usize {
    graph.neighbors(start).map(|v| graph.neighbors(v).count()).sum()
}

let line = indexed(4, |i| (i < 3).then_some(i + 1));
assert_eq!(two_hop_walks(&line, 0), 1);
```

The [interop example](../examples/interop.rs) turns this function into an extension
method for both an implicit graph and a petgraph `StableDiGraph` with gaps in its IDs.
With the `petgraph` feature, petgraph algorithms such as `has_path_connecting` can
also operate directly on a Nodix CSR.

| Trait | Contract | Example use |
| --- | --- | --- |
| `Neighbors` | Copyable handles and stable outgoing adjacency during an operation | Filtering and custom algorithms |
| `Dense` | All and only IDs in `0..node_count()` are valid | Dense BFS and matrix assembly |
| `Undirected` | Two opposite incidences per edge and an exact edge count | Graph Betti numbers |
| `Weighted` | A weight for each arc, in the same order as `arcs()` | Parallel contributions to a matrix |

Neighbor iterators use static dispatch. For runtime storage selection, implement
the traits on an enum wrapping your backends. `Neighbors` is not dyn-compatible.
The capability model has parallels in [gryf](https://docs.rs/gryf/latest/gryf/core/)
and [WebGraph](https://docs.rs/webgraph/latest/webgraph/traits/).

## Aggregate features with Kernix

Enable the `kernix` feature. For an arc u → v, the message matrix has an entry at
M[v, u]. Multiplying by a vertex-by-channel feature matrix X sums incoming messages.

```rust
use nodix::math::kernix::matrix;
use nodix::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let graph = DiGraph::from_edges(3, [(0, 2), (1, 2), (1, 2)])?;
    let messages = graph.message_matrix()?;
    let x = matrix![1.0f32, 2.; 3., 4.; 5., 6.]?;
    let y = messages.matmul_dense(&x)?;
    assert_eq!(y.storage_slice(), &[0., 0., 0., 0., 7., 10.]);
    Ok(())
}
```

Use `weighted_message_matrix()` for per-edge weights or `message_matrix_by` for a
function of the endpoints. Assembly makes two passes over the arcs, takes O(V + A)
time and uses O(V + K) space for K distinct endpoint pairs. Parallel contributions
are summed in traversal order. Add normalization and self-loops explicitly.
Rebuild the operator after changing the weights.

The inverse view, `rows_as_graph`, treats each stored entry as an arc, including
explicit zeros. On a message matrix it reverses the flow. For nonlinear per-edge
messages or attention, use `weighted_arcs()` before aggregation loses edge identity.
The sparse examples perform forward inference without recording gradients.

## Next steps

See the [topology guide](topology.md) for coefficient fields, filtration order,
interval endpoints, and Hodge operators. The [Lean exporter](../src/lean.rs)
checks reachability on a concrete small graph. Its proof establishes both
closure under outgoing arcs and a path to each reported vertex. It does not
verify the Rust implementation, serialization, BFS order, or distances.
