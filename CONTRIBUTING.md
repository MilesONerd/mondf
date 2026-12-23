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

## License

Unless you state otherwise, contributions are licensed under MIT OR Apache-2.0, without any
additional terms or conditions.
