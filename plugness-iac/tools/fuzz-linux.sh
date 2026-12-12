#!/bin/sh
set -eu
# Build first, outside the runtime memory cap. Intended for Linux CI/containers.
seconds=${1:-60}
case "$seconds" in ''|*[!0-9]*|0) echo 'positive seconds required' >&2; exit 2;; esac
cd "$(dirname "$0")/.."
cargo build --offline --locked -p iac-syntax --example syntax_fuzz
target=${CARGO_TARGET_DIR:-../target}
# Address-space cap is stronger than RSS sampling and includes allocator growth.
ulimit -v 262144
exec timeout "$((seconds + 15))" "$target/debug/examples/syntax_fuzz" "$seconds"
