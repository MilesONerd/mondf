//! `mondf update`: replaces the binary with the latest signed release.
//!
//! Order matters: signature, then checksum, then the new binary is run to read its version.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Result;

const BASE: &str = "https://github.com/MilesONerd/mondf/releases/latest/download";
const SIGNERS: &str = include_str!("../../../allowed_signers");
const IDENTITY: &str = "projects@milesonerd.aleeas.com";

/// Release asset built for this system.
fn asset() -> Result<String> {
    let arch = std::env::consts::ARCH;
    let system = match std::env::consts::OS {
        "linux" => "linux-musl",
        "macos" => "macos",
        "freebsd" => "freebsd",
        "openbsd" => "openbsd8.0",
        "netbsd" => "netbsd11",
        "dragonfly" => "dragonfly6.4",
        other => return Err(format!("no release binary for {other}").into()),
    };
    Ok(format!("mondf-{arch}-{system}"))
}

/// Uses whichever download tool the system has.
fn download(name: &str, to: &Path) -> Result<()> {
    let url = format!("{BASE}/{name}");
    let tools: [(&str, &[&str]); 4] = [
        ("curl", &["-fsSL", "--proto", "=https", "-o"]),
        ("wget", &["-q", "-O"]),
        ("fetch", &["-q", "-o"]),
        ("ftp", &["-o"]),
    ];
    for (tool, flags) in tools {
        match Command::new(tool).args(flags).arg(to).arg(&url).status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(_) => return Err(format!("{tool} could not download {url}").into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err("no download tool found (curl, wget, fetch or ftp)".into())
}

/// Checks `signature` over `data` against an OpenSSH allowed signers file.
fn verify(signers: &Path, identity: &str, signature: &Path, data: &[u8]) -> Result<()> {
    let mut child = Command::new("ssh-keygen")
        .args(["-Y", "verify", "-n", "file", "-I", identity, "-f"])
        .arg(signers)
        .arg("-s")
        .arg(signature)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run ssh-keygen, so the release cannot be verified: {e}"))?;
    // Ignored on purpose: if ssh-keygen exits early, its status tells what happened.
    let _ = child.stdin.take().ok_or("no stdin")?.write_all(data);
    if !child.wait()?.success() {
        return Err("signature verification failed; nothing was changed".into());
    }
    Ok(())
}

/// The hex digest listed for `name`.
fn listed<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once("  ")?;
        (file == name).then_some(hash)
    })
}

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().split('.').map(|p| p.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

/// Removes its path when dropped, so failures leave nothing behind.
struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0).or_else(|_| fs::remove_dir_all(&self.0));
    }
}

pub fn run(dry_run: bool) -> Result<()> {
    let asset = asset()?;
    let exe = fs::canonicalize(std::env::current_exe()?)?;

    let work = std::env::temp_dir().join(format!("mondf-update-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&work)?;
    let work = Temporary(work);
    let file = |name: &str| work.0.join(name);
    for name in ["BLAKE3SUMS", "BLAKE3SUMS.sig", &asset] {
        download(name, &file(name))?;
    }
    fs::write(file("allowed_signers"), SIGNERS)?;
    let sums = fs::read(file("BLAKE3SUMS"))?;
    verify(&file("allowed_signers"), IDENTITY, &file("BLAKE3SUMS.sig"), &sums)?;

    let expected = listed(std::str::from_utf8(&sums)?, &asset)
        .ok_or_else(|| format!("the release lists no {asset}"))?;
    let actual = mondf_state::encode(mondf_state::hash_file(&file(&asset))?);
    if actual.strip_prefix("blake3:") != Some(expected) {
        return Err("checksum mismatch; nothing was changed".into());
    }

    // Staged next to the current binary, so the final rename is atomic.
    let dir = exe.parent().ok_or("the binary has no parent directory")?;
    let staged = Temporary(dir.join(format!(".mondf.update{}", std::process::id())));
    let data = fs::read(file(&asset))?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(&staged.0)
        .and_then(|mut f| f.write_all(&data).and_then(|()| f.sync_all()))
        .map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;

    // Running it also proves it works on this system.
    let out = Command::new(&staged.0).arg("--version").output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let new = text
        .strip_prefix("mondf ")
        .filter(|_| out.status.success())
        .and_then(version)
        .ok_or("the downloaded binary does not run here; nothing was changed")?;
    let current = version(env!("CARGO_PKG_VERSION")).ok_or("unexpected current version")?;
    let [major, minor, patch] = new;
    if new <= current {
        println!("already up to date ({})", env!("CARGO_PKG_VERSION"));
    } else if dry_run {
        println!("update available: {major}.{minor}.{patch}");
    } else {
        fs::rename(&staged.0, &exe)?;
        println!("updated to {major}.{minor}.{patch}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions_and_sums() {
        assert_eq!(version("1.20.3\n"), Some([1, 20, 3]));
        assert!(version("1.2") < version("0.0.0") && version("1.2.3-rc1").is_none());
        assert_eq!(listed("aa  x\nbb  mondf-a\n", "mondf-a"), Some("bb"));
        assert_eq!(listed("bb  mondf-a-evil\n", "mondf-a"), None);
    }

    /// Exercises the real `ssh-keygen` syntax with a throwaway key.
    #[test]
    fn verifies_real_ssh_signatures() {
        let dir = std::env::temp_dir().join(format!("mondf-sign-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dir = Temporary(dir);
        let (key, data) = (dir.0.join("key"), dir.0.join("data"));
        let keygen = |args: &[&str], path: &Path| {
            Command::new("ssh-keygen").args(args).arg(path).output().map(|o| o.status.success())
        };
        if keygen(&["-q", "-t", "ed25519", "-N", "", "-f"], &key).is_err() {
            eprintln!("skipped: ssh-keygen is not installed");
            return;
        }
        fs::write(&data, "content\n").unwrap();
        let signed = Command::new("ssh-keygen")
            .args(["-q", "-Y", "sign", "-n", "file", "-f"])
            .arg(&key)
            .arg(&data)
            .status()
            .unwrap();
        assert!(signed.success());
        let public = fs::read_to_string(dir.0.join("key.pub")).unwrap();
        let signers = dir.0.join("signers");
        fs::write(&signers, format!("t@t namespaces=\"file\" {public}")).unwrap();
        let signature = dir.0.join("data.sig");
        assert!(verify(&signers, "t@t", &signature, b"content\n").is_ok());
        assert!(verify(&signers, "t@t", &signature, b"tampered\n").is_err());
    }
}
