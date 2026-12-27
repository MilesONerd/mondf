#!/bin/sh
# Usage: deb.sh <binary> <version> <amd64|arm64|riscv64> <outdir>
# The binary must be built with --no-default-features.
set -eu
[ $# -eq 4 ] || { echo "usage: $0 <binary> <version> <arch> <outdir>" >&2; exit 2; }
binary=$1 version=$2 arch=$3
mkdir -p "$4"
out=$(cd "$4" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
maintainer=${MAINTAINER:-"MilesONerd <projects@milesonerd.aleeas.com>"}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022
chmod 755 "$work"
mkdir -p "$work/DEBIAN" "$work/usr/bin" "$work/usr/share/doc/mondf"
cp "$binary" "$work/usr/bin/mondf"
chmod 755 "$work/usr/bin/mondf"
cat "$root/LICENSE-MIT" "$root/LICENSE-APACHE" > "$work/usr/share/doc/mondf/copyright"
cat > "$work/DEBIAN/control" <<CONTROL
Package: mondf
Version: $version
Architecture: $arch
Maintainer: $maintainer
Section: utils
Priority: optional
Homepage: https://gitlab.com/MilesONerd/mondf
Description: small dotfiles manager
 Symlinks or copies dotfiles declared in a single dotfiles.toml.
CONTROL
dpkg-deb --root-owner-group --build "$work" "$out/mondf_${version}_${arch}.deb"
