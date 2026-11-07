//! Bounded source discovery using directory descriptors. Each child is opened
//! relative to its held parent with NOFOLLOW; checking a path then reopening it
//! by absolute name would allow a concurrent symlink replacement to escape.

use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use rustix::fd::OwnedFd;
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};
use serde::{Deserialize, Serialize};

use crate::{error::ParseError, hash::sha256_hex};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    pub max_depth: usize,
    pub max_file_bytes: usize,
    pub max_total_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_depth: 16,
            max_file_bytes: 32 * 1024 * 1024,
            max_total_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SourceFormat {
    Markdown,
    Text,
    Pdf,
    Docx,
    Transcript,
    ExtractionNeeded,
    Unsupported,
}

impl SourceFormat {
    pub(super) fn of(path: &str) -> Self {
        match Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "md" | "markdown" => Self::Markdown,
            "txt" | "text" => Self::Text,
            "pdf" => Self::Pdf,
            "docx" => Self::Docx,
            "srt" | "vtt" => Self::Transcript,
            "wav" | "mp3" | "m4a" | "mp4" | "mov" | "ogg" | "webm" | "png" | "jpg" | "jpeg"
            | "tif" | "tiff" => Self::ExtractionNeeded,
            _ => Self::Unsupported,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub format: SourceFormat,
    pub original: Vec<u8>,
    pub sha256: String,
    /// An outside edit of a registered canonical artefact. Route through the
    /// existing approval invalidation process; never treat it as new authority.
    pub managed_edit: bool,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub files: Vec<SourceFile>,
    pub problems: Vec<ParseError>,
    /// Traversal finished without reported errors, not an atomic filesystem
    /// snapshot. Deletion reconciliation also requires a stable watcher generation.
    pub complete: bool,
    pub unchanged_managed: usize,
    /// Exact trusted ownership matches; count alone cannot distinguish an owned
    /// document from a removed source during presence reconciliation.
    pub managed_paths: BTreeMap<String, String>,
}

struct Walker<'a> {
    result: Scan,
    limits: &'a Limits,
    owned: &'a BTreeMap<String, String>,
    entries: usize,
    bytes: usize,
}

impl Walker<'_> {
    fn problem(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.result
            .problems
            .push(ParseError::new(code, path, 1, message));
    }

    fn budget(&mut self, path: &str) {
        self.problem(
            "knowledge.scan.budget",
            path,
            "source scan exceeded a depth, entry or byte limit; inventory is incomplete",
        );
    }

    fn walk(&mut self, dir: &OwnedFd, path: &str, depth: usize) {
        if depth > self.limits.max_depth {
            self.budget(path);
            return;
        }
        let reader = match Dir::read_from(dir) {
            Ok(reader) => reader,
            Err(e) => {
                self.problem("knowledge.scan.io", path, e.to_string());
                return;
            }
        };
        let mut names = Vec::new();
        for entry in reader {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    self.problem("knowledge.scan.io", path, e.to_string());
                    return;
                }
            };
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            self.entries += 1;
            if self.entries > self.limits.max_entries {
                self.budget(path);
                return;
            }
            let Ok(name) = name.to_str() else {
                self.problem(
                    "knowledge.scan.name",
                    path,
                    "a source name is not valid UTF-8",
                );
                continue;
            };
            if name.contains('\\')
                || name.chars().any(char::is_control)
                || path.len() + name.len() + 1 > 2048
            {
                self.problem(
                    "knowledge.scan.name",
                    path,
                    "a source name is invalid or exceeds the path budget",
                );
                continue;
            }
            names.push(name.to_string());
        }
        names.sort();
        for name in names {
            if self.entries > self.limits.max_entries {
                return;
            }
            let rel = format!("{path}/{name}");
            let stat = match statat(dir, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(e) => {
                    self.problem("knowledge.scan.io", &rel, e.to_string());
                    continue;
                }
            };
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Symlink => self.problem(
                    "knowledge.scan.symlink",
                    &rel,
                    "source links are not followed",
                ),
                FileType::Directory => {
                    match openat(
                        dir,
                        name.as_str(),
                        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    ) {
                        Ok(child) => self.walk(&child, &rel, depth + 1),
                        Err(e) => self.problem("knowledge.scan.io", &rel, e.to_string()),
                    }
                }
                FileType::RegularFile => self.read(dir, &name, &rel),
                _ => self.problem(
                    "knowledge.scan.special",
                    &rel,
                    "a source must be an ordinary file, not a device, pipe or socket",
                ),
            }
        }
    }

    fn read(&mut self, dir: &OwnedFd, name: &str, rel: &str) {
        if self.bytes >= self.limits.max_total_bytes {
            self.budget(rel);
            return;
        }
        // NONBLOCK prevents a concurrent regular-file → FIFO replacement from
        // blocking open before the descriptor's own metadata can be checked.
        let fd = match openat(
            dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(e) => {
                self.problem("knowledge.scan.io", rel, e.to_string());
                return;
            }
        };
        let file = File::from(fd);
        let before = match file.metadata() {
            Ok(m) if m.is_file() => m,
            Ok(_) => {
                self.problem(
                    "knowledge.scan.special",
                    rel,
                    "source changed into a non-file",
                );
                return;
            }
            Err(e) => {
                self.problem("knowledge.scan.io", rel, e.to_string());
                return;
            }
        };
        let limit = self
            .limits
            .max_file_bytes
            .min(self.limits.max_total_bytes.saturating_sub(self.bytes));
        if before.len() > limit as u64 {
            self.budget(rel);
            return;
        }
        let Some(original) = self.read_original(&file, rel) else {
            return;
        };
        let after = match file.metadata() {
            Ok(m) => m,
            Err(e) => {
                self.problem("knowledge.scan.io", rel, e.to_string());
                return;
            }
        };
        if before.len() != after.len()
            || before.len() != original.len() as u64
            || before.modified().ok() != after.modified().ok()
        {
            self.problem(
                "knowledge.scan.changed",
                rel,
                "source changed while being read; scan again",
            );
            return;
        }
        let sha256 = sha256_hex(&original);
        if self.owned.get(rel) == Some(&sha256) {
            self.result.unchanged_managed += 1;
            self.result.managed_paths.insert(rel.into(), sha256);
            return;
        }
        self.result.files.push(SourceFile {
            path: rel.into(),
            format: SourceFormat::of(rel),
            original,
            sha256,
            managed_edit: self.owned.contains_key(rel),
        });
    }

    fn read_original(&mut self, reader: impl Read, rel: &str) -> Option<Vec<u8>> {
        if self.bytes >= self.limits.max_total_bytes {
            self.budget(rel);
            return None;
        }
        let limit = self
            .limits
            .max_file_bytes
            .min(self.limits.max_total_bytes.saturating_sub(self.bytes));
        let mut original = Vec::new();
        let result = reader
            .take((limit as u64).saturating_add(1))
            .read_to_end(&mut original);
        // Failed or concurrently changed inputs still consumed I/O. Charge every
        // outcome before later checks; otherwise repeated bad files evade the cap.
        self.bytes = self.bytes.saturating_add(original.len());
        if let Err(e) = result {
            self.problem("knowledge.scan.io", rel, e.to_string());
            return None;
        }
        if original.len() > limit {
            self.budget(rel);
            return None;
        }
        Some(original)
    }
}

/// Discover the whole docs tree. The caller supplies a trusted registry of
/// qboot-owned paths/hashes; file content cannot declare itself exempt.
pub fn scan(root: &Path, limits: &Limits, owned: &BTreeMap<String, String>) -> Scan {
    let mut walker = Walker {
        result: Scan::default(),
        limits,
        owned,
        entries: 0,
        bytes: 0,
    };
    let root = match rustix::fs::open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(root) => root,
        Err(e) => {
            walker.problem("knowledge.scan.io", "docs", e.to_string());
            return walker.result;
        }
    };
    scan_at(&root, limits, owned)
}

pub(crate) fn scan_at(root: &OwnedFd, limits: &Limits, owned: &BTreeMap<String, String>) -> Scan {
    let mut walker = Walker {
        result: Scan::default(),
        limits,
        owned,
        entries: 0,
        bytes: 0,
    };
    match openat(
        root,
        "docs",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(docs) => walker.walk(&docs, "docs", 0),
        Err(rustix::io::Errno::NOENT) => {}
        Err(e) => walker.problem("knowledge.scan.io", "docs", e.to_string()),
    }
    walker.result.files.sort_by(|a, b| a.path.cmp(&b.path));
    walker.result.complete = walker.result.problems.is_empty();
    walker.result
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;

    #[test]
    fn failed_reads_consume_the_aggregate_budget_and_stop_further_reads() {
        struct FailAfter {
            remaining: usize,
        }
        impl Read for FailAfter {
            fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
                if self.remaining == 0 {
                    return Err(std::io::Error::other("injected read failure"));
                }
                let n = self.remaining.min(bytes.len());
                bytes[..n].fill(b'x');
                self.remaining -= n;
                Ok(n)
            }
        }
        struct MustNotRead;
        impl Read for MustNotRead {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                panic!("exhausted budget must prevent I/O")
            }
        }
        let limits = Limits {
            max_total_bytes: 8,
            ..Limits::default()
        };
        let owned = BTreeMap::new();
        let mut walker = Walker {
            result: Scan::default(),
            limits: &limits,
            owned: &owned,
            entries: 0,
            bytes: 0,
        };
        assert!(
            walker
                .read_original(FailAfter { remaining: 8 }, "docs/unstable.txt")
                .is_none()
        );
        assert_eq!(walker.bytes, 8);
        assert!(walker.read_original(MustNotRead, "docs/next.txt").is_none());
        assert_eq!(walker.result.problems[0].code, "knowledge.scan.io");
        assert_eq!(walker.result.problems[1].code, "knowledge.scan.budget");
    }

    #[test]
    fn descriptor_open_rejects_a_link_even_without_the_earlier_type_check() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("docs")).unwrap();
        std::fs::write(root.path().join("docs/real.txt"), b"inside").unwrap();
        std::fs::write(outside.path().join("secret.txt"), b"outside").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.txt"),
            root.path().join("docs/link.txt"),
        )
        .unwrap();
        let parent = File::open(root.path()).unwrap();
        let docs = openat(
            &parent,
            "docs",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .unwrap();
        let limits = Limits::default();
        let owned = BTreeMap::new();
        let mut walker = Walker {
            result: Scan::default(),
            limits: &limits,
            owned: &owned,
            entries: 0,
            bytes: 0,
        };
        walker.read(&docs, "real.txt", "docs/real.txt");
        assert_eq!(
            walker.result.files.len(),
            1,
            "positive control executes the read"
        );
        // Models a file swapped to a symlink after statat. The descriptor open
        // itself must reject it; the earlier classification cannot protect it.
        walker.read(&docs, "link.txt", "docs/link.txt");
        assert_eq!(walker.result.files.len(), 1);
        assert_eq!(walker.result.problems.len(), 1);
        assert_eq!(walker.result.files[0].original, b"inside");
    }
}
