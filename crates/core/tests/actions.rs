use branchboard_core::action::{Action, ActionDesk, Proposal, Requester};
use branchboard_core::{Error, ErrorKind, Git, Repository};
use branchboard_testkit::TestRepo;

fn propose(
    desk: &ActionDesk,
    repo: &TestRepo,
    name: &str,
    start_at: Option<&str>,
) -> Result<Proposal, Error> {
    let repository = Repository::open(Git::locate().unwrap(), repo.folder()).unwrap();
    let action = Action::CreateBranch {
        name: name.into(),
        start_at: start_at.map(Into::into),
    };
    desk.propose(repository, Requester::Person, action)
}

fn branches(repo: &TestRepo) -> Vec<String> {
    let list = repo.git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"]);
    list.lines().map(Into::into).collect()
}

#[test]
fn nothing_happens_until_approval() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let proposal = propose(&desk, &repo, "idea", None).unwrap();
    assert_eq!(branches(&repo), ["main"]);

    desk.approve(proposal.id).unwrap();
    assert_eq!(branches(&repo), ["idea", "main"]);
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
}

#[test]
fn a_proposal_runs_once_and_never_after_cancelling() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let first = propose(&desk, &repo, "first", None).unwrap();
    let second = propose(&desk, &repo, "second", None).unwrap();
    desk.approve(first.id).unwrap();
    desk.cancel(second.id);
    for id in [first.id, second.id, 999] {
        assert_eq!(
            desk.approve(id).unwrap_err().kind,
            ErrorKind::UnknownProposal
        );
    }
    assert_eq!(branches(&repo), ["first", "main"]);
}

#[test]
fn stops_if_the_project_changed_after_the_preview() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());

    let moved = propose(&desk, &repo, "idea", None).unwrap();
    repo.commit_file("agent.txt", "x", "An agent commits");
    assert_eq!(
        desk.approve(moved.id).unwrap_err().kind,
        ErrorKind::ChangedSincePreview
    );

    let taken = propose(&desk, &repo, "idea", None).unwrap();
    repo.git(&["branch", "idea"]);
    assert_eq!(
        desk.approve(taken.id).unwrap_err().kind,
        ErrorKind::ChangedSincePreview
    );
}

#[test]
fn unrelated_file_edits_do_not_block_approval() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let proposal = propose(&desk, &repo, "idea", None).unwrap();
    repo.write("agent.txt", "still working");
    desk.approve(proposal.id).unwrap();
}

#[test]
fn undo_is_previewed_and_removes_only_an_untouched_branch() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let create = |name| {
        let proposal = propose(&desk, &repo, name, None).unwrap();
        desk.approve(proposal.id).unwrap().undo_id.unwrap()
    };

    let undo = desk.propose_undo(create("untouched")).unwrap();
    assert_eq!(branches(&repo), ["main", "untouched"]);
    desk.approve(undo.id).unwrap();
    assert_eq!(branches(&repo), ["main"]);

    let open_now = create("open-now");
    repo.git(&["checkout", "--quiet", "open-now"]);
    assert_eq!(
        desk.propose_undo(open_now).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    repo.commit_file("work.txt", "x", "Real work");
    repo.git(&["checkout", "--quiet", "main"]);
    assert_eq!(
        desk.propose_undo(open_now).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(branches(&repo), ["main", "open-now"]);
}

#[test]
fn refuses_names_that_git_would_reject_or_misread() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    for name in [
        "", "  ", "main", "-D", "--force", "HEAD", "a b", "a..b", "x.lock", "@{-1}", "a\nb",
    ] {
        let error = propose(&desk, &repo, name, None).unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidInput, "{name:?}");
    }
    for start in ["missing", "--all", "-x"] {
        let error = propose(&desk, &repo, "fine", Some(start)).unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidInput, "{start:?}");
    }
    propose(&desk, &repo, "feature/हिन्दी", Some("main")).unwrap();
}

#[test]
fn starts_from_the_right_place() {
    let desk = ActionDesk::default();

    let empty = TestRepo::empty();
    assert_eq!(
        propose(&desk, &empty, "idea", None).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    let detached = TestRepo::detached();
    desk.approve(propose(&desk, &detached, "from-here", None).unwrap().id)
        .unwrap();
    desk.approve(
        propose(&desk, &detached, "from-main", Some("main"))
            .unwrap()
            .id,
    )
    .unwrap();
    let commit = |name| detached.git(&["rev-parse", name]);
    assert_eq!(commit("from-here"), commit("HEAD"));
    assert_eq!(commit("from-main"), commit("main"));
}

#[test]
fn requests_with_unknown_parts_are_rejected() {
    let read = serde_json::from_str::<Action>;
    assert!(read(r#"{"type":"createBranch","name":"idea"}"#).is_ok());
    assert!(read(r#"{"type":"createBranch","name":"idea","approved":true}"#).is_err());
    assert!(read(r#"{"type":"undoCreateBranch","name":"main","commit":"abc"}"#).is_err());
}

fn switch(desk: &ActionDesk, repo: &TestRepo, name: &str) -> Result<Proposal, Error> {
    let repository = Repository::open(Git::locate().unwrap(), repo.folder()).unwrap();
    desk.propose(
        repository,
        Requester::Person,
        Action::SwitchBranch { name: name.into() },
    )
}

#[test]
fn switches_branch_and_back() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::conflicting_branches());
    repo.write("untracked.txt", "mine");
    let outcome = desk
        .approve(switch(&desk, &repo, "theirs").unwrap().id)
        .unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "theirs");
    assert!(repo.folder().join("untracked.txt").exists());

    let undo = desk.propose_undo(outcome.undo_id.unwrap()).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
}

#[test]
fn never_switches_when_work_could_be_lost_or_mixed_up() {
    let desk = ActionDesk::default();
    let refused = |repo: &TestRepo, name: &str| {
        assert_eq!(
            switch(&desk, repo, name).unwrap_err().kind,
            ErrorKind::InvalidInput
        );
    };

    let edited = TestRepo::conflicting_branches();
    let proposal = switch(&desk, &edited, "theirs").unwrap();
    edited.write("shared.txt", "an agent edits this after the preview\n");
    assert_eq!(
        desk.approve(proposal.id).unwrap_err().kind,
        ErrorKind::ChangedSincePreview
    );
    refused(&edited, "theirs");

    refused(&TestRepo::rebase_conflict(), "theirs");
    refused(&TestRepo::with_worktree().0, "feature");
    refused(&TestRepo::with_commit(), "main");
    refused(&TestRepo::with_commit(), "missing");

    let detached = TestRepo::detached();
    detached.commit_file("stray.txt", "x", "On no branch");
    refused(&detached, "main");
}

#[test]
fn switching_never_replaces_an_ignored_file() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.git(&["checkout", "--quiet", "-b", "other"]);
    repo.commit_file("settings.local", "from the branch\n", "Add settings");
    repo.git(&["checkout", "--quiet", "main"]);
    repo.commit_file(".gitignore", "settings.local\n", "Ignore settings");
    repo.write("settings.local", "my private settings\n");

    let proposal = switch(&desk, &repo, "other").unwrap();
    assert_eq!(
        desk.approve(proposal.id).unwrap_err().kind,
        ErrorKind::GitFailed
    );
    let kept = std::fs::read_to_string(repo.folder().join("settings.local")).unwrap();
    assert_eq!(kept, "my private settings\n");
}
