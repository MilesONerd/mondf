#!/bin/sh
# Usage: package.sh <built binary> <asset name>
# Copies the binary to dist/ and records its BLAKE3 sum.
set -eu
mkdir -p dist
cp "$1" "dist/$2"
cargo build --release --locked -p mondf-state --example b3sum
cd dist
../target/release/examples/b3sum "$2" > "SUMS.$2"
