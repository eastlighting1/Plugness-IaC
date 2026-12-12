#!/bin/sh
set -eu
seconds=${1:-60}
case "$seconds" in ''|*[!0-9]*|0) echo 'positive seconds required' >&2; exit 2;; esac
cd "$(dirname "$0")/.."
cargo build --offline --locked -p iac-loader --example loader_fuzz
target=${CARGO_TARGET_DIR:-../target}
ulimit -v 262144
exec timeout "$((seconds + 15))" "$target/debug/examples/loader_fuzz" "$seconds"
