//! Checks that each test repository really is in the state it claims to be.

use branchboard_testkit::TestRepo;

#[test]
fn ahead_and_behind() {
    let repo = TestRepo::ahead_and_behind();
    assert_eq!(
        repo.git(&["rev-list", "--left-right", "--count", "main...origin/main"]),
        "1\t1"
    );
    let upstream = "--format=%(upstream)";
    assert_eq!(
        repo.git(&["for-each-ref", upstream, "refs/heads/local-only"]),
        ""
    );
}

#[test]
fn every_file_state() {
    let status = TestRepo::every_file_state().git(&["status", "--porcelain", "--ignored"]);
    let mut lines: Vec<_> = status.lines().collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            " D deleted.txt",
            " M unstaged.txt",
            "!! ignored.log",
            "?? untracked.txt",
            "M  staged.txt",
            "R  renamed-old.txt -> renamed-new.txt",
        ]
    );
}

#[test]
fn stopped_merge_and_rebase() {
    let merge = TestRepo::merge_conflict();
    assert!(merge.folder().join(".git/MERGE_HEAD").exists());
    let rebase = TestRepo::rebase_conflict();
    assert!(rebase.folder().join(".git/rebase-merge").exists());
    for repo in [merge, rebase] {
        assert_eq!(
            repo.git(&["diff", "--name-only", "--diff-filter=U"]),
            "shared.txt"
        );
    }
}

#[test]
fn shallow_copy() {
    let repo = TestRepo::shallow();
    assert_eq!(repo.git(&["rev-parse", "--is-shallow-repository"]), "true");
    assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]), "1");
}

#[test]
fn submodule() {
    let repo = TestRepo::with_submodule();
    assert!(
        repo.git(&["ls-files", "--stage", "library"])
            .starts_with("160000")
    );
}

#[test]
fn unusual_file_names() {
    let (repo, mut names) = TestRepo::unusual_file_names();
    let listed = repo.git(&["ls-files", "--others", "-z"]);
    let mut listed: Vec<_> = listed.split_terminator('\0').collect();
    listed.sort_unstable();
    names.sort_unstable();
    assert_eq!(listed, names);
}

#[cfg(unix)]
#[test]
fn symlink_leads_outside() {
    let repo = TestRepo::escaping_symlink();
    let target = repo.folder().join("escape").canonicalize().unwrap();
    assert!(!target.starts_with(repo.folder().canonicalize().unwrap()));
}
