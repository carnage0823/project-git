use branchboard_core::files::{EntryKind, FilePreview};
use branchboard_core::{ErrorKind, Git, Repository};
use branchboard_testkit::TestRepo;

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

#[test]
fn lists_folders_first_and_marks_ignored_files() {
    let repo = TestRepo::with_commit();
    repo.write(".gitignore", "*.log\nbuild/\n");
    for name in [
        "a.txt",
        "debug.log",
        "build/out.js",
        "src/main.rs",
        "src/trace.log",
    ] {
        repo.write(name, "x");
    }
    let list = |path| -> Vec<_> {
        let entries = open(&repo).list_folder(path).unwrap();
        entries
            .into_iter()
            .map(|e| (e.path, e.kind == EntryKind::Folder, e.ignored))
            .collect()
    };
    let item = |path: &str, folder, ignored| (path.to_owned(), folder, ignored);
    assert_eq!(
        list(""),
        [
            item("build", true, true),
            item("src", true, false),
            item(".gitignore", false, false),
            item("a.txt", false, false),
            item("debug.log", false, true),
            item("readme.md", false, false),
        ]
    );
    assert_eq!(
        list("src"),
        [
            item("src/main.rs", false, false),
            item("src/trace.log", false, true)
        ]
    );
    assert_eq!(list("build"), [item("build/out.js", false, true)]);
}

#[test]
fn never_leaves_the_project_or_shows_gits_own_data() {
    let repo = TestRepo::with_commit();
    std::fs::write(repo.beside("private.txt"), "private").unwrap();
    let absolute = repo.beside("private.txt");
    for path in [
        "../private.txt",
        "x/../../private.txt",
        absolute.to_str().unwrap(),
        ".git/config",
        ".GIT/config",
    ] {
        assert_eq!(
            open(&repo).preview_file(path).unwrap_err().kind,
            ErrorKind::InvalidInput,
            "{path}"
        );
    }
}

#[cfg(unix)]
#[test]
fn lists_links_but_never_follows_them_outside() {
    let repo = TestRepo::escaping_symlink();
    let entries = open(&repo).list_folder("").unwrap();
    let link = entries.iter().find(|entry| entry.name == "escape").unwrap();
    assert_eq!(link.kind, EntryKind::Link);
    assert_eq!(
        open(&repo).preview_file("escape").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn previews_by_kind_and_size() {
    let repo = TestRepo::with_commit();
    repo.write("binary.dat", "a\0b");
    repo.write("huge.txt", &"x".repeat(2 * 1024 * 1024));
    repo.write("dot.svg", "<svg/>");
    let preview = |path| open(&repo).preview_file(path).unwrap();
    assert_eq!(
        preview("readme.md"),
        FilePreview::Text {
            text: "hello\n".into()
        }
    );
    assert_eq!(preview("binary.dat"), FilePreview::Binary { size: 3 });
    assert!(matches!(preview("huge.txt"), FilePreview::TooLarge { .. }));
    assert_eq!(
        preview("dot.svg"),
        FilePreview::Image {
            source: "data:image/svg+xml;base64,PHN2Zy8+".into()
        }
    );
}

#[test]
fn finds_files_by_name_first() {
    let repo = TestRepo::with_commit();
    repo.write(".gitignore", "*.log\n");
    for name in ["cart/readme.txt", "src/Cart.ts", "cart.log"] {
        repo.write(name, "x");
    }
    assert_eq!(
        open(&repo).find_files("cart").unwrap(),
        ["src/Cart.ts", "cart/readme.txt"]
    );
}
