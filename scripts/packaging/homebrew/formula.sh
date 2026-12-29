#!/bin/sh
# Writes Formula/mondf.rb for a published release.
# Usage: formula.sh <version> [tap directory]
set -eu
[ $# -ge 1 ] || { echo "usage: $0 <version> [tap directory]" >&2; exit 2; }
version=${1#v}
tap=${2:-.}
root=$(cd "$(dirname "$0")/../../.." && pwd)
release="https://github.com/MilesONerd/mondf/releases/download/v$version"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for file in SHA256SUMS SHA256SUMS.sig; do
  curl -fsSL --proto '=https' -o "$work/$file" "$release/$file"
done
# Checksums are only trusted after the signature.
ssh-keygen -Y verify -f "$root/allowed_signers" -I projects@milesonerd.aleeas.com \
  -n file -s "$work/SHA256SUMS.sig" < "$work/SHA256SUMS"

sum() {
  found=$(awk -v name="$1" '$2 == name { print $1 }' "$work/SHA256SUMS")
  [ -n "$found" ] || { echo "the release has no $1" >&2; exit 1; }
  printf '%s' "$found"
}
arm=$(sum mondf-aarch64-macos-packaged)
intel=$(sum mondf-x86_64-macos-packaged)
linux_arm=$(sum mondf-aarch64-linux-musl-packaged)
linux_intel=$(sum mondf-x86_64-linux-musl-packaged)

mkdir -p "$tap/Formula"
cat > "$tap/Formula/mondf.rb" <<FORMULA
class Mondf < Formula
  desc "Small dotfiles manager"
  homepage "https://gitlab.com/MilesONerd/mondf"
  version "$version"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "$release/mondf-aarch64-macos-packaged", using: :nounzip
      sha256 "$arm"
    end

    on_intel do
      url "$release/mondf-x86_64-macos-packaged", using: :nounzip
      sha256 "$intel"
    end
  end

  on_linux do
    on_arm do
      url "$release/mondf-aarch64-linux-musl-packaged", using: :nounzip
      sha256 "$linux_arm"
    end

    on_intel do
      url "$release/mondf-x86_64-linux-musl-packaged", using: :nounzip
      sha256 "$linux_intel"
    end
  end

  def install
    bin.install Dir["mondf-*"].first => "mondf"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/mondf --version")
  end
end
FORMULA
echo "wrote $tap/Formula/mondf.rb"
