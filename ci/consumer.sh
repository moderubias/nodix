#!/usr/bin/env bash
# A separate Cargo workspace with no feature inheritance or local patches.
set -euo pipefail

root=$(pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/src"
cp examples/memory.rs "$tmp/src/main.rs"
cat > "$tmp/Cargo.toml" <<TOML
[workspace]
resolver = "3"
[package]
name = "memory-client"
edition = "2024"
version = "0.0.0"
publish = false
[dependencies]
nodix = { path = '$root', default-features = false, features = ["memory"] }
TOML
cd "$tmp"
unset CARGO_TARGET_DIR
cargo generate-lockfile --offline
cargo run --offline --locked
deps=$(cargo tree --locked --offline --prefix none -e normal | awk '{print $1}')
if [[ $deps != $'memory-client\nnodix\nnodix-core' ]]; then
    echo "Unexpected external dependency tree: $deps" >&2
    exit 1
fi
