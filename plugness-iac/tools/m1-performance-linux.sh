#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --offline --locked -p iac-protocol --example m1_performance
target=${CARGO_TARGET_DIR:-../target}
ulimit -v 262144
exec timeout 180 "$target/debug/examples/m1_performance"
