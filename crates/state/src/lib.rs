//! Machine state (`state.lock`) and content hashing.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("state: {0}")]
    Io(#[from] io::Error),
    #[error("corrupted state.lock: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("state.lock has version {0}, this mondf supports version {VERSION}; update mondf")]
    Version(u32),
    #[error("state: {0}")]
    Write(#[from] toml::ser::Error),
}

/// Format version written to `state.lock`. Files without the field are version 1.
const VERSION: u32 = 1;

fn first_version() -> u32 {
    1
}

/// Read on its own first, so a newer format is not reported as corruption.
#[derive(Deserialize)]
struct Header {
    #[serde(default = "first_version")]
    version: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default = "first_version")]
    version: u32,
    #[serde(default)]
    pub repos: BTreeMap<String, Repo>,
}

impl Default for State {
    fn default() -> State {
        State { version: VERSION, repos: BTreeMap::new() }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Repo {
    #[serde(default)]
    pub files: BTreeMap<String, Record>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub item: String,
    pub source: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    pub synced_at: String,
}

pub fn hash_file(path: &Path) -> io::Result<[u8; 32]> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(fs::File::open(path)?)?;
    Ok(*hasher.finalize().as_bytes())
}

pub fn encode(hash: [u8; 32]) -> String {
    format!("blake3:{}", blake3::Hash::from_bytes(hash).to_hex())
}

pub fn decode(text: &str) -> Option<[u8; 32]> {
    let hex = text.strip_prefix("blake3:")?;
    blake3::Hash::from_hex(hex).ok().map(|h| *h.as_bytes())
}

/// Current time in UTC, RFC 3339.
pub fn now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    format_utc(secs)
}

/// Formats seconds since the Unix epoch as RFC 3339 in UTC.
fn format_utc(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil_from_days algorithm (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

impl State {
    pub fn load(path: &Path) -> Result<State, Error> {
        match fs::read_to_string(path) {
            Ok(text) => State::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e.into()),
        }
    }

    fn parse(text: &str) -> Result<State, Error> {
        let version = toml::from_str::<Header>(text)?.version;
        if version != VERSION {
            return Err(Error::Version(version));
        }
        Ok(toml::from_str(text)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let mut file = fs::File::create(&tmp)?;
        file.write_all(toml::to_string(self)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_leap_years_century_rules_and_boundaries() {
        for (secs, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (946_684_799, "1999-12-31T23:59:59Z"),
            (946_684_800, "2000-01-01T00:00:00Z"),
            (951_827_696, "2000-02-29T12:34:56Z"),
            (1_709_164_800, "2024-02-29T00:00:00Z"),
            (1_709_251_200, "2024-03-01T00:00:00Z"),
            (1_777_593_599, "2026-04-30T23:59:59Z"),
            (1_777_593_600, "2026-05-01T00:00:00Z"),
            (4_107_542_399, "2100-02-28T23:59:59Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
            (13_574_563_200, "2400-02-29T00:00:00Z"),
        ] {
            assert_eq!(format_utc(secs), expected, "{secs}");
        }
    }

    #[test]
    fn reads_the_unversioned_format_and_saves_it_as_version_1() {
        let old = "[repos.\"/r\".files.\"/h/.z\"]\nitem = 'z'\nsource = 'z'\nkind = 'copy'\n\
                   hash = 'blake3:00'\nsynced_at = '2026-12-22T00:00:00Z'\n";
        let state = State::parse(old).unwrap();
        assert_eq!(state.repos["/r"].files["/h/.z"].item, "z");
        let saved = toml::to_string(&state).unwrap();
        assert!(saved.starts_with("version = 1\n"), "{saved}");
        assert_eq!(State::parse(&saved).unwrap().repos["/r"].files.len(), 1);
        assert!(toml::to_string(&State::default()).unwrap().starts_with("version = 1\n"));
    }

    #[test]
    fn refuses_other_versions_even_with_an_unknown_layout() {
        let newer = "version = 2\nrepos = 'something else'\n";
        assert!(matches!(State::parse(newer), Err(Error::Version(2))));
        assert!(matches!(State::parse("version = 0\n"), Err(Error::Version(0))));
    }

    #[test]
    fn now_is_an_rfc3339_utc_timestamp() {
        let shape: String =
            now().chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        assert_eq!(shape, "0000-00-00T00:00:00Z");
    }
}
