use std::path::Path;

use branchboard_core::{ErrorKind, Git, Head, Repository, Result};
use branchboard_testkit::TestRepo;

fn open(folder: &Path) -> Result<Repository> {
    Repository::open(Git::locate().unwrap(), folder)
}

fn head(folder: &Path) -> Head {
    open(folder).unwrap().head().unwrap()
}

fn branch(name: &str) -> Head {
    Head::Branch { name: name.into() }
}

#[test]
fn opens_the_project_from_a_folder_inside_it() {
    let repo = TestRepo::with_commit();
    repo.write("deep/inside/file.txt", "x");
    let info = open(&repo.folder().join("deep/inside")).unwrap().overview().unwrap();
    assert_eq!(info.name, "project");
    assert_eq!(info.folder.canonicalize().unwrap(), repo.folder().canonicalize().unwrap());
    assert_eq!(info.head, branch("main"));
}

#[test]
fn reports_what_is_open_in_each_awkward_state() {
    assert_eq!(head(TestRepo::empty().folder()), Head::NoCommitsYet { branch: "main".into() });
    assert_eq!(head(TestRepo::merge_conflict().folder()), branch("main"));
    assert_eq!(head(TestRepo::shallow().folder()), branch("main"));
    assert_eq!(head(TestRepo::with_submodule().folder()), branch("main"));

    let detached = TestRepo::detached();
    let commit = detached.git(&["rev-parse", "HEAD"]);
    assert_eq!(head(detached.folder()), Head::Detached { commit });
}

#[test]
fn working_folders_each_have_their_own_branch() {
    let (repo, other) = TestRepo::with_worktree();
    assert_eq!(head(repo.folder()), branch("main"));
    assert_eq!(head(&other), branch("feature"));
}

#[test]
fn explains_folders_that_cannot_be_opened() {
    let repo = TestRepo::ahead_and_behind();
    let plain = repo.beside("plain");
    std::fs::create_dir(&plain).unwrap();
    for (folder, kind) in [
        (plain, ErrorKind::NotARepository),
        (repo.beside("remote.git"), ErrorKind::NotARepository),
        (repo.beside("missing"), ErrorKind::FolderUnavailable),
    ] {
        assert_eq!(open(&folder).unwrap_err().kind, kind, "{}", folder.display());
    }
}

#[cfg(unix)]
#[test]
fn never_runs_a_program_named_in_the_projects_settings() {
    use std::os::unix::fs::PermissionsExt;

    let repo = TestRepo::with_commit();
    let marker = repo.beside("it-ran");
    let program = repo.beside("program.sh");
    std::fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.git(&["config", "core.fsmonitor", program.to_str().unwrap()]);

    open(repo.folder()).unwrap().overview().unwrap();
    assert!(!marker.exists());
}

#[test]
fn starts_using_git_in_a_plain_folder_once() {
    let repo = TestRepo::with_commit();
    let plain = repo.beside("plain");
    std::fs::create_dir(&plain).unwrap();
    std::fs::write(plain.join("notes.txt"), "x").unwrap();
    let git = Git::locate().unwrap();
    Repository::create(&git, &plain).unwrap();
    assert_eq!(head(&plain), Head::NoCommitsYet { branch: "main".into() });
    assert!(plain.join("notes.txt").exists());
    assert!(Repository::create(&git, &plain).is_err());
}
