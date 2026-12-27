<p align="center">
  <img src="https://raw.githubusercontent.com/moderubias/nodix/main/docs/assets/nodix.svg" alt="Nodix — Graph topology for Rust" width="100%">
</p>

<p align="center">
  <a href="https://crates.io/crates/nodix"><img alt="crates.io" src="https://img.shields.io/crates/v/nodix?color=087f76&amp;label=crates.io"></a>
  <a href="https://docs.rs/nodix"><img alt="API documentation" src="https://docs.rs/nodix/badge.svg"></a>
  <a href="https://github.com/moderubias/nodix/actions/workflows/ci.yml"><img alt="Rust CI" src="https://github.com/moderubias/nodix/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/moderubias/nodix/blob/main/Cargo.toml"><img alt="Rust edition 2024" src="https://img.shields.io/badge/Rust-2024-345269"></a>
  <a href="https://github.com/moderubias/nodix/blob/main/docs/README-LICENSING.md"><img alt="Kiyoshima Open License profile" src="https://img.shields.io/badge/Kiyoshima-Open%20License-087f76"></a>
  <a href="https://github.com/moderubias/nodix/blob/main/LICENSE"><img alt="MIT or Apache 2.0" src="https://img.shields.io/badge/SPDX-MIT%20or%20Apache--2.0-345269"></a>
</p>

<p align="center">
  <a href="https://docs.rs/nodix"><strong>API reference</strong></a> ·
  <a href="https://github.com/moderubias/nodix/blob/main/docs/design.md">Graph guide</a> ·
  <a href="https://github.com/moderubias/nodix/blob/main/docs/topology.md">Topology</a> ·
  <a href="https://github.com/moderubias/nodix/tree/main/examples">Examples</a> ·
  <a href="https://github.com/moderubias/nodix/blob/main/docs/benchmarks.md">Benchmarks</a> ·
  <a href="https://github.com/moderubias/nodix/releases/latest">Latest release</a>
</p>

**Nodix** provides graph traversal, compact sparse storage and computational topology for Rust.
Use your own adjacency provider or build a compressed sparse row (CSR) graph.
The default build has no third-party runtime dependencies.

```sh
cargo add nodix
```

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

## Choose an operation

| Task | API | Example |
| --- | --- | --- |
| Traverse an existing graph | `Neighbors`, `Pet`, `Bfs` | [Storage adapters](https://github.com/moderubias/nodix/blob/main/examples/interop.rs) |
| Read an earlier revision with a work limit | `Journal`, `Search` | [Versioned graph](https://github.com/moderubias/nodix/blob/main/examples/memory.rs) · [Guide](https://github.com/moderubias/nodix/blob/main/docs/memory.md) |
| Track cycles and cavities over F₂ | `Filtration`, `FlagComplex` | [Flag persistence](https://github.com/moderubias/nodix/blob/main/examples/topology.rs) |
| Aggregate node features | `MessagesExt` | [Incoming messages](https://github.com/moderubias/nodix/blob/main/examples/messages.rs) |
| Analyze edge signals over the reals | `HodgeExt` | [Circulation across scales](https://github.com/moderubias/nodix/blob/main/examples/hodge.rs) |

Enable the experimental `memory` module in your own project with Rust's standard library and `nodix-core` only.

```sh
cargo add nodix@0.1.2 --no-default-features --features memory
```

From the repository root, run `cargo run --no-default-features --features memory --example memory`.

## Performance

[CSR and BFS](https://github.com/moderubias/nodix/blob/main/docs/benchmarks.md) · [Persistent homology](https://github.com/moderubias/nodix/blob/main/docs/topology-benchmarks.md) · [Revisioned queries](https://github.com/moderubias/nodix/blob/main/docs/memory-benchmarks.md)

The benchmarks compare identical traversal orders or persistence intervals before timing.
The revisioned workloads report query work separately from replay, packing, and operator construction.

## Choose a build

The default build uses only Nodix crates. Set `default-features = false` to select
individual modules. The standalone [nodix-core](https://crates.io/crates/nodix-core) crate supports `no_std`.

| Feature | Default | Provides |
| --- | :---: | --- |
| `csr` | Yes | Directed and undirected graphs, borrowed CSR, attributes, and key maps |
| `algo` | Yes | Lazy BFS, reusable traversal buffers, and graph cycle rank |
| `topology` | Yes | Flag persistence, directed path homology, discrete homology, and chordless motifs |
| `petgraph` | No | Borrowed adapters and traversal of Nodix CSR with petgraph |
| `kernix` | No | Sparse message passing and, with `topology`, Hodge operators on edge signals |
| `memory` | No | Experimental revisioned graphs and bounded search. Add `csr` for packed snapshots and `kernix` for checked operators |
| `lean` | No | Lean 4 reachability certificates for small graphs |

## Development

```sh
just ci
just bench-memory
```

[Contributing](https://github.com/moderubias/nodix/blob/main/CONTRIBUTING.md) · [API status and roadmap](https://github.com/moderubias/nodix/blob/main/docs/evolution.md) · [Lean proofs](https://github.com/moderubias/nodix/blob/main/proofs/Lune.lean)

## License

Nodix uses the **[Kiyoshima Open License](https://github.com/moderubias/nodix/blob/main/docs/README-LICENSING.md)** profile.
Choose the [MIT License](https://github.com/moderubias/nodix/blob/main/LICENSES/MIT.txt) or the [Apache License 2.0](https://github.com/moderubias/nodix/blob/main/LICENSES/Apache-2.0.txt).

The [license passport](https://github.com/moderubias/nodix/blob/main/KIYOSHIMA.json) records `MIT OR Apache-2.0` for tools and adds no extra conditions.
See the [licensing notice](https://github.com/moderubias/nodix/blob/main/LICENSE).

Copyright © 2026 Akayo Kiyoshima.
