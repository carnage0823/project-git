use branchboard_core::diff::{Combining, DiffSource, FileDiff, HistoryQuery};
use branchboard_core::overview::ChangeKind;
use branchboard_core::{Git, Repository};
use branchboard_testkit::TestRepo;

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

/// Every line as `-text`, `+text` or ` text`.
fn lines(diff: FileDiff) -> Vec<String> {
    let FileDiff::Text { parts, .. } = diff else {
        panic!("not text")
    };
    let lines = parts.into_iter().flat_map(|part| part.lines);
    lines
        .map(|line| {
            let marker = match (line.old, line.new) {
                (Some(_), Some(_)) => ' ',
                (Some(_), None) => '-',
                _ => '+',
            };
            format!("{marker}{}", line.text)
        })
        .collect()
}

#[test]
fn shows_uncommitted_edits_of_every_kind() {
    let repo = TestRepo::every_file_state();
    let project = open(&repo);
    let shown = |path: &str| {
        let changes = project.changes().unwrap();
        let change = changes.iter().find(|change| change.path == path).unwrap();
        lines(project.file_diff(&DiffSource::Uncommitted, change).unwrap())
    };
    assert_eq!(
        shown("staged.txt"),
        ["-original contents of staged.txt", "+changed"]
    );
    assert_eq!(
        shown("unstaged.txt"),
        ["-original contents of unstaged.txt", "+changed"]
    );
    assert_eq!(shown("deleted.txt"), ["-original contents of deleted.txt"]);
    assert_eq!(shown("untracked.txt"), ["+new"]);
    assert!(shown("renamed-new.txt").is_empty());
}

#[test]
fn handles_unusual_names_and_projects_without_commits() {
    let (repo, _) = TestRepo::unusual_file_names();
    let empty = TestRepo::empty();
    empty.write("first.txt", "one\n");
    empty.git(&["add", "first.txt"]);
    for repo in [repo, empty] {
        let project = open(&repo);
        for change in project.changes().unwrap() {
            let diff = project
                .file_diff(&DiffSource::Uncommitted, &change)
                .unwrap();
            assert_eq!(lines(diff).len(), 1, "{}", change.path);
        }
    }
}

#[test]
fn numbers_lines_and_keeps_text_that_looks_like_a_header() {
    let repo = TestRepo::empty();
    repo.commit_file("a.sql", "one\n-- note\nthree\n", "Add");
    repo.write("a.sql", "one\n++ note\nthree");
    let project = open(&repo);
    let change = &project.changes().unwrap()[0];
    let FileDiff::Text { parts, .. } = project.file_diff(&DiffSource::Uncommitted, change).unwrap()
    else {
        panic!("not text")
    };
    let found: Vec<_> = parts[0]
        .lines
        .iter()
        .map(|l| (l.old, l.new, l.text.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (Some(1), Some(1), "one"),
            (Some(2), None, "-- note"),
            (Some(3), None, "three"),
            (None, Some(2), "++ note"),
            (None, Some(3), "three"),
        ]
    );
}

#[test]
fn recognises_binary_files() {
    let repo = TestRepo::empty();
    repo.commit_file("a.dat", "a\0b", "Add");
    repo.write("a.dat", "a\0c");
    repo.write("new.dat", "a\0b");
    let project = open(&repo);
    for change in project.changes().unwrap() {
        assert_eq!(
            project
                .file_diff(&DiffSource::Uncommitted, &change)
                .unwrap(),
            FileDiff::Binary
        );
    }
}

#[cfg(unix)]
#[test]
fn shows_where_a_new_link_leads_but_not_what_is_there() {
    let repo = TestRepo::escaping_symlink();
    let project = open(&repo);
    let change = &project.changes().unwrap()[0];
    let shown = lines(project.file_diff(&DiffSource::Uncommitted, change).unwrap());
    assert!(shown[0].ends_with("private.txt"), "{shown:?}");
}

#[test]
fn describes_a_commit_including_the_first() {
    let repo = TestRepo::conflicting_branches();
    let project = open(&repo);
    let latest = project.commit_details("main").unwrap();
    assert_eq!(
        (latest.message.as_str(), latest.changes[0].kind),
        ("Our change", ChangeKind::Edited)
    );
    let first = project.commit_details("main~1").unwrap();
    assert_eq!(first.changes[0].kind, ChangeKind::New);
    let source = DiffSource::Commit { id: "main".into() };
    let diff = project.file_diff(&source, &latest.changes[0]).unwrap();
    assert_eq!(lines(diff), ["-original", "+our version"]);
}

#[test]
fn compares_from_where_the_branches_parted() {
    let repo = TestRepo::conflicting_branches();
    let clash = open(&repo).compare("main", "theirs").unwrap();
    assert_eq!(clash.ours.commits[0].message, "Our change");
    assert_eq!(clash.theirs.commits[0].message, "Their change");
    assert_eq!(
        clash.combining,
        Combining::Clashes {
            files: vec!["shared.txt".into()]
        }
    );
    assert!(repo.git(&["status", "--porcelain"]).is_empty());
}

#[test]
fn the_same_file_changed_twice_is_not_always_a_clash() {
    let repo = TestRepo::empty();
    let text = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n{last}\n");
    repo.commit_file("shared.txt", &text("1", "8"), "Original");
    repo.git(&["checkout", "--quiet", "-b", "theirs"]);
    repo.commit_file("shared.txt", &text("1", "changed"), "End");
    repo.git(&["checkout", "--quiet", "main"]);
    repo.commit_file("shared.txt", &text("changed", "8"), "Start");
    let result = open(&repo).compare("main", "theirs").unwrap();
    assert_eq!(result.ours.changes[0].path, result.theirs.changes[0].path);
    assert_eq!(result.combining, Combining::Clean);
}

#[test]
fn compares_branches_with_nothing_in_common() {
    let repo = TestRepo::with_commit();
    repo.git(&["checkout", "--quiet", "--orphan", "island"]);
    repo.commit_file("other.txt", "x", "Separate");
    let result = open(&repo).compare("main", "island").unwrap();
    assert_eq!((result.base, result.combining), (None, Combining::Unknown));
}

#[test]
fn searches_history_and_labels_commits() {
    let repo = TestRepo::conflicting_branches();
    repo.git(&["tag", "v1", "main~1"]);
    let search = |start: Option<&str>, text: &str, skip| {
        let query = HistoryQuery {
            start: start.map(Into::into),
            text: text.into(),
            skip,
        };
        open(&repo).history(&query).unwrap()
    };
    assert_eq!(search(None, "", 0).len(), 3);
    assert_eq!(search(None, "", 2).len(), 1);
    assert_eq!(search(None, "THEIR", 0)[0].labels, ["refs/heads/theirs"]);
    assert!(search(None, "--all", 0).is_empty());
    let main = search(Some("main"), "", 0);
    assert_eq!(
        (main[0].labels.as_slice(), main[1].labels.as_slice()),
        (
            &["refs/heads/main".to_owned()][..],
            &["refs/tags/v1".to_owned()][..]
        )
    );
    let query = HistoryQuery {
        start: None,
        text: String::new(),
        skip: 0,
    };
    assert!(open(&TestRepo::empty()).history(&query).unwrap().is_empty());
}
