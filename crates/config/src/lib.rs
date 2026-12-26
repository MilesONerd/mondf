//! Reads `dotfiles.toml` and converts it into `mondf-model` types.

use std::collections::BTreeMap;
use std::path::PathBuf;

use mondf_model::{Config, Item, Mode, Os, Profile};
use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid dotfiles.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid permissions in '{0}': use octal, e.g. \"600\"")]
    Permissions(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    profile: BTreeMap<String, RawProfile>,
    #[serde(default)]
    dot: Vec<RawDot>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfile {
    os: RawOs,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum RawOs {
    Linux,
    FreeBsd,
    OpenBsd,
    NetBsd,
    DragonFly,
    MacOs,
}

impl From<RawOs> for Os {
    fn from(os: RawOs) -> Os {
        match os {
            RawOs::Linux => Os::Linux,
            RawOs::FreeBsd => Os::FreeBsd,
            RawOs::OpenBsd => Os::OpenBsd,
            RawOs::NetBsd => Os::NetBsd,
            RawOs::DragonFly => Os::DragonFly,
            RawOs::MacOs => Os::MacOs,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
enum RawMode {
    #[default]
    Symlink,
    Copy,
    CaptureOnly,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDot {
    name: String,
    source: PathBuf,
    target: PathBuf,
    #[serde(default)]
    targets: BTreeMap<RawOs, PathBuf>,
    #[serde(default)]
    mode: RawMode,
    #[serde(default)]
    profiles: Vec<String>,
    permissions: Option<String>,
}

pub fn parse(text: &str) -> Result<Config, Error> {
    let raw: Raw = toml::from_str(text)?;
    let profiles =
        raw.profile.into_iter().map(|(name, p)| Profile { name, os: p.os.into() }).collect();
    let mut items = Vec::new();
    for d in raw.dot {
        let permissions = match &d.permissions {
            None => None,
            Some(s) => Some(
                u32::from_str_radix(s, 8)
                    .ok()
                    .filter(|m| *m <= 0o7777)
                    .ok_or_else(|| Error::Permissions(d.name.clone()))?,
            ),
        };
        items.push(Item {
            name: d.name,
            source: d.source,
            target: d.target,
            targets: d.targets.into_iter().map(|(os, t)| (os.into(), t)).collect(),
            mode: match d.mode {
                RawMode::Symlink => Mode::Symlink,
                RawMode::Copy => Mode::Copy,
                RawMode::CaptureOnly => Mode::CaptureOnly,
            },
            profiles: d.profiles,
            permissions,
        });
    }
    Ok(Config { profiles, items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modes_and_rejects_unknown_fields() {
        let ok = "[profile.f]\nos='freebsd'\n[[dot]]\nname='g'\nsource='g'\ntarget='/etc/g'\n\
                  targets={freebsd='/usr/local/etc/g'}\nmode='capture-only'\n";
        let c = parse(ok).unwrap();
        assert_eq!(c.items[0].mode, Mode::CaptureOnly);
        assert!(c.items[0].targets.contains_key(&Os::FreeBsd));
        assert!(parse("[[dot]]\nname='a'\nsource='a'\ntarget='a'\nmod='copy'\n").is_err());
    }
}
