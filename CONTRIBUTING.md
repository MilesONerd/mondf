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

The version lives in two places: `version` under `[workspace.package]` in `Cargo.toml`, and the
heading in `CHANGELOG.md`. The date only goes in the changelog. `Cargo.lock` is updated by Cargo.

1. In `CHANGELOG.md`, add `## [X.Y.Z] - YYYY-MM-DD` right below `## [Unreleased]`.
2. Set `version = "X.Y.Z"` in `Cargo.toml`, then run:

```sh
cargo update --workspace
cargo test --locked
git commit -am "chore(release): X.Y.Z"
git push origin main
```

3. Once the mirror has the commit, run every platform and wait for it to pass:

```sh
gh workflow run build.yml --repo MilesONerd/mondf
gh run watch --repo MilesONerd/mondf
```

4. Tag, and wait for the draft release:

```sh
git tag vX.Y.Z
git push origin vX.Y.Z
```

5. In an empty directory, check the assets, sign the sums and publish:

```sh
gh release download vX.Y.Z --repo MilesONerd/mondf
sha256sum --check SHA256SUMS
ssh-keygen -Y sign -f ~/.ssh/mondf_release -n file SHA256SUMS
ssh-keygen -Y sign -f ~/.ssh/mondf_release -n file BLAKE3SUMS   # used by `mondf update`
gh release upload vX.Y.Z SHA256SUMS.sig BLAKE3SUMS.sig --repo MilesONerd/mondf
gh release edit vX.Y.Z --repo MilesONerd/mondf --draft=false
```

6. Update the packages, from the mondf checkout:

```sh
scripts/packaging/homebrew/formula.sh X.Y.Z ../homebrew-tap
MAINTAINER="Name <email>" scripts/packaging/arch/pkgbuild-bin.sh X.Y.Z
```

## License

Unless you state otherwise, contributions are licensed under MIT OR Apache-2.0, without any
additional terms or conditions.
