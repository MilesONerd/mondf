//! Reads the disk, asks `mondf-plan` what to do and does it.

use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use mondf_model::{Active, Config, Mode};
use mondf_plan::{Action, Facts, Found, Status};
use mondf_state::{Record, State, encode, hash_file};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("two files point to {}", .0.display())]
    Collision(PathBuf),
    #[error("{} holds the repo or the backup directory; refusing to move it", .0.display())]
    Protected(PathBuf),
    #[error("item '{0}': dir_permissions needs a directory source")]
    NotADirectory(String),
}

fn at<T>(path: &Path, r: io::Result<T>) -> Result<T, Error> {
    r.map_err(|source| Error::Io { path: path.into(), source })
}

/// A concrete file, expanded from an item.
#[derive(Debug)]
pub struct Entry {
    pub item: String,
    pub mode: Mode,
    pub source: PathBuf,
    pub source_rel: PathBuf,
    pub dest: PathBuf,
    pub permissions: Option<u32>,
}

fn walk(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> Result<(), Error> {
    for e in at(dir, fs::read_dir(dir))? {
        let e = at(dir, e)?;
        let name = e.file_name();
        if [".git", ".hg", ".fossil", ".pijul"].iter().any(|v| name == *v) {
            continue;
        }
        if at(&e.path(), e.file_type())?.is_dir() {
            walk(&e.path(), &rel.join(&name), out)?;
        } else {
            out.push(rel.join(&name));
        }
    }
    Ok(())
}

/// `repo` must be absolute and canonical.
pub fn expand(repo: &Path, active: &[Active]) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for a in active {
        let root = repo.join(&a.item.source);
        let files = if root.is_dir() {
            let mut files = Vec::new();
            walk(&root, Path::new(""), &mut files)?;
            files.sort();
            files
        } else {
            vec![PathBuf::new()]
        };
        for rel in files {
            // `join("")` would append a trailing slash.
            let join = |base: &Path| {
                if rel.as_os_str().is_empty() { base.to_path_buf() } else { base.join(&rel) }
            };
            let dest = join(&a.dest);
            if !seen.insert(dest.clone()) {
                return Err(Error::Collision(dest));
            }
            out.push(Entry {
                item: a.item.name.clone(),
                mode: a.item.mode,
                source: join(&root),
                source_rel: join(&a.item.source),
                dest,
                permissions: a.item.permissions,
            });
        }
    }
    Ok(out)
}

/// Targets declared for any profile or OS, used to find orphans.
pub fn declared(repo: &Path, cfg: &Config, home: &Path) -> Result<HashSet<PathBuf>, Error> {
    let mut out = HashSet::new();
    for item in &cfg.items {
        for target in std::iter::once(&item.target).chain(item.targets.values()) {
            let one = [Active { item, dest: home.join(target) }];
            out.extend(expand(repo, &one)?.into_iter().map(|e| e.dest));
        }
    }
    Ok(out)
}

/// A link in a parent directory of the target that leads into the repo.
fn parent_link(repo: &Path, dest: &Path) -> Option<PathBuf> {
    let mut parents: Vec<&Path> = dest.ancestors().skip(1).collect();
    parents.reverse();
    parents
        .into_iter()
        .find(|p| p.is_symlink() && fs::canonicalize(p).is_ok_and(|c| c.starts_with(repo)))
        .map(Path::to_path_buf)
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

fn found(entry: &Entry) -> Result<Found, Error> {
    let dest = &entry.dest;
    let meta = match fs::symlink_metadata(dest) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Missing),
        Err(e) => return at(dest, Err(e)),
    };
    if meta.is_symlink() {
        let to = at(dest, fs::read_link(dest))?;
        let to = dest.parent().map_or(to.clone(), |p| p.join(&to));
        Ok(Found::Link { to_source: same_file(&to, &entry.source), dangling: !dest.exists() })
    } else if meta.is_file() {
        Ok(Found::File(at(dest, hash_file(dest))?))
    } else {
        Ok(Found::Other)
    }
}

pub fn facts(repo: &Path, state: &State, entry: &Entry) -> Result<Facts, Error> {
    let source = if entry.source.is_file() {
        Some(at(&entry.source, hash_file(&entry.source))?)
    } else {
        None
    };
    let last = state
        .repos
        .get(&key(repo))
        .and_then(|r| r.files.get(&key(&entry.dest)))
        .and_then(|r| r.hash.as_deref())
        .and_then(mondf_state::decode);
    Ok(Facts {
        mode: entry.mode,
        repo: source,
        found: found(entry)?,
        last,
        parent_into_repo: parent_link(repo, &entry.dest).is_some(),
    })
}

pub fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn file_mode(path: &Path) -> Result<u32, Error> {
    Ok(at(path, fs::metadata(path))?.permissions().mode() & 0o7777)
}

/// Current and expected mode of the target, if they differ.
pub fn wrong_permissions(entry: &Entry, f: &Facts) -> Result<Option<(u32, u32)>, Error> {
    if entry.mode != Mode::Copy || mondf_plan::status(f) != Status::Ok {
        return Ok(None);
    }
    let now = file_mode(&entry.dest)?;
    let want = match entry.permissions {
        Some(p) => p,
        None if file_mode(&entry.source)? & 0o111 != 0 => now | 0o100,
        None => now & !0o111,
    };
    Ok((want != now).then_some((now, want)))
}

fn temp_path(dest: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(dest.file_name().unwrap_or_default());
    name.push(format!(".mondf{}", std::process::id()));
    dest.with_file_name(name)
}

fn make_parent(path: &Path) -> Result<(), Error> {
    match path.parent() {
        Some(p) => at(p, fs::create_dir_all(p)),
        None => Ok(()),
    }
}

/// Temporary file in the same directory, mode set, then rename.
fn atomic_copy(from: &Path, to: &Path, mode: u32) -> Result<(), Error> {
    make_parent(to)?;
    let data = at(from, fs::read(from))?;
    let tmp = temp_path(to);
    let mut file = at(&tmp, fs::OpenOptions::new().write(true).create_new(true).open(&tmp))?;
    let result = file
        .set_permissions(fs::Permissions::from_mode(mode))
        .and_then(|()| file.write_all(&data))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&tmp, to));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    at(to, result)
}

fn atomic_link(source: &Path, dest: &Path) -> Result<(), Error> {
    make_parent(dest)?;
    let tmp = temp_path(dest);
    at(&tmp, symlink(source, &tmp))?;
    let result = fs::rename(&tmp, dest);
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    at(dest, result)
}

pub fn backup(path: &Path, dir: &Path) -> Result<(), Error> {
    let to = dir.join(path.strip_prefix("/").unwrap_or(path));
    make_parent(&to)?;
    if path.is_symlink() {
        let link = at(path, fs::read_link(path))?;
        at(&to, symlink(link, &to))
    } else {
        at(path, fs::copy(path, &to)).map(drop)
    }
}

/// Canonical form of a path that may not exist yet.
fn resolve(path: &Path) -> PathBuf {
    if let Ok(p) = fs::canonicalize(path) {
        return p;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => resolve(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Copies a tree keeping symlinks. Fails on special files, which cannot be copied.
fn copy_tree(from: &Path, to: &Path) -> Result<(), Error> {
    let meta = at(from, fs::symlink_metadata(from))?;
    if meta.is_dir() {
        at(to, fs::create_dir(to))?;
        for e in at(from, fs::read_dir(from))? {
            let name = at(from, e)?.file_name();
            copy_tree(&from.join(&name), &to.join(&name))?;
        }
        at(to, fs::set_permissions(to, meta.permissions()))
    } else if meta.is_symlink() {
        let link = at(from, fs::read_link(from))?;
        at(to, symlink(link, to))
    } else if meta.is_file() {
        at(from, fs::copy(from, to)).map(drop)
    } else {
        at(from, Err(io::Error::other("special file, move it by hand")))
    }
}

/// Moves `path` into the backup directory, copying first if it is on another filesystem.
fn move_to_backup(repo: &Path, path: &Path, dir: &Path) -> Result<(), Error> {
    let real = resolve(path);
    if resolve(repo).starts_with(&real) || resolve(dir).starts_with(&real) {
        return Err(Error::Protected(path.into()));
    }
    let to = dir.join(path.strip_prefix("/").unwrap_or(path));
    make_parent(&to)?;
    match fs::rename(path, &to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            // Nothing is removed unless the whole copy succeeded.
            copy_tree(path, &to)?;
            at(path, fs::remove_dir_all(path))
        }
        result => at(path, result),
    }
}

/// Replaces whatever link sits at the target with a real copy of the source.
pub fn materialize(entry: &Entry) -> Result<(), Error> {
    let mode = match entry.permissions {
        Some(p) => p,
        None => file_mode(&entry.source)?,
    };
    atomic_copy(&entry.source, &entry.dest, mode)
}

/// A directory of an item that declares `dir_permissions`.
#[derive(Debug)]
pub struct Dir {
    pub item: String,
    pub dest: PathBuf,
    pub mode: u32,
}

/// The target directories whose mode mondf controls: the item root and those holding its files.
pub fn dirs(repo: &Path, active: &[Active]) -> Result<Vec<Dir>, Error> {
    let mut out = Vec::new();
    for a in active {
        let Some(mode) = a.item.dir_permissions else { continue };
        if a.item.mode == Mode::CaptureOnly {
            continue;
        }
        let root = repo.join(&a.item.source);
        if root.is_file() {
            return Err(Error::NotADirectory(a.item.name.clone()));
        }
        if !root.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        walk(&root, Path::new(""), &mut files)?;
        let relative: BTreeSet<&Path> = files.iter().flat_map(|f| f.ancestors().skip(1)).collect();
        for rel in relative {
            let dest = if rel.as_os_str().is_empty() { a.dest.clone() } else { a.dest.join(rel) };
            out.push(Dir { item: a.item.name.clone(), dest, mode });
        }
    }
    Ok(out)
}

/// Current mode of a directory, if it differs. Links and absent directories are left alone.
pub fn wrong_dir_permissions(repo: &Path, dir: &Dir) -> Option<u32> {
    let meta = fs::symlink_metadata(&dir.dest).ok()?;
    if !meta.is_dir() || parent_link(repo, &dir.dest).is_some() {
        return None;
    }
    // Inherited setgid and sticky bits only count when the declaration mentions special bits.
    let mask = if dir.mode > 0o777 { 0o7777 } else { 0o777 };
    let now = meta.permissions().mode() & mask;
    (now != dir.mode).then_some(now)
}

pub fn set_permissions(path: &Path, mode: u32) -> Result<(), Error> {
    at(path, fs::set_permissions(path, fs::Permissions::from_mode(mode)))
}

pub fn execute(repo: &Path, entry: &Entry, action: Action, backups: &Path) -> Result<(), Error> {
    let write = || -> Result<(), Error> {
        if entry.mode == Mode::Symlink {
            atomic_link(&entry.source, &entry.dest)
        } else {
            let mode = match entry.permissions {
                Some(p) => p,
                None => file_mode(&entry.source)?,
            };
            atomic_copy(&entry.source, &entry.dest, mode)
        }
    };
    match action {
        Action::Nothing | Action::Record | Action::Refuse => Ok(()),
        Action::Create => write(),
        Action::Replace { backup: keep } => {
            // Directories and special files cannot be overwritten: they are moved away.
            let meta = fs::symlink_metadata(&entry.dest);
            let movable = meta.is_ok_and(|m| !m.is_file() && !m.is_symlink());
            if movable {
                move_to_backup(repo, &entry.dest, backups)?;
            } else if keep {
                backup(&entry.dest, backups)?;
            }
            write()
        }
        Action::ReplaceParent => {
            if let Some(link) = parent_link(repo, &entry.dest) {
                backup(&link, backups)?;
                at(&link, fs::remove_file(&link))?;
            }
            write()
        }
        Action::Capture { backup: keep } => {
            if keep {
                backup(&entry.source, backups)?;
            }
            atomic_copy(&entry.dest, &entry.source, file_mode(&entry.dest)?)
        }
    }
}

/// Records the file as synced if it is `ok` now.
/// Returns `true` if the state changed.
pub fn record(repo: &Path, state: &mut State, entry: &Entry) -> Result<bool, Error> {
    let f = facts(repo, state, entry)?;
    if mondf_plan::status(&f) != Status::Ok {
        return Ok(false);
    }
    let hash = (entry.mode != Mode::Symlink).then(|| f.repo.map(encode)).flatten();
    let kind = match entry.mode {
        Mode::Symlink => "symlink",
        Mode::Copy => "copy",
        Mode::CaptureOnly => "capture-only",
    };
    let files = &mut state.repos.entry(key(repo)).or_default().files;
    let dest = key(&entry.dest);
    if files.get(&dest).is_some_and(|r| r.hash == hash && r.kind == kind && r.item == entry.item) {
        return Ok(false);
    }
    files.insert(
        dest,
        Record {
            item: entry.item.clone(),
            source: key(&entry.source_rel),
            kind: kind.into(),
            hash,
            synced_at: mondf_state::now(),
        },
    );
    Ok(true)
}

/// Unified diff from `old` to `new`; `None` if the contents match.
pub fn unified(old: &Path, new: &Path) -> Result<Option<String>, Error> {
    let a = at(old, fs::read(old))?;
    let b = at(new, fs::read(new))?;
    if a == b {
        return Ok(None);
    }
    let text = |v: &[u8]| {
        (!v.contains(&0)).then(|| std::str::from_utf8(v).ok().map(str::to_owned)).flatten()
    };
    let (Some(a), Some(b)) = (text(&a), text(&b)) else {
        return Ok(Some(format!("binary files differ: {} and {}\n", old.display(), new.display())));
    };
    let diff = similar::TextDiff::from_lines(&a, &b);
    let out = diff.unified_diff().header(&key(old), &key(new)).to_string();
    Ok(Some(out))
}

/// Removes an orphan link only if it still points to the recorded source.
/// Returns `true` if it removed it (or would, under `dry_run`).
pub fn remove_orphan_link(
    repo: &Path,
    dest: &Path,
    source_rel: &str,
    dry_run: bool,
) -> Result<bool, Error> {
    let ours = parent_link(repo, dest).is_none()
        && fs::read_link(dest).is_ok_and(|to| to == repo.join(source_rel));
    if ours && !dry_run {
        at(dest, fs::remove_file(dest))?;
    }
    Ok(ours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_tree_keeps_links_and_contents() {
        let root = std::env::temp_dir().join(format!("mondf-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/sub")).unwrap();
        fs::write(root.join("a/sub/f"), "x").unwrap();
        symlink("sub/f", root.join("a/l")).unwrap();
        copy_tree(&root.join("a"), &root.join("b")).unwrap();
        assert_eq!(fs::read_to_string(root.join("b/sub/f")).unwrap(), "x");
        assert_eq!(fs::read_link(root.join("b/l")).unwrap(), Path::new("sub/f"));
        fs::remove_dir_all(&root).unwrap();
    }
}
