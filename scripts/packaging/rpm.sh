#!/bin/sh
# Usage: rpm.sh <binary> <version> <x86_64|aarch64|riscv64> <outdir>
# The binary must be built with --no-default-features.
set -eu
[ $# -eq 4 ] || { echo "usage: $0 <binary> <version> <arch> <outdir>" >&2; exit 2; }
version=$2 arch=$3
mkdir -p "$4"
out=$(cd "$4" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/SOURCES" "$work/SPECS"
cp "$1" "$work/SOURCES/mondf"
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$work/SOURCES/"
cat > "$work/SPECS/mondf.spec" <<SPEC
# The binary is prebuilt and already stripped.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

Name: mondf
Version: $version
Release: 1
Summary: Small dotfiles manager
License: MIT OR Apache-2.0
URL: https://gitlab.com/MilesONerd/mondf
AutoReqProv: no

%description
Symlinks or copies dotfiles declared in a single dotfiles.toml.

%install
install -Dm755 %{_sourcedir}/mondf %{buildroot}/usr/bin/mondf
install -Dm644 %{_sourcedir}/LICENSE-MIT %{buildroot}/usr/share/licenses/mondf/LICENSE-MIT
install -Dm644 %{_sourcedir}/LICENSE-APACHE %{buildroot}/usr/share/licenses/mondf/LICENSE-APACHE

%files
/usr/bin/mondf
%license /usr/share/licenses/mondf/LICENSE-MIT
%license /usr/share/licenses/mondf/LICENSE-APACHE
SPEC
rpmbuild -bb --quiet --define "_topdir $work" --target "$arch-linux" "$work/SPECS/mondf.spec"
cp "$work/RPMS/$arch/mondf-$version-1.$arch.rpm" "$out/"
