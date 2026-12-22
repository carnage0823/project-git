//! Which files are hidden from Git, and why.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::Extra;
use crate::overview::records;
use crate::text_file::TextFile;
use crate::{Repository, Result};

/// Something to hide. Turned into Git's own notation here, so nobody has to write it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Hide {
    File {
        path: String,
    },
    Folder {
        path: String,
    },
    /// Every file with this ending, such as `log`.
    Ending {
        ending: String,
    },
    /// One of the rules from [`Repository::ignore_suggestions`].
    Suggested {
        rule: String,
    },
    /// Show this file again, although another rule hides it.
    Except {
        path: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HideFor {
    /// Everyone who works on the project.
    Everyone,
    /// Only this copy of the project.
    Me,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    /// The `.gitignore` file it is in. Absent if it is only for this copy.
    pub file: Option<String>,
    /// Counted from 1.
    pub line: usize,
    pub text: String,
    /// How many files and folders it hides right now.
    pub hides: usize,
}

/// The rule that hides a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    pub rule: String,
    /// Where the rule is: a `.gitignore` file, or one of Git's own files.
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub rule: String,
    pub reason: String,
}

/// A rule, why it helps, and the files that show it applies. No files means always.
const SUGGESTIONS: [(&str, &str, &[&str]); 17] = [
    (".DS_Store", "Folder settings that macOS leaves behind", &[]),
    ("Thumbs.db", "Picture previews that Windows leaves behind", &[]),
    (".env", "Usually holds passwords and keys", &[]),
    (".env.local", "Usually holds passwords and keys", &[]),
    ("*.log", "Notes that programs write while running", &[]),
    ("node_modules/", "Downloaded packages, which npm can fetch again", &["package.json"]),
    ("dist/", "Built files, which can be made again", &["package.json"]),
    (
        ".next/",
        "Built files, which can be made again",
        &["next.config.js", "next.config.ts", "next.config.mjs"],
    ),
    ("__pycache__/", "Files Python makes to start faster", &["requirements.txt", "pyproject.toml"]),
    (".venv/", "Downloaded Python packages", &["requirements.txt", "pyproject.toml"]),
    ("/target/", "Built files, which can be made again", &["Cargo.toml", "pom.xml"]),
    ("vendor/", "Downloaded packages, which Composer can fetch again", &["composer.json"]),
    (".gradle/", "Files that Gradle makes while building", &["build.gradle", "build.gradle.kts"]),
    (
        "build/",
        "Built files, which can be made again",
        &["build.gradle", "build.gradle.kts", "pubspec.yaml"],
    ),
    (".dart_tool/", "Files that Dart makes while building", &["pubspec.yaml"]),
    ("Pods/", "Downloaded packages for iOS", &["Podfile"]),
    ("*.tfstate", "Can hold passwords in plain text", &["main.tf"]),
];

impl Hide {
    /// The line for a `.gitignore` file. `None` if it can't be expressed safely.
    pub(crate) fn rule(&self) -> Option<String> {
        let exact = |path: &str| {
            let odd = path.is_empty() || path.contains(['\n', '\r']) || path.starts_with('/');
            // These characters have a special meaning, and so does a space at the end.
            let mut text = String::from("/");
            for letter in path.chars() {
                if matches!(letter, '*' | '?' | '[' | ']' | '\\') {
                    text.push('\\');
                }
                text.push(letter);
            }
            if text.ends_with(' ') {
                text.insert(text.len() - 1, '\\');
            }
            (!odd).then_some(text)
        };
        match self {
            Self::File { path } => exact(path),
            Self::Folder { path } => exact(path.trim_end_matches('/')).map(|rule| rule + "/"),
            Self::Except { path } => exact(path).map(|rule| format!("!{rule}")),
            Self::Ending { ending } => {
                let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
                (!ending.is_empty() && ending.chars().all(plain)).then(|| format!("*.{ending}"))
            }
            Self::Suggested { rule } => {
                SUGGESTIONS.iter().any(|(known, ..)| known == rule).then(|| rule.clone())
            }
        }
    }
}

impl Repository {
    pub fn ignore_rules(&self) -> Result<Vec<Rule>> {
        let hidden = self.ask(&[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ])?;
        let mut hides: HashMap<(String, usize), usize> = HashMap::new();
        for reason in self.reasons(&hidden)? {
            *hides.entry((reason.file, reason.line)).or_default() += 1;
        }
        let private = self.shared_data.join("info/exclude");
        let mut rules = Vec::new();
        for file in self.ignore_files()? {
            let text = self.read_text(&file)?.unwrap_or_default();
            for (line, text) in (1..).zip(text.lines()) {
                if text.trim().is_empty() || text.starts_with('#') {
                    continue;
                }
                let count = hides.iter().filter(|((name, at), _)| {
                    *at == line
                        && match &file {
                            TextFile::Project(path) => name == path,
                            TextFile::PrivateIgnore => {
                                self.folder.join(name).canonicalize().ok()
                                    == private.canonicalize().ok()
                            }
                        }
                });
                rules.push(Rule {
                    file: match &file {
                        TextFile::Project(path) => Some(path.clone()),
                        TextFile::PrivateIgnore => None,
                    },
                    line,
                    text: text.into(),
                    hides: count.map(|(_, count)| count).sum(),
                });
            }
        }
        Ok(rules)
    }

    /// Why a file is hidden, or `None` if it isn't.
    pub fn why_hidden(&self, path: &str) -> Result<Option<Reason>> {
        Ok(self.reasons(path)?.pop().filter(|reason| !reason.rule.starts_with('!')))
    }

    /// Common rules for this kind of project that it doesn't have yet.
    pub fn ignore_suggestions(&self) -> Result<Vec<Suggestion>> {
        let rules = self.ignore_rules()?;
        let bare = |rule: &str| rule.trim().trim_matches('/').to_owned();
        let known = |rule: &str| rules.iter().any(|have| bare(&have.text) == bare(rule));
        let applies = |signs: &[&str]| {
            signs.is_empty() || signs.iter().any(|name| self.folder.join(name).is_file())
        };
        Ok(SUGGESTIONS
            .iter()
            .filter(|(rule, _, signs)| applies(signs) && !known(rule))
            .map(|&(rule, reason, _)| Suggestion { rule: rule.into(), reason: reason.into() })
            .collect())
    }

    fn ignore_files(&self) -> Result<Vec<TextFile>> {
        let args = ["ls-files", "--cached", "--others", "--exclude-standard", "-z", "--"];
        let list = self.ask(&[&args[..], &[".gitignore", "**/.gitignore"]].concat())?;
        let mut files: Vec<_> = list
            .split_terminator('\0')
            .filter(|path| self.folder.join(path).is_file())
            .map(|path| TextFile::Project(path.into()))
            .collect();
        files.dedup();
        files.push(TextFile::PrivateIgnore);
        Ok(files)
    }

    /// The deciding rule for each of these paths that has one.
    fn reasons(&self, paths: &str) -> Result<Vec<Reason>> {
        let extra = Extra { input: Some(paths), ..Extra::default() };
        let args = ["check-ignore", "--verbose", "-z", "--stdin"];
        // It reports failure when no path is ignored.
        let output = self.git.run_with(&self.folder, &args, &extra)?;
        Ok(records(&output.stdout)
            .map(|[file, line, rule, _path]| Reason {
                rule: rule.into(),
                file: Path::new(file).display().to_string(),
                line: line.parse().unwrap_or(0),
            })
            .collect())
    }

    /// Files that a new rule would affect: ones it would hide, and ones that Git already
    /// tracks, on which rules have no effect.
    pub(crate) fn matches(&self, rules: &[String]) -> Result<(Vec<String>, Vec<String>)> {
        let options: Vec<String> = rules.iter().map(|rule| format!("--exclude={rule}")).collect();
        let list = |kind: &str| -> Result<Vec<String>> {
            let mut args = vec!["ls-files", kind, "--ignored", "-z"];
            args.extend(options.iter().map(String::as_str));
            Ok(self.ask(&args)?.split_terminator('\0').map(Into::into).collect())
        };
        let visible = self.ask(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        let visible: std::collections::HashSet<&str> = visible.split_terminator('\0').collect();
        let mut hidden = list("--others")?;
        hidden.retain(|path| visible.contains(path.as_str()));
        Ok((hidden, list("--cached")?))
    }
}

#[cfg(test)]
mod tests {
    use super::Hide;

    #[test]
    fn writes_rules_that_mean_exactly_one_thing() {
        let file = |path: &str| Hide::File { path: path.into() }.rule();
        assert_eq!(file("a.txt").as_deref(), Some("/a.txt"));
        assert_eq!(file("#1 [draft]*.txt").as_deref(), Some(r"/#1 \[draft\]\*.txt"));
        assert_eq!(file("ends with space ").as_deref(), Some(r"/ends with space\ "));
        assert_eq!(file("two\nlines"), None);
        assert_eq!(Hide::Folder { path: "logs/".into() }.rule().as_deref(), Some("/logs/"));
        assert_eq!(Hide::Ending { ending: "log".into() }.rule().as_deref(), Some("*.log"));
        assert_eq!(Hide::Ending { ending: "*/".into() }.rule(), None);
        assert_eq!(Hide::Suggested { rule: "*".into() }.rule(), None);
    }
}
