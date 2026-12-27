ci:
    cargo fmt --all --check
    cargo check --locked --no-default-features
    cargo check --locked --no-default-features --features topology
    cargo check --locked --no-default-features --features kernix
    cargo check --locked --no-default-features --features csr,algo
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked
    cargo test --locked --workspace --all-features
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
    cargo run --locked --example interop --features petgraph
    cargo run --locked --example messages --features kernix
    cargo run --locked --example topology
    cargo run --locked --no-default-features --features topology,kernix --example hodge

lean:
    mkdir -p target
    cargo run --locked --quiet --example certificate --features lean > target/Nodix.lean
    lean target/Nodix.lean
    lean proofs/Lune.lean

bench:
    cargo bench --locked --bench compare

# Independent optional numerical oracle, isolated from the Rust dependency tree.
gudhi:
    uv run --isolated --no-project --with gudhi==3.13.0 --with numpy==2.5.5 cargo test --locked -p nodix-topology --test gudhi -- --ignored --nocapture

bench-topology:
    cargo bench --locked -p nodix-topology --bench filtrations

compare-topology:
    NODIX_COMPARE=1 uv run --with ripser==0.7.1 --with scipy==1.18.1 --isolated --no-project --with gudhi==3.13.0 --with numpy==2.5.5 cargo bench --locked -p nodix-topology --bench filtrations
