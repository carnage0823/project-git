use branchboard_core::action::{Action, ActionDesk, Requester};
use branchboard_core::ignore::{Hide, HideFor};
use branchboard_core::{Error, Git, Repository};
use branchboard_testkit::TestRepo;

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

fn act(desk: &ActionDesk, repo: &TestRepo, action: Action) -> Result<u64, Error> {
    let proposal = desk.propose(open(repo), Requester::Person, action)?;
    Ok(desk.approve(proposal.id)?.undo_id.unwrap())
}

fn hide(what: Hide) -> Action {
    Action::Hide { what: vec![what], who: HideFor::Everyone, stop_tracking: false }
}

fn visible(repo: &TestRepo) -> Vec<String> {
    open(repo).changes().unwrap().into_iter().map(|change| change.path).collect()
}

fn read(repo: &TestRepo, name: &str) -> String {
    std::fs::read_to_string(repo.folder().join(name)).unwrap()
}

#[test]
fn hides_a_file_without_disturbing_existing_rules() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    // Windows line endings, a comment, and no line break at the end.
    repo.commit_file(".gitignore", "# Mine\r\n*.tmp", "Rules");
    repo.write("a [1].txt", "x");
    repo.write("a 1.txt", "x");
    let undo = act(&desk, &repo, hide(Hide::File { path: "a [1].txt".into() })).unwrap();
    assert_eq!(read(&repo, ".gitignore"), "# Mine\r\n*.tmp\r\n/a \\[1\\].txt\r\n");
    assert_eq!(visible(&repo), [".gitignore", "a 1.txt"]);

    let undo = desk.propose_undo(open(&repo), undo).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(read(&repo, ".gitignore"), "# Mine\r\n*.tmp");
}

#[test]
fn hides_only_for_me_without_touching_the_project() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write("notes/todo.txt", "x");
    let what = vec![Hide::Folder { path: "notes".into() }];
    act(&desk, &repo, Action::Hide { what, who: HideFor::Me, stop_tracking: false }).unwrap();
    assert!(visible(&repo).is_empty());
    let rule = open(&repo).ignore_rules().unwrap().pop().unwrap();
    assert_eq!((rule.file, rule.text.as_str(), rule.hides), (None, "/notes/", 1));
}

#[test]
fn explains_that_tracked_files_are_not_affected_and_can_stop_tracking() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.commit_file(".env", "KEY=1\n", "Oops");
    let action = |stop_tracking| Action::Hide {
        what: vec![Hide::Suggested { rule: ".env".into() }],
        who: HideFor::Everyone,
        stop_tracking,
    };
    let shown = desk.propose(open(&repo), Requester::Person, action(false)).unwrap().preview;
    assert!(shown.cautions[0].contains("already tracks"));
    assert!(shown.cautions[1].contains("replace that password"));

    let undo = act(&desk, &repo, action(true)).unwrap();
    assert_eq!(read(&repo, ".env"), "KEY=1\n");
    assert_eq!(repo.git(&["ls-files", ".env"]), "");
    let undo = desk.propose_undo(open(&repo), undo).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn lists_rules_and_says_why_a_file_is_hidden() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    repo.write(".gitignore", "# Logs\n*.log\n\nbuild/\n");
    repo.write("web/.gitignore", "cache\n");
    for name in ["a.log", "b.log", "build/x", "web/cache"] {
        repo.write(name, "x");
    }
    let rules = open(&repo).ignore_rules().unwrap();
    let found: Vec<_> = rules
        .iter()
        .filter_map(|rule| Some((rule.file.as_deref()?, rule.line, rule.text.as_str(), rule.hides)))
        .collect();
    assert_eq!(
        found,
        [
            (".gitignore", 2, "*.log", 2),
            (".gitignore", 4, "build/", 1),
            ("web/.gitignore", 1, "cache", 1)
        ]
    );
    let reason = open(&repo).why_hidden("a.log").unwrap().unwrap();
    assert_eq!((reason.rule.as_str(), reason.line), ("*.log", 2));
    assert_eq!(open(&repo).why_hidden("readme.md").unwrap(), None);

    act(&desk, &repo, hide(Hide::Except { path: "a.log".into() })).unwrap();
    assert_eq!(open(&repo).why_hidden("a.log").unwrap(), None);
    assert!(act(&desk, &repo, hide(Hide::Except { path: "build/x".into() })).is_err());

    let remove = |line, text: &str| Action::RemoveHideRule {
        file: Some(".gitignore".into()),
        line,
        text: text.into(),
    };
    assert!(act(&desk, &repo, remove(2, "build/")).is_err());
    act(&desk, &repo, remove(2, "*.log")).unwrap();
    assert_eq!(read(&repo, ".gitignore"), "# Logs\n\nbuild/\n!/a.log\n");
}

#[test]
fn removing_a_rule_can_only_change_ignore_files() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    for file in ["readme.md", "../.gitignore", ".git/config"] {
        let action =
            Action::RemoveHideRule { file: Some(file.into()), line: 1, text: "hello".into() };
        assert!(act(&desk, &repo, action).is_err(), "{file}");
    }
}

#[test]
fn suggests_rules_that_fit_the_project() {
    let repo = TestRepo::with_commit();
    repo.write("package.json", "{}");
    repo.write(".gitignore", "/node_modules\n");
    let rules: Vec<_> =
        open(&repo).ignore_suggestions().unwrap().into_iter().map(|item| item.rule).collect();
    assert!(rules.contains(&"dist/".into()) && rules.contains(&".env".into()));
    assert!(!rules.contains(&"node_modules/".into()) && !rules.contains(&"/target/".into()));
}
