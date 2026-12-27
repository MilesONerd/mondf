# mondf specification

mondf (MilesONerd Dotfiles) is a small dotfiles manager written in Rust, shipped as a single
binary. This document describes what the current code does.

## Repository

All declarations live in `dotfiles.toml` at the root of the dotfiles directory. No version control
system is required. The directory is found in this order:

1. `--repo <path>`
2. `MONDF_REPO`
3. a `dotfiles.toml` in the current directory or one of its parents
4. `~/.dotfiles/`

## `dotfiles.toml`

```toml
[profile.linux]
os = "linux"

[[dot]]
name = "zshrc"
source = "zsh/zshrc"
target = ".zshrc"
mode = "copy"
```

| Field | Required | Meaning |
|---|---|---|
| `name` | yes | unique item name, used by the CLI |
| `source` | yes | file or directory, relative to the repo |
| `target` | yes | relative to home, or absolute |
| `targets` | no | per-OS target, keyed by OS; replaces `target` |
| `mode` | no | `symlink` (default), `copy` or `capture-only` |
| `profiles` | no | profiles where the item applies; empty means all |
| `permissions` | no | octal mode for `copy` targets |
| `dir_permissions` | no | octal mode for the directories of a directory item; needs owner `rwx` |

`os` is one of `linux`, `freebsd`, `openbsd`, `netbsd`, `dragonfly` or `macos`. The profile is taken from
`--profile`, then `MONDF_PROFILE`, then the running system. Unknown fields, duplicate names,
duplicate targets, `..` in paths and symlinks outside home are errors.

Directory items are handled file by file. Extra files at the target are ignored.

## Permission limitations

- `permissions` is one value per item. If the files of a directory item need different modes, `add`
  warns and records nothing; declare the sensitive file as a separate item.
- `add` records what it finds. With `umask 002`, new files are `664`, so that value is recorded:
  review `dotfiles.toml` afterwards.
- `permissions` only applies to `copy` items. A symlink has the mode of the file in the repo, and
  `capture-only` targets are never changed.
- `dir_permissions` covers the item root and the subdirectories that hold its files, never the
  directories above the item.
- Git keeps only the executable bit. Declare any other mode that must survive a clone.
- Releases up to 0.3.0 reject a `dotfiles.toml` that uses `dir_permissions`. Update every machine
  that shares the repo before using it.

## State

`$XDG_STATE_HOME/mondf/state.lock` (default `~/.local/state`) records each synced file, keyed by
repo and target, with its BLAKE3 hash. Timestamps are RFC 3339 in UTC.

The file carries a format `version`, currently `1`; a file without it is version 1. mondf refuses
any other version and leaves the file untouched. Releases up to 0.2.0 ignore the field and drop it
when they save.

## Divergence

The target type is checked first, without following links. For `copy` and `capture-only`, the repo
(R), target (T) and last sync (S) hashes are then compared:

| Case | Status |
|---|---|
| R = T | `ok` |
| R ≠ S, T = S | `repo-changed` |
| R = S, T ≠ S | `target-changed` |
| R, S and T all differ | `conflict` |
| no S, R ≠ T | `never-synced` |

Other states: `missing`, `broken-link`, `wrong-type`, `perms-changed`, `source-missing`,
`orphaned` and `error`.

## Commands

| Command | Behaviour |
|---|---|
| `status` | shows name, mode, state and target; writes nothing |
| `apply` | repo → target; never writes `capture-only` targets |
| `capture` | target → repo, for `copy` and `capture-only` |
| `diff` | unified diff of diverged copies |
| `add <path>` | copies into the repo and declares the item, recording unusual modes |
| `untrack <item...>` | stops managing items |
| `prune` | removes orphan links and state entries; never deletes copies |
| `init [path]` | creates a commented `dotfiles.toml` |
| `update` | installs the latest signed release; `-n` only checks |

Options: `-n`/`--dry-run`, `--force`, `--profile`, `--repo`, `--version` and `--help`. `add` also takes
`--mode`, `--name` and `--source`; `untrack` takes `--keep-source`.

Exit codes: `0` clean, `1` divergence, refusal or per-file error, `2` usage or configuration error.

### `untrack`

A real file at the target is never overwritten. Links into the repo, and missing targets of
`symlink` and `copy` items, are replaced by real files. The source is deleted when its content
stays installed. Diverged sources are kept and the diff is shown; `--force` moves them to the
backup. `--keep-source` keeps everything, and a source shared with another item is never deleted.

## Safety

- Diverged files are only overwritten with `--force`. Without it, `apply` and `capture` replace a
  file only if it is unchanged since the last sync, or when no content would be lost.
- `--force` shows what will be lost and backs it up under `mondf/backup/` in the state directory.
- A directory that holds the repo or the backups is never moved.
- Copies are written to a temporary file and renamed.
- `add` refuses known sensitive paths, such as `.ssh`, `.gnupg`, `.aws` and shell history.
- Only `update` uses the network, and only when called. It verifies the SSH signature with the key
  built into the binary, then the checksum, and refuses older versions. Builds without the
  `self-update` feature have no update code.
- mondf uses no version control and no privilege escalation.

## Out of scope

Templates, package installation, secrets, hooks, watch daemons and Windows.
