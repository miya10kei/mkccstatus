//! Reads the worktree and branch straight from `.git`, without spawning git.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq)]
pub struct GitInfo {
    /// Name of the linked worktree, or `None` in the main working tree.
    pub worktree: Option<String>,
    pub branch: String,
}

pub fn read(cwd: &Path) -> Option<GitInfo> {
    let git_dir = find_git_dir(cwd)?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    Some(GitInfo {
        worktree: worktree_name(&git_dir),
        branch: branch_name(head.trim(), cwd)?,
    })
}

fn find_git_dir(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors().find_map(|dir| {
        let dot_git = dir.join(".git");
        let meta = fs::metadata(&dot_git).ok()?;
        if meta.is_dir() {
            // An unrelated directory called `.git` has no HEAD; keep looking.
            return dot_git.join("HEAD").exists().then_some(dot_git);
        }
        // Linked worktrees and submodules use a file: `gitdir: <path>`.
        let content = fs::read_to_string(&dot_git).ok()?;
        let target = content.strip_prefix("gitdir:")?.trim();
        Some(dir.join(target))
    })
}

fn worktree_name(git_dir: &Path) -> Option<String> {
    // Only linked worktrees have `commondir`; submodules do not.
    if !git_dir.join("commondir").exists() {
        return None;
    }
    Some(git_dir.file_name()?.to_string_lossy().into_owned())
}

fn branch_name(head: &str, cwd: &Path) -> Option<String> {
    match head.strip_prefix("ref:").map(str::trim) {
        // Placeholder written by repositories using the reftable format,
        // whose real HEAD only git can read.
        Some("refs/heads/.invalid") => ask_git(cwd),
        Some(name) => Some(name.strip_prefix("refs/heads/").unwrap_or(name).to_owned()),
        None => Some(format!("({})", head.get(..7)?)),
    }
}

fn ask_git(cwd: &Path) -> Option<String> {
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("--no-optional-locks")
            .args(args)
            .current_dir(cwd)
            .output()
            .ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let text = text.trim();
        (out.status.success() && !text.is_empty()).then(|| text.to_owned())
    };
    run(&["symbolic-ref", "--short", "HEAD"])
        .or_else(|| run(&["rev-parse", "--short", "HEAD"]).map(|sha| format!("({sha})")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("mkccstatus-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, content: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        fn read(&self, cwd: &str) -> Option<(Option<String>, String)> {
            read(&self.0.join(cwd)).map(|g| (g.worktree, g.branch))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn info(worktree: Option<&str>, branch: &str) -> Option<(Option<String>, String)> {
        Some((worktree.map(str::to_owned), branch.to_owned()))
    }

    #[test]
    fn branch_from_subdirectory() {
        let t = TempDir::new();
        t.write("repo/.git/HEAD", "ref: refs/heads/feature/x\n");
        t.write("repo/src/deep/file", "");
        assert_eq!(t.read("repo/src/deep"), info(None, "feature/x"));
    }

    #[test]
    fn detached_head_shows_short_sha() {
        let t = TempDir::new();
        t.write(".git/HEAD", "38781f8a00000000000000000000000000000000\n");
        assert_eq!(t.read(""), info(None, "(38781f8)"));
    }

    #[test]
    fn linked_worktree() {
        let t = TempDir::new();
        t.write("repo/.git/worktrees/wt/HEAD", "ref: refs/heads/topic\n");
        t.write("repo/.git/worktrees/wt/commondir", "../..\n");
        t.write("wt/.git", "gitdir: ../repo/.git/worktrees/wt\n");
        assert_eq!(t.read("wt"), info(Some("wt"), "topic"));
    }

    #[test]
    fn submodule_is_not_a_worktree() {
        let t = TempDir::new();
        t.write("repo/.git/modules/sub/HEAD", "ref: refs/heads/main\n");
        t.write("repo/sub/.git", "gitdir: ../.git/modules/sub\n");
        assert_eq!(t.read("repo/sub"), info(None, "main"));
    }

    #[test]
    fn outside_a_repository() {
        let t = TempDir::new();
        assert_eq!(t.read(""), None);
    }
}
