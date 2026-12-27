# API status and extension criteria

The graph traits, CSR, traversal and matrix conventions in 0.1.1 remain the
compatibility baseline. Nodix 0.1.2 keeps the original default features and
adds an **experimental**, opt-in `memory` module in the facade. Its IDs,
journal and layout tokens are process-local. There is no stable binary layout,
disk format, automatic feature store or synchronization protocol.

## Feature boundaries

| Cargo choice | Dependencies and use |
| --- | --- |
| `default-features = false` | `nodix-core` only. Depend directly on that crate for `no_std`. |
| Defaults | Core, CSR, algorithms and topology, with no external runtime dependencies. |
| `memory` alone | Core plus standard-library collections, atomics and Arc. |
| `memory,csr` | Checked packing, provenance and explicit projections. |
| `memory,csr,kernix` | Checked numerical operators using Kernix 0.14.1 and its CPU dependencies. |
| `memory,csr,topology` | Path and flag analysis of explicit projections. Add `kernix` for Hodge operators. |
| `petgraph` | petgraph 0.8.3, plus fixedbitset through CSR when enabled. |
| `lean` | Enables `algo`. Lean itself is only needed to check the emitted proofs. |

The allocation counter is dev-only. [The feature checks](../ci/features.sh)
inspect dependency trees. [A separate consumer](../ci/consumer.sh) compiles
the minimal example without relying on workspace feature unification.

## Release planning

Version 0.1.2 adds the experimental `memory` feature in the facade.
The five component crates remain at 0.1.0. No existing public trait gained
a required method. Revisit the minor version before making breaking changes.

If components also change, release `nodix-core` first, then `nodix-algo`,
`nodix-csr` and `nodix-topology`, then `nodix-kernix`, then `nodix`. Match
version requirements and path dependencies. Check package contents before
upload and verify the released crate in a separate project. The CI workflow
never publishes packages.

## Evidence required before extending the model

These are decision criteria, not promised interfaces. Nodix owns graph contracts.
The application owns domain policy, data and evaluation. Kernix owns numerical kernels.

| Direction | Existing extension point | Signal and boundary | Acceptance test |
| --- | --- | --- | --- |
| Concurrent readers and writes | Owned snapshots, exclusive edits | Writer contention or replay latency. The application schedules readers. | Readers at barriers see whole commits and unchanged prior versions under concurrent writes. |
| Durable recovery | Ordered changes and immutable versions | Restart requirements. The application supplies persistence, migration and external key namespaces. | Interrupt every record boundary and recover only the last complete prefix with the same logical keys. |
| Larger-than-RAM graphs | Lazy `SearchGraph` | RSS exceeds working memory. An application backend owns page I/O. | Identical IDs and traces with bounded page reads, including a hub. |
| Approximate retrieval | `FeatureSource` and scorer | Exhaustive scoring dominates. The application pins and evaluates a historical index. | Compare recall and work at equal reads, reject a future index, repeat after a suffix. |
| Batched and GPU operators | Checked projection, feature rows | Kernel time dominates transfer. Kernix plans batches and placement. | Match CPU sums across channels and report upload, kernel and synchronization separately. |
| GNN training and edge gradients | Unmerged links, Kernix operators | A loss requires gradients. Kernix defines differentiable kernels, the application owns training. | Finite-difference checks per original parallel edge and a stale-layout rejection. |
| Neighbor sampling | Raw row iterators | High-degree expansions dominate. The application chooses a sampling law and seed. | Replay the same sample and measure raw inspections before selection. |
| Heterogeneous networks | Typed relations, projection predicates | Different node domains need separate features. The application maps types and legal endpoints. | Cross-type errors fail before aggregation and per-type results match independent sums. |
| Hypergraphs | Stable handles and incidence adapters | Pairwise projection loses event identity. The application defines membership semantics. | Recover all original incidences after packing, including repeated events. |
| Topology generation | Atomic edits | Generated edges require constraints. The application proposes candidates, Kernix scores them. | A single illegal edge aborts the whole proposed batch. |
| Weighted spectral operators | Oriented boundaries and projection groups | Unit weights misrepresent signal energy. The application defines the metric, Kernix applies it. | Compare a tiny weighted operator with a dense reference under reorientation and isolates. |
| General cell complexes | Triangle boundaries and incidence views | Non-clique cells are needed. The application supplies cells, orientations and coefficient field. | Check boundary of boundary is zero, validate closure and recover known ranks. |
| Updating topology | Commit deltas, snapshot filtrations | Rebuilding dominates analysis. The application chooses time semantics. | Compare every prefix with full recomputation, including edge deletion and weight increases. |

A monotone insertion filtration is valid only for nested complexes. Raising
an edge cost past a fixed threshold or deleting the edge can remove simplices.
Analyze each revision separately today. A future zigzag model would need
explicit forward and backward maps and a test tracking a cycle that dies and
reappears. A commit sequence alone is not that filtration.
