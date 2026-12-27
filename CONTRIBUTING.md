# Contributing to mondf

Thanks for helping. Participation follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Where

Development happens on [GitLab](https://gitlab.com/MilesONerd/mondf); GitHub is a mirror. Send a
merge request on GitLab, or patches made with `git format-patch`.

## Setup

The toolchain is pinned in `rust-toolchain.toml`; the minimum supported Rust version is 1.88. You
also need a C compiler.

Before sending a change, run:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

## Changes

- Write code, comments and documentation in English.
- Use [Conventional Commits](https://www.conventionalcommits.org/), e.g. `feat(cli): add --version`.
- Add user-visible changes to `[Unreleased]` in `CHANGELOG.md`.
- Add tests for behaviour changes, especially anything that writes or deletes files.
- Update `docs/specification.md` when behaviour changes.

## Dependencies

Open an issue before adding or updating a dependency, including crates, system packages and GitHub
Actions. Include the repository link, what you checked and any new transitive dependencies. Wait
for explicit approval. GitHub Actions are pinned by commit SHA.

## Releasing

1. Date the `[Unreleased]` section of `CHANGELOG.md`, set `version` in `Cargo.toml`, then commit.
2. Push a `v*` tag and wait for the draft release.
3. In an empty directory, download the assets and check them, then sign and publish:

```sh
gh release download <tag> --repo MilesONerd/mondf
sha256sum --check SHA256SUMS
ssh-keygen -Y sign -f ~/.ssh/mondf_release -n file SHA256SUMS
ssh-keygen -Y sign -f ~/.ssh/mondf_release -n file BLAKE3SUMS   # used by `mondf update`
gh release upload <tag> SHA256SUMS.sig BLAKE3SUMS.sig --repo MilesONerd/mondf
gh release edit <tag> --repo MilesONerd/mondf --draft=false
```

## License

Unless you state otherwise, contributions are licensed under MIT OR Apache-2.0, without any
additional terms or conditions.
