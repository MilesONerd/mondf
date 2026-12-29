#!/bin/sh
# Writes the PKGBUILD of mondf-bin for a published release.
# Usage: MAINTAINER="Name <email>" pkgbuild-bin.sh <version> [outdir]
set -eu
[ $# -ge 1 ] || { echo "usage: $0 <version> [outdir]" >&2; exit 2; }
: "${MAINTAINER:?set MAINTAINER=\"Name <email>\"}"
version=${1#v}
out=${2:-mondf-bin}
root=$(cd "$(dirname "$0")/../../.." && pwd)
release="https://github.com/MilesONerd/mondf/releases/download/v$version"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fetch() { curl -fsSL --proto '=https' -o "$work/$2" "$1"; }

# Checksums are only trusted after the signature.
fetch "$release/SHA256SUMS" SHA256SUMS
fetch "$release/SHA256SUMS.sig" SHA256SUMS.sig
ssh-keygen -Y verify -f "$root/allowed_signers" -I projects@milesonerd.aleeas.com \
  -n file -s "$work/SHA256SUMS.sig" < "$work/SHA256SUMS"

sum() {
  found=$(awk -v name="$1" '$2 == name { print $1 }' "$work/SHA256SUMS")
  [ -n "$found" ] || { echo "the release has no $1" >&2; exit 1; }
  printf '%s' "$found"
}
x86_64=$(sum mondf-x86_64-linux-musl-packaged)
aarch64=$(sum mondf-aarch64-linux-musl-packaged)
riscv64=$(sum mondf-riscv64-linux-musl-packaged)

raw="https://raw.githubusercontent.com/MilesONerd/mondf/v$version"
fetch "$raw/LICENSE-MIT" LICENSE-MIT
license=$(sha256sum "$work/LICENSE-MIT" | cut -d' ' -f1)
fetch "$raw/LICENSE-APACHE" LICENSE-APACHE
license_apache=$(sha256sum "$work/LICENSE-APACHE" | cut -d' ' -f1)

mkdir -p "$out"
cat > "$out/PKGBUILD" <<PKGBUILD
# Maintainer: $MAINTAINER
pkgname=mondf-bin
pkgver=$version
pkgrel=1
pkgdesc='Small dotfiles manager (prebuilt binary)'
arch=('x86_64' 'aarch64' 'riscv64')
url='https://gitlab.com/MilesONerd/mondf'
license=('MIT OR Apache-2.0')
provides=('mondf')
conflicts=('mondf')
options=('!strip')
source=("LICENSE-MIT-\$pkgver::$raw/LICENSE-MIT" "LICENSE-APACHE-\$pkgver::$raw/LICENSE-APACHE")
source_x86_64=("mondf-\$pkgver-x86_64::$release/mondf-x86_64-linux-musl-packaged")
source_aarch64=("mondf-\$pkgver-aarch64::$release/mondf-aarch64-linux-musl-packaged")
source_riscv64=("mondf-\$pkgver-riscv64::$release/mondf-riscv64-linux-musl-packaged")
sha256sums=('$license' '$license_apache')
sha256sums_x86_64=('$x86_64')
sha256sums_aarch64=('$aarch64')
sha256sums_riscv64=('$riscv64')

package() {
  install -Dm755 "\$srcdir/mondf-\$pkgver-\$CARCH" "\$pkgdir/usr/bin/mondf"
  install -Dm644 "\$srcdir/LICENSE-MIT-\$pkgver" "\$pkgdir/usr/share/licenses/\$pkgname/LICENSE-MIT"
  install -Dm644 "\$srcdir/LICENSE-APACHE-\$pkgver" "\$pkgdir/usr/share/licenses/\$pkgname/LICENSE-APACHE"
}
PKGBUILD
command -v makepkg >/dev/null && (cd "$out" && makepkg --printsrcinfo > .SRCINFO) || echo "run: makepkg --printsrcinfo > .SRCINFO"
echo "wrote $out/PKGBUILD"
