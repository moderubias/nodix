ci:
    cargo fmt --all --check
    bash ci/features.sh
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked
    cargo test --locked --workspace --all-features
    cargo test --locked --no-default-features --features memory --test memory --test search
    cargo test --locked --no-default-features --features memory,csr --test packing --test causality --test revision_oracle
    cargo test --locked --no-default-features --features memory,csr,kernix --test memory_math
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
    cargo run --locked --example interop --features petgraph
    cargo run --locked --example messages --features kernix
    cargo run --locked --example topology
    cargo run --locked --no-default-features --features topology,kernix --example hodge
    bash ci/consumer.sh
    bash ci/package-list.sh
    cargo run --locked --no-default-features --features memory --example memory
    cargo run --locked --no-default-features --features memory,csr,topology,kernix --example memory_topology
    cargo test --locked --no-default-features --features memory,csr,kernix --bench memory --bench memory_alloc --quiet > /dev/null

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

# Optional machine-local commands, excluded from source control and packages.
import? '.local/recipes.just'

bench-memory:
    cargo bench --locked --no-default-features --features memory,csr,kernix --bench memory
    cargo bench --locked --no-default-features --features memory,csr --bench memory_alloc

bench-memory-full:
    NODIX_EXTENDED=1 just bench-memory
