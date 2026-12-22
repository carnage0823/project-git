use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use branchboard_core::overview::{ChangeKind, Overview, Unfinished, Upload};
use branchboard_core::{Git, ProjectWatcher, Repository};
use branchboard_testkit::TestRepo;

fn open(folder: &Path) -> Repository {
    Repository::open(Git::locate().unwrap(), folder).unwrap()
}

fn overview(repo: &TestRepo) -> Overview {
    open(repo.folder()).overview().unwrap()
}

#[test]
fn lists_each_kind_of_change_but_not_ignored_files() {
    let changes = overview(&TestRepo::every_file_state()).changes;
    let found: Vec<_> = changes
        .iter()
        .map(|change| (change.path.as_str(), change.kind, change.tracked))
        .collect();
    assert_eq!(
        found,
        [
            ("deleted.txt", ChangeKind::Deleted, true),
            ("renamed-new.txt", ChangeKind::Renamed, true),
            ("staged.txt", ChangeKind::Edited, true),
            ("unstaged.txt", ChangeKind::Edited, true),
            ("untracked.txt", ChangeKind::New, false),
        ]
    );
    assert_eq!(changes[1].previous_path.as_deref(), Some("renamed-old.txt"));
}

#[test]
fn keeps_unusual_file_names_intact() {
    let (repo, mut names) = TestRepo::unusual_file_names();
    names.sort_unstable();
    let changes = overview(&repo).changes;
    assert_eq!(
        changes
            .iter()
            .map(|change| change.path.as_str())
            .collect::<Vec<_>>(),
        names
    );
}

#[test]
fn tells_uploaded_branches_from_the_rest() {
    let repo = TestRepo::ahead_and_behind();
    let project = overview(&repo);
    let linked = Upload::Linked {
        upstream: "origin/main".into(),
        ahead: 1,
        behind: 1,
    };
    assert_eq!(project.upload, linked);
    let find = |name| {
        project
            .branches
            .iter()
            .find(|branch| branch.name == name)
            .unwrap()
    };
    assert_eq!(find("local-only").upload, Some(Upload::NotLinked));
    assert_eq!(find("main").open_in.as_ref(), Some(&project.folder));
    assert!(find("origin/main").online);

    repo.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(
        overview(&repo).upload,
        Upload::Gone {
            upstream: "origin/main".into()
        }
    );
    assert_eq!(overview(&TestRepo::with_commit()).upload, Upload::NoRemote);
}

#[test]
fn notices_unfinished_work() {
    for (repo, expected) in [
        (TestRepo::merge_conflict(), Some(Unfinished::Merge)),
        (TestRepo::rebase_conflict(), Some(Unfinished::Rebase)),
        (TestRepo::with_commit(), None),
    ] {
        let project = overview(&repo);
        assert_eq!(project.unfinished, expected);
        let conflict = project
            .changes
            .iter()
            .any(|change| change.kind == ChangeKind::Conflicted);
        assert_eq!(conflict, expected.is_some());
    }
}

#[test]
fn reads_commits_even_when_there_are_none() {
    let empty = overview(&TestRepo::empty());
    assert!(empty.commits.is_empty() && empty.branches.is_empty());

    let shallow = overview(&TestRepo::shallow());
    assert!(shallow.shallow);
    assert_eq!(shallow.commits.len(), 1);

    let repo = TestRepo::conflicting_branches();
    let commits = open(repo.folder())
        .recent_commits("refs/heads/theirs")
        .unwrap();
    let messages: Vec<_> = commits
        .iter()
        .map(|commit| commit.message.as_str())
        .collect();
    assert_eq!(messages, ["Their change", "Original"]);
    assert_eq!(commits[0].author, "Test Person");
    assert_eq!(commits[0].parents, [commits[1].id.clone()]);
}

#[test]
fn describes_every_working_folder() {
    let (repo, other) = TestRepo::with_worktree();
    std::fs::write(other.join("agent.txt"), "x").unwrap();
    let folders = overview(&repo).working_folders;
    let found: Vec<_> = folders
        .iter()
        .map(|f| (f.branch.as_deref(), f.current, f.exists, f.changed_files))
        .collect();
    assert_eq!(
        found,
        [
            (Some("main"), true, true, Some(0)),
            (Some("feature"), false, true, Some(1))
        ]
    );

    std::fs::remove_dir_all(&other).unwrap();
    let folders = overview(&repo).working_folders;
    assert_eq!((folders[1].exists, folders[1].changed_files), (false, None));
}

#[test]
fn notices_changes_in_any_working_folder_and_then_stops() {
    let (repo, other) = TestRepo::with_worktree();
    let folders = open(repo.folder()).folders_to_watch().unwrap();
    let (sender, changed) = mpsc::channel();
    let watcher = ProjectWatcher::start(&folders, move || {
        let _ = sender.send(());
    })
    .unwrap();
    let wait = Duration::from_secs(10);

    // Creating the test project can itself still be reported, so let that settle.
    while changed.recv_timeout(Duration::from_secs(1)).is_ok() {}
    std::fs::write(other.join("agent.txt"), "x").unwrap();
    changed
        .recv_timeout(wait)
        .expect("a change in the other folder");

    while changed.recv_timeout(Duration::from_secs(1)).is_ok() {}
    repo.git(&["branch", "made-elsewhere"]);
    changed.recv_timeout(wait).expect("a new branch");

    drop(watcher);
    while changed.recv_timeout(Duration::from_secs(1)).is_ok() {}
    assert_eq!(changed.try_recv(), Err(mpsc::TryRecvError::Disconnected));
}
