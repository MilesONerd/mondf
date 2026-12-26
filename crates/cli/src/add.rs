//! `mondf add`: brings a file or directory into the repo and declares it.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use mondf_engine::{self as engine, Entry};
use mondf_model::{Mode, Os, active_items, select_profile};
use mondf_plan::Action;
use mondf_state::State;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use crate::{Args, Result};

/// Small explicit list of paths that never enter the repo.
fn sensitive(path: &Path) -> bool {
    let has = |names: &[&str]| path.components().any(|c| names.iter().any(|n| c.as_os_str() == *n));
    has(&[".ssh", ".gnupg", ".aws", ".netrc", ".git-credentials"])
        || has(&[
            ".bash_history",
            ".zsh_history",
            ".sh_history",
            ".python_history",
            ".histfile",
            "fish_history",
        ])
        || path.ends_with("gh/hosts.yml")
        || path.ends_with("cargo/credentials.toml")
        || path.ends_with(".cargo/credentials.toml")
        || path.ends_with(".docker/config.json")
}

/// Regular files under `root`, relative to it (empty if `root` is a file).
fn collect(root: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let path = if rel.as_os_str().is_empty() { root.to_path_buf() } else { root.join(rel) };
    if sensitive(&path) {
        return Err(format!("sensitive path, refused: {}", path.display()).into());
    }
    let meta = fs::symlink_metadata(&path)?;
    if meta.is_dir() {
        for e in fs::read_dir(&path)? {
            let name = e?.file_name();
            if ![".git", ".hg", ".fossil", ".pijul"].iter().any(|v| name == *v) {
                collect(root, &rel.join(name), out)?;
            }
        }
    } else if meta.is_file() {
        out.push(rel.to_path_buf());
    } else {
        return Err(format!("not a regular file or directory: {}", path.display()).into());
    }
    Ok(())
}

/// `~/.config/kitty` -> `config/kitty`.
fn mirrored(target: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in target.components().filter_map(|c| match c {
        Component::Normal(n) => Some(n),
        _ => None,
    }) {
        match c.to_str().and_then(|s| s.strip_prefix('.')) {
            Some(s) if out.as_os_str().is_empty() => out.push(s),
            _ => out.push(c),
        }
    }
    out
}

fn ask(default: &Path) -> Result<PathBuf> {
    if !io::stdin().is_terminal() {
        return Err("not a terminal, pass --source".into());
    }
    print!("path in repo [{}]: ", default.display());
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(match line.trim() {
        "" => default.to_path_buf(),
        s => s.into(),
    })
}

/// The one mode shared by all `paths`, if it is worth declaring.
fn unusual_mode(paths: &[PathBuf], common: &[u32], field: &str) -> Result<Option<u32>> {
    let mut modes = BTreeSet::new();
    for path in paths {
        modes.insert(fs::metadata(path)?.permissions().mode() & 0o777);
    }
    if modes.iter().all(|m| common.contains(m)) {
        return Ok(None);
    }
    match (modes.len(), modes.first()) {
        (1, Some(&mode)) => Ok(Some(mode)),
        _ => {
            eprintln!("warning: modes differ, {field} not recorded");
            Ok(None)
        }
    }
}

fn declare(
    text: &str,
    name: &str,
    source: &str,
    target: &str,
    mode: Mode,
    modes: [Option<u32>; 2],
) -> Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    let dots = doc
        .entry("dot")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("`dot` in dotfiles.toml is not a [[dot]] list")?;
    let mut t = Table::new();
    t["name"] = value(name);
    t["source"] = value(source);
    t["target"] = value(target);
    match mode {
        Mode::Symlink => {}
        Mode::Copy => t["mode"] = value("copy"),
        Mode::CaptureOnly => t["mode"] = value("capture-only"),
    }
    for (field, bits) in ["permissions", "dir_permissions"].into_iter().zip(modes) {
        if let Some(bits) = bits {
            t[field] = value(format!("{bits:03o}"));
        }
    }
    dots.push(t);
    Ok(doc.to_string())
}

pub fn run(args: &Args, repo: &Path, home: &Path, os: Os, state_file: &Path) -> Result<()> {
    let [input] = args.names.as_slice() else {
        return Err("usage: mondf add <path>".into());
    };
    let mode = match args.mode.as_deref() {
        None | Some("symlink") => Mode::Symlink,
        Some("copy") => Mode::Copy,
        Some("capture-only") => Mode::CaptureOnly,
        Some(m) => return Err(format!("unknown mode: {m}").into()),
    };
    // `components` normalizes `./` and trailing slashes without following links.
    let path: PathBuf = std::env::current_dir()?.join(input).components().collect();
    if path.components().any(|c| c == Component::ParentDir) {
        return Err("use a path without `..`".into());
    }
    if fs::symlink_metadata(&path)?.is_symlink() {
        return Err("the path is a symlink".into());
    }
    let real = fs::canonicalize(&path)?;
    if real.starts_with(repo) || repo.starts_with(&real) {
        return Err("the path overlaps the repo".into());
    }
    if sensitive(&real) {
        return Err(format!("sensitive path, refused: {}", real.display()).into());
    }
    let mut files = Vec::new();
    collect(&path, Path::new(""), &mut files)?;
    files.sort();

    let text = fs::read_to_string(repo.join("dotfiles.toml"))?;
    let cfg = mondf_config::parse(&text)?;
    if let Some(d) = engine::declared(repo, &cfg, home)?
        .iter()
        .find(|d| d.starts_with(&path) || path.starts_with(d))
    {
        return Err(format!("already declared: {}", d.display()).into());
    }

    let target = path.strip_prefix(home).unwrap_or(&path).to_path_buf();
    let name = args
        .name
        .clone()
        .or_else(|| {
            let file = path.file_name()?.to_str()?;
            Some(file.trim_start_matches('.').to_string())
        })
        .ok_or("pass --name")?;
    let default = mirrored(&target);
    let source = match &args.source {
        Some(s) => s.clone(),
        None => ask(&default)?,
    };
    if source.is_absolute() || source.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("--source must be a path relative to the repo".into());
    }
    if fs::symlink_metadata(repo.join(&source)).is_ok() {
        return Err(format!("already in the repo: {}", source.display()).into());
    }
    let mut up = repo.join(&source);
    while up.pop() && up != repo {
        if up.is_symlink() {
            return Err("--source goes through a symlink".into());
        }
    }

    let utf8 = |p: &Path| p.to_str().map(str::to_owned).ok_or("path is not UTF-8");
    let under = |rel: &Path| {
        if rel.as_os_str().is_empty() { path.clone() } else { path.join(rel) }
    };
    let file_paths: Vec<PathBuf> = files.iter().map(|f| under(f)).collect();
    let permissions = match mode {
        Mode::Copy => unusual_mode(&file_paths, &[0o644, 0o755], "permissions")?,
        _ => None,
    };
    let dir_permissions = if path.is_dir() && mode != Mode::CaptureOnly {
        let dirs: BTreeSet<&Path> = files.iter().flat_map(|f| f.ancestors().skip(1)).collect();
        let dir_paths: Vec<PathBuf> = dirs.into_iter().map(under).collect();
        unusual_mode(&dir_paths, &[0o755], "dir_permissions")?.filter(|m| m & 0o700 == 0o700)
    } else {
        None
    };
    let updated = declare(
        &text,
        &name,
        &utf8(&source)?,
        &utf8(&target)?,
        mode,
        [permissions, dir_permissions],
    )?;
    // Validate the new declaration before writing anything.
    let new_cfg = mondf_config::parse(&updated)?;
    let profile = select_profile(&new_cfg, args.profile.as_deref(), os)
        .map_err(|e| format!("profile: {e}"))?;
    let active = active_items(&new_cfg, profile, home).map_err(|e| format!("declaration: {e}"))?;

    // Loaded before anything is written: an unreadable state must leave the repo untouched.
    let mut state = State::load(state_file)?;
    for rel in &files {
        println!("add             {name:<12} {}", source.join(rel).display());
    }
    if args.dry_run {
        return Ok(());
    }

    let dest_root = repo.join(&source);
    let tmp = repo.join(".dotfiles.toml.mondf");
    let write = || -> Result<()> {
        for rel in &files {
            let join = |base: &Path| {
                if rel.as_os_str().is_empty() { base.to_path_buf() } else { base.join(rel) }
            };
            let to = join(&dest_root);
            fs::create_dir_all(to.parent().ok_or("path has no parent directory")?)?;
            fs::copy(join(&path), &to)?;
        }
        // Temporary file plus rename, so dotfiles.toml is always whole.
        fs::write(&tmp, &updated)?;
        fs::rename(&tmp, repo.join("dotfiles.toml"))?;
        Ok(())
    };
    if let Err(e) = write() {
        // `dest_root` did not exist before: removing it undoes only what this `add` created.
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(&dest_root).or_else(|_| fs::remove_dir_all(&dest_root));
        return Err(e);
    }

    let added: Vec<_> = active.into_iter().filter(|a| a.item.name == name).collect();
    let entries: Vec<Entry> = engine::expand(repo, &added)?;
    for entry in &entries {
        // Same content as the repo: replacing it with a link loses nothing.
        if mode == Mode::Symlink {
            engine::execute(repo, entry, Action::Replace { backup: false }, Path::new(""))?;
        }
        engine::record(repo, &mut state, entry)?;
        state.save(state_file)?;
    }
    Ok(())
}
