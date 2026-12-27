# CSR and breadth-first search

These measurements compare adjacency access, graph construction, and two ways
to run BFS. See [persistence benchmarks](topology-benchmarks.md) for the topology algorithms.

## Results

Times are in milliseconds. Each cell is the median of five run medians.
Lower is better. The [CSV](benchmarks.csv) includes quartiles for each run.

| Graph | Operation | Nodix | petgraph 0.8.3 CSR | graph_builder 0.4.2 |
| --- | --- | ---: | ---: | ---: |
| Local | Build and drop | 0.580 | 1.014 | — |
| Local | Sum neighbor IDs | 0.175 | 0.170 | 0.156 |
| Local | Shared BFS, reused buffers | 0.813 | 0.836 | 0.752 |
| Local | Native BFS, collected output | 0.678 | 1.034 | — |
| Random links | Build and drop | 19.651 | 23.178 | — |
| Random links | Sum neighbor IDs | 4.680 | 3.223 | 4.539 |
| Random links | Shared BFS, reused buffers | 78.539 | 61.766 | 48.800 |
| Random links | Native BFS, collected output | 65.823 | 107.556 | — |

**Interpretation.** These runs used a machine with varying background load.
On the larger graph, median times for a fresh Nodix BFS ranged from 33.246
to 97.237 ms across five runs. Use a dedicated machine and a representative
dataset to establish regression thresholds.

## Workloads

- The local graph has 65,536 vertices and 262,144 arcs. Each vertex connects
  to offsets ±1 and ±256 modulo the vertex count.
- The other graph has 262,144 vertices, a directed ring, and up to 11 additional
  pseudorandom targets per vertex. It has 3,145,656 arcs after deduplication.
  Vertex zero reaches every vertex in both graphs.
- Input pairs use u32 IDs. Sorting is outside the measurement. Grouping by
  source enables fast construction in Nodix and allows the use of
  [petgraph Csr::from_sorted_edges](https://docs.rs/petgraph/0.8.3/petgraph/csr/struct.Csr.html#method.from_sorted_edges).
  The representations have different semantics for parallel edges.
- [DirectedCsrGraph](https://docs.rs/graph_builder/0.4.2/graph_builder/) also
  builds an incoming index. Its construction time is omitted because it
  performs additional work.
- The shared traversal runs the same `nodix::algo::Bfs` on each storage type.
  Each case reuses a warmed workspace and returns a borrowed slice. Both
  external storage types use the `indexed` adapter.
- The native traversal compares `g.bfs(0)` with
  [petgraph::visit::Bfs](https://docs.rs/petgraph/0.8.3/petgraph/visit/struct.Bfs.html)
  collected into a preallocated vector. Both times include creating and
  dropping the buffers. Nodix reuses the result vector as the queue.

## Reproduce

The [harness](../benches/compare.rs) first checks arc sequences and discovery
order. It warms each case once and rotates the execution order over 17 timed
samples. The original host ran Linux x86-64 on an Intel Core i3-1215U with
rustc 1.99.1 and the standard Cargo bench profile.

On Linux with logical CPU 2 available, run the following from the repository root.

```sh
for i in 1 2 3 4 5; do
    taskset -c 2 cargo bench --locked --bench compare
done
```
