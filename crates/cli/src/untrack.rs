//! `mondf untrack`: stops managing an item without losing anything.
//!
//! A real file already at the target is never overwritten.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use mondf_engine::{self as engine, Entry};
use mondf_model::{Config, Item, Mode, Os, active_items, select_profile};
use mondf_plan::Found;
use mondf_state::State;
use toml_edit::DocumentMut;

use crate::{Args, Result, line};

/// Removes one `[[dot]]` block, keeping the comments that preceded it.
fn undeclare(text: &str, name: &str) -> Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    let dots = doc
        .get_mut("dot")
        .and_then(|d| d.as_array_of_tables_mut())
        .ok_or("`dot` in dotfiles.toml is not a [[dot]] list")?;
    let index = dots
        .iter()
        .position(|t| t.get("name").and_then(|n| n.as_str()) == Some(name))
        .ok_or("item not found in dotfiles.toml")?;
    let prefix = dots
        .get(index)
        .and_then(|t| t.decor().prefix())
        .and_then(|p| p.as_str())
        .filter(|p| p.contains('#'))
        .map(str::to_owned);
    dots.remove(index);
    let mut orphaned = None;
    if let Some(prefix) = prefix {
        match dots.get_mut(index) {
            Some(next) => {
                let old = next.decor().prefix().and_then(|p| p.as_str()).unwrap_or("").to_owned();
                next.decor_mut().set_prefix(prefix + &old);
            }
            None => orphaned = Some(prefix),
        }
    }
    if let Some(prefix) = orphaned {
        let trailing = doc.trailing().as_str().unwrap_or("").to_owned();
        doc.set_trailing(prefix + &trailing);
    }
    Ok(doc.to_string())
}

/// Another item reads the same source, or part of it.
fn shared(cfg: &Config, item: &Item) -> bool {
    cfg.items.iter().any(|o| {
        o.name != item.name
            && (o.source.starts_with(&item.source) || item.source.starts_with(&o.source))
    })
}

/// Deletes a source file and the directories it leaves empty.
fn delete_source(repo: &Path, source: &Path) -> Result<()> {
    fs::remove_file(source)?;
    let mut dir = source.parent();
    while let Some(d) = dir.filter(|d| *d != repo) {
        if fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
    Ok(())
}

pub fn run(args: &Args, repo: &Path, home: &Path, os: Os, state_dir: &Path) -> Result<bool> {
    if args.names.is_empty() {
        return Err("usage: mondf untrack <item>...".into());
    }
    let state_file = state_dir.join("state.lock");
    let stamp = format!("{}-{}", mondf_state::now().replace(':', ""), std::process::id());
    let backups = state_dir.join("backup").join(stamp);
    let names: BTreeSet<&String> = args.names.iter().collect();
    let mut clean = true;

    // Every name is checked before anything changes.
    let toml_file = repo.join("dotfiles.toml");
    let check = mondf_config::parse(&fs::read_to_string(&toml_file)?)?;
    let profile =
        select_profile(&check, args.profile.as_deref(), os).map_err(|e| format!("profile: {e}"))?;
    let active = active_items(&check, profile, home).map_err(|e| format!("declaration: {e}"))?;
    if let Some(n) = names.iter().find(|n| !active.iter().any(|a| &&a.item.name == *n)) {
        return Err(format!("no such item in this profile: {n}").into());
    }

    for name in names {
        let text = fs::read_to_string(&toml_file)?;
        let cfg = mondf_config::parse(&text)?;
        let active = active_items(&cfg, profile, home).map_err(|e| format!("declaration: {e}"))?;
        let mine: Vec<_> = active.into_iter().filter(|a| &a.item.name == name).collect();
        let Some(item) = mine.first().map(|a| a.item) else { continue };
        let updated = undeclare(&text, name)?;
        mondf_config::parse(&updated)?;

        let mut state = State::load(&state_file)?;
        let entries: Vec<Entry> = engine::expand(repo, &mine)?;
        let mut facts = Vec::new();
        for entry in &entries {
            let f = engine::facts(repo, &state, entry)?;
            if f.parent_into_repo {
                line("refused", entry);
                eprintln!("  a parent directory links into the repo; run `apply --force` first");
                facts.clear();
                clean = false;
                break;
            }
            facts.push(f);
        }
        if facts.len() != entries.len() {
            continue;
        }

        let keep_all = args.keep_source || shared(&cfg, item);
        let mut removable: Vec<(PathBuf, bool)> = Vec::new();
        for (entry, f) in entries.iter().zip(&facts) {
            let linked = matches!(f.found, Found::Link { to_source: true, .. });
            let writes = entry.mode != Mode::CaptureOnly;
            let restore = writes && f.repo.is_some() && (linked || f.found == Found::Missing);
            let same = matches!(f.found, Found::File(h) if Some(h) == f.repo);
            let differs = f.repo.is_some() && !same && !restore;

            line(if restore { "restore" } else { "untracked" }, entry);
            if differs {
                println!("  differs from the repo");
                if entry.dest.is_file()
                    && !linked
                    && let Some(diff) = engine::unified(&entry.source, &entry.dest)?
                {
                    print!("{diff}");
                }
            }
            // Restored before the declaration changes: a failure leaves the item tracked.
            if restore && !args.dry_run {
                engine::materialize(entry)?;
            }
            if f.repo.is_some() {
                if !keep_all && (same || restore) {
                    removable.push((entry.source.clone(), false));
                } else if !keep_all && args.force {
                    removable.push((entry.source.clone(), true));
                } else {
                    println!("  source kept at {}", entry.source_rel.display());
                }
            }
        }

        for (source, backup) in &removable {
            println!("  removing source {}", source.display());
            if !args.dry_run && *backup {
                engine::backup(source, &backups)?;
            }
        }
        if args.dry_run {
            continue;
        }
        let tmp = repo.join(".dotfiles.toml.mondf");
        fs::write(&tmp, &updated)?;
        fs::rename(&tmp, &toml_file)?;
        if let Some(r) = state.repos.get_mut(&engine::key(repo)) {
            for entry in &entries {
                r.files.remove(&engine::key(&entry.dest));
            }
        }
        state.save(&state_file)?;
        for (source, _) in &removable {
            delete_source(repo, source)?;
        }
        let applies =
            if item.profiles.is_empty() { cfg.profiles.len() } else { item.profiles.len() };
        if !removable.is_empty() && (applies > 1 || !item.targets.is_empty()) {
            println!("note: '{name}' also applies to other systems; their links to it will break");
        }
    }
    if backups.exists() {
        println!("backup in {}", backups.display());
    }
    Ok(clean)
}
