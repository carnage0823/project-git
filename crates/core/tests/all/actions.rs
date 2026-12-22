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

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

fn propose_undo(desk: &ActionDesk, repo: &TestRepo, id: u64) -> Result<Proposal, Error> {
    desk.propose_undo(open(repo), id)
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

    let undo = propose_undo(&desk, &repo, create("untouched")).unwrap();
    assert_eq!(branches(&repo), ["main", "untouched"]);
    desk.approve(undo.id).unwrap();
    assert_eq!(branches(&repo), ["main"]);

    let open_now = create("open-now");
    repo.git(&["checkout", "--quiet", "open-now"]);
    assert_eq!(
        propose_undo(&desk, &repo, open_now).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    repo.commit_file("work.txt", "x", "Real work");
    repo.git(&["checkout", "--quiet", "main"]);
    assert_eq!(
        propose_undo(&desk, &repo, open_now).unwrap_err().kind,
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

    let undo = propose_undo(&desk, &repo, outcome.undo_id.unwrap()).unwrap();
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

fn act(desk: &ActionDesk, repo: &TestRepo, action: Action) -> Result<Option<u64>, Error> {
    let proposal = desk.propose(open(repo), Requester::Person, action)?;
    Ok(desk.approve(proposal.id)?.undo_id)
}

/// Every file with its contents, leaving out Git's own.
fn contents(repo: &TestRepo) -> Vec<(String, String)> {
    let list = repo.git(&["ls-files", "--cached", "--others", "-z"]);
    let mut names: Vec<_> = list.split_terminator('\0').collect();
    names.sort_unstable();
    names.dedup();
    let read = |name: &str| std::fs::read_to_string(repo.folder().join(name)).ok();
    names
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), read(name)?)))
        .collect()
}

#[test]
fn discards_every_kind_of_change_and_brings_it_back() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::every_file_state());
    let before = contents(&repo);
    let paths = open(&repo)
        .changes()
        .unwrap()
        .into_iter()
        .map(|change| change.path)
        .collect();
    let undo = act(&desk, &repo, Action::Discard { paths })
        .unwrap()
        .unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(repo.folder().join("ignored.log")).unwrap(),
        "noise\n"
    );

    let undo = propose_undo(&desk, &repo, undo).unwrap();
    desk.approve(undo.id).unwrap();
    // The deleted and renamed files were recreated by discarding, and are gone again.
    assert_eq!(contents(&repo), before);
}

#[test]
fn discards_only_what_was_chosen() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::every_file_state());
    act(
        &desk,
        &repo,
        Action::Discard {
            paths: vec!["unstaged.txt".into()],
        },
    )
    .unwrap();
    let left: Vec<_> = open(&repo)
        .changes()
        .unwrap()
        .into_iter()
        .map(|c| c.path)
        .collect();
    assert_eq!(
        left,
        [
            "deleted.txt",
            "renamed-new.txt",
            "staged.txt",
            "untracked.txt"
        ]
    );
}

#[test]
fn never_discards_a_file_it_keeps_no_copy_of() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write(".env", "PASSWORD=x");
    let error = act(
        &desk,
        &repo,
        Action::Discard {
            paths: vec![".env".into()],
        },
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidInput);
    assert!(repo.folder().join(".env").exists());
}

#[test]
fn discards_files_with_unusual_names() {
    let (repo, names) = TestRepo::unusual_file_names();
    let paths = names.iter().map(|&name| name.to_owned()).collect();
    act(&ActionDesk::default(), &repo, Action::Discard { paths }).unwrap();
    assert_eq!(contents(&repo).len(), 1);
}

#[test]
fn undo_still_works_after_a_restart_but_only_once() {
    let repo = TestRepo::with_commit();
    let file = repo.beside("app/done.json");
    repo.write("readme.md", "edited\n");
    let discard = Action::Discard {
        paths: vec!["readme.md".into()],
    };
    let id = act(&ActionDesk::with_log(file.clone()), &repo, discard)
        .unwrap()
        .unwrap();

    let desk = ActionDesk::with_log(file);
    let folder = open(&repo).overview().unwrap().folder;
    assert!(desk.done(&folder)[0].can_undo);
    let undo = propose_undo(&desk, &repo, id).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(contents(&repo)[0].1, "edited\n");
    assert!(desk.done(&folder)[1].undone);
    assert_eq!(
        propose_undo(&desk, &repo, id).unwrap_err().kind,
        ErrorKind::UnknownProposal
    );
    // Another project can't use this one's list.
    let other = TestRepo::with_commit();
    assert!(propose_undo(&desk, &other, id + 1).is_err());
}
