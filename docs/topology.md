# Graph topology

Choose which cycles count as boundaries before computing a Betti number.
A triangle can represent a loop in a network or a filled face in a flag complex.
These choices change the answer even for the same input edges.

| Model | Triangle | Square without diagonals | Chordless pentagon |
| --- | ---: | ---: | ---: |
| Graph as a one-dimensional complex, `graph.betti()?.b1` | 1 | 1 | 1 |
| Flag complex, `graph.flag_complex()?.betti().b1` | 0 | 1 | 1 |
| Discrete homology, `graph.flag_complex()?.discrete_betti().b1` | 0 | 0 | 1 |

Each column describes an isolated cycle. Direction matters for regular path
homology. The directed cycle 0 → 1 → 2 → 0 has first Betti number one.
Reversing the last arc creates a transitive triangle with first Betti number zero.

## Build a filtration

`graph.betti()?` supports multigraphs. A spanning forest has V − β₀ edges, so
β₁ = E − V + β₀, with each loop counted once. The models below require simple
input. They reject loops and duplicate edges rather than guessing how to merge observations.

| Input | Constructor |
| --- | --- |
| Simple undirected graph | `graph.flag_complex()?` checks both directions |
| Foreign graph with dense IDs | `FlagComplex::from_symmetric(&view)?` checks symmetry |
| One pair per undirected edge | `FlagComplex::from_edges(n, pairs)?` |
| One (source, target, time) triple per edge | `Filtration::from_edges(n, triples)?` |
| Attributed undirected graph | `graph.weighted_filtration()?` |
| Edge times in canonical order | `complex.filtration(&times)?` |
| Edge times from a function | `complex.filtration_by(research_weight)?` |
| Vertex values only | `complex.lower_star(&values)?` |
| Both vertex and edge times | `complex.filtration_with_vertices(&vertices, &edges)?` |

For string keys or sparse IDs, `CompactGraph::from_graph(&graph, keys)?` copies
the adjacency into CSR once. The key order defines dense IDs. The list must
contain all neighbors of the specified vertices. For petgraph, use
`let snap = Pet(&stable).compact()?;`. The source retains the weights.
`snap.keys()` and `snap.id(key)` provide both mapping directions. See the
[interop example](../examples/interop.rs).

**Edge order.** The slice returned by `complex.edges()` contains pairs (u, v)
with u < v, in lexicographic order. Use `complex.edge_id(u, v)` to locate a
row. This order may differ from insertion order in `Graph::builder()`.
Clones of the complex share their underlying arrays.

**Time order.** Vertices appear at zero in edge-only filtrations. A lower-star
filtration adds a clique when its last vertex appears. Explicit vertex and
edge times can be negative, but an edge cannot appear before an endpoint.
All times must be finite `f64` values. Equality is exact. Convert similarity
scores to increasing entry times explicitly if stronger links should enter first.

## Read the intervals

```rust
use nodix::prelude::*;

fn main() -> Result<(), TopologyError> {
    let f = Filtration::from_edges(4, [
        (0, 1, 1.), (1, 2, 1.), (2, 3, 1.), (3, 0, 1.), (0, 2, 3.),
    ])?;
    let diagram = f.persistence();
    let bar = diagram.h1()[0];
    assert_eq!((bar.birth, bar.death), (1., Some(3.)));
    assert_eq!(diagram.betti_at(3.)?.b1, 0);
    assert!(f.discrete_persistence().h1().is_empty());
    Ok(())
}
```

Nodix computes ordinary, unreduced homology over F₂. A nonempty connected
graph has β₀ = 1. Intervals include their birth and exclude their death.
A death of `None` denotes a class that survives the filtration. The output
omits intervals of zero length.

- `betti_curve()` processes simultaneous events together.
- `betti_at(t)?` returns the ranks at a threshold. Use negative or positive
  infinity for the empty or final complex.
- `persistence_with_cycles()` also returns representative edge sets in the
  order of `h1()`. Finite classes use reduced boundaries. Essential classes
  use fundamental cycles of the spanning forest. A representative may be
  disconnected and need not be shortest.

## How the reduction works

Order edges by time, then by endpoints. At the step for edge uv, consider
each common neighbor x for which ux and vx already exist. Connect two such
neighbors if their mutual edge also precedes uv. This forms the link graph.

If x and y are adjacent in this link, the sum of the boundaries of uvx and
uvy equals the sum of the earlier boundaries of uxy and vxy over F₂.
The identity extends along paths. For H₁, one representative per connected
component therefore suffices. Nodix favors a representative whose other edges
entered early to shorten later substitutions.

This construction draws on [Koyama et al., sections 3–4](https://arxiv.org/html/2307.16333v3)
and [Bauer, Matuszewski and Vejdemo-Johansson, section 2](https://arxiv.org/html/2411.05495v3).
Nodix uses the combinatorial identity on graphs. Bounds for point clouds in
fixed-dimensional Euclidean space do not automatically apply to arbitrary graphs.

### Cavities in H₂

Call `f.persistence_with_h2(limit)?` for intervals through dimension two, or
`complex.betti_with_h2(limit)?` for the final ranks. The [octahedron example](../examples/topology.rs)
shows how a spherical cavity appears and disappears.

Each triangle either kills an H₁ class or creates an H₂ class. The reduction
counts all these births, including pairs that cancel immediately. Simply
dropping the triangles skipped for H₁ would give incorrect H₂ results.

Deaths require a separate tetrahedron pass. For a common latest face uvx,
the boundaries of uvxa and uvxb differ by three earlier tetrahedron
boundaries if a and b are adjacent in the corresponding link. Nodix applies
the component argument again at this level.

The limit counts all triangles and tetrahedra **before reduction**.
Exceeding it returns `TopologyError::SimplexLimit` without a partial diagram.
The limit controls the number of simplices, not total memory. Sparse columns
can grow during reduction.

The [Lean proofs](../proofs/Lune.lean) show that a Boolean cochain vanishing
on earlier boundaries vanishes on all candidates exactly when it vanishes
on the selected representatives, assuming they cover all link components.
The Rust implementation, order and enumeration are tested separately.

## Short paths and directed networks

Discrete homology fills every triangle and quadrangle, including squares
with chords. The cellular description follows [Ender and Kapulkin, theorem 3.4](https://arxiv.org/html/2512.13929v1).
For each cycle it suffices to retain the paths starting at its highest-priority
vertex under a degree and ID ordering. This avoids generating all pairs of
leaves in a high-degree star.

Regular directed path homology uses reciprocal arcs, transitive triangles,
and pairs of two-step paths sharing a source and target. β₀ counts weakly
connected components. Use `digraph.path_betti()?`, `path_persistence_by`, or
`weighted_path_persistence()?`. Arc times are nonnegative. There is no implicit
shortest-path completion or symmetrization. See [Dey, Li and Wang, SoCG 2020](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SoCG.2020.36).

For each pair of endpoints, Nodix compares new paths of length one or two to
the first path. The sum of two such relations gives the relation between the
corresponding paths. One reference path per endpoint pair suffices, but there
can still be quadratically many pairs.

Use `path_persistence_with_limit(max_pairs, time)`,
`weighted_path_persistence_with_limit(max_pairs)`, or
`discrete_persistence_with_limit(max_pairs)` to bound the number of stored
pairs, including the input arcs or edges. Exceeding the budget returns
`TopologyError::EndpointLimit`. The counters in `PathStats` count generated
relations, not distinct induced subgraphs.

## Chordless cycle features

`complex.chordless_cycles()` counts incident triangles, induced squares, and
induced pentagons for each edge. Use `profile.get(u, v)` for a single edge
or `profile.filtration(Motif::Square)` to filter by square density.

For edge uv, let A and B be the exclusive neighbors of u and v, respectively,
excluding both endpoints. Divide the number of incident cycles of each length
by the corresponding denominator.

| Length | Denominator |
| --- | --- |
| 3 | min(deg u, deg v) − 1 |
| 4 | Number of pairs in A × B |
| 5 | Sum of (deg a − 1)(deg b − 1) over nonadjacent pairs (a,b) in A × B |

A zero denominator gives density zero. To count pentagons, sum the products
of the numbers of neighbors in A and B over eligible middle vertices, then
subtract cases with an A–B chord. The normalizations follow [Ferrà Marcús et al.,
Nature Communications, 2026](https://doi.org/10.1038/s41467-026-72687-z),
the [methods section](https://arxiv.org/html/2509.08350v1) and the
[authors' implementation](https://github.com/networkgeometry/detecting-dimensionality-TDA-DimNN/blob/main/cycles/compute_edgecycles.for).

`profile.features()` returns `[C₃, C₄, C₅, TP₃, TP₄, TP₅]`. The first three
values are mean edge densities. The last three are total extended H₁ persistence
for the three weightings. An edgeless graph yields six zeros. Inferring latent
dimension as in the paper also requires calibration and a trained model.

### Extended H₁

`f.extended_cycles()` uses the one-dimensional graph without filling cliques.
It uses only edge times for both filtration directions, even if those times
were derived from vertex values. Birth is measured in increasing order and
death in decreasing order. Equal endpoints are omitted.

Dynamic forest exchanges follow [GEFL, algorithm 1](https://arxiv.org/html/2406.02732v1)
and take amortized O(E log V) after sorting. For the sum alone,
`total_extended_h1()` uses two Kruskal passes. The total edge weight cancels,
leaving the difference between the maximum and minimum spanning forest weights.

## Real edge signals with Kernix

Enable `topology` and `kernix`. The input X has shape [edges, channels].
Orient edges from smaller to larger vertex IDs. For a triangle a < b < c,
the signs on (ab, ac, bc) are (+1, −1, +1). Negate any flow supplied in the
opposite direction.

At threshold t use `let s = f.sublevel(t)?;` and
`gather_axis(&x, 0, s.edge_ids())?`. Vertices also receive compact IDs.
Recover original vertex rows with `s.vertex_ids()`.

`s.complex().hodge_with_limit::<f64>(max_triangles)?` builds both boundary
matrices on the full two-dimensional skeleton. The operator needs **all**
triangles, including those with dependent boundaries. Storage consists of
2E + 3T nonzero coefficients, indices, and offsets. Kernix borrows the
original buffers when transposing.

| Method | Expression |
| --- | --- |
| `lower(&x)` | B₁ᵀ B₁ X |
| `upper(&x)` | B₂ B₂ᵀ X |
| `apply(&x)` | Sum of both terms without materializing an E × E matrix |
| `rayleigh(&x)` | ‖B₁X‖² / ‖X‖² and ‖B₂ᵀX‖² / ‖X‖² using Frobenius norms |

The two quotients for a nonzero signal implement the diagnostic in
[Liao et al., equation 3](https://arxiv.org/html/2611.41894v1) for the
combinatorial Laplacian. The [example](../examples/hodge.rs) tracks a
circulation before and after the square fills. These are forward computations.

**The coefficient field matters.** The nullity of the real Hodge Laplacian
can differ from β₁ over F₂. A [regression test](../tests/hodge.rs) verifies
this on the barycentric subdivision of a projective plane using `kernix::SymmetricEigen`.

## Validation

`just ci` compares with full matrix reduction on every simple graph on six
labeled vertices and direct boundary enumeration on all loop-free digraphs
on four vertices. Each graph gets a deterministic assignment of weights.
[Turán graph families from Beers and Botnan, SoCG 2025](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.SoCG.2025.14)
provide tests with high Betti numbers.

`just gudhi` checks barcodes over F₂ against GUDHI. For extended H₁ the
reference uses degree-splitting subdivision from Ferrà Marcús et al.
The [benchmark protocol](topology-benchmarks.md) also compares against Ripser.py.
