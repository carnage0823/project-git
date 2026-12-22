use branchboard_core::action::{Action, ActionDesk, Decision, Requester, Suggestion};
use branchboard_core::diff::Combining;
use branchboard_core::news::What;
use branchboard_core::{Git, Repository};
use branchboard_testkit::TestRepo;

fn open(folder: &std::path::Path) -> Repository {
    Repository::open(Git::locate().unwrap(), folder).unwrap()
}

#[test]
fn tells_what_happened_to_branches_meanwhile() {
    let repo = TestRepo::with_commit();
    for name in ["gone", "rewritten"] {
        repo.git(&["branch", name]);
    }
    repo.git(&["checkout", "-q", "rewritten"]);
    repo.commit_file("r.txt", "1", "Old idea");
    repo.git(&["checkout", "-q", "main"]);
    let project = open(repo.folder());
    let before = project.heads().unwrap();
    assert!(project.news_since(&before).unwrap().is_empty());

    repo.commit_file("a.txt", "1", "Add a");
    repo.git(&["branch", "-D", "gone"]);
    repo.git(&["branch", "-f", "rewritten", "main~1"]);
    repo.git(&["checkout", "-q", "-b", "fresh"]);
    repo.commit_file("b.txt", "1", "Add b");

    let news = project.news_since(&before).unwrap();
    let find = |name: &str| &news.iter().find(|item| item.name == name).unwrap().what;
    let messages = |commits: &[branchboard_core::overview::Commit]| -> Vec<String> {
        commits.iter().map(|commit| commit.message.clone()).collect()
    };
    assert_eq!(news.len(), 4);
    assert_eq!(find("gone"), &What::Deleted);
    assert!(matches!(find("main"), What::Moved { commits, rewritten: false }
        if messages(commits) == ["Add a"]));
    assert!(matches!(find("rewritten"), What::Moved { commits, rewritten: true }
        if commits.is_empty()));
    assert!(matches!(find("fresh"), What::New { commits }
        if messages(commits) == ["Add b", "Add a"]));

    // A saved commit that no longer exists is not an error.
    let lost = [("refs/heads/main".to_owned(), "1".repeat(40))].into();
    assert!(!project.news_since(&lost).unwrap().is_empty());
}

#[test]
fn warns_when_two_folders_change_the_same_things() {
    let (repo, other) = TestRepo::with_worktree();
    let project = open(repo.folder());
    assert!(project.clash_alerts().unwrap().is_empty());

    repo.write("same.txt", "mine");
    std::fs::write(other.join("same.txt"), "theirs").unwrap();
    let alerts = project.clash_alerts().unwrap();
    assert_eq!(alerts.len(), 1);
    assert!(!alerts[0].committed);
    assert_eq!(alerts[0].files, ["same.txt"]);

    repo.commit_file("same.txt", "mine", "Mine");
    let there = ["-C", other.to_str().unwrap()];
    repo.git(&[&there[..], &["add", "same.txt"]].concat());
    repo.git(&[&there[..], &["commit", "-qm", "Theirs"]].concat());
    let alerts = project.clash_alerts().unwrap();
    assert_eq!(alerts.len(), 1);
    assert!(alerts[0].committed);
    assert_eq!(alerts[0].files, ["same.txt"]);
}

#[test]
fn gathers_what_to_check_before_combining() {
    let repo = TestRepo::with_commit();
    repo.git(&["checkout", "-q", "-b", "work"]);
    repo.commit_file("key.txt", &format!("AKIA{}", "A".repeat(16)), "Add key");
    repo.git(&["checkout", "-q", "main"]);
    let review = open(repo.folder()).review("refs/heads/work").unwrap();
    assert_eq!((review.commits, review.changes.len()), (1, 1));
    assert_eq!(review.combining, Combining::Clean);
    assert!(review.worries[0].contains("key.txt"));
}

#[test]
fn agents_can_ask_and_learn_the_answer() {
    let repo = TestRepo::with_commit();
    let (desk, project) = (ActionDesk::default(), open(repo.folder()));
    let ask = |name: &str| {
        let requester = Requester::Agent { name: "robot".into() };
        let action = Action::CreateBranch { name: name.into(), start_at: None };
        desk.propose(project.clone(), requester, action)
    };
    let (one, two, three) = (ask("one").unwrap(), ask("two").unwrap(), ask("three").unwrap());
    let mine = desk.propose(
        project.clone(),
        Requester::Person,
        Action::Commit { message: "x".into(), paths: vec![] },
    );
    assert!(mine.is_err());
    assert_eq!(desk.waiting(&project).len(), 3);
    assert_eq!(desk.decision(one.id), Decision::Waiting);

    desk.approve(one.id).unwrap();
    desk.cancel(two.id);
    repo.git(&["branch", "three"]);
    desk.approve(three.id).unwrap_err();
    assert!(matches!(desk.decision(one.id), Decision::Done { .. }));
    assert_eq!(desk.decision(two.id), Decision::Declined);
    assert!(matches!(desk.decision(three.id), Decision::Failed { .. }));
    assert_eq!(desk.decision(99), Decision::Unknown);
    assert!(desk.waiting(&project).is_empty());

    for number in 0..20 {
        ask(&format!("n{number}")).unwrap();
    }
    assert!(ask("one-too-many").is_err());
}

#[test]
fn an_ai_can_only_ask_for_a_short_list_of_things() {
    let filled = |kind: &str| Suggestion {
        kind: kind.into(),
        paths: vec!["a".into()],
        ..Suggestion::default()
    };
    assert!(Suggestion::KINDS.iter().all(|kind| filled(kind).into_action().is_some()));
    for kind in ["none", "discard", "deleteBranch", "useAccount", "connect", "approve"] {
        assert!(filled(kind).into_action().is_none());
    }
}
