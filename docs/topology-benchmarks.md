# Persistent homology on CPU

The benchmark builds a flag filtration and returns its persistence intervals
over F₂. Each case checks that all three implementations produce the same
intervals, including multiplicities, in every requested dimension.

## Results

Times are in milliseconds. Each cell is the median of five run medians.
Lower is better. The [raw measurements](topology-benchmarks.csv) include
quartiles and additional Nodix operations.

| Graph | Dimensions | Nodix | GUDHI 3.13.0 | Ripser.py 0.7.1 |
| --- | --- | ---: | ---: | ---: |
| Grid | H₀, H₁ | 1.555 | 18.582 | 7.172 |
| Grid | H₀–H₂ | 2.011 | 17.838 | 8.573 |
| Ladder | H₀, H₁ | 1.758 | 17.102 | 7.618 |
| Ladder | H₀–H₂ | 2.203 | 17.359 | 12.368 |
| Complete K₁₂₀ | H₀, H₁ | 8.834 | 132.355 | 155.890 |
| Band | H₀, H₁ | 19.040 | 173.759 | 103.175 |
| Band | H₀–H₂ | 81.319 | 765.674 | 262.304 |
| ca-GrQc | H₀, H₁ | 4.848 | 35.441 | 24.101 |
| ca-GrQc | H₀–H₂ | 25.980 | 265.179 | 68.653 |

The numbers compare public APIs on a single host. The Python entry points
include their native kernels. Timings depend on the input, weights, CPU
frequency, system load, and language bindings. These runs do not isolate
the cost of each implementation's numerical kernel.

## Measurement protocol

The host ran Linux x86-64 on an Intel Core i3-1215U with rustc 1.99.1 and
the standard Cargo bench profile. Processes and their children were pinned
to logical CPU 2. Each case had one warm-up and 13 timed samples in a fixed
implementation order. An interrupted fifth run was repeated in full. Partial
measurements were discarded.

- [Nodix](../crates/topology/benches/filtrations.rs) starts with prepared
  edge triples. The timer includes `Filtration::from_edges`, validation, index
  construction, sorting, reduction and interval extraction using either
  `persistence()` or `persistence_with_h2(limit)`.
- [The reference script](../crates/topology/benches/compare.py) supplies NumPy
  arrays to [GUDHI SimplexTree](https://gudhi.inria.fr/python/latest/simplex_tree_ref.html)
  via `insert_batch`, expands the complex to the required dimension, computes
  persistence and extracts intervals.
  [Ripser.py](https://ripser.scikit-tda.org/en/latest/reference/stubs/ripser.ripser.html)
  receives a prebuilt sparse upper-triangular COO matrix with threshold 32.
- File I/O, weight generation, process startup, imports, input conversion
  and barcode comparisons are outside the timed regions. The table excludes
  representative extraction, discrete persistence and extended persistence.
- The H₂ budget was 1,500,000 triangles and tetrahedra combined. K₁₂₀ exceeded
  this limit, so all three programs skipped H₂ on that graph.

## Graphs and reduction counts

All vertices enter at time zero. Edge times are deterministic synthetic
integers from 1 to 32 computed from the endpoint IDs. They do not model
publication dates.

| Input | Vertices | Edges | Triangles | Kept for H₁ | Tetrahedra | Kept for H₂ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 96 × 96 grid | 9,216 | 18,240 | 0 | 0 | 0 | 0 |
| Path with links at offsets 1 and 2 | 8,192 | 16,381 | 8,190 | 8,190 | 0 | 0 |
| Complete K₁₂₀ | 120 | 7,140 | 280,840 | 8,340 | — | — |
| Band with offsets 1 through 12 | 4,096 | 49,074 | 269,764 | 47,320 | 898,975 | 225,789 |
| SNAP ca-GrQc | 5,242 | 14,484 | 48,260 | 9,205 | 329,297 | 40,419 |

The retained counts are representatives from connected components of simplex
links. H₂ still accounts for births from every triangle. Simply deleting the
other faces would not preserve the answer.

[SNAP ca-GrQc](https://snap.stanford.edu/data/ca-GrQc.html) is an arXiv
coauthorship network in general relativity and quantum cosmology. Its
28,980 input records include 12 loops. The benchmark loader discards those
loops, merges reciprocal records and maps the sorted unique vertex IDs
to dense indices. The final flag complex has β₀ = 355, β₁ = 810 and β₂ = 2.
These ranks do not estimate the physical dimension of the system.

## Reproduce

Run `just bench-topology` for the synthetic Rust benchmarks. Comparisons with
Python require uv. On Linux with logical CPU 2 available, run the following
from the repository root to reproduce the full comparison.

```sh
mkdir -p target/topology
curl -fLsS https://snap.stanford.edu/data/ca-GrQc.txt.gz -o target/topology/ca-GrQc.txt.gz
echo 'a254442cdf5d684712578b630c2e0d7543518ab154ef2341cabb607572ce7230  target/topology/ca-GrQc.txt.gz' | sha256sum -c -
gzip -cd target/topology/ca-GrQc.txt.gz > target/topology/ca-GrQc.txt
export NODIX_SNAP="$PWD/target/topology/ca-GrQc.txt" NODIX_H2=1500000
for i in 1 2 3 4 5; do
    taskset -c 2 just compare-topology
done
```

Omit `NODIX_SNAP` to skip the external dataset. Omit `NODIX_H2` to compare
only H₀ and H₁. Nodix itself does not require Python.
