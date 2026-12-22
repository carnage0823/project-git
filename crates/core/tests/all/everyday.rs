use branchboard_core::action::{Action, ActionDesk, Keep, Preview, Requester};
use branchboard_core::overview::{Unfinished, Upload};
use branchboard_core::{Error, ErrorKind, Git, Repository};
use branchboard_testkit::TestRepo;

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

fn preview(repo: &TestRepo, action: Action) -> Result<Preview, Error> {
    Ok(ActionDesk::default().propose(open(repo), Requester::Person, action)?.preview)
}

fn act(desk: &ActionDesk, repo: &TestRepo, action: Action) -> Result<Option<u64>, Error> {
    let proposal = desk.propose(open(repo), Requester::Person, action)?;
    Ok(desk.approve(proposal.id)?.undo_id)
}

fn undo(desk: &ActionDesk, repo: &TestRepo, id: Option<u64>) -> Result<(), Error> {
    let proposal = desk.propose_undo(open(repo), id.expect("something to undo"))?;
    desk.approve(proposal.id).map(|_| ())
}

fn commit(message: &str, paths: &[&str]) -> Action {
    Action::Commit { message: message.into(), paths: paths.iter().map(|&p| p.into()).collect() }
}

fn combine(branch: &str) -> Action {
    Action::Combine { branch: format!("refs/heads/{branch}") }
}

fn status(repo: &TestRepo) -> String {
    repo.git(&["status", "--porcelain"])
}

fn read(repo: &TestRepo, name: &str) -> String {
    std::fs::read_to_string(repo.folder().join(name)).unwrap()
}

#[test]
fn commits_only_the_chosen_files_and_can_undo() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::every_file_state());
    let before = repo.git(&["rev-parse", "HEAD"]);
    let id = act(
        &desk,
        &repo,
        commit("# My work\n\nMore", &["untracked.txt", "renamed-new.txt", "deleted.txt"]),
    );
    assert_eq!(repo.git(&["log", "-1", "--format=%B"]).trim(), "# My work\n\nMore");
    let changed = repo.git(&["diff", "--name-status", "--no-renames", "HEAD~1", "HEAD"]);
    assert_eq!(changed, "D\tdeleted.txt\nA\trenamed-new.txt\nD\trenamed-old.txt\nA\tuntracked.txt");
    // Something prepared elsewhere stays prepared.
    assert_eq!(status(&repo), "M  staged.txt\n M unstaged.txt");

    undo(&desk, &repo, id.unwrap()).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(open(&repo).changes().unwrap().len(), 5);
}

#[test]
fn makes_and_undoes_the_very_first_commit() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::empty());
    repo.write("a.txt", "x");
    let id = act(&desk, &repo, commit("First", &["a.txt"])).unwrap();
    assert_eq!(repo.git(&["log", "--format=%s"]), "First");
    undo(&desk, &repo, id).unwrap();
    assert_eq!(read(&repo, "a.txt"), "x");
    assert_eq!(open(&repo).changes().unwrap().len(), 1);
}

#[test]
fn commits_files_with_unusual_names() {
    let (repo, names) = TestRepo::unusual_file_names();
    act(&ActionDesk::default(), &repo, commit("All", &names)).unwrap();
    assert_eq!(status(&repo), "");
}

#[test]
fn refuses_commits_that_make_no_sense() {
    let repo = TestRepo::every_file_state();
    for (message, path) in [(" ", "staged.txt"), ("x", "readme.md"), ("x", "ignored.log")] {
        assert_eq!(
            preview(&repo, commit(message, &[path])).unwrap_err().kind,
            ErrorKind::InvalidInput
        );
    }
    assert!(preview(&repo, commit("x", &[])).is_err());
}

#[test]
fn warns_about_secrets_before_committing_and_uploading() {
    let desk = ActionDesk::default();
    let repo = TestRepo::ahead_and_behind();
    repo.git(&["reset", "--quiet", "--hard", "origin/main"]);
    let key = format!("key = 'ghp_{}'\n", "a1B2".repeat(10));
    repo.write("config.js", &key);
    repo.write(".env", "x=1\n");
    let action = commit("Settings", &["config.js", ".env"]);
    let cautions = preview(&repo, action.clone()).unwrap().cautions.join("\n");
    assert!(
        cautions.contains("“config.js” seems to contain") && cautions.contains("“.env” usually")
    );

    act(&desk, &repo, action).unwrap();
    // Removing it in a later commit doesn't help: the earlier one is uploaded too.
    repo.commit_file("config.js", "clean\n", "Remove key");
    let cautions = preview(&repo, Action::Upload).unwrap().cautions.join("\n");
    assert!(cautions.contains("“config.js” seems to contain"), "{cautions}");
    assert!(!cautions.contains("ghp_"));
}

#[test]
fn uploads_and_links_a_new_branch() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::ahead_and_behind());
    // This one is behind, so uploading would be refused online anyway.
    assert_eq!(preview(&repo, Action::Upload).unwrap_err().kind, ErrorKind::InvalidInput);

    repo.git(&["checkout", "--quiet", "local-only"]);
    act(&desk, &repo, Action::Upload).unwrap();
    let upload = open(&repo).overview().unwrap().upload;
    assert_eq!(
        upload,
        Upload::Linked { upstream: "origin/local-only".into(), ahead: 0, behind: 0 }
    );
    assert!(preview(&repo, Action::Upload).is_err());
    assert!(preview(&TestRepo::with_commit(), Action::Upload).is_err());
}

#[test]
fn an_uploaded_commit_can_no_longer_be_undone() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::ahead_and_behind());
    repo.git(&["checkout", "--quiet", "local-only"]);
    repo.write("a.txt", "x");
    let id = act(&desk, &repo, commit("A", &["a.txt"])).unwrap();
    act(&desk, &repo, Action::Upload).unwrap();
    assert_eq!(undo(&desk, &repo, id).unwrap_err().kind, ErrorKind::InvalidInput);
}

#[test]
fn says_plainly_when_someone_uploaded_in_the_meantime() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::ahead_and_behind());
    // Pretend the last check found nothing new.
    repo.git(&["update-ref", "refs/remotes/origin/main", "main~1"]);
    let error = act(&desk, &repo, Action::Upload).unwrap_err();
    assert_eq!(error.kind, ErrorKind::OnlineIsNewer);
}

#[test]
fn gets_updates_and_can_go_back() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::ahead_and_behind());
    let before = repo.git(&["rev-parse", "HEAD"]);
    let id = act(&desk, &repo, Action::GetUpdates).unwrap();
    assert_eq!(
        (read(&repo, "ours.txt"), read(&repo, "theirs.txt")),
        ("ours\n".into(), "theirs\n".into())
    );
    undo(&desk, &repo, id).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert!(!repo.folder().join("theirs.txt").exists());
}

#[test]
fn never_combines_over_uncommitted_work() {
    let repo = TestRepo::conflicting_branches();
    repo.write("shared.txt", "still editing\n");
    assert_eq!(preview(&repo, combine("theirs")).unwrap_err().kind, ErrorKind::InvalidInput);
    assert_eq!(read(&repo, "shared.txt"), "still editing\n");
}

#[test]
fn decides_a_clash_and_finishes() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::conflicting_branches());
    let shown = preview(&repo, combine("theirs")).unwrap();
    assert!(shown.cautions[0].contains("shared.txt"));
    assert_eq!(act(&desk, &repo, combine("theirs")).unwrap(), None);

    let clash = open(&repo).read_clash("shared.txt").unwrap();
    assert_eq!((clash.ours_name.as_str(), clash.theirs_name.as_str()), ("main", "theirs"));
    assert_eq!(clash.ours.as_deref(), Some("our version"));
    let current = clash.current.unwrap();
    assert!(current.contains("<<<<<<< "));

    let resolve = |keep| Action::ResolveClash { path: "shared.txt".into(), keep };
    assert!(preview(&repo, Action::Finish).is_err());
    assert!(preview(&repo, resolve(Keep::Text { text: current })).is_err());
    let id = act(&desk, &repo, resolve(Keep::Theirs)).unwrap();
    assert_eq!(read(&repo, "shared.txt"), "their version\n");
    undo(&desk, &repo, id).unwrap();
    assert!(read(&repo, "shared.txt").contains("<<<<<<< "));

    act(&desk, &repo, resolve(Keep::Text { text: "both versions\n".into() })).unwrap();
    let id = act(&desk, &repo, Action::Finish).unwrap();
    assert_eq!(open(&repo).overview().unwrap().unfinished, None);
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "Combine theirs into main");
    undo(&desk, &repo, id).unwrap();
    assert_eq!(read(&repo, "shared.txt"), "our version\n");
}

#[test]
fn cancels_a_merge_or_rebase_halfway() {
    for repo in [TestRepo::merge_conflict(), TestRepo::rebase_conflict()] {
        act(&ActionDesk::default(), &repo, Action::CancelUnfinished).unwrap();
        assert_eq!(open(&repo).overview().unwrap().unfinished, None);
        assert_eq!(
            (read(&repo, "shared.txt").as_str(), status(&repo).as_str()),
            ("our version\n", "")
        );
    }
}

#[test]
fn finishes_a_rebase_that_was_started_elsewhere() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::rebase_conflict());
    assert_eq!(open(&repo).overview().unwrap().unfinished, Some(Unfinished::Rebase));
    let keep = Keep::Text { text: "both\n".into() };
    act(&desk, &repo, Action::ResolveClash { path: "shared.txt".into(), keep }).unwrap();
    act(&desk, &repo, Action::Finish).unwrap();
    assert_eq!(repo.git(&["log", "--format=%s"]), "Our change\nTheir change\nOriginal");
}

#[test]
fn decides_when_one_side_deleted_the_file() {
    for (keep, exists) in [(Keep::Ours, true), (Keep::Theirs, false)] {
        let (desk, repo) = (ActionDesk::default(), TestRepo::conflicting_branches());
        repo.git(&["checkout", "--quiet", "theirs"]);
        repo.git(&["rm", "--quiet", "shared.txt"]);
        repo.git(&["commit", "--quiet", "-m", "Delete"]);
        repo.git(&["checkout", "--quiet", "main"]);
        act(&desk, &repo, combine("theirs")).unwrap();
        assert_eq!(open(&repo).read_clash("shared.txt").unwrap().theirs, None);
        act(&desk, &repo, Action::ResolveClash { path: "shared.txt".into(), keep }).unwrap();
        act(&desk, &repo, Action::Finish).unwrap();
        assert_eq!(repo.folder().join("shared.txt").exists(), exists);
    }
}

#[test]
fn sets_work_aside_and_brings_it_back() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write("readme.md", "edited\n");
    repo.write("new.txt", "new\n");
    let aside = |name: &str| Action::SetAside { name: name.into() };
    let id = act(&desk, &repo, aside("Homepage: draft")).unwrap();
    assert_eq!(status(&repo), "");
    let asides = open(&repo).asides().unwrap();
    assert_eq!(asides[0].name, "Homepage: draft");

    // A second one must not be mistaken for the first.
    repo.write("readme.md", "other\n");
    act(&desk, &repo, aside("")).unwrap();
    undo(&desk, &repo, id).unwrap();
    assert_eq!(
        (read(&repo, "readme.md"), read(&repo, "new.txt")),
        ("edited\n".into(), "new\n".into())
    );
    assert_eq!(open(&repo).asides().unwrap().len(), 1);
    assert!(preview(&TestRepo::with_commit(), aside("")).is_err());
}

#[test]
fn keeps_set_aside_work_when_bringing_it_back_clashes() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write("readme.md", "aside\n");
    act(&desk, &repo, Action::SetAside { name: String::new() }).unwrap();
    repo.commit_file("readme.md", "committed\n", "Change");
    let id = open(&repo).asides().unwrap()[0].id.clone();
    act(&desk, &repo, Action::BringBack { id }).unwrap();
    assert_eq!(open(&repo).asides().unwrap().len(), 1);
    act(&desk, &repo, Action::ResolveClash { path: "readme.md".into(), keep: Keep::Theirs })
        .unwrap();
    assert_eq!(read(&repo, "readme.md"), "aside\n");
}

#[test]
fn deletes_a_branch_and_brings_it_back() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::conflicting_branches());
    let commit = repo.git(&["rev-parse", "theirs"]);
    let delete = |name: &str| Action::DeleteBranch { name: name.into() };
    assert!(preview(&repo, delete("theirs")).unwrap().cautions[0].contains("nowhere else: 1"));
    let id = act(&desk, &repo, delete("theirs")).unwrap();
    undo(&desk, &repo, id).unwrap();
    assert_eq!(repo.git(&["rev-parse", "theirs"]), commit);

    repo.git(&["branch", "merged"]);
    assert!(preview(&repo, delete("merged")).unwrap().cautions.is_empty());
    assert!(preview(&repo, delete("main")).is_err());
}
