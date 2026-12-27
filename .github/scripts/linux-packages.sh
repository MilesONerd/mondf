#!/bin/sh
# Usage: linux-packages.sh <target> <arch> <deb arch>
# Builds without self-update and adds that binary, the .deb and the .rpm to dist/.
set -eu
target=$1 arch=$2 deb_arch=$3
CARGO_TARGET_DIR=target/packaged cargo build --release --locked --target "$target" --no-default-features
binary=target/packaged/$target/release/mondf
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
sh scripts/packaging/deb.sh "$binary" "$version" "$deb_arch" pkg
sh scripts/packaging/rpm.sh "$binary" "$version" "$arch" pkg
sh .github/scripts/package.sh "$binary" "mondf-$arch-linux-musl-packaged"
for file in pkg/*; do
  sh .github/scripts/package.sh "$file" "${file#pkg/}"
done
