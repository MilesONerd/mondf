#!/bin/sh
# Usage: macos-packages.sh <x86_64|aarch64>
# Adds a binary without self-update to dist/, for the Homebrew tap.
set -eu
arch=$1
CARGO_TARGET_DIR=target/packaged MONDF_PACKAGE_MANAGER=Homebrew \
  cargo build --release --locked --no-default-features
sh .github/scripts/package.sh target/packaged/release/mondf "mondf-$arch-macos-packaged"
