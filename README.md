# Nodix

[![crates.io](https://img.shields.io/crates/v/nodix?color=00796b&style=flat)](https://crates.io/crates/nodix)
[![docs.rs](https://docs.rs/nodix/badge.svg)](https://docs.rs/nodix)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-35546b.svg)](https://github.com/moderubias/nodix/blob/main/LICENSE)

**Graph algorithms and computational topology for Rust.** Traverse a graph in your own storage, build a compact CSR snapshot, or track how connected components, cycles, and cavities change as you add edges.

```sh
cargo add nodix
```

[API reference](https://docs.rs/nodix) · [Graph guide](https://github.com/moderubias/nodix/blob/main/docs/design.md) · [Topology guide](https://github.com/moderubias/nodix/blob/main/docs/topology.md) · [Examples](https://github.com/moderubias/nodix/tree/main/examples)

## Track a cycle

Four edges form a square at time 1. At time 3, a diagonal completes two triangles.
In a flag complex, those triangles fill the hole. The cycle lives on the interval **[1, 3)**.

![A square at time 1, two filled triangles at time 3, and the corresponding persistence interval](https://raw.githubusercontent.com/moderubias/nodix/main/docs/assets/filtration.svg)

```rust
use nodix::prelude::*;

fn main() -> Result<(), TopologyError> {
    let filtration = Filtration::from_edges(4, [
        (0, 1, 1.0), (1, 2, 1.0), (2, 3, 1.0), (3, 0, 1.0),
        (0, 2, 3.0),
    ])?;

    let (diagram, cycles) = filtration.persistence_with_cycles();
    assert_eq!(diagram.betti_at(1.0)?.b1, 1);
    assert_eq!(diagram.betti_at(3.0)?.b1, 0);
    assert_eq!(cycles[0].edges, [(0, 1), (0, 3), (1, 2), (2, 3)]);
    Ok(())
}
```

Use `persistence()` for intervals alone. To track cavities, call
`persistence_with_h2(limit)`. The limit caps the combined number of triangles
and tetrahedra. Homology computations use coefficients in F₂.

## Bring your own graph

Implement `Neighbors` for custom node handles, or use `indexed` for dense integer IDs.
This example traverses a million-vertex path without storing its edges.

```rust
use nodix::prelude::*;

let path = indexed(1_000_000, |u| (u < 999_999).then_some(u + 1));
assert!(path.walk_bfs(0).take(4).eq([0, 1, 2, 3]));
```

## Cargo features

The default build uses only Nodix crates. Set `default-features = false` to select
individual modules. The standalone [nodix-core](https://crates.io/crates/nodix-core) crate supports `no_std`.

| Feature | Default | Provides |
| --- | :---: | --- |
| `csr` | Yes | Directed and undirected graphs, borrowed CSR, attributes, and key maps |
| `algo` | Yes | Lazy BFS, reusable traversal buffers, and graph cycle rank |
| `topology` | Yes | Flag persistence, directed path homology, discrete homology, and chordless motifs |
| `petgraph` | No | Borrowed adapters and traversal of Nodix CSR with petgraph |
| `kernix` | No | Sparse message passing and, with `topology`, Hodge operators on edge signals |
| `lean` | No | Lean 4 reachability certificates for small graphs |

## Benchmarks and verification

- [Traversal benchmarks](https://github.com/moderubias/nodix/blob/main/docs/benchmarks.md) compare CSR storage and BFS with petgraph and graph_builder.
- [Topology benchmarks](https://github.com/moderubias/nodix/blob/main/docs/topology-benchmarks.md) compare full barcodes and timings with GUDHI and Ripser.py.
- [Contributing](https://github.com/moderubias/nodix/blob/main/CONTRIBUTING.md) covers local checks, independent reference tests, and Lean proofs.

## License

Dual-licensed under [MIT](https://github.com/moderubias/nodix/blob/main/LICENSES/MIT.txt) or [Apache-2.0](https://github.com/moderubias/nodix/blob/main/LICENSES/Apache-2.0.txt) at your option.
