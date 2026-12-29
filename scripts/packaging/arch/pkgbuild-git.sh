#!/bin/sh
# Writes the PKGBUILD of mondf-git.
# Usage: MAINTAINER="Name <email>" pkgbuild-git.sh [outdir]
#
# pkgver() computes the version from the latest commit at build time,
# so new commits do not need a new PKGBUILD.
set -eu
: "${MAINTAINER:?set MAINTAINER=\"Name <email>\"}"
out=${1:-mondf-git}
mkdir -p "$out"
{
  printf '# Maintainer: %s\n' "$MAINTAINER"
  cat <<'PKGBUILD'
pkgname=mondf-git
pkgver=0
pkgrel=1
pkgdesc='Small dotfiles manager (latest commit)'
arch=('x86_64' 'aarch64' 'riscv64')
url='https://gitlab.com/MilesONerd/mondf'
license=('MIT OR Apache-2.0')
depends=('gcc-libs' 'glibc')
makedepends=('cargo' 'git')
provides=('mondf')
conflicts=('mondf')
options=('!lto')
source=('mondf::git+https://gitlab.com/MilesONerd/mondf.git')
sha256sums=('SKIP')

pkgver() {
  cd mondf
  git describe --long --tags --abbrev=7 | sed 's/^v//;s/\([^-]*-g\)/r\1/;s/-/./g'
}

prepare() {
  cd mondf
  export RUSTUP_TOOLCHAIN=stable
  cargo fetch --locked --target "$(rustc -vV | sed -n 's/host: //p')"
}

build() {
  cd mondf
  export RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=target MONDF_PACKAGE_MANAGER=pacman
  cargo build --frozen --release --no-default-features
}

check() {
  cd mondf
  export RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=target MONDF_PACKAGE_MANAGER=pacman
  cargo test --frozen --no-default-features
}

package() {
  cd mondf
  install -Dm755 target/release/mondf "$pkgdir/usr/bin/mondf"
  install -Dm644 LICENSE-MIT "$pkgdir/usr/share/licenses/$pkgname/LICENSE-MIT"
  install -Dm644 LICENSE-APACHE "$pkgdir/usr/share/licenses/$pkgname/LICENSE-APACHE"
}
PKGBUILD
} > "$out/PKGBUILD"
command -v makepkg >/dev/null && (cd "$out" && makepkg --printsrcinfo > .SRCINFO) || echo "run: makepkg --printsrcinfo > .SRCINFO"
echo "wrote $out/PKGBUILD"
