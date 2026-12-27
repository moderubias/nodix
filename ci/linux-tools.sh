#!/usr/bin/env bash
# Pinned upstream Linux x86_64 releases, used only on the hosted runner.
set -euo pipefail
: "${RUNNER_TEMP:?}" "${GITHUB_PATH:?}"
tools="$RUNNER_TEMP/nodix-tools"
mkdir -p "$tools"
cd "$tools"

fetch() {
    curl --proto '=https' -fLsS --retry 3 "$1" -o "$2"
    printf '%s  %s\n' "$3" "$2" | sha256sum --check -
}

fetch https://github.com/casey/just/releases/download/1.59.0/just-1.59.0-x86_64-unknown-linux-musl.tar.gz just.tar.gz \
    409044617b6f06517c1035e55ca38c8c856ff8b650e41bc2aa1ef82d5903a23e
tar -xzf just.tar.gz just
echo "$tools" >> "$GITHUB_PATH"

if [[ ${1:-} == reference ]]; then
    fetch https://github.com/astral-sh/uv/releases/download/0.13.13/uv-x86_64-unknown-linux-gnu.tar.gz uv.tar.gz \
        f5721ccf97321af0b405ca7d615a830a332848e3dfb293bcd93e95c829ab37a9
    tar -xzf uv.tar.gz --strip-components=1 uv-x86_64-unknown-linux-gnu/uv
    fetch https://github.com/leanprover/lean4/releases/download/v4.37.1/lean-4.37.1-linux.tar.zst lean.tar.zst \
        dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1
    tar --zstd -xf lean.tar.zst
    echo "$tools/lean-4.37.1-linux/bin" >> "$GITHUB_PATH"
fi
