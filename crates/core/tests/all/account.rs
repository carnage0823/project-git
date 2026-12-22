use std::sync::Arc;

use branchboard_core::account::{Access, Account, Accounts};
use branchboard_core::action::{Action, ActionDesk, Requester};
use branchboard_core::{Error, ErrorKind, Git, Repository, Result};
use branchboard_testkit::TestRepo;

struct Work;

impl Accounts for Work {
    fn find(&self, id: &str) -> Option<Account> {
        (id == "2").then(|| Account {
            id: "2".into(),
            label: "Work".into(),
            login: "asha-work".into(),
            name: "Asha K".into(),
            email: "asha@work.example".into(),
            ssh_key: None,
        })
    }

    fn access(&self, _: &str) -> Result<Access> {
        Ok(Access { token: "secret-token".into(), login: "asha-work".into(), ssh_key: None })
    }

    fn make_project(&self, _: &str, name: &str, _: bool) -> Result<()> {
        match name {
            "taken" => Err(Error::new(ErrorKind::InvalidInput, "taken")),
            _ => Ok(()),
        }
    }
}

fn open(repo: &TestRepo) -> Repository {
    Repository::open(Git::locate().unwrap(), repo.folder()).unwrap()
}

fn act(desk: &ActionDesk, repo: &TestRepo, action: Action) -> Result<Option<u64>> {
    let proposal = desk.propose(open(repo), Requester::Person, action)?;
    Ok(desk.approve(proposal.id)?.undo_id)
}

#[test]
fn an_account_applies_to_one_project_and_can_be_undone() {
    let desk = ActionDesk::default().with_accounts(Arc::new(Work));
    let (repo, other) = (TestRepo::with_commit(), TestRepo::with_commit());
    let undo = act(&desk, &repo, Action::UseAccount { id: Some("2".into()) }).unwrap().unwrap();
    let identity = open(&repo).identity().unwrap();
    assert_eq!(identity.account.as_deref(), Some("2"));
    assert_eq!(identity.email.as_deref(), Some("asha@work.example"));
    assert_eq!(open(&other).identity().unwrap().account, None);

    let undo = desk.propose_undo(open(&repo), undo).unwrap();
    desk.approve(undo.id).unwrap();
    let identity = open(&repo).identity().unwrap();
    assert_eq!((identity.account, identity.name.as_deref()), (None, Some("Test Person")));
    assert!(act(&desk, &repo, Action::UseAccount { id: Some("9".into()) }).is_err());
}

#[test]
fn sets_who_commits_are_from() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let set = |name: &str, email: &str| {
        act(&desk, &repo, Action::SetIdentity { name: name.into(), email: email.into() })
    };
    set(" Asha ", "asha@home.example").unwrap();
    assert_eq!(open(&repo).identity().unwrap().name.as_deref(), Some("Asha"));
    for (name, email) in [("", "a@b"), ("Asha", ""), ("Asha", "nowhere"), ("A <b>", "a@b")] {
        assert!(set(name, email).is_err(), "{name} {email}");
    }
}

#[test]
fn connects_only_to_safe_addresses() {
    let (desk, repo) = (ActionDesk::default(), TestRepo::with_commit());
    let connect = |address: &str| act(&desk, &repo, Action::Connect { address: address.into() });
    for address in ["ext::sh -c x", "/tmp/x", "https://me:pass@github.com/a/b", "--x"] {
        assert_eq!(connect(address).unwrap_err().kind, ErrorKind::InvalidInput, "{address}");
    }
    let undo = connect("https://github.com/a/b").unwrap().unwrap();
    assert_eq!(repo.git(&["remote", "get-url", "origin"]), "https://github.com/a/b");
    let undo = desk.propose_undo(open(&repo), undo).unwrap();
    desk.approve(undo.id).unwrap();
    assert_eq!(repo.git(&["remote"]), "");
}

#[test]
fn never_shows_a_password_that_is_part_of_the_address() {
    let repo = TestRepo::with_commit();
    repo.git(&["remote", "add", "origin", "https://me:s3cret@github.com/a/b"]);
    let address = open(&repo).identity().unwrap().address.unwrap();
    assert_eq!(address, "https://[hidden]@github.com/a/b");
}

#[test]
fn checking_online_finds_new_commits_without_moving_any_branch() {
    let repo = TestRepo::ahead_and_behind();
    let before = repo.git(&["rev-parse", "main"]);
    let copy = repo.beside("copy");
    let remote = repo.beside("remote.git");
    repo.git(&["clone", "--quiet", remote.to_str().unwrap(), copy.to_str().unwrap()]);
    let there = ["-C", copy.to_str().unwrap(), "-c", "user.name=x", "-c", "user.email=x@x"];
    repo.git(&[&there[..], &["commit", "--quiet", "--allow-empty", "-m", "New"]].concat());
    repo.git(&[&there[..], &["push", "--quiet"]].concat());

    open(&repo).check_online(&Work).unwrap();
    assert_eq!(repo.git(&["rev-list", "--count", "main..origin/main"]), "2");
    assert_eq!(repo.git(&["rev-parse", "main"]), before);
}

/// Asks Git for a login in the way it does for uploads, using a web server that wants one.
#[test]
fn gives_git_the_chosen_account_and_only_for_github() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/a/b", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut sent = String::new();
        for _ in 0..1 {
            let (mut stream, _) = listener.accept().unwrap();
            for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                sent.push_str(&line);
            }
            let answer = "HTTP/1.1 401 X\r\nWWW-Authenticate: Basic realm=x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(answer.as_bytes()).unwrap();
        }
        sent
    });
    let repo = TestRepo::with_commit();
    repo.git(&["remote", "add", "origin", &address]);
    repo.git(&["config", "branchboard.account", "2"]);
    let error = open(&repo).check_online(&Work).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NoAccess);
    assert!(!server.join().unwrap().contains("Authorization"));
    assert!(!format!("{error:?}").contains("secret-token"));
}

#[test]
fn commits_with_gits_own_default_like_a_terminal_does() {
    let repo = TestRepo::with_commit();
    for name in ["user.name", "user.email"] {
        repo.git(&["config", "--unset-all", name]);
    }
    repo.write("new.txt", "x");
    let desk = ActionDesk::default();
    let commit = || Action::Commit { message: "New".into(), paths: vec!["new.txt".into()] };
    let ask = || desk.propose(open(&repo), Requester::Person, commit());

    let identity = open(&repo).identity().unwrap();
    assert!(identity.guessed);
    // Some computers have no name that Git could use.
    if let Some(email) = identity.email {
        let proposal = ask().unwrap();
        assert!(proposal.preview.cautions.iter().any(|text| text.contains(&email)));
        desk.approve(proposal.id).unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%ae"]).trim(), email);
        repo.write("new.txt", "y");
    }
    repo.git(&["config", "user.useConfigOnly", "true"]);
    assert_eq!(open(&repo).identity().unwrap().email, None);
    assert!(ask().unwrap_err().message.contains("name and email"));
}

#[test]
fn puts_a_project_online_in_one_go() {
    let repo = TestRepo::with_commit();
    let desk = ActionDesk::default().with_accounts(Arc::new(Work));
    // Stands in for GitHub, so that nothing leaves this computer.
    let online = repo.beside("online");
    let there = online.join("shop.git");
    repo.git(&["init", "--quiet", "--bare", there.to_str().unwrap()]);
    let instead = format!("url.{}/.insteadOf", online.display());
    repo.git(&["config", &instead, "https://github.com/asha-work/"]);
    let publish = |account: &str, name: &str| {
        let (account, name) = (account.into(), name.into());
        act(&desk, &repo, Action::Publish { account, name, private: true })
    };

    for (account, name) in [("9", "shop"), ("2", ""), ("2", "my shop"), ("2", ".."), ("2", "a/b")] {
        assert_eq!(publish(account, name).unwrap_err().kind, ErrorKind::InvalidInput, "{name}");
    }
    // If GitHub refuses, the project stays as it was.
    assert!(publish("2", "taken").is_err());
    assert_eq!(repo.git(&["remote"]), "");
    assert_eq!(open(&repo).identity().unwrap().account, None);

    assert_eq!(publish("2", "shop").unwrap(), None);
    let head = repo.git(&["rev-parse", "main"]);
    assert_eq!(repo.git(&["-C", there.to_str().unwrap(), "rev-parse", "main"]), head);
    assert_eq!(repo.git(&["rev-parse", "main@{upstream}"]), head);
    let address = repo.git(&["config", "remote.origin.url"]);
    assert_eq!(address, "https://github.com/asha-work/shop.git");
    assert_eq!(open(&repo).identity().unwrap().account.as_deref(), Some("2"));
    assert!(publish("2", "again").is_err());
}
