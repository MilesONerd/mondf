# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.0] - 2026-12-29

### Added

- `add` records `permissions` (for `copy`) and `dir_permissions` when modes are not the usual
  `644` and `755`.
- `.deb` and `.rpm` packages in releases, and scripts that write the `mondf-bin` and `mondf-git`
  `PKGBUILD` files.
- macOS binaries without self-update, and a script that writes the Homebrew formula.
- `update` command, verifying the release signature and checksum. Packagers can disable it by
  building without the `self-update` feature.
- `dir_permissions` field for the directories of a directory item. Releases up to 0.3.0 reject a
  `dotfiles.toml` that uses it.

### Changed

- `status` and `apply` show the current and expected mode when permissions differ.

## [0.3.0] - 2026-12-26

### Added

- DragonFly BSD support.
- `-n` as a short form of `--dry-run`.
- CI and release binaries for Linux, macOS, FreeBSD, OpenBSD, NetBSD and DragonFly BSD on
  several architectures.
- Format `version` in `state.lock`. Existing files are read as version 1, and unknown versions are
  refused.

## [0.2.0] - 2026-12-23

### Added

- `untrack` command: restores real files and removes the item from the repo.
- `--version` / `-V` flag.
- `SHA256SUMS` file in releases, next to `BLAKE3SUMS`.
- SSH signature verification for releases, using `allowed_signers`.

### Changed

- `--force` now replaces a directory target, moving it to the backup first.

## [0.1.0] - 2026-12-23

### Added

- `init`, `status`, `apply`, `capture`, `diff`, `add` and `prune` commands.
- `symlink`, `copy` and `capture-only` modes, with per-OS `targets`.
- Three-hash divergence classification using BLAKE3.
- Backup before `--force`, with a preview of the content that will be lost.
- GitHub Actions CI (Linux and FreeBSD) and draft releases with `BLAKE3SUMS`.
