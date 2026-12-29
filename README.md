# mondf — MilesONerd Dotfiles

A small dotfiles manager written in Rust: one binary and one `dotfiles.toml`.
Still in development.

Repository: <https://gitlab.com/MilesONerd/mondf> · Mirror: <https://github.com/MilesONerd/mondf>

## Install

Each [release](https://github.com/MilesONerd/mondf/releases) has binaries named
`mondf-<arch>-<system>`:

| System | Architectures |
|---|---|
| Linux (static musl) | `x86_64`, `aarch64`, `riscv64` |
| macOS | `x86_64`, `aarch64` |
| FreeBSD 15.1 | `x86_64`, `aarch64` |
| OpenBSD 8.0 | `x86_64`, `aarch64`, `riscv64` |
| NetBSD 11 | `x86_64`, `aarch64` |
| DragonFly BSD 6.4 | `x86_64` |

[Verify](#verify-a-release) the download, then:

```sh
install -m 755 mondf-x86_64-linux-musl ~/.local/bin/mondf   # pick your platform
```

## Packages

Releases also carry `.deb` and `.rpm` packages for `x86_64`, `aarch64` and `riscv64`. They are built
without self-update, as are the `-packaged` binaries meant for package recipes.

The macOS `-packaged` binaries are meant for Homebrew. Write the formula into a tap checkout:

```sh
scripts/packaging/homebrew/formula.sh <version> ../homebrew-tap
```

For the AUR, generate a `PKGBUILD`:

```sh
export MAINTAINER="Name <email>"
scripts/packaging/arch/pkgbuild-bin.sh <version>   # mondf-bin, from a signed release
scripts/packaging/arch/pkgbuild-git.sh             # mondf-git
```

## Update

```sh
mondf update --dry-run   # only tells whether there is a new version
mondf update
```

It downloads the latest release with `curl`, `wget`, `fetch` or `ftp`, checks the signature with
`ssh-keygen` and then the BLAKE3 checksum, and replaces the binary. Nothing changes if any step
fails.

Packagers disable it with `--no-default-features`, and may set `MONDF_PACKAGE_MANAGER` to name the
package manager in the message:

```sh
MONDF_PACKAGE_MANAGER=pacman cargo build --release --locked --no-default-features
```

## Build

Requires Rust 1.88 or newer and a C compiler.

```sh
cargo build --release --locked
cp target/release/mondf ~/.local/bin/
```

## Verify a release

Releases are signed with an SSH key listed in [`allowed_signers`](allowed_signers). Get that file
from the repository, not from the release. Download the binary, `SHA256SUMS` and `SHA256SUMS.sig`,
check the signature, then the checksum:

```sh
ssh-keygen -Y verify -f allowed_signers -I projects@milesonerd.aleeas.com \
  -n file -s SHA256SUMS.sig < SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
b3sum --check BLAKE3SUMS   # alternative; reports the files you did not download as missing
```

## Usage

```sh
mondf init
mondf add ~/.config/kitty --source config/kitty
mondf status
mondf apply --dry-run
```

| Command | What it does |
|---|---|
| `status` | shows the state of each file |
| `apply` | repo → target |
| `capture` | target → repo |
| `diff` | compares repo and target |
| `add` | declares a file or directory |
| `untrack` | stops managing an item, leaving real files behind |
| `prune` | removes orphans |
| `init` | creates the dotfiles directory |
| `update` | installs the latest signed release |

| Option | What it does |
|---|---|
| `-n`, `--dry-run` | shows what would happen, writes nothing |
| `--force` | overwrites diverged files, after showing and backing them up |
| `--repo <path>` | uses this dotfiles directory |
| `--profile <name>` | uses this profile |
| `-h`, `--help` / `-V`, `--version` | help and version |

`add` also takes `--mode`, `--name` and `--source`; `untrack` takes `--keep-source`.

## Example `dotfiles.toml`

```toml
[profile.linux]
os = "linux"

[[dot]]
name = "zshrc"
source = "zsh/zshrc"
target = ".zshrc"
mode = "copy"   # symlink (default), copy or capture-only
```

`apply` updates a copy without `--force` only if the target is unchanged since the last sync;
`capture` does the same in the other direction. Diverged files need `--force`.

## Permissions

Use `permissions` and `dir_permissions` to keep modes such as `600` and `700`. Read the
[limitations](docs/specification.md#permission-limitations) first.

## Documentation

- [Specification](docs/specification.md)
- [Contributing](CONTRIBUTING.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)

## License

MIT OR Apache-2.0.
