//! Looks for things that people regret committing or uploading. It can't find everything.

use std::sync::LazyLock;

use regex::Regex;

use crate::snapshot::is_private;
use crate::{ErrorKind, Repository, Result};

/// GitHub refuses files larger than this.
const TOO_LARGE: u64 = 100 * 1024 * 1024;
const MAX_READ: u64 = 2 * 1024 * 1024;

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
        r"|\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
        r"|\bgh[pousr]_[A-Za-z0-9]{36,}\b|\bgithub_pat_[A-Za-z0-9_]{50,}\b",
        r"|\bsk-[A-Za-z0-9_-]{24,}",
        r"|\bAIza[0-9A-Za-z_-]{35}",
        r"|\bxox[abprs]-[0-9A-Za-z-]{10,}",
        r"|\b[sr]k_live_[0-9A-Za-z]{20,}\b",
    ))
    .expect("the pattern is valid")
});

/// Whether text contains something that looks like a password or key.
pub fn has_secret(text: &str) -> bool {
    SECRET.is_match(text)
}

/// Replaces anything that looks like a password or key, and counts how many there were.
pub fn redact_secrets(text: &str) -> (String, usize) {
    let count = SECRET.find_iter(text).count();
    (SECRET.replace_all(text, "[hidden secret]").into_owned(), count)
}

pub(crate) fn has_clash_marks(text: &str) -> bool {
    let starts = |mark: &str| text.lines().any(|line| line.starts_with(mark));
    starts("<<<<<<< ") && starts(">>>>>>> ")
}

impl Repository {
    /// What to warn about before committing these files.
    pub(crate) fn worries_about_files(&self, paths: &[&str]) -> Vec<String> {
        let mut worries = Vec::new();
        for path in paths {
            // Deleted files have nothing in them to worry about.
            let Ok(details) = self.folder.join(path).symlink_metadata() else { continue };
            let text = if details.is_file() && details.len() <= MAX_READ {
                self.read_inside(path, MAX_READ).ok()
            } else {
                None
            };
            let text = String::from_utf8_lossy(text.as_deref().unwrap_or_default()).into_owned();
            worries.extend(worry(path, details.len(), has_secret(&text), has_clash_marks(&text)));
        }
        worries
    }

    /// What to warn about before uploading every commit that `range` selects.
    pub(crate) fn worries_about_commits(&self, range: &[&str]) -> Result<Vec<String>> {
        let mut args = vec!["-c", "core.quotePath=false", "log", "--patch", "--unified=0"];
        args.extend(["--format=", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames"]);
        args.extend(range);
        args.push("--");
        let text = match self.ask(&args) {
            Ok(text) => text,
            Err(error) if error.kind == ErrorKind::OutputTooLarge => {
                return Ok(vec!["There is too much here to check for passwords and keys.".into()]);
            }
            Err(error) => return Err(error),
        };
        let mut worries = Vec::new();
        let mut path = "";
        let mut in_header = true;
        for line in text.lines() {
            if line.starts_with("diff --git ") {
                in_header = true;
            } else if in_header {
                if let Some(name) = line.strip_prefix("+++ ") {
                    // A tab follows names that contain spaces.
                    path = name.trim_end_matches('\t').strip_prefix("b/").unwrap_or("");
                    worries.extend(worry(path, 0, false, false));
                }
                in_header = !line.starts_with("@@");
            } else if line.starts_with('+') && has_secret(line) {
                worries.extend(worry(path, 0, true, false));
            }
        }
        worries.extend(self.large_files(range)?);
        // One warning per file, however many commits it is in.
        let mut seen = std::collections::HashSet::new();
        worries.retain(|worry| seen.insert(worry.clone()));
        Ok(worries)
    }

    fn large_files(&self, range: &[&str]) -> Result<Vec<String>> {
        let mut args = vec!["rev-list", "--objects"];
        args.extend(range);
        let objects = self.ask(&args)?;
        let extra = crate::git::Extra { input: Some(&objects), ..Default::default() };
        let sizes = self.git.read_with(
            &self.folder,
            &["cat-file", "--batch-check=%(objecttype) %(objectsize) %(rest)"],
            &extra,
        )?;
        let large = sizes.lines().filter_map(|line| {
            let (size, path) = line.strip_prefix("blob ")?.split_once(' ')?;
            worry(path, size.parse().ok()?, false, false).pop()
        });
        Ok(large.collect())
    }
}

fn worry(path: &str, size: u64, secret: bool, clash: bool) -> Vec<String> {
    let mut worries = Vec::new();
    if is_private(path) {
        worries.push(format!(
            "“{path}” usually holds passwords or keys. Think twice before sharing it."
        ));
    } else if secret {
        worries.push(format!(
            "“{path}” seems to contain a password or key. Anyone who gets a copy could use it."
        ));
    }
    if size > TOO_LARGE {
        worries.push(format!("“{path}” is over 100 MB, which GitHub does not accept."));
    }
    if clash {
        worries.push(format!("“{path}” still contains marks from an unfinished clash (<<<<<<<)."));
    }
    worries
}

#[cfg(test)]
mod tests {
    use super::{has_secret, redact_secrets};

    #[test]
    fn finds_common_kinds_of_keys() {
        let filler = "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8s9T0";
        for text in [
            format!("token = ghp_{filler}"),
            format!("sk-ant-api03-{filler}"),
            "key: AKIAIOSFODNN7EXAMPLE".into(),
            "-----BEGIN RSA PRIVATE KEY-----".into(),
        ] {
            assert!(has_secret(&text), "{text}");
            let (hidden, count) = redact_secrets(&text);
            assert!(count == 1 && !has_secret(&hidden), "{hidden}");
        }
        for text in
            ["sk-learn", "task-management-for-everyone", "ghp_short", "-----BEGIN PUBLIC KEY-----"]
        {
            assert!(!has_secret(text), "{text}");
        }
    }
}
