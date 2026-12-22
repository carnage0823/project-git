use branchboard_core::action::{Action, ActionDesk, Requester};
use branchboard_core::snapshot::SnapshotKeeper;
use branchboard_core::{Git, Repository};
use branchboard_testkit::TestRepo;
use std::time::{Duration, Instant};

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

fn paths(repo: &TestRepo, id: &str) -> Vec<String> {
    let changes = open(repo).commit_details(id).unwrap().changes;
    changes.into_iter().map(|change| change.path).collect()
}

#[test]
fn keeps_all_work_without_disturbing_anything() {
    let repo = TestRepo::every_file_state();
    let state = || {
        (
            repo.git(&["status", "--porcelain=v2", "--branch"]),
            repo.git(&["ls-files", "--stage"]),
            repo.git(&["branch", "--all"]),
            repo.git(&["stash", "list"]),
        )
    };
    let before = state();
    let snapshot = open(&repo).take_snapshot("Test").unwrap().unwrap();
    assert_eq!(state(), before);
    let mut kept = paths(&repo, &snapshot.id);
    kept.sort_unstable();
    assert_eq!(
        kept,
        [
            "deleted.txt",
            "renamed-new.txt",
            "staged.txt",
            "unstaged.txt",
            "untracked.txt"
        ]
    );
}

#[test]
fn leaves_out_likely_secrets() {
    let repo = TestRepo::with_commit();
    repo.write(".env", "PASSWORD=x");
    repo.write("app.js", "x");
    let snapshot = open(&repo).take_snapshot("Test").unwrap().unwrap();
    assert_eq!(paths(&repo, &snapshot.id), ["app.js"]);
}

#[test]
fn makes_none_when_nothing_changed() {
    let repo = TestRepo::with_commit();
    assert_eq!(open(&repo).take_snapshot("Test").unwrap(), None);
    repo.write("a.txt", "x");
    let first = open(&repo).take_snapshot("Test").unwrap();
    assert_eq!(open(&repo).take_snapshot("Again").unwrap(), first);
    assert_eq!(open(&repo).snapshots().unwrap().len(), 1);
}

#[test]
fn works_before_the_first_commit_and_during_a_clash() {
    let empty = TestRepo::empty();
    empty.write("first.txt", "x");
    let clash = TestRepo::merge_conflict();
    for (repo, file) in [(empty, "first.txt"), (clash, "shared.txt")] {
        let snapshot = open(&repo).take_snapshot("Test").unwrap().unwrap();
        assert_eq!(paths(&repo, &snapshot.id), [file]);
    }
}

#[test]
fn each_working_folder_has_its_own() {
    let (repo, other) = TestRepo::with_worktree();
    std::fs::write(other.join("agent.txt"), "x").unwrap();
    let there = Repository::open(Git::locate().unwrap(), &other).unwrap();
    there.take_snapshot("Test").unwrap().unwrap();
    assert_eq!(there.snapshots().unwrap().len(), 1);
    assert!(open(&repo).snapshots().unwrap().is_empty());
}

#[test]
fn old_ones_are_forgotten() {
    let repo = TestRepo::with_commit();
    for number in 0..63 {
        repo.write("a.txt", &number.to_string());
        open(&repo)
            .take_snapshot(&format!("Number {number}"))
            .unwrap();
    }
    let kept = open(&repo).snapshots().unwrap();
    assert_eq!((kept.len(), kept[0].reason.as_str()), (60, "Number 62"));
}

#[test]
fn brings_back_one_file_that_an_agent_overwrote() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write("mine.txt", "an hour of work\n");
    repo.write("other.txt", "old\n");
    let snapshot = open(&repo).take_snapshot("Test").unwrap().unwrap();
    repo.write("mine.txt", "overwritten\n");
    repo.write("other.txt", "newer\n");
    repo.write("later.txt", "made afterwards\n");

    let restore = |paths: Option<Vec<String>>| {
        let action = Action::RestoreSnapshot {
            id: snapshot.id.clone(),
            paths,
        };
        let proposal = desk
            .propose(open(&repo), Requester::Person, action)
            .unwrap();
        desk.approve(proposal.id).unwrap()
    };
    let read = |name| std::fs::read_to_string(repo.folder().join(name)).unwrap();
    restore(Some(vec!["mine.txt".into()]));
    assert_eq!(
        (read("mine.txt"), read("other.txt")),
        ("an hour of work\n".into(), "newer\n".into())
    );

    let undo = restore(None).undo_id.unwrap();
    assert_eq!(
        (read("other.txt"), read("later.txt")),
        ("old\n".into(), "made afterwards\n".into())
    );
    let undo = desk.propose_undo(open(&repo), undo).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(read("other.txt"), "newer\n");
}

#[test]
fn only_restores_real_snapshots() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let id = repo.git(&["rev-parse", "HEAD"]);
    let action = Action::RestoreSnapshot { id, paths: None };
    assert!(
        desk.propose(open(&repo), Requester::Person, action)
            .is_err()
    );
}

#[test]
fn keeps_copies_by_itself_until_stopped() {
    let repo = TestRepo::with_commit();
    repo.write("a.txt", "first");
    let every = Duration::from_millis(50);
    let keeper = SnapshotKeeper::start(vec![open(&repo)], every, |error| panic!("{error}"));
    let wait_for = |count| {
        let start = Instant::now();
        while open(&repo).snapshots().unwrap().len() < count {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no snapshot was made"
            );
            std::thread::sleep(every);
        }
    };
    wait_for(1);
    repo.write("a.txt", "second");
    wait_for(2);
    drop(keeper);
}
