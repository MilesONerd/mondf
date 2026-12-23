# mondf — MilesONerd Dotfiles

A small dotfiles manager written in Rust: one binary and one `dotfiles.toml`.
Still in development (0.1.0).

Repository: <https://gitlab.com/MilesONerd/mondf> · Mirror: <https://github.com/MilesONerd/mondf>

## Build

Requires Rust 1.88 or newer and a C compiler.

```sh
cargo build --release --locked
cp target/release/mondf ~/.local/bin/
```

## Verify a release

Download the binary with `SHA256SUMS` or `BLAKE3SUMS`, then run one of:

```sh
sha256sum --check --ignore-missing SHA256SUMS
b3sum --check BLAKE3SUMS   # needs both binaries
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

Nothing is overwritten without `--force`, except when no content would be lost.

## Documentation

- [Specification](docs/specification.md)
- [Contributing](CONTRIBUTING.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)

## License

MIT OR Apache-2.0.
