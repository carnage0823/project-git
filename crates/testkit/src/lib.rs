//! Throwaway repositories in states that are awkward to handle.
//!
//! Each lives in its own temporary folder and ignores the computer's Git settings, so
//! tests can run side by side and never touch a real project.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use tempfile::TempDir;

pub struct TestRepo {
    temp: TempDir,
    folder: PathBuf,
}

impl TestRepo {
    /// A repository with no commits.
    pub fn empty() -> Self {
        let temp = tempfile::tempdir().expect("temporary folder");
        let folder = temp.path().join("project");
        fs::create_dir(&folder).expect("project folder");
        fs::write(temp.path().join("gitconfig"), "").expect("empty settings");
        let repo = Self { temp, folder };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        repo.configure(&repo.folder);
        repo
    }

    /// One commit on `main`, containing `readme.md`.
    pub fn with_commit() -> Self {
        let repo = Self::empty();
        repo.commit_file("readme.md", "hello\n", "First commit");
        repo
    }

    /// `main` in the project folder, and `feature` in a second working folder.
    pub fn with_worktree() -> (Self, PathBuf) {
        let repo = Self::with_commit();
        let other = repo.beside("feature-folder");
        repo.git(&["worktree", "add", "--quiet", "-b", "feature", path(&other)]);
        (repo, other)
    }

    /// `main` has one commit to upload and one to download. `local-only` has no upstream.
    pub fn ahead_and_behind() -> Self {
        let repo = Self::with_commit();
        let remote = repo.beside("remote.git");
        repo.git(&["init", "--quiet", "--bare", path(&remote)]);
        repo.git(&["remote", "add", "origin", path(&remote)]);
        repo.commit_file("theirs.txt", "theirs\n", "Their commit");
        repo.git(&["push", "--quiet", "--set-upstream", "origin", "main"]);
        repo.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        repo.commit_file("ours.txt", "ours\n", "Our commit");
        repo.git(&["branch", "--no-track", "local-only"]);
        repo
    }

    /// One file in each state, named after it: `staged.txt`, `unstaged.txt`, `deleted.txt`,
    /// `renamed-new.txt`, `untracked.txt` and `ignored.log`.
    pub fn every_file_state() -> Self {
        let repo = Self::empty();
        repo.write(".gitignore", "*.log\n");
        for name in [
            "staged.txt",
            "unstaged.txt",
            "deleted.txt",
            "renamed-old.txt",
        ] {
            repo.write(name, &format!("original contents of {name}\n"));
        }
        repo.git(&["add", "--all"]);
        repo.git(&["commit", "--quiet", "-m", "Files"]);
        repo.write("staged.txt", "changed\n");
        repo.git(&["add", "staged.txt"]);
        repo.git(&["mv", "renamed-old.txt", "renamed-new.txt"]);
        repo.write("unstaged.txt", "changed\n");
        fs::remove_file(repo.folder.join("deleted.txt")).expect("delete");
        repo.write("untracked.txt", "new\n");
        repo.write("ignored.log", "noise\n");
        repo
    }

    /// An older commit is open instead of a branch.
    pub fn detached() -> Self {
        let repo = Self::with_commit();
        repo.commit_file("second.txt", "second\n", "Second commit");
        repo.git(&["checkout", "--quiet", "--detach", "HEAD~1"]);
        repo
    }

    /// Stopped halfway through a merge, with a conflict in `shared.txt`.
    pub fn merge_conflict() -> Self {
        let repo = Self::conflicting_branches();
        repo.git_expecting_failure(&["merge", "theirs"]);
        repo
    }

    /// Stopped halfway through a rebase, with a conflict in `shared.txt`.
    pub fn rebase_conflict() -> Self {
        let repo = Self::conflicting_branches();
        repo.git_expecting_failure(&["rebase", "theirs"]);
        repo
    }

    /// `main` and `theirs` change the same line of `shared.txt`. No merge has been started.
    pub fn conflicting_branches() -> Self {
        let repo = Self::empty();
        repo.commit_file("shared.txt", "original\n", "Original");
        repo.git(&["checkout", "--quiet", "-b", "theirs"]);
        repo.commit_file("shared.txt", "their version\n", "Their change");
        repo.git(&["checkout", "--quiet", "main"]);
        repo.commit_file("shared.txt", "our version\n", "Our change");
        repo
    }

    /// Contains another repository, in `library/`.
    pub fn with_submodule() -> Self {
        let library = Self::with_commit();
        let repo = Self::with_commit();
        let source = path(&library.folder);
        repo.git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            source,
            "library",
        ]);
        repo.git(&["commit", "--quiet", "-m", "Add library"]);
        repo
    }

    /// A copy that was downloaded with only its latest commit.
    pub fn shallow() -> Self {
        let mut repo = Self::with_commit();
        repo.commit_file("second.txt", "second\n", "Second commit");
        let copy = repo.beside("shallow");
        // Git ignores `--depth` for plain paths, but not for `file://` addresses.
        let slashes = path(&repo.folder).replace('\\', "/");
        let source = format!("file:///{}", slashes.trim_start_matches('/'));
        repo.git(&["clone", "--quiet", "--depth=1", &source, path(&copy)]);
        repo.configure(&copy);
        repo.folder = copy;
        repo
    }

    /// Untracked files whose names are easy to mishandle. Returns the names.
    pub fn unusual_file_names() -> (Self, Vec<&'static str>) {
        let repo = Self::with_commit();
        let mut names = vec![
            "with space.txt",
            "-starts-with-dash.txt",
            "हिन्दी.txt",
            "🎉.txt",
        ];
        // Windows does not allow these characters in file names.
        if cfg!(unix) {
            names.extend(["line\nbreak.txt", "quote\".txt", "tab\t.txt"]);
        }
        for name in &names {
            repo.write(name, "x\n");
        }
        (repo, names)
    }

    /// `escape` is a link that leads to a private file outside the project.
    #[cfg(unix)]
    pub fn escaping_symlink() -> Self {
        let repo = Self::with_commit();
        let outside = repo.beside("private.txt");
        fs::write(&outside, "private\n").expect("outside file");
        std::os::unix::fs::symlink(&outside, repo.folder.join("escape")).expect("link");
        repo
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A path next to the project, removed along with it.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.temp.path().join(name)
    }

    pub fn write(&self, name: &str, contents: &str) {
        let file = self.folder.join(name);
        fs::create_dir_all(file.parent().expect("parent")).expect("folders");
        fs::write(file, contents).expect("write file");
    }

    pub fn commit_file(&self, name: &str, contents: &str, message: &str) {
        self.write(name, contents);
        self.git(&["add", "--", name]);
        self.git(&["commit", "--quiet", "-m", message]);
    }

    /// Runs Git in the project folder and returns its trimmed output. Panics if it fails.
    pub fn git(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .expect("UTF-8 output")
            .trim_end()
            .to_owned()
    }

    fn git_expecting_failure(&self, args: &[&str]) {
        assert!(
            !self.run(args).status.success(),
            "git {args:?} should have failed"
        );
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(program())
            .args(args)
            .current_dir(&self.folder)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.temp.path().join("gitconfig"))
            .env("GIT_EDITOR", "true")
            .env("LC_ALL", "C")
            .output()
            .expect("Git must be installed to run the tests")
    }

    /// Settings kept in the repository also apply when the code under test runs Git.
    fn configure(&self, folder: &Path) {
        for (key, value) in [
            ("user.name", "Test Person"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            self.git(&["-C", path(folder), "config", key, value]);
        }
    }
}

/// The real Git on macOS, because Apple's launcher makes every command slower.
fn program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let output = Command::new("git")
            .arg("--exec-path")
            .output()
            .expect("Git is installed");
        let folder = String::from_utf8(output.stdout).expect("UTF-8 path");
        let direct = Path::new(folder.trim_end()).join("git");
        if cfg!(target_os = "macos") && direct.is_file() {
            direct
        } else {
            "git".into()
        }
    })
}

fn path(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}
