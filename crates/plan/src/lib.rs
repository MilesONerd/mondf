//! Classifies a file and decides what to do. No I/O.

use mondf_model::Mode;

/// Content identified by hash; the algorithm is up to whoever reads the disk.
pub type Hash = [u8; 32];

/// What sits at the target, as seen by `symlink_metadata`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    Missing,
    File(Hash),
    Link { to_source: bool, dangling: bool },
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct Facts {
    pub mode: Mode,
    /// Hash of the file in the repo; `None` if the source is gone.
    pub repo: Option<Hash>,
    pub found: Found,
    /// Hash from the last sync.
    pub last: Option<Hash>,
    /// A parent directory of the target is a link into the repo.
    pub parent_into_repo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Missing,
    BrokenLink,
    WrongType,
    RepoChanged,
    TargetChanged,
    Conflict,
    NeverSynced,
    SourceMissing,
}

pub fn status(f: &Facts) -> Status {
    let Some(repo) = f.repo else { return Status::SourceMissing };
    if f.parent_into_repo {
        return Status::WrongType;
    }
    match (f.mode, f.found) {
        (_, Found::Missing) => Status::Missing,
        (Mode::Symlink, Found::Link { to_source: true, .. }) => Status::Ok,
        (_, Found::Link { dangling: true, .. }) => Status::BrokenLink,
        (Mode::Symlink, _) | (_, Found::Link { .. } | Found::Other) => Status::WrongType,
        (_, Found::File(dest)) if dest == repo => Status::Ok,
        (_, Found::File(dest)) => match f.last {
            None => Status::NeverSynced,
            Some(s) if s == dest => Status::RepoChanged,
            Some(s) if s == repo => Status::TargetChanged,
            Some(_) => Status::Conflict,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// Only stores the hash in the state.
    Record,
    Create,
    Replace {
        backup: bool,
    },
    /// Removes the parent directory link and creates a real directory.
    ReplaceParent,
    Capture {
        backup: bool,
    },
    Refuse,
}

fn needs_record(f: &Facts) -> bool {
    f.mode != Mode::Symlink && f.last != f.repo
}

pub fn apply(f: &Facts, force: bool) -> Action {
    let st = status(f);
    if st == Status::SourceMissing {
        return Action::Refuse;
    }
    if f.mode == Mode::CaptureOnly {
        return Action::Nothing;
    }
    // Replaces without --force when no content is lost (spec 6.1).
    let lossless = !f.parent_into_repo
        && match (f.mode, f.found) {
            (Mode::Copy, Found::Link { to_source, .. }) => to_source,
            (Mode::Symlink, Found::File(h)) => Some(h) == f.repo,
            _ => false,
        };
    match st {
        Status::Ok if needs_record(f) => Action::Record,
        Status::Ok => Action::Nothing,
        Status::Missing if !f.parent_into_repo => Action::Create,
        Status::RepoChanged => Action::Replace { backup: false },
        _ if lossless => Action::Replace { backup: false },
        _ if !force => Action::Refuse,
        _ if f.parent_into_repo => Action::ReplaceParent,
        _ => Action::Replace { backup: true },
    }
}

pub fn capture(f: &Facts, force: bool) -> Action {
    if f.mode == Mode::Symlink {
        return Action::Nothing;
    }
    match status(f) {
        Status::Ok if needs_record(f) => Action::Record,
        Status::Ok | Status::RepoChanged | Status::Missing => Action::Nothing,
        Status::TargetChanged => Action::Capture { backup: false },
        Status::Conflict | Status::NeverSynced if force => Action::Capture { backup: true },
        _ => Action::Refuse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Hash = [1; 32];
    const B: Hash = [2; 32];
    const C: Hash = [3; 32];

    fn copy(repo: Hash, dest: Hash, last: Option<Hash>) -> Facts {
        Facts {
            mode: Mode::Copy,
            repo: Some(repo),
            found: Found::File(dest),
            last,
            parent_into_repo: false,
        }
    }

    #[test]
    fn three_hash_table() {
        for (r, t, s, want) in [
            (A, A, Some(A), Status::Ok),
            (B, A, Some(A), Status::RepoChanged),
            (A, B, Some(A), Status::TargetChanged),
            (B, C, Some(A), Status::Conflict),
            (B, B, Some(A), Status::Ok),
            (A, A, None, Status::Ok),
            (A, B, None, Status::NeverSynced),
        ] {
            assert_eq!(status(&copy(r, t, s)), want);
        }
    }

    #[test]
    fn link_to_own_source_becomes_a_copy() {
        let f =
            Facts { found: Found::Link { to_source: true, dangling: false }, ..copy(A, A, None) };
        assert_eq!(status(&f), Status::WrongType);
        assert_eq!(apply(&f, false), Action::Replace { backup: false });
    }

    #[test]
    fn never_writes_through_a_parent_link() {
        let f = Facts { parent_into_repo: true, ..copy(A, A, None) };
        assert_eq!(apply(&f, false), Action::Refuse);
        assert_eq!(apply(&f, true), Action::ReplaceParent);
        assert_eq!(capture(&f, true), Action::Refuse);
    }

    #[test]
    fn conflict_needs_force_and_backup() {
        let f = copy(B, C, Some(A));
        assert_eq!(apply(&f, false), Action::Refuse);
        assert_eq!(apply(&f, true), Action::Replace { backup: true });
        assert_eq!(capture(&f, true), Action::Capture { backup: true });
    }

    #[test]
    fn capture_only_never_applies() {
        let f = Facts { mode: Mode::CaptureOnly, ..copy(B, A, Some(A)) };
        assert_eq!(apply(&f, true), Action::Nothing);
    }
}
