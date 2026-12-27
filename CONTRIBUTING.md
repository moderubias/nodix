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

## Revisioned graph checks

The [workflow](.github/workflows/ci.yml) and the local entry point use the
same `just ci` recipe. The reference environment is Rust 1.99.1, just 1.59.0,
two Cargo build jobs and a bare-metal `thumbv7em-none-eabi` target for
`nodix-core`. Install that target for your active toolchain before running CI.

```sh
rustup target add thumbv7em-none-eabi
export CARGO_BUILD_JOBS=2
just ci
just bench-memory
just bench-memory-full
```

The main job checks [feature isolation](ci/features.sh), runs the memory
examples, exercises the smoke workloads without timing thresholds, and
builds an [external consumer](ci/consumer.sh) in a separate workspace.
`just bench-memory-full` runs the extended workloads on explicit request.
See [measurements](docs/memory-benchmarks.md) and [API status](docs/evolution.md).

The manually dispatched reference job uses Lean 4.37.1, uv 0.13.13 and
Python 3.14.10. The isolated environments pin GUDHI 3.13.0, NumPy 2.5.5,
SciPy 1.18.1 and Ripser.py 0.7.1. The Linux bootstrap verifies upstream
archive digests before extraction. No workflow publishes packages, tags or
artifacts. Validate YAML locally with `actionlint .github/workflows/ci.yml`
and check the scripts with `shellcheck ci/*.sh`. Neither command executes
a GitHub-hosted run.

See the [local verification matrix](docs/verification.md) for the scope of each check.
