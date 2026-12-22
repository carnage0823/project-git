use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use std::fs;

use branchboard_storage::MemoryVault;

use super::*;

/// A stand-in for GitHub. Tokens are named after the person they belong to.
fn fake_github() -> GitHub {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let checks = Arc::new(Mutex::new(0));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut first, mut token, mut length) = (String::new(), String::new(), 0);
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let lower = line.trim().to_lowercase();
                if lower.is_empty() {
                    break;
                }
                if let Some(value) = lower.strip_prefix("authorization: bearer ") {
                    token = value.into();
                }
                if let Some(value) = lower.strip_prefix("content-length: ") {
                    length = value.parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let path = first.split(' ').nth(1).unwrap();
            let (status, answer) = match (path, token.as_str()) {
                ("/user", "asha-token") => (200, r#"{"id":1,"login":"asha","name":"Asha K"}"#),
                ("/user", "work-token") => (200, r#"{"id":2,"login":"asha-work","name":null}"#),
                ("/repos/team/shop", "work-token") => (200, "{}"),
                ("/repos/team/shop", _) => (404, "{}"),
                ("/user/repos", "work-token") => (403, "{}"),
                ("/user/repos", _) => match serde_json::from_slice(&body).unwrap() {
                    serde_json::Value::Object(asked) if asked["name"] == "taken" => (422, "{}"),
                    serde_json::Value::Object(asked) if asked["private"] == true => (201, "{}"),
                    _ => (500, "{}"),
                },
                ("/login/device/code", _) => (
                    200,
                    r#"{"device_code":"d","user_code":"AB-12","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
                ),
                ("/login/oauth/access_token", _) => {
                    let mut checks = checks.lock().unwrap();
                    *checks += 1;
                    match *checks {
                        1 => (200, r#"{"error":"authorization_pending"}"#),
                        2 => (200, r#"{"access_token":"asha-token"}"#),
                        _ => (200, r#"{"error":"expired_token"}"#),
                    }
                }
                _ => (401, "{}"),
            };
            let length = answer.len();
            write!(stream, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}").unwrap();
        }
    });
    GitHub::at(&address, &address, Some("app"))
}

fn store(file: &std::path::Path) -> AccountStore {
    AccountStore::open(file.into(), Box::new(MemoryVault::default()), fake_github()).unwrap()
}

#[test]
fn keeps_several_accounts_and_never_writes_tokens_to_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("app/accounts.json");
    let accounts = store(&file);
    let personal = accounts.add("Personal", " asha-token\n").unwrap();
    assert_eq!((personal.name.as_str(), personal.login.as_str()), ("Asha K", "asha"));
    assert_eq!(personal.email, "1+asha@users.noreply.github.com");
    let work = accounts.add("", "work-token").unwrap();
    assert_eq!((work.label.as_str(), work.name.as_str()), ("asha-work", "asha-work"));
    // Signing in again keeps the account as it was.
    assert_eq!(accounts.add("Other", "asha-token").unwrap(), personal);

    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("asha-work") && !saved.contains("token"), "{saved}");
    assert_eq!(accounts.access("2").unwrap().token, "work-token");

    accounts.remove("2").unwrap();
    assert_eq!(accounts.access("2").err().unwrap().kind, ErrorKind::SignedOut);
    assert_eq!(store(&file).list(), [personal]);
}

#[test]
fn refuses_bad_tokens_without_repeating_them() {
    let folder = tempfile::tempdir().unwrap();
    let accounts = store(&folder.path().join("accounts.json"));
    for token in ["", "wrong", "two words", "line\nbreak"] {
        let error = accounts.add("x", token).unwrap_err();
        assert_eq!(error.kind, ErrorKind::SignedOut);
        assert!(token.is_empty() || !format!("{error:?}").contains(token));
    }
    assert!(accounts.list().is_empty());
}

#[test]
fn finds_the_account_that_can_see_a_private_project() {
    let folder = tempfile::tempdir().unwrap();
    let accounts = store(&folder.path().join("accounts.json"));
    accounts.add("Personal", "asha-token").unwrap();
    accounts.add("Work", "work-token").unwrap();
    let answer =
        |account: &str, allowed| CanSee { account: account.into(), allowed: Some(allowed) };
    let expected = [answer("1", false), answer("2", true)];
    for address in ["https://github.com/team/shop.git", "git@github.com:team/shop.git"] {
        assert_eq!(accounts.who_can_see(address), expected, "{address}");
    }
    assert!(accounts.who_can_see("https://example.com/team/shop").is_empty());
}

#[test]
fn understands_only_real_github_addresses() {
    for address in [
        "https://github.com/a/b",
        "https://me@github.com/a/b.git/",
        "ssh://git@github.com/a/b.git",
        "git@github.com:a/b",
    ] {
        assert_eq!(github_project(address).as_deref(), Some("a/b"), "{address}");
    }
    for address in [
        "https://github.com.evil.example/a/b",
        "https://evil.example/github.com/a",
        "http://github.com/a/b",
        "https://github.com/a/b/c",
        "https://github.com/a/..",
        "https://github.com/a",
        "/github.com/a/b",
    ] {
        assert_eq!(github_project(address), None, "{address}");
    }
}

#[test]
fn signs_in_through_the_browser() {
    let github = fake_github();
    let sign_in = github.start_sign_in().unwrap();
    assert_eq!(sign_in.user_code, "AB-12");
    assert_eq!(github.check_sign_in(&sign_in).unwrap(), SignInProgress::Waiting { interval: 5 });
    let done = SignInProgress::Done { token: "asha-token".into() };
    assert_eq!(github.check_sign_in(&sign_in).unwrap(), done);
    assert!(github.check_sign_in(&sign_in).is_err());
    assert!(GitHub::new(None).start_sign_in().is_err());
}

#[test]
fn a_damaged_list_is_set_aside_instead_of_blocking_the_app() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("accounts.json");
    fs::write(&file, "{ not json").unwrap();
    assert!(store(&file).list().is_empty());
    assert_eq!(fs::read_to_string(folder.path().join("accounts.damaged")).unwrap(), "{ not json");
}

#[test]
fn makes_a_project_and_explains_why_it_could_not() {
    let folder = tempfile::tempdir().unwrap();
    let accounts = store(&folder.path().join("accounts.json"));
    accounts.add("Personal", "asha-token").unwrap();
    accounts.add("Work", "work-token").unwrap();
    accounts.make_project("1", "shop", true).unwrap();
    let error = accounts.make_project("1", "taken", true).unwrap_err();
    assert!(error.message.contains("already have"), "{error:?}");
    assert_eq!(accounts.make_project("2", "shop", true).unwrap_err().kind, ErrorKind::NoAccess);
    assert_eq!(accounts.make_project("9", "shop", true).unwrap_err().kind, ErrorKind::SignedOut);
}
