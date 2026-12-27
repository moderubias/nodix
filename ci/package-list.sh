#!/usr/bin/env bash
# Inspect Cargo's public file selection without building or uploading packages.
set -euo pipefail
files=$(cargo package --locked --allow-dirty --list -p nodix)
if grep -Eq '^([.]local|[.]serena|target|[.]git)/' <<< "$files"; then
    echo "Unexpected local files in the facade package" >&2
    exit 1
fi
for name in README.md LICENSE KIYOSHIMA.json LICENSES/MIT.txt LICENSES/Apache-2.0.txt \
    docs/assets/nodix.svg docs/README-LICENSING.md docs/memory.md examples/memory.rs \
    src/memory/{mod,journal,packed,math,search}.rs; do
    grep -Fxq "$name" <<< "$files" || { echo "Missing from package: $name" >&2; exit 1; }
done
