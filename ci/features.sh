#!/usr/bin/env bash
# Check the facade in isolation. Workspace feature unification can hide missing gates.
set -euo pipefail

cargo check --locked --no-default-features
cargo check --locked --lib
cargo check --locked --lib --all-features
cargo check --locked -p nodix-core --no-default-features --target thumbv7em-none-eabi
for feature in csr algo topology kernix petgraph lean memory; do
    cargo check --locked --lib --no-default-features --features "$feature"
done
for features in csr,algo memory,csr memory,algo memory,kernix memory,petgraph memory,topology memory,lean \
    memory,csr,petgraph memory,csr,topology memory,csr,kernix memory,csr,topology,kernix; do
    cargo check --locked --lib --no-default-features --features "$features"
done
for mode in default minimal memory; do
    flags=()
    if [[ $mode != default ]]; then flags+=(--no-default-features); fi
    if [[ $mode == memory ]]; then flags+=(--features memory); fi
    deps=$(cargo tree --locked -p nodix -e normal --prefix none "${flags[@]}" | awk '{print $1}')
    while read -r name; do
        case "$name" in
            nodix|nodix-core) ;;
            nodix-algo|nodix-csr|nodix-topology) [[ $mode == default ]] || exit 1 ;;
            *) echo "Unexpected dependency in $mode build: $name" >&2; exit 1 ;;
        esac
    done <<< "$deps"
done
