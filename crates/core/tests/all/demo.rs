use branchboard_core::diff::Combining;
use branchboard_core::{Git, Repository};

#[test]
fn the_practice_project_shows_the_main_situations_and_is_made_once() {
    let parent = tempfile::tempdir().unwrap();
    let make = || Repository::practice(Git::locate().unwrap(), parent.path()).unwrap();
    let project = make();
    let overview = project.overview().unwrap();
    assert_eq!(overview.head.to_string(), "main");
    assert_eq!((overview.changes.len(), overview.working_folders.len()), (2, 2));
    let result = project.compare("amounts", "discounts").unwrap();
    assert_eq!(result.combining, Combining::Clashes { files: vec!["cart.js".into()] });

    std::fs::write(overview.folder.join("notes.txt"), "mine").unwrap();
    make();
    assert_eq!(std::fs::read_to_string(overview.folder.join("notes.txt")).unwrap(), "mine");
}
