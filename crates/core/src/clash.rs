//! Files that two sides changed in the same place.

use serde::Serialize;

use crate::files::is_binary;
use crate::overview::{Unfinished, records};
use crate::text_file::TextFile;
use crate::{Error, ErrorKind, Repository, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    pub ours_name: String,
    pub theirs_name: String,
    /// The whole file on each side. Absent if that side deleted it.
    pub ours: Option<String>,
    pub theirs: Option<String>,
    /// The file as it is now, with Git's marks around each clash.
    pub current: Option<String>,
    pub binary: bool,
}

/// Work that was set aside for later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Aside {
    pub id: String,
    pub time: i64,
    pub name: String,
}

impl Repository {
    pub fn read_clash(&self, path: &str) -> Result<Clash> {
        let stages =
            self.ask(&["--literal-pathspecs", "ls-files", "--unmerged", "-z", "--", path])?;
        if stages.is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "This file doesn't need a decision any more.",
            ));
        }
        let side = |stage: char| -> Result<Option<String>> {
            let entry = stages.split_terminator('\0').find_map(|entry| {
                let (details, _) = entry.split_once('\t')?;
                details.ends_with(stage).then(|| details.split(' ').nth(1))?
            });
            entry.map(|object| self.ask(&["cat-file", "blob", object])).transpose()
        };
        let (ours, theirs) = (side('2')?, side('3')?);
        let binary = [&ours, &theirs].into_iter().flatten().any(|text| is_binary(text.as_bytes()));
        let (ours_name, theirs_name) = self.side_names()?;
        let hide = |text: Option<String>| if binary { text.map(|_| String::new()) } else { text };
        Ok(Clash {
            ours_name,
            theirs_name,
            ours: hide(ours),
            theirs: hide(theirs),
            current: if binary { None } else { self.read_text(&TextFile::Project(path.into()))? },
            binary,
        })
    }

    fn side_names(&self) -> Result<(String, String)> {
        let branch = |commit: &str| -> Result<Option<String>> {
            let points = format!("--points-at={commit}");
            let args = ["for-each-ref", "--count=1", "--format=%(refname:short)", &points];
            let name = self.ask(&[&args[..], &["refs/heads", "refs/remotes"]].concat())?;
            Ok((!name.is_empty()).then_some(name))
        };
        Ok(match self.unfinished()? {
            Some(Unfinished::Merge) => {
                let theirs = self.resolve_commit("MERGE_HEAD")?;
                let theirs = theirs.map(|commit| branch(&commit)).transpose()?.flatten();
                (self.head()?.to_string(), theirs.unwrap_or_else(|| "the other branch".into()))
            }
            // Here Git's "ours" is the place the commits are being moved to.
            Some(Unfinished::Rebase) => {
                ("the new starting point".into(), "the commit being moved".into())
            }
            Some(_) => ("this branch".into(), "the commit being applied".into()),
            None => ("this branch".into(), "the changes set aside".into()),
        })
    }

    pub fn asides(&self) -> Result<Vec<Aside>> {
        // Without this check, Git complains when nothing was ever set aside.
        if self.resolve_commit("refs/stash")?.is_none() {
            return Ok(vec![]);
        }
        let text = self.ask(&["stash", "list", "-z", "--format=%H%x00%ct%x00%gs"])?;
        Ok(records(&text)
            .map(|[id, time, name]| Aside {
                id: id.into(),
                time: time.parse().unwrap_or(0),
                // Git puts "On main: " in front.
                name: name.split_once(": ").map_or(name, |(_, name)| name).into(),
            })
            .collect())
    }
}
