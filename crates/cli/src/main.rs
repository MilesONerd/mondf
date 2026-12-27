mod add;
mod untrack;
#[cfg(feature = "self-update")]
mod update;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mondf_engine::{self as engine, Entry};
use mondf_model::{Config, Mode, Os, active_items, select_profile};
use mondf_plan::{Action, Status};
use mondf_state::{Record, State};

const HELP: &str = "mondf - MilesONerd Dotfiles

usage: mondf <command> [item...]

commands:
  status              show the state of each file
  apply [item...]     repo -> target
  capture [item...]   target -> repo
  diff [item...]      compare repo and target
  prune [item...]     remove orphans
  add <path>          declare a file or directory
  untrack <item...>   stop managing items, leaving real files behind
  init [path]         create the dotfiles directory
  update              install the latest signed release

options:
  --mode <mode>  --name <name>  --source <path-in-repo>   (add)
  --keep-source                                           (untrack)
  --repo <path>  --profile <name>  -n, --dry-run  --force  -h, --help  -V, --version
";

const TEMPLATE: &str = "# mondf - https://gitlab.com/MilesONerd/mondf
# One profile per system, so the same repo works everywhere.
[profile.linux]
os = \"linux\"

[profile.freebsd]
os = \"freebsd\"

[profile.openbsd]
os = \"openbsd\"

[profile.netbsd]
os = \"netbsd\"

[profile.dragonfly]
os = \"dragonfly\"

[profile.macos]
os = \"macos\"

# [[dot]]
# name = \"zshrc\"
# source = \"zsh/zshrc\"
# target = \".zshrc\"
# mode = \"copy\"          # symlink (default), copy or capture-only
";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Args {
    command: String,
    names: Vec<String>,
    repo: Option<PathBuf>,
    profile: Option<String>,
    mode: Option<String>,
    name: Option<String>,
    source: Option<PathBuf>,
    dry_run: bool,
    keep_source: bool,
    force: bool,
}

fn parse_args() -> Result<Option<Args>> {
    use lexopt::prelude::*;
    let mut args = Args::default();
    let mut parser = lexopt::Parser::from_env();
    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => return Ok(None),
            Short('V') | Long("version") => {
                println!("mondf {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            Long("repo") => args.repo = Some(parser.value()?.into()),
            Long("profile") => args.profile = Some(parser.value()?.string()?),
            Long("mode") => args.mode = Some(parser.value()?.string()?),
            Long("name") => args.name = Some(parser.value()?.string()?),
            Long("source") => args.source = Some(parser.value()?.into()),
            Short('n') | Long("dry-run") => args.dry_run = true,
            Long("keep-source") => args.keep_source = true,
            Long("force") => args.force = true,
            Value(v) if args.command.is_empty() => args.command = v.string()?,
            Value(v) => args.names.push(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    Ok((!args.command.is_empty()).then_some(args))
}

fn current_os() -> Result<Os> {
    Ok(match env::consts::OS {
        "linux" => Os::Linux,
        "freebsd" => Os::FreeBsd,
        "openbsd" => Os::OpenBsd,
        "netbsd" => Os::NetBsd,
        "dragonfly" => Os::DragonFly,
        "macos" => Os::MacOs,
        other => return Err(format!("unsupported system: {other}").into()),
    })
}

fn var(name: &str) -> Option<PathBuf> {
    env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn find_repo(flag: Option<PathBuf>, home: &Path) -> Result<PathBuf> {
    let cwd = env::current_dir()?;
    let explicit =
        flag.map(|p| (p, "--repo")).or_else(|| var("MONDF_REPO").map(|p| (p, "MONDF_REPO")));
    let chosen = match explicit {
        Some((path, origin)) => {
            if !path.join("dotfiles.toml").is_file() {
                let msg = format!("no dotfiles.toml in {} (from {origin})", path.display());
                return Err(format!("{msg}; run `mondf init {}`", path.display()).into());
            }
            path
        }
        None => {
            let default = home.join(".dotfiles");
            let has_toml = |p: &Path| p.join("dotfiles.toml").is_file();
            let found = cwd.ancestors().chain([default.as_path()]).find(|p| has_toml(p));
            found.map(Path::to_path_buf).ok_or_else(|| {
                format!(
                    "no dotfiles.toml found; looked in {} and its parents, then in {}; run `mondf init`",
                    cwd.display(),
                    default.display()
                )
            })?
        }
    };
    Ok(fs::canonicalize(chosen)?)
}

fn init(args: &Args, home: &Path) -> Result<()> {
    let dir = args
        .names
        .first()
        .map(PathBuf::from)
        .or_else(|| args.repo.clone())
        .unwrap_or_else(|| home.join(".dotfiles"));
    let file = dir.join("dotfiles.toml");
    if file.exists() {
        println!("already exists: {}", file.display());
    } else if args.dry_run {
        println!("would create: {}", file.display());
    } else {
        fs::create_dir_all(&dir)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?
            .write_all(TEMPLATE.as_bytes())?;
        println!("created: {}", file.display());
    }
    Ok(())
}

fn label(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::Missing => "missing",
        Status::BrokenLink => "broken-link",
        Status::WrongType => "wrong-type",
        Status::RepoChanged => "repo-changed",
        Status::TargetChanged => "target-changed",
        Status::Conflict => "conflict",
        Status::NeverSynced => "never-synced",
        Status::SourceMissing => "source-missing",
    }
}

fn line(tag: &str, e: &Entry) {
    println!("{tag:<15} {:<12} {:<12} {}", e.item, mode_name(e.mode), e.dest.display());
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Symlink => "symlink",
        Mode::Copy => "copy",
        Mode::CaptureOnly => "capture-only",
    }
}

fn preview(entry: &Entry, action: Action) -> Result<()> {
    if let Ok(to) = fs::read_link(&entry.dest) {
        println!("  the target is a link to {}", to.display());
    } else if entry.dest.is_dir() {
        println!("  the target is a directory; it will be moved to the backup with:");
        for e in fs::read_dir(&entry.dest)? {
            println!("    {}", e?.file_name().to_string_lossy());
        }
    } else if entry.dest.is_file() {
        let (old, new) = match action {
            Action::Capture { .. } => (&entry.source, &entry.dest),
            _ => (&entry.dest, &entry.source),
        };
        if let Some(text) = engine::unified(old, new)? {
            print!("{text}");
        }
    }
    Ok(())
}

fn orphans(repo: &Path, cfg: &Config, home: &Path, state: &State) -> Result<Vec<(String, Record)>> {
    let declared = engine::declared(repo, cfg, home)?;
    let files = state.repos.get(&engine::key(repo)).map(|r| &r.files);
    Ok(files
        .into_iter()
        .flatten()
        .filter(|(dest, _)| !declared.contains(Path::new(dest)))
        .map(|(dest, record)| (dest.clone(), record.clone()))
        .collect())
}

fn prune(args: &Args, repo: &Path, cfg: &Config, home: &Path, state: &mut State) -> Result<()> {
    for (dest, record) in orphans(repo, cfg, home, state)? {
        if !args.names.is_empty() && !args.names.contains(&record.item) {
            continue;
        }
        let removed = record.kind == "symlink"
            && engine::remove_orphan_link(repo, Path::new(&dest), &record.source, args.dry_run)?;
        let tag = if removed { "link-removed" } else { "forgotten" };
        println!("{tag:<15} {:<12} {:<12} {dest}", record.item, record.kind);
        if !args.dry_run
            && let Some(r) = state.repos.get_mut(&engine::key(repo))
        {
            r.files.remove(&dest);
        }
    }
    Ok(())
}

/// Handles one file. `Ok(false)` if it diverges or was refused.
fn handle(
    args: &Args,
    repo: &Path,
    state: &mut State,
    entry: &Entry,
    backups: &Path,
) -> Result<bool> {
    let facts = engine::facts(repo, state, entry)?;
    let status = mondf_plan::status(&facts);
    let perms = engine::wrong_permissions(entry, &facts)?;

    if args.command == "diff" {
        if entry.mode != Mode::Symlink
            && entry.source.is_file()
            && entry.dest.is_file()
            && let Some(text) = engine::unified(&entry.source, &entry.dest)?
        {
            print!("{text}");
            return Ok(false);
        }
        return Ok(true);
    }

    if args.command == "status" {
        let tag = match perms {
            Some((now, want)) => format!("perms-changed ({now:03o} -> {want:03o})"),
            None => label(status).to_string(),
        };
        line(&tag, entry);
        return Ok(tag == "ok");
    }

    let action = if args.command == "apply" {
        mondf_plan::apply(&facts, args.force)
    } else {
        mondf_plan::capture(&facts, args.force)
    };
    let verb = match action {
        Action::Create => Some("create"),
        Action::Replace { backup: false } => Some("replace"),
        Action::Replace { backup: true } => Some("force"),
        Action::ReplaceParent => Some("replace-parent"),
        Action::Capture { .. } => Some("capture"),
        Action::Refuse => Some("refused"),
        Action::Nothing | Action::Record => None,
    };
    // Announced before writing.
    if let Some(verb) = verb {
        line(verb, entry);
    }
    if action == Action::Refuse {
        eprintln!("  reason: {}", label(status));
        return Ok(false);
    }
    if let (Some((now, mode)), "apply") = (perms, args.command.as_str()) {
        line(&format!("permissions ({now:03o} -> {mode:03o})"), entry);
        if !args.dry_run {
            engine::set_permissions(&entry.dest, mode)?;
        }
    }
    // With --force, show what gets lost before writing.
    if matches!(action, Action::Replace { backup: true } | Action::Capture { backup: true }) {
        preview(entry, action)?;
    }
    if args.dry_run {
        return Ok(true);
    }
    engine::execute(repo, entry, action, backups)?;
    engine::record(repo, state, entry)?;
    Ok(true)
}

#[cfg(feature = "self-update")]
fn self_update(args: &Args) -> Result<()> {
    update::run(args.dry_run)
}

#[cfg(not(feature = "self-update"))]
fn self_update(_: &Args) -> Result<()> {
    let manager = option_env!("MONDF_PACKAGE_MANAGER").unwrap_or("your package manager");
    Err(format!(
        "self-update is disabled in this build.\nUpdate it with {manager}, or uninstall it and \
         install from\na release or from source: https://gitlab.com/MilesONerd/mondf"
    )
    .into())
}

/// Returns `false` if something diverges or was refused.
fn run(args: Args) -> Result<bool> {
    if args.command == "update" {
        self_update(&args)?;
        return Ok(true);
    }
    let home = var("HOME").ok_or("HOME is not set")?;
    if args.command == "init" {
        init(&args, &home)?;
        return Ok(true);
    }
    if !["status", "apply", "capture", "diff", "prune", "add", "untrack"]
        .contains(&args.command.as_str())
    {
        return Err(format!("unknown command: {}", args.command).into());
    }

    let repo = find_repo(args.repo.clone(), &home)?;
    let state_dir = var("XDG_STATE_HOME")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"))
        .join("mondf");
    let state_file = state_dir.join("state.lock");
    if args.command == "add" {
        let mut args = args;
        args.profile = args.profile.or_else(|| env::var("MONDF_PROFILE").ok());
        add::run(&args, &repo, &home, current_os()?, &state_file)?;
        return Ok(true);
    }
    if args.command == "untrack" {
        let mut args = args;
        args.profile = args.profile.or_else(|| env::var("MONDF_PROFILE").ok());
        return untrack::run(&args, &repo, &home, current_os()?, &state_dir);
    }
    let cfg = mondf_config::parse(&fs::read_to_string(repo.join("dotfiles.toml"))?)?;
    let explicit = args.profile.clone().or_else(|| env::var("MONDF_PROFILE").ok());
    let profile = select_profile(&cfg, explicit.as_deref(), current_os()?)
        .map_err(|e| format!("profile: {e}"))?;
    let active = active_items(&cfg, profile, &home).map_err(|e| format!("declaration: {e}"))?;
    if args.command != "prune"
        && let Some(n) = args.names.iter().find(|n| !active.iter().any(|a| &a.item.name == *n))
    {
        return Err(format!("no such item in this profile: {n}").into());
    }

    let mut state = State::load(&state_file)?;
    let stamp = format!("{}-{}", mondf_state::now().replace(':', ""), std::process::id());
    let backups = state_dir.join("backup").join(stamp);

    if args.command == "prune" {
        prune(&args, &repo, &cfg, &home, &mut state)?;
        if !args.dry_run {
            state.save(&state_file)?;
        }
        return Ok(true);
    }

    let entries: Vec<Entry> = engine::expand(&repo, &active)?
        .into_iter()
        .filter(|e| args.names.is_empty() || args.names.contains(&e.item))
        .collect();
    let mut clean = true;

    // Read before anything is written, so a bad declaration stops the run early.
    let dirs = if ["status", "apply"].contains(&args.command.as_str()) {
        engine::dirs(&repo, &active)?
    } else {
        Vec::new()
    };

    for entry in &entries {
        // An error stops this file, not the whole run.
        match handle(&args, &repo, &mut state, entry, &backups) {
            Ok(ok) => clean &= ok,
            Err(e) => {
                line("error", entry);
                eprintln!("  {e}");
                clean = false;
            }
        }
        // Save after each file so a later error does not lose finished work.
        if !args.dry_run && ["apply", "capture"].contains(&args.command.as_str()) {
            state.save(&state_file)?;
        }
    }

    // After the files, so directories created by this run are covered.
    for dir in dirs.iter().filter(|d| args.names.is_empty() || args.names.contains(&d.item)) {
        let Some(now) = engine::wrong_dir_permissions(&repo, dir) else { continue };
        let apply = args.command == "apply";
        let tag = if apply { "permissions" } else { "perms-changed" };
        let tag = format!("{tag} ({now:03o} -> {:03o})", dir.mode);
        println!("{tag:<15} {:<12} {:<12} {}", dir.item, "dir", dir.dest.display());
        if !apply {
            clean = false;
        } else if !args.dry_run
            && let Err(e) = engine::set_permissions(&dir.dest, dir.mode)
        {
            eprintln!("  {e}");
            clean = false;
        }
    }

    if args.command == "status" && args.names.is_empty() {
        for (dest, record) in orphans(&repo, &cfg, &home, &state)? {
            println!("{:<15} {:<12} {:<12} {dest}", "orphaned", record.item, record.kind);
            clean = false;
        }
    }
    if backups.exists() {
        println!("backup in {}", backups.display());
    }
    Ok(clean)
}

fn main() -> ExitCode {
    let result = parse_args().and_then(|a| match a {
        Some(args) => run(args),
        None => {
            print!("{HELP}");
            Ok(true)
        }
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("mondf: {e}");
            ExitCode::from(2)
        }
    }
}
