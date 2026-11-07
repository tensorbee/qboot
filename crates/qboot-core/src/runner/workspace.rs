//! Scratch workspaces (spec/15 §6.1): checks run in a `git worktree` of the
//! project at its current commit, or in a copy when the folder is not a git
//! repository with a commit. The project tree is never written by a check.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::CoreError;
use crate::project::IGNORED_DIRS;

pub const WORK_DIR: &str = ".qboot/review/work";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceKind {
    Worktree,
    Copy,
}

/// Removed (worktree unregistered, folder deleted) when dropped.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    path: PathBuf,
    kind: WorkspaceKind,
}

fn git(root: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Does `root` hold a git repository with at least one commit?
pub fn has_commit(root: &Path) -> bool {
    git(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
}

impl Workspace {
    /// Start from HEAD for isolation, then overlay the exact current project
    /// files, including accepted-but-uncommitted task output and deletions.
    pub fn create_current(root: &Path, run_id: &str) -> Result<Workspace, CoreError> {
        let workspace = Self::create(root, run_id)?;
        if workspace.kind == WorkspaceKind::Worktree {
            for entry in
                fs::read_dir(&workspace.path).map_err(|e| CoreError::io(&workspace.path, &e))?
            {
                let entry = entry.map_err(|e| CoreError::io(&workspace.path, &e))?;
                if entry.file_name() == ".git" {
                    continue;
                }
                let path = entry.path();
                let result = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                result.map_err(|e| CoreError::io(&path, &e))?;
            }
            copy_tree(root, root, &workspace.path)
                .map_err(|e| CoreError::io(&workspace.path, &e))?;
        }
        Ok(workspace)
    }

    pub fn create(root: &Path, run_id: &str) -> Result<Workspace, CoreError> {
        let path = root.join(WORK_DIR).join(run_id);
        let io = |e: std::io::Error| CoreError::io(&path, &e);
        if path.exists() {
            fs::remove_dir_all(&path).map_err(io)?;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        if has_commit(root) {
            let target = path.display().to_string();
            if git(
                root,
                &["worktree", "add", "--detach", "--quiet", &target, "HEAD"],
            ) {
                return Ok(Workspace {
                    root: root.to_path_buf(),
                    path,
                    kind: WorkspaceKind::Worktree,
                });
            }
            tracing::warn!("git worktree failed in {}; copying instead", root.display());
        }
        copy_tree(root, root, &path).map_err(io)?;
        Ok(Workspace {
            root: root.to_path_buf(),
            path,
            kind: WorkspaceKind::Copy,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> WorkspaceKind {
        self.kind
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if self.kind == WorkspaceKind::Worktree {
            let target = self.path.display().to_string();
            git(&self.root, &["worktree", "remove", "--force", &target]);
        }
        if self.path.exists()
            && let Err(e) = fs::remove_dir_all(&self.path)
        {
            tracing::warn!("removing {}: {e}", self.path.display());
        }
    }
}

/// Copy `dir` (under `root`) into `to`, skipping `.git`, `.qboot` and build
/// output. `fs::copy` keeps permissions, so `scripts/check.sh` stays executable.
fn copy_tree(root: &Path, dir: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        let from = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            if dir == root && (IGNORED_DIRS.contains(&name_s.as_ref()) || name_s == ".git") {
                continue;
            }
            copy_tree(root, &from, &to.join(&name))?;
        } else if file_type.is_file() {
            fs::copy(&from, to.join(&name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).expect("ls").flatten() {
                let p = e.path();
                let rel = p.strip_prefix(root).expect("rel").display().to_string();
                if rel.starts_with(".qboot") || rel.starts_with(".git") {
                    continue;
                }
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.push((rel, fs::read(&p).expect("read")));
                }
            }
        }
        out.sort();
        out
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        fs::write(dir.path().join("src/a.txt"), "a").expect("write");
        fs::write(dir.path().join("qboot.toml"), "[intake]\nname = \"p\"\n").expect("write");
        dir
    }

    #[test]
    fn copy_when_there_is_no_git() {
        let dir = project();
        let before = tree(dir.path());
        {
            let ws = Workspace::create(dir.path(), "run-1").expect("ws");
            assert_eq!(ws.kind(), WorkspaceKind::Copy);
            assert_eq!(fs::read(ws.path().join("src/a.txt")).expect("copied"), b"a");
            // A failing build writes in the workspace, never the project.
            fs::write(ws.path().join("src/a.txt"), "broken").expect("write");
            fs::create_dir_all(ws.path().join("target")).expect("mkdir");
        }
        assert_eq!(tree(dir.path()), before, "the project tree is untouched");
        assert!(
            !dir.path().join(WORK_DIR).join("run-1").exists(),
            "removed on drop"
        );
    }

    #[test]
    fn worktree_when_there_is_a_commit() {
        let dir = project();
        let ok = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        if !ok(&["init", "-q"]) {
            eprintln!("git not available; skipping");
            return;
        }
        assert!(ok(&["add", "-A"]));
        assert!(ok(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "init"
        ]));
        let before = tree(dir.path());
        {
            let ws = Workspace::create(dir.path(), "run-2").expect("ws");
            assert_eq!(ws.kind(), WorkspaceKind::Worktree);
            fs::write(ws.path().join("src/a.txt"), "broken").expect("write");
        }
        assert_eq!(tree(dir.path()), before);
        assert!(!dir.path().join(WORK_DIR).join("run-2").exists());
        // The worktree is unregistered too.
        let out = Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["worktree", "list"])
            .output()
            .expect("git");
        assert_eq!(String::from_utf8_lossy(&out.stdout).lines().count(), 1);
    }
}
