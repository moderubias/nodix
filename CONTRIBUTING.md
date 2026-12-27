# Contributing to Nodix

Use stable Rust with Cargo, rustfmt, and Clippy. Run commands from the workspace root.
The default library build has no third-party dependencies. Tests and benchmarks also
exercise external implementations.

## Local checks

```sh
cargo test --workspace --all-features
just ci
```

The [justfile](justfile) runs formatting checks, feature-specific builds, Clippy,
tests, documentation with warnings denied, and executable examples. For a focused
test run, use `cargo test -p nodix-topology --test persistence`.

## Independent checks

| Command | Requirements | What it checks |
| --- | --- | --- |
| `just gudhi` | uv | Flag H₀–H₂ and extended H₁ against GUDHI on 256 graphs |
| `just lean` | Lean 4 on PATH | A concrete reachability certificate and the [link-reduction lemmas](proofs/Lune.lean) |
| `just bench` | Rust | [CSR and BFS](docs/benchmarks.md) |
| `just bench-topology` | Rust | [Flag, discrete, and extended persistence](docs/topology-benchmarks.md) |
| `just compare-topology` | uv | The same flag barcodes and timings with GUDHI and Ripser.py |

The Python checks use isolated environments. Lean is needed to check the proofs,
not to generate a certificate. See the [benchmark protocol](docs/topology-benchmarks.md)
for the optional SNAP dataset.

## Changes to algorithms

State the graph model, coefficient field, and handling of ties in the relevant
documentation. Include a small example with a known answer. For optimizations,
keep an independent correctness check and report the input size, distribution,
and measurement method. Separate construction time from repeated queries.
