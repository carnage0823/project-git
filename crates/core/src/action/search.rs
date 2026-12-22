//! Finding the commit that broke something, by trying versions in between.

use serde::Deserialize;

use super::branch::leaves_nothing_behind;
use super::history::{describe, not_halfway};
use super::sync::{clean, commits};
use super::{Plan, Preview, Step, invalid, owned};
use crate::overview::Unfinished;
use crate::{Head, Repository, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Works,
    Broken,
    /// This version can't be tried.
    Skip,
}

pub(super) fn plan_start(repository: &Repository, works: &str, broken: &str) -> Result<Plan> {
    not_halfway(repository)?;
    clean(repository)?;
    if let Head::Detached { commit } = repository.head()? {
        leaves_nothing_behind(repository, &commit)?;
    }
    let works = describe(repository, &repository.commit(works)?)?;
    let broken = describe(repository, &repository.commit(broken)?)?;
    if works.id == broken.id || !repository.includes(&broken.id, &works.id)? {
        return Err(invalid("The version that worked must be older than the broken one."));
    }
    let between =
        repository.ask(&["rev-list", "--count", &format!("{}..{}", works.id, broken.id)])?;
    Ok(Plan {
        preview: Preview {
            title: "Find what broke it".into(),
            what_happens: vec![
                format!(
                    "The cause is one of {} after “{}”.",
                    commits(&between),
                    works.message
                ),
                "Your files change to a version in the middle. Try it, then say whether it works. Each answer halves what is left."
                    .into(),
                "You can stop at any time and return to where you are now.".into(),
            ],
            ..Preview::default()
        },
        done: "Started looking. Try this version now.".into(),
        undo: None,
        steps: vec![Step::Search(owned(&["bisect", "start", &broken.id, &works.id, "--"]))],
        changes_files: true,
    }
    .ready())
}

pub(super) fn plan_answer(repository: &Repository, verdict: Verdict) -> Result<Plan> {
    if repository.unfinished()? != Some(Unfinished::Bisect) {
        return Err(invalid("No search is running."));
    }
    clean(repository)?;
    let commit = describe(repository, &repository.commit("HEAD")?)?;
    let (word, answer) = match verdict {
        Verdict::Works => ("good", "works"),
        Verdict::Broken => ("bad", "is broken"),
        Verdict::Skip => ("skip", "can't be tried"),
    };
    Ok(Plan {
        preview: Preview {
            title: format!("This version {answer}"),
            what_happens: vec![
                format!("Your answer for “{}” is noted.", commit.message),
                "Your files change to the next version to try, if one is left.".into(),
            ],
            ..Preview::default()
        },
        done: "Noted.".into(),
        undo: None,
        steps: vec![Step::Search(owned(&["bisect", word]))],
        changes_files: true,
    }
    .ready())
}
