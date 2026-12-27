use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

/// Every supported system, so the tests run on all of them.
const PROFILES: &str = "[profile.l]\nos='linux'\n[profile.f]\nos='freebsd'\n[profile.o]\nos='openbsd'\n\
    [profile.n]\nos='netbsd'\n[profile.d]\nos='dragonfly'\n[profile.m]\nos='macos'\n";

struct Home(PathBuf);

impl Home {
    fn new(name: &str, toml: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("mondf-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".dotfiles")).unwrap();
        let dir = fs::canonicalize(dir).unwrap();
        fs::write(dir.join(".dotfiles/dotfiles.toml"), format!("{PROFILES}{toml}")).unwrap();
        Home(dir)
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }
    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_mondf"))
            .args(args)
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap(), String::from_utf8_lossy(&text).into_owned())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ZSH: &str = "[[dot]]\nname='zsh'\nsource='zshrc'\ntarget='.zshrc'\nmode='copy'\n";

#[test]
fn force_shows_the_lost_content_and_keeps_a_backup() {
    let h = Home::new("diff", ZSH);
    h.write(".dotfiles/zshrc", "repo\n");
    h.write(".zshrc", "mine\n");
    let (code, out) = h.run(&["diff"]);
    assert_eq!(code, 1);
    assert!(out.contains("-repo") && out.contains("+mine"), "{out}");
    assert_eq!(h.run(&["apply"]).0, 1);
    assert_eq!(h.read(".zshrc"), "mine\n");
    let (code, out) = h.run(&["apply", "--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("-mine") && out.contains("backup in"), "{out}");
    assert_eq!(h.read(".zshrc"), "repo\n");
}

#[test]
fn prune_removes_orphan_links_but_never_copies() {
    let h = Home::new("prune", &format!("{ZSH}[[dot]]\nname='n'\nsource='n'\ntarget='.n'\n"));
    h.write(".dotfiles/zshrc", "a\n");
    h.write(".dotfiles/n/x", "x\n");
    h.write(".dotfiles/n/y", "y\n");
    assert_eq!(h.run(&["apply"]).0, 0);
    fs::remove_file(h.0.join(".dotfiles/n/y")).unwrap();
    h.write(
        ".dotfiles/dotfiles.toml",
        &format!("{PROFILES}[[dot]]\nname='n'\nsource='n'\ntarget='.n'\n"),
    );
    assert!(h.run(&["status"]).1.contains("orphaned"));
    let (code, out) = h.run(&["prune"]);
    assert_eq!(code, 0, "{out}");
    assert!(!h.0.join(".n/y").is_symlink());
    assert_eq!(h.read(".zshrc"), "a\n");
    assert_eq!(h.run(&["status"]).0, 0);
}

#[test]
fn add_keeps_comments_links_files_and_refuses_secrets() {
    let h = Home::new("add", "# my comment\n");
    h.write(".config/kitty/kitty.conf", "k\n");
    let (code, out) = h.run(&["add", ".config/kitty", "--source", "config/kitty"]);
    assert_eq!(code, 0, "{out}");
    assert!(h.0.join(".config/kitty/kitty.conf").is_symlink());
    assert!(h.read(".dotfiles/dotfiles.toml").contains("# my comment"));
    assert_eq!(h.run(&["status"]).0, 0);
    h.write(".config/gh/hosts.yml", "token\n");
    assert_eq!(h.run(&["add", ".config", "--source", "c"]).0, 2);
    assert_eq!(h.run(&["add", ".config/gh", "--source", "gh"]).0, 2);
    assert!(!h.0.join(".dotfiles/gh").exists());
    assert_eq!(h.run(&["add", ".config/kitty", "--source", "k2"]).0, 2);
}

#[test]
fn one_failing_file_does_not_stop_the_others() {
    let h = Home::new(
        "error",
        "[[dot]]\nname='a'\nsource='a'\ntarget='blocker/a'\n[[dot]]\nname='b'\nsource='b'\ntarget='.b'\n",
    );
    h.write(".dotfiles/a", "a\n");
    h.write(".dotfiles/b", "b\n");
    h.write("blocker", "I am a file, not a directory\n");
    let (code, out) = h.run(&["apply"]);
    assert_eq!(code, 1, "{out}");
    assert!(h.0.join(".b").is_symlink(), "{out}");
}

#[test]
fn failed_add_leaves_nothing_in_the_repo() {
    let h = Home::new("rollback", "");
    h.write(".app/conf", "c\n");
    // A directory where the temporary file goes makes writing dotfiles.toml fail.
    fs::create_dir(h.0.join(".dotfiles/.dotfiles.toml.mondf")).unwrap();
    let (code, out) = h.run(&["add", ".app", "--source", "app"]);
    assert_eq!(code, 2, "{out}");
    assert!(!h.0.join(".dotfiles/app").exists());
    assert!(!h.0.join(".app/conf").is_symlink());
}

#[test]
fn switching_from_symlink_to_copy_creates_a_real_file() {
    let item = "[[dot]]\nname='z'\nsource='z'\ntarget='.z'\n";
    let h = Home::new("mode", item);
    h.write(".dotfiles/z", "z\n");
    assert_eq!(h.run(&["apply"]).0, 0);
    let toml = h.read(".dotfiles/dotfiles.toml");
    h.write(".dotfiles/dotfiles.toml", &format!("{toml}mode='copy'\n"));
    assert_eq!(h.run(&["apply"]).0, 0);
    assert!(!h.0.join(".z").is_symlink());
    assert_eq!(h.read(".z"), "z\n");
}

#[test]
fn never_writes_through_a_parent_link_into_the_repo() {
    let h = Home::new("parent", "[[dot]]\nname='n'\nsource='n'\ntarget='.n'\nmode='copy'\n");
    h.write(".dotfiles/n/x", "x\n");
    std::os::unix::fs::symlink(h.0.join(".dotfiles/n"), h.0.join(".n")).unwrap();
    assert_eq!(h.run(&["apply"]).0, 1);
    assert!(h.0.join(".n").is_symlink());
    let (code, out) = h.run(&["apply", "--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(!h.0.join(".n").is_symlink());
    assert_eq!(h.read(".dotfiles/n/x"), "x\n");
}

#[test]
fn init_template_has_a_profile_for_every_system() {
    let h = Home::new("init", "");
    assert_eq!(h.run(&["init", "fresh"]).0, 0);
    for profile in ["linux", "freebsd", "openbsd", "netbsd", "dragonfly", "macos"] {
        let (code, out) = h.run(&["status", "--repo", "fresh", "--profile", profile]);
        assert_eq!(code, 0, "{out}");
    }
}

#[test]
fn declaration_errors_are_readable() {
    let h = Home::new("msg", "[[dot]]\nname='a'\nsource='a'\ntarget='/etc/a'\n");
    let (code, out) = h.run(&["status"]);
    assert_eq!(code, 2);
    assert!(out.contains("symlinks are not allowed outside home"), "{out}");
}

#[test]
fn status_shows_the_mode_of_each_file() {
    let h = Home::new("shows-mode", ZSH);
    h.write(".dotfiles/zshrc", "a\n");
    let (_, out) = h.run(&["status"]);
    let line: Vec<_> = out.split_whitespace().collect();
    assert_eq!(&line[..3], ["missing", "zsh", "copy"], "{out}");
}

#[test]
fn missing_repo_error_says_where_it_looked() {
    let h = Home::new("lookup", "");
    fs::remove_file(h.0.join(".dotfiles/dotfiles.toml")).unwrap();
    let (code, out) = h.run(&["status"]);
    assert_eq!(code, 2);
    assert!(out.contains("and its parents") && out.contains(".dotfiles"), "{out}");
    let (_, out) = h.run(&["status", "--repo", "nowhere"]);
    assert!(out.contains("from --repo"), "{out}");
}

#[test]
fn force_replaces_a_directory_and_keeps_it_in_the_backup() {
    let h = Home::new("dir", ZSH);
    h.write(".dotfiles/zshrc", "repo\n");
    h.write(".zshrc/inside", "keep me\n");
    assert_eq!(h.run(&["apply"]).0, 1);
    assert_eq!(h.read(".zshrc/inside"), "keep me\n");
    let (code, out) = h.run(&["apply", "--force"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("inside"), "{out}");
    assert_eq!(h.read(".zshrc"), "repo\n");
    let backup = out.lines().find_map(|l| l.strip_prefix("backup in ")).unwrap();
    let saved = PathBuf::from(backup).join(h.0.strip_prefix("/").unwrap()).join(".zshrc/inside");
    assert_eq!(fs::read_to_string(saved).unwrap(), "keep me\n");
}

#[test]
fn force_never_moves_a_directory_that_holds_the_repo() {
    let h = Home::new("protect", "");
    h.write("nest/repo/f", "f\n");
    h.write(
        "nest/repo/dotfiles.toml",
        &format!("{PROFILES}[[dot]]\nname='n'\nsource='f'\ntarget='nest'\n"),
    );
    let (code, out) = h.run(&["apply", "--force", "--repo", "nest/repo"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("refusing to move it"), "{out}");
    assert_eq!(h.read("nest/repo/f"), "f\n");
}

#[test]
fn untrack_leaves_a_real_file_and_removes_the_source() {
    let h = Home::new("untrack", "# about n\n[[dot]]\nname='n'\nsource='cfg/n'\ntarget='.n'\n");
    h.write(".dotfiles/cfg/n", "n\n");
    assert_eq!(h.run(&["apply"]).0, 0);
    let (code, out) = h.run(&["untrack", "n", "--dry-run"]);
    assert_eq!(code, 0, "{out}");
    assert!(h.0.join(".n").is_symlink() && h.0.join(".dotfiles/cfg/n").exists());
    let (code, out) = h.run(&["untrack", "n"]);
    assert_eq!(code, 0, "{out}");
    assert!(!h.0.join(".n").is_symlink());
    assert_eq!(h.read(".n"), "n\n");
    assert!(!h.0.join(".dotfiles/cfg").exists());
    let toml = h.read(".dotfiles/dotfiles.toml");
    assert!(toml.contains("# about n") && !toml.contains("[[dot]]"), "{toml}");
}

#[test]
fn untrack_keeps_a_diverged_copy_and_shows_the_diff() {
    let h = Home::new("diverged", ZSH);
    h.write(".dotfiles/zshrc", "repo\n");
    h.write(".zshrc", "installed\n");
    let (code, out) = h.run(&["untrack", "zsh"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("-repo") && out.contains("+installed"), "{out}");
    assert_eq!(h.read(".zshrc"), "installed\n");
    assert_eq!(h.read(".dotfiles/zshrc"), "repo\n");
    assert!(!h.read(".dotfiles/dotfiles.toml").contains("[[dot]]"));
}

#[test]
fn version_flag_prints_the_package_version() {
    let h = Home::new("version", "");
    for flag in ["--version", "-V"] {
        let (code, out) = h.run(&[flag]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out, format!("mondf {}\n", env!("CARGO_PKG_VERSION")));
    }
}

#[test]
fn a_newer_state_file_stops_before_anything_changes() {
    let h = Home::new("newer", ZSH);
    h.write(".dotfiles/zshrc", "a\n");
    h.write(".app", "x\n");
    h.write(".local/state/mondf/state.lock", "version = 2\n");
    let toml = h.read(".dotfiles/dotfiles.toml");
    for args in [&["apply"][..], &["add", ".app", "--source", "app"], &["untrack", "zsh"]] {
        let (code, out) = h.run(args);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("update mondf"), "{out}");
    }
    assert!(!h.0.join(".zshrc").exists() && !h.0.join(".dotfiles/app").exists());
    assert_eq!(h.read(".dotfiles/dotfiles.toml"), toml);
    assert_eq!(h.read(".local/state/mondf/state.lock"), "version = 2\n");
}

#[test]
fn short_dry_run_writes_nothing() {
    let h = Home::new("short-dry-run", ZSH);
    h.write(".dotfiles/zshrc", "a\n");
    let (code, out) = h.run(&["apply", "-n"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("create"), "{out}");
    assert!(!h.0.join(".zshrc").exists());
}

fn mode_of(path: PathBuf) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn chmod(path: PathBuf, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn dir_permissions_are_reported_and_applied() {
    let h =
        Home::new("dirs", "[[dot]]\nname='n'\nsource='n'\ntarget='.n'\ndir_permissions='700'\n");
    h.write(".dotfiles/n/sub/f", "f\n");
    assert_eq!(h.run(&["apply"]).0, 0);
    assert_eq!(mode_of(h.0.join(".n")), 0o700);
    assert_eq!(mode_of(h.0.join(".n/sub")), 0o700);
    chmod(h.0.join(".n/sub"), 0o755);
    let (code, out) = h.run(&["status"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("perms-changed (755 -> 700)"), "{out}");
    assert_eq!(h.run(&["apply", "-n"]).0, 0);
    assert_eq!(mode_of(h.0.join(".n/sub")), 0o755);
    assert_eq!(h.run(&["apply"]).0, 0);
    assert_eq!(mode_of(h.0.join(".n/sub")), 0o700);
}

#[test]
fn status_shows_current_and_expected_modes() {
    let h = Home::new("numbers", &format!("{ZSH}permissions='600'\n"));
    h.write(".dotfiles/zshrc", "a\n");
    assert_eq!(h.run(&["apply"]).0, 0);
    chmod(h.0.join(".zshrc"), 0o644);
    let (code, out) = h.run(&["status"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("perms-changed (644 -> 600)"), "{out}");
}

#[test]
fn add_records_unusual_modes_only() {
    let h = Home::new("add-modes", "");
    h.write(".app/conf", "c\n");
    h.write(".plain", "p\n");
    chmod(h.0.join(".app"), 0o700);
    chmod(h.0.join(".app/conf"), 0o600);
    chmod(h.0.join(".plain"), 0o644);
    let (code, out) = h.run(&["add", ".app", "--mode", "copy", "--source", "app"]);
    assert_eq!(code, 0, "{out}");
    let toml = h.read(".dotfiles/dotfiles.toml");
    assert!(toml.contains("permissions = \"600\""), "{toml}");
    assert!(toml.contains("dir_permissions = \"700\""), "{toml}");
    let (code, out) = h.run(&["add", ".plain", "--mode", "copy", "--source", "plain"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(h.read(".dotfiles/dotfiles.toml").matches("permissions").count(), 2);
}

/// Runs a copy of mondf with fake `curl` and `ssh-keygen`, so nothing touches the network.
#[cfg(feature = "self-update")]
fn update_with(h: &Home, signature: &str, sum: Option<&str>, args: &[&str]) -> (i32, String) {
    let asset = match std::env::consts::OS {
        "linux" => "linux-musl",
        "openbsd" => "openbsd8.0",
        "netbsd" => "netbsd11",
        "dragonfly" => "dragonfly6.4",
        other => other,
    };
    let asset = format!("mondf-{}-{asset}", std::env::consts::ARCH);
    let script = |path: &str, body: &str| {
        h.write(path, &format!("#!/bin/sh\n{body}\n"));
        chmod(h.0.join(path), 0o755);
    };
    script(&format!("release/{asset}"), "echo mondf 99.0.0");
    let real =
        mondf_state::encode(mondf_state::hash_file(&h.0.join("release").join(&asset)).unwrap());
    let sum = sum.unwrap_or_else(|| real.trim_start_matches("blake3:"));
    h.write("release/BLAKE3SUMS", &format!("{sum}  {asset}\n"));
    h.write("release/BLAKE3SUMS.sig", signature);
    // The last two arguments are the destination and the URL.
    script(
        "tools/curl",
        "PATH=/bin:/usr/bin; for a; do to=$url; url=$a; done; cp \"$HOME/release/${url##*/}\" \"$to\"",
    );
    script("tools/ssh-keygen", "PATH=/bin:/usr/bin; for a; do sig=$a; done; grep -q good \"$sig\"");
    let exe = h.0.join("bin/mondf");
    fs::create_dir_all(h.0.join("bin")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mondf"), &exe).unwrap();
    // A test running in parallel may briefly hold the fresh copy open for writing.
    let out = loop {
        let run = Command::new(&exe)
            .arg("update")
            .args(args)
            .env_clear()
            .env("HOME", &h.0)
            .env("PATH", h.0.join("tools"))
            .output();
        match run {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => continue,
            run => break run.unwrap(),
        }
    };
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap(), String::from_utf8_lossy(&text).into_owned())
}

#[cfg(feature = "self-update")]
#[test]
fn update_replaces_the_binary_only_when_verified() {
    let h = Home::new("update", "");
    let unchanged = || {
        fs::read(h.0.join("bin/mondf")).unwrap() == fs::read(env!("CARGO_BIN_EXE_mondf")).unwrap()
    };
    let (code, out) = update_with(&h, "bad", None, &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("signature verification failed") && unchanged(), "{out}");
    let (code, out) = update_with(&h, "good", Some("00"), &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("checksum mismatch") && unchanged(), "{out}");
    let (code, out) = update_with(&h, "good", None, &["--dry-run"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("update available: 99.0.0") && unchanged(), "{out}");
    let (code, out) = update_with(&h, "good", None, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(h.read("bin/mondf").contains("99.0.0"), "{out}");
}

#[cfg(not(feature = "self-update"))]
#[test]
fn update_is_disabled_in_packaged_builds() {
    let h = Home::new("packaged", "");
    let (code, out) = h.run(&["update"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("self-update is disabled"), "{out}");
}
