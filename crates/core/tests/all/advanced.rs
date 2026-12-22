use std::path::{Path, PathBuf};

use branchboard_core::action::{Action, ActionDesk, Outcome, Proposal, Requester, Verdict};
use branchboard_core::overview::Unfinished;
use branchboard_core::{Error, Git, Head, Repository};
use branchboard_testkit::TestRepo;

fn at(folder: &Path) -> Repository {
    Repository::open(Git::locate().unwrap(), folder).unwrap()
}

struct Person {
    desk: ActionDesk,
    repo: TestRepo,
}

impl Person {
    fn with(repo: TestRepo) -> Self {
        Self { desk: ActionDesk::default(), repo }
    }

    fn project(&self) -> Repository {
        at(self.repo.folder())
    }

    fn propose(&self, action: Action) -> Result<Proposal, Error> {
        self.desk.propose(self.project(), Requester::Person, action)
    }

    /// Approves whatever the action asks for.
    fn act(&self, action: Action) -> Result<Outcome, Error> {
        let proposal = self.propose(action)?;
        self.desk.approve_danger(proposal.id)
    }

    fn undo(&self, outcome: &Outcome) -> Result<(), Error> {
        let id = outcome.undo_id.expect("something to undo");
        let proposal = self.desk.propose_undo(self.project(), id)?;
        self.desk.approve(proposal.id).map(|_| ())
    }

    fn refuses(&self, action: Action) -> String {
        self.propose(action).unwrap_err().message
    }

    fn id(&self, name: &str) -> String {
        self.repo.git(&["rev-parse", name]).trim().into()
    }

    fn messages(&self) -> Vec<String> {
        self.repo.git(&["log", "--format=%s"]).lines().map(Into::into).collect()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.repo.folder().join(name)).unwrap()
    }

    fn exists(&self, name: &str) -> bool {
        self.repo.folder().join(name).exists()
    }
}

/// `main` with the commits One, Two and Three, each adding a file.
fn three() -> Person {
    let repo = TestRepo::with_commit();
    for (file, message) in [("1.txt", "One"), ("2.txt", "Two"), ("3.txt", "Three")] {
        repo.commit_file(file, message, message);
    }
    Person::with(repo)
}

/// A project whose online copy is a folder on this computer.
fn online() -> (Person, PathBuf) {
    let me = three();
    let copy = me.repo.beside("online.git");
    let place = copy.to_str().unwrap();
    me.repo.git(&["init", "--quiet", "--bare", "--initial-branch=main", place]);
    me.repo.git(&["remote", "add", "origin", place]);
    me.repo.git(&["push", "--quiet", "--set-upstream", "origin", "main"]);
    (me, copy)
}

fn text(value: &str) -> String {
    value.into()
}

#[test]
fn reverses_a_commit_and_can_undo_it() {
    let me = three();
    let done = me.act(Action::ReverseCommit { id: me.id("HEAD~1") }).unwrap();
    assert!(!me.exists("2.txt") && me.exists("3.txt"));
    me.undo(&done).unwrap();
    assert!(me.exists("2.txt"));
    assert_eq!(me.messages()[0], "Three");
}

#[test]
fn copies_a_commit_from_another_branch() {
    let me = three();
    me.repo.git(&["switch", "-qc", "other", "HEAD~3"]);
    let wanted = me.id("main~1");
    let done = me.act(Action::CopyCommit { id: wanted.clone() }).unwrap();
    assert!(me.exists("2.txt") && !me.exists("1.txt"));
    // The same change a second time would be empty, and must not leave things half done.
    me.act(Action::CopyCommit { id: wanted }).unwrap_err();
    assert_eq!(me.project().overview().unwrap().unfinished, None);
    me.undo(&done).unwrap();
    assert!(!me.exists("2.txt"));

    me.repo.commit_file("3.txt", "mine", "Mine");
    me.act(Action::CopyCommit { id: me.id("main") }).unwrap();
    assert_eq!(me.project().overview().unwrap().unfinished, Some(Unfinished::CherryPick));
    me.act(Action::CancelUnfinished).unwrap();
    assert_eq!(me.read("3.txt"), "mine");
}

#[test]
fn tidies_commits_without_touching_files() {
    let me = three();
    me.repo.write("1.txt", "being edited");
    me.repo.write("staged.txt", "x");
    me.repo.git(&["add", "staged.txt"]);
    let status = me.repo.git(&["status", "--porcelain"]);

    me.act(Action::ChangeMessage { message: text("Third\n\nWhy") }).unwrap();
    assert_eq!(me.messages()[0], "Third");
    let join = Action::JoinCommits { first: me.id("HEAD~2"), message: text("All three") };
    let done = me.act(join).unwrap();
    assert_eq!(me.messages()[0], "All three");
    assert_eq!(me.messages().len(), 2);
    assert_eq!(me.repo.git(&["status", "--porcelain"]), status);
    me.repo.git(&["stash", "-qu"]);
    me.undo(&done).unwrap();
    assert_eq!(me.messages()[..3], ["Third", "Two", "One"]);
}

#[test]
fn joins_from_the_very_first_commit() {
    let me = three();
    let first = me.id("HEAD~3");
    me.act(Action::JoinCommits { first, message: text("Everything") }).unwrap();
    assert_eq!(me.messages(), ["Everything"]);
    assert!(me.exists("3.txt"));
}

#[test]
fn adds_forgotten_files_to_the_last_commit() {
    let me = three();
    me.repo.write("forgotten.txt", "x");
    me.repo.write("1.txt", "not this one");
    let done = me.act(Action::AddToLastCommit { paths: vec![text("forgotten.txt")] }).unwrap();
    assert_eq!(me.messages()[0], "Three");
    assert_eq!(me.repo.git(&["status", "--porcelain"]).trim(), "M 1.txt");
    let undo = me.desk.propose_undo(me.project(), done.undo_id.unwrap()).unwrap();
    assert!(undo.preview.title.contains("change to the last commit"));
    me.undo(&done).unwrap();
    assert_eq!(me.read("forgotten.txt"), "x");
    assert!(me.repo.git(&["status", "--porcelain"]).contains("forgotten.txt"));
}

#[test]
fn leaves_uploaded_commits_alone() {
    let (me, _) = online();
    for action in [
        Action::ChangeMessage { message: text("x") },
        Action::JoinCommits { first: me.id("HEAD~1"), message: text("x") },
    ] {
        assert!(me.refuses(action).contains("uploaded"));
    }
}

#[test]
fn moves_a_branch_onto_another() {
    let me = three();
    me.repo.git(&["switch", "-qc", "work", "HEAD~2"]);
    me.repo.commit_file("w.txt", "w", "Work");
    let onto = || Action::MoveOnto { branch: text("refs/heads/main") };
    let done = me.act(onto()).unwrap();
    assert_eq!(me.messages()[..2], ["Work", "Three"]);
    assert!(me.refuses(onto()).contains("already builds"));
    me.undo(&done).unwrap();
    assert_eq!(me.messages()[..2], ["Work", "One"]);

    me.repo.commit_file("3.txt", "clash", "Clash");
    assert!(me.propose(onto()).unwrap().preview.cautions[0].contains("3.txt"));
    me.act(onto()).unwrap();
    assert_eq!(me.project().overview().unwrap().unfinished, Some(Unfinished::Rebase));
    me.act(Action::CancelUnfinished).unwrap();
    assert_eq!(me.messages()[..2], ["Clash", "Work"]);
}

#[test]
fn going_back_needs_a_second_yes_and_loses_nothing() {
    let me = three();
    me.repo.write("1.txt", "uncommitted");
    let tip = me.id("HEAD");
    let proposal = me.propose(Action::GoBackTo { id: me.id("HEAD~2") }).unwrap();
    assert!(proposal.preview.danger);
    let text = format!("{:?}", proposal.preview);
    assert!(text.contains("Three") && text.contains("Two") && text.contains("1.txt"));
    me.desk.approve(proposal.id).unwrap_err();
    assert_eq!(me.id("HEAD"), tip);

    // The first refusal doesn't use up the request.
    let done = me.desk.approve_danger(proposal.id).unwrap();
    assert_eq!(me.messages()[0], "One");
    assert_eq!(me.read("1.txt"), "One");
    assert_eq!(me.project().lost_work().unwrap()[0].id, tip);
    let copy = me.project().snapshots().unwrap().remove(0).id;
    me.act(Action::RestoreSnapshot { id: copy, paths: None }).unwrap();
    assert_eq!(me.read("1.txt"), "uncommitted");
    me.repo.git(&["restore", "1.txt"]);
    me.undo(&done).unwrap();
    assert_eq!(me.id("HEAD"), tip);
    assert!(me.project().lost_work().unwrap().is_empty());
}

#[test]
fn never_replaces_a_hidden_file_with_an_old_version() {
    let repo = TestRepo::with_commit();
    repo.commit_file("settings.local", "old", "Add settings");
    repo.git(&["rm", "-q", "settings.local"]);
    repo.commit_file(".gitignore", "settings.local\n", "Hide settings");
    repo.write("settings.local", "precious");
    let me = Person::with(repo);
    let old = me.id("HEAD~1");
    assert!(me.refuses(Action::GoBackTo { id: old.clone() }).contains("settings.local"));
    assert!(me.refuses(Action::ReverseCommit { id: me.id("HEAD") }).contains("settings.local"));
    let restore = Action::RestoreFile { id: old.clone(), path: text("settings.local") };
    assert!(me.refuses(restore).contains("settings.local"));
    assert!(me.act(Action::OpenCommit { id: old }).is_err());
    assert_eq!(me.read("settings.local"), "precious");
}

#[test]
fn looks_at_an_old_version_and_returns() {
    let me = three();
    let done = me.act(Action::OpenCommit { id: me.id("HEAD~2") }).unwrap();
    assert!(!me.exists("2.txt"));
    assert!(matches!(me.project().head().unwrap(), Head::Detached { .. }));
    me.undo(&done).unwrap();
    assert_eq!(me.project().head().unwrap(), Head::Branch { name: text("main") });
}

#[test]
fn brings_back_one_file_from_an_old_commit() {
    let me = three();
    me.repo.commit_file("1.txt", "changed", "Change one");
    me.repo.write("1.txt", "editing");
    let restore = |path: &str| Action::RestoreFile { id: me.id("HEAD~1"), path: text(path) };
    let done = me.act(restore("1.txt")).unwrap();
    assert_eq!(me.read("1.txt"), "One");
    me.undo(&done).unwrap();
    assert_eq!(me.read("1.txt"), "editing");
    assert!(me.refuses(restore("missing.txt")).contains("not in the project"));
}

#[test]
fn renames_branches_and_marks_versions() {
    let me = three();
    let done = me.act(Action::RenameBranch { name: text("main"), to: text("trunk") }).unwrap();
    assert_eq!(me.project().head().unwrap(), Head::Branch { name: text("trunk") });
    me.undo(&done).unwrap();

    for message in ["", "First release"] {
        let id = me.id("HEAD~1");
        let create = Action::CreateTag { name: text("v1"), id: id.clone(), message: text(message) };
        me.act(create.clone()).unwrap();
        assert!(me.refuses(create).contains("already"));
        assert_eq!(me.project().version_marks().unwrap()[0].commit, id);
        let done = me.act(Action::DeleteTag { name: text("v1") }).unwrap();
        assert!(me.project().version_marks().unwrap().is_empty());
        me.undo(&done).unwrap();
        let mark = me.project().version_marks().unwrap().remove(0);
        assert_eq!(mark.commit, id);
        me.act(Action::DeleteTag { name: text("v1") }).unwrap();
    }
    for name in ["-d", "a b", "", "*"] {
        let id = me.id("HEAD");
        me.refuses(Action::CreateTag { name: text(name), id, message: text("") });
    }
}

#[test]
fn opens_a_branch_in_its_own_folder() {
    let me = three();
    let add = Action::AddFolder { branch: text("ai/search"), create: true };
    me.act(add.clone()).unwrap();
    assert!(me.refuses(add).contains("already"));
    let folders = me.project().working_folders().unwrap();
    let folder = folders[1].folder.clone();
    assert_eq!(folders[1].branch.as_deref(), Some("ai/search"));
    assert!(folder.to_str().unwrap().ends_with("-ai-search"));

    let remove = || Action::RemoveFolder { folder: folder.clone() };
    std::fs::write(folder.join("new.txt"), "x").unwrap();
    assert!(me.refuses(remove()).contains("aren't committed"));
    std::fs::remove_file(folder.join("new.txt")).unwrap();
    std::fs::write(me.repo.folder().join(".git/info/exclude"), "secret\n").unwrap();
    std::fs::write(folder.join("secret"), "x").unwrap();
    let preview = me.propose(remove()).unwrap().preview;
    assert!(preview.danger && preview.cautions[0].contains("secret"));
    me.act(remove()).unwrap();
    assert!(!folder.exists());
    assert_eq!(me.repo.git(&["branch", "--list", "ai/search"]).trim(), "ai/search");
    let main = me.project().working_folders().unwrap().remove(0).folder;
    assert!(me.refuses(Action::RemoveFolder { folder: main }).contains("main folder"));
}

#[test]
fn removes_set_aside_work_and_brings_it_back() {
    let me = three();
    me.repo.write("1.txt", "later");
    me.act(Action::SetAside { name: text("For later") }).unwrap();
    let id = me.project().asides().unwrap().remove(0).id;
    let done = me.act(Action::RemoveAside { id: id.clone() }).unwrap();
    assert!(me.project().asides().unwrap().is_empty());
    me.undo(&done).unwrap();
    let aside = me.project().asides().unwrap().remove(0);
    assert_eq!((aside.id, aside.name), (id.clone(), text("For later")));
    me.act(Action::BringBack { id }).unwrap();
    assert_eq!(me.read("1.txt"), "later");
}

#[test]
fn finds_the_commit_that_broke_it() {
    let repo = TestRepo::with_commit();
    for number in 1..=8 {
        repo.commit_file("n.txt", &number.to_string(), &format!("Number {number}"));
    }
    let me = Person::with(repo);
    let (works, broken) = (me.id("HEAD~8"), me.id("HEAD"));
    let start = Action::StartSearch { works: broken.clone(), broken: works.clone() };
    assert!(me.refuses(start).contains("older"));
    me.act(Action::StartSearch { works, broken }).unwrap();
    let mut answers = 0;
    let found = loop {
        let search = me.project().search().unwrap().unwrap();
        if let Some(found) = search.found {
            break found;
        }
        // The fifth commit broke it.
        let verdict = if me.read("n.txt").parse::<u8>().unwrap() < 5 {
            Verdict::Works
        } else {
            Verdict::Broken
        };
        me.act(Action::AnswerSearch { verdict }).unwrap();
        answers += 1;
        assert!(answers <= 4);
    };
    assert_eq!(found.message, "Number 5");
    me.act(Action::CancelUnfinished).unwrap();
    assert_eq!(me.project().head().unwrap(), Head::Branch { name: text("main") });
    assert!(me.project().search().unwrap().is_none());
}

#[test]
fn says_when_every_version_left_was_skipped() {
    let me = three();
    me.act(Action::StartSearch { works: me.id("HEAD~3"), broken: me.id("HEAD") }).unwrap();
    for _ in 0..2 {
        me.act(Action::AnswerSearch { verdict: Verdict::Skip }).unwrap();
    }
    let search = me.project().search().unwrap().unwrap();
    assert!(search.stuck && search.found.is_none());
}

#[test]
fn tells_who_changed_each_line() {
    let me = three();
    me.repo.commit_file("poem.txt", "a\nb\nc\n", "Write poem");
    me.repo.commit_file("poem.txt", "a\nB\nc\n", "Louder");
    me.repo.write("poem.txt", "a\nB\nc\nd\n");
    let origins = me.project().origins("poem.txt").unwrap();
    let seen: Vec<_> = origins
        .iter()
        .map(|origin| (origin.first_line, origin.message.as_str(), origin.lines.len()))
        .collect();
    assert_eq!(seen[..3], [(1, "Write poem", 1), (2, "Louder", 1), (3, "Write poem", 1)]);
    assert_eq!((seen[3].0, &origins[3].commit), (4, &None));
    let history = me.project().file_history("poem.txt").unwrap();
    assert_eq!(history.len(), 2);
    me.repo.write("new.txt", "x");
    assert!(me.project().origins("new.txt").is_err());
}

#[test]
fn replaces_the_online_copy_only_when_nobody_else_added_to_it() {
    let (me, copy) = online();
    let old = me.id("HEAD");
    assert!(me.refuses(Action::ReplaceOnline).contains("ordinary upload"));
    me.act(Action::GoBackTo { id: me.id("HEAD~1") }).unwrap();
    me.repo.commit_file("better.txt", "x", "Better");

    let proposal = me.propose(Action::ReplaceOnline).unwrap();
    assert!(proposal.preview.danger);
    assert!(proposal.preview.what_happens[1].contains("Three"));
    me.desk.approve(proposal.id).unwrap_err();

    // Someone else uploads after the last check: the app must not overwrite that.
    let other = me.repo.beside("other");
    me.repo.git(&["clone", "-q", copy.to_str().unwrap(), other.to_str().unwrap()]);
    let there = ["-C", other.to_str().unwrap(), "-c", "user.name=B", "-c", "user.email=b@x"];
    me.repo.git(&[&there[..], &["commit", "-qm", "Theirs", "--allow-empty"]].concat());
    me.repo.git(&[&there[..], &["push", "-q"]].concat());
    me.desk.approve_danger(proposal.id).unwrap_err();
    let online =
        || me.repo.git(&["--git-dir", copy.to_str().unwrap(), "log", "-1", "--format=%s", "main"]);
    assert_eq!(online().trim(), "Theirs");

    me.repo.git(&["fetch", "-q"]);
    me.act(Action::ReplaceOnline).unwrap();
    assert_eq!(online().trim(), "Better");
    let lost = me.project().lost_work().unwrap();
    assert!(lost.iter().any(|commit| commit.message == "Theirs"));
    assert!(!lost.iter().any(|commit| commit.id == old), "it is below “Theirs”");
}

#[test]
fn manages_branches_and_marks_online() {
    let (me, copy) = online();
    let online =
        |args: &[&str]| me.repo.git(&[&["--git-dir", copy.to_str().unwrap()], args].concat());
    me.repo.git(&["push", "-q", "origin", "main~1:refs/heads/old/idea"]);
    me.repo.git(&["fetch", "-q"]);
    let delete = Action::DeleteOnlineBranch { branch: text("refs/remotes/origin/old/idea") };
    assert!(me.propose(delete.clone()).unwrap().preview.danger);
    me.act(delete).unwrap();
    assert_eq!(online(&["branch", "--list"]).trim(), "* main");

    let id = me.id("HEAD");
    me.act(Action::CreateTag { name: text("v1"), id, message: text("") }).unwrap();
    me.act(Action::UploadTag { name: text("v1") }).unwrap();
    assert_eq!(online(&["tag"]).trim(), "v1");

    let done = me.act(Action::Disconnect).unwrap();
    assert_eq!(me.repo.git(&["remote"]), "");
    // Only web addresses can be connected again from here; this one is a folder.
    me.undo(&done).unwrap_err();
}

#[test]
fn downloads_the_rest_of_the_history() {
    let me = Person::with(TestRepo::shallow());
    let before = me.messages().len();
    me.act(Action::GetFullHistory).unwrap();
    assert!(me.messages().len() > before);
    assert!(me.refuses(Action::GetFullHistory).contains("already here"));
}

#[test]
fn names_the_projects_inside_before_downloading_them() {
    let me = Person::with(TestRepo::with_submodule());
    let preview = me.propose(Action::GetParts).unwrap().preview;
    assert!(preview.cautions[0].contains("trust"));
    assert!(three().refuses(Action::GetParts).contains("doesn't contain"));
}

#[test]
fn another_branch_catches_up_without_being_opened() {
    let me = Person::with(TestRepo::ahead_and_behind());
    me.repo.git(&["branch", "--track", "late", "origin/main"]);
    let new = me.id("late");
    me.repo.git(&["branch", "--force", "--no-track", "late", "late~1"]);
    let old = me.id("late");
    me.repo.write("ours.txt", "still editing\n");
    let head = me.id("HEAD");

    let update = || Action::UpdateBranch { name: "late".into() };
    let done = me.act(update()).unwrap();
    assert_eq!((me.id("late"), me.id("HEAD")), (new, head.clone()));
    assert_eq!(me.read("ours.txt"), "still editing\n");
    assert!(!me.exists("theirs.txt"));
    assert!(me.refuses(update()).contains("Nothing new"));
    me.undo(&done).unwrap();
    assert_eq!(me.id("late"), old);
    // It is still linked to its online copy.
    me.act(update()).unwrap();

    // Both sides have something new, or it is open: this can't be done from the outside.
    me.repo.git(&["branch", "--track", "both", "origin/main"]);
    me.repo.git(&["branch", "--force", "--no-track", "both", "main"]);
    let refused = me.refuses(Action::UpdateBranch { name: "both".into() });
    assert!(refused.contains("Switch to it first"), "{refused}");
    let folder = me.repo.beside("late-folder");
    me.repo.git(&["branch", "--force", "--no-track", "late", "late~1"]);
    me.repo.git(&["worktree", "add", "--quiet", folder.to_str().unwrap(), "late"]);
    assert!(me.refuses(update()).contains("open in a working folder"));
}

#[test]
fn another_branch_can_be_uploaded_without_being_opened() {
    let me = Person::with(TestRepo::ahead_and_behind());
    me.repo.git(&["branch", "--no-track", "side", "origin/main"]);
    me.repo.git(&["switch", "--quiet", "side"]);
    me.repo.commit_file("side.txt", "side\n", "Side work");
    me.repo.git(&["switch", "--quiet", "main"]);
    me.repo.write("ours.txt", "still editing\n");
    let proposal = me.propose(Action::UploadBranch { name: "side".into() }).unwrap();
    let shown = proposal.preview.what_happens.join(" ");
    assert!(shown.starts_with("1 commit will be uploaded to “side”"), "{shown}");
    me.desk.approve(proposal.id).unwrap();
    assert_eq!(me.id("origin/side"), me.id("side"));
    assert!(me.refuses(Action::UploadBranch { name: "side".into() }).contains("already uploaded"));
}
