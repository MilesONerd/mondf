//! mondf declaration: types, profiles and validation. No I/O.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Os {
    Linux,
    FreeBsd,
    OpenBsd,
    NetBsd,
    DragonFly,
    MacOs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Symlink,
    Copy,
    CaptureOnly,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub name: String,
    pub os: Os,
}

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub name: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub targets: BTreeMap<Os, PathBuf>,
    pub mode: Mode,
    /// Empty means every profile.
    pub profiles: Vec<String>,
    pub permissions: Option<u32>,
    /// Mode of the directories of a directory item.
    pub dir_permissions: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub items: Vec<Item>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NoProfile,
    AmbiguousProfile(Vec<String>),
    UnknownProfile(String),
    DuplicateName(String),
    BadSource(String),
    BadTarget(String),
    SymlinkOutsideHome(String),
    DuplicateTarget(PathBuf),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoProfile => write!(
                f,
                "no profile declares this system; add a [profile.<name>] or use --profile"
            ),
            Error::AmbiguousProfile(names) => write!(
                f,
                "several profiles match this system ({}); choose one with --profile or MONDF_PROFILE",
                names.join(", ")
            ),
            Error::UnknownProfile(name) => write!(f, "profile '{name}' is not declared"),
            Error::DuplicateName(name) => write!(f, "two items are named '{name}'"),
            Error::BadSource(name) => write!(
                f,
                "item '{name}': source must be a relative path inside the repo, without '..'"
            ),
            Error::BadTarget(name) => {
                write!(f, "item '{name}': target must not be empty or contain '..'")
            }
            Error::SymlinkOutsideHome(name) => write!(
                f,
                "item '{name}': symlinks are not allowed outside home; use copy or capture-only"
            ),
            Error::DuplicateTarget(path) => {
                write!(f, "two items have the same target: {}", path.display())
            }
        }
    }
}

impl std::error::Error for Error {}

/// `explicit` is `--profile` or `MONDF_PROFILE`, already resolved by the CLI.
pub fn select_profile<'a>(
    cfg: &'a Config,
    explicit: Option<&str>,
    os: Os,
) -> Result<&'a Profile, Error> {
    if let Some(name) = explicit {
        return cfg
            .profiles
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| Error::UnknownProfile(name.into()));
    }
    let found: Vec<_> = cfg.profiles.iter().filter(|p| p.os == os).collect();
    match found.as_slice() {
        [] => Err(Error::NoProfile),
        [one] => Ok(one),
        many => Err(Error::AmbiguousProfile(many.iter().map(|p| p.name.clone()).collect())),
    }
}

#[derive(Debug)]
pub struct Active<'a> {
    pub item: &'a Item,
    pub dest: PathBuf,
}

/// Validates the declaration and returns the profile's items with absolute targets.
/// The check is lexical; collisions between files of directory items are left to the I/O layer.
pub fn active_items<'a>(
    cfg: &'a Config,
    profile: &Profile,
    home: &Path,
) -> Result<Vec<Active<'a>>, Error> {
    let climbs = |p: &Path| p.components().any(|c| c == Component::ParentDir);
    let mut names = HashSet::new();
    let mut dests = HashSet::new();
    let mut out = Vec::new();

    for item in &cfg.items {
        if !names.insert(&item.name) {
            return Err(Error::DuplicateName(item.name.clone()));
        }
        if let Some(p) = item.profiles.iter().find(|n| !cfg.profiles.iter().any(|p| &p.name == *n))
        {
            return Err(Error::UnknownProfile(p.clone()));
        }
        if item.source.as_os_str().is_empty() || item.source.is_absolute() || climbs(&item.source) {
            return Err(Error::BadSource(item.name.clone()));
        }
        if std::iter::once(&item.target)
            .chain(item.targets.values())
            .any(|t| t.as_os_str().is_empty() || climbs(t))
        {
            return Err(Error::BadTarget(item.name.clone()));
        }
        if !item.profiles.is_empty() && !item.profiles.contains(&profile.name) {
            continue;
        }
        let target = item.targets.get(&profile.os).unwrap_or(&item.target);
        let dest = home.join(target); // an absolute path replaces `home`
        if item.mode == Mode::Symlink && !dest.starts_with(home) {
            return Err(Error::SymlinkOutsideHome(item.name.clone()));
        }
        if !dests.insert(dest.clone()) {
            return Err(Error::DuplicateTarget(dest));
        }
        out.push(Active { item, dest });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(items: Vec<Item>) -> Config {
        Config { profiles: vec![Profile { name: "linux".into(), os: Os::Linux }], items }
    }
    fn item(name: &str, target: &str, mode: Mode) -> Item {
        Item {
            name: name.into(),
            source: name.into(),
            target: target.into(),
            mode,
            ..Item::default()
        }
    }
    fn check(c: &Config) -> Result<usize, Error> {
        active_items(c, &c.profiles[0], Path::new("/home/e")).map(|v| v.len())
    }

    #[test]
    fn symlink_outside_home_is_rejected() {
        let c = cfg(vec![item("a", "/etc/a", Mode::Symlink)]);
        assert_eq!(check(&c), Err(Error::SymlinkOutsideHome("a".into())));
        assert_eq!(check(&cfg(vec![item("a", "/etc/a", Mode::CaptureOnly)])), Ok(1));
    }

    #[test]
    fn relative_and_absolute_forms_collide() {
        let c = cfg(vec![item("a", ".zshrc", Mode::Copy), item("b", "/home/e/.zshrc", Mode::Copy)]);
        assert_eq!(check(&c), Err(Error::DuplicateTarget("/home/e/.zshrc".into())));
    }

    #[test]
    fn two_profiles_for_one_os_are_ambiguous() {
        let mut c = cfg(vec![]);
        c.profiles.push(Profile { name: "note".into(), os: Os::Linux });
        assert!(matches!(select_profile(&c, None, Os::Linux), Err(Error::AmbiguousProfile(_))));
        assert_eq!(select_profile(&c, Some("note"), Os::Linux).unwrap().name, "note");
    }
}
