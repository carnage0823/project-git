use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{Error, ErrorKind, Git, Result};

/// What a working folder currently has checked out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Head {
    Branch {
        name: String,
    },
    /// A branch that exists in name only, because nothing has been committed yet.
    NoCommitsYet {
        branch: String,
    },
    /// An older commit is open instead of a branch.
    Detached {
        commit: String,
    },
}

impl std::fmt::Display for Head {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Branch { name } | Self::NoCommitsYet { branch: name } => name,
            Self::Detached { commit } => commit,
        })
    }
}

/// One working folder of a Git repository.
#[derive(Debug, Clone)]
pub struct Repository {
    pub(crate) git: Git,
    pub(crate) folder: PathBuf,
    /// Git's own data, shared by every working folder of the same repository.
    pub(crate) shared_data: PathBuf,
}

impl Repository {
    /// Opens the repository that contains `folder`.
    pub fn open(git: Git, folder: &Path) -> Result<Self> {
        let folder = folder.canonicalize().map_err(|error| {
            Error::new(ErrorKind::FolderUnavailable, "That folder could not be opened.")
                .with_detail(&error.to_string())
        })?;
        // Two calls, because a folder name may itself contain a line break.
        let top = find(&git, &folder, "--show-toplevel")?;
        let shared_data = find(&git, &folder, "--git-common-dir")?;
        Ok(Self { git, folder: top, shared_data })
    }

    /// Starts using Git in a folder that isn't part of a project yet.
    pub fn create(git: &Git, folder: &Path) -> Result<()> {
        if find(git, folder, "--show-toplevel").is_ok() {
            return Err(Error::new(ErrorKind::InvalidInput, "This folder already uses Git."));
        }
        git.change(folder, &["-c", "init.defaultBranch=main", "init", "--quiet"]).map(|_| ())
    }

    /// Folders to watch in order to notice every change to this project.
    pub fn folders_to_watch(&self) -> Result<Vec<PathBuf>> {
        let mut folders: Vec<_> = self
            .working_folders()?
            .into_iter()
            .filter(|item| item.exists)
            .map(|item| item.folder)
            .collect();
        if !folders.iter().any(|folder| self.shared_data.starts_with(folder)) {
            folders.push(self.shared_data.clone());
        }
        Ok(folders)
    }

    pub fn head(&self) -> Result<Head> {
        let branch = self.git.run(&self.folder, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        let commit = self.resolve_commit("HEAD")?;
        let name = branch.stdout.trim_end().to_owned();
        match (branch.status.success(), commit) {
            (true, Some(_)) => Ok(Head::Branch { name }),
            (true, None) => Ok(Head::NoCommitsYet { branch: name }),
            (false, Some(commit)) => Ok(Head::Detached { commit }),
            (false, None) => Err(Error::new(
                ErrorKind::GitFailed,
                "Git can't tell which branch this folder is on. The project may be damaged.",
            )
            .with_detail(&branch.stderr)),
        }
    }

    /// The full ID of the commit that `name` refers to, or `None` if there isn't one.
    pub(crate) fn resolve_commit(&self, name: &str) -> Result<Option<String>> {
        let commit = format!("{name}^{{commit}}");
        let output = self.git.run(
            &self.folder,
            &["rev-parse", "--verify", "--quiet", "--end-of-options", &commit],
        )?;
        Ok(output.status.success().then(|| output.stdout.trim_end().to_owned()))
    }
}

fn find(git: &Git, folder: &Path, what: &str) -> Result<PathBuf> {
    let output = git.run(folder, &["rev-parse", "--path-format=absolute", what])?;
    if output.status.success() {
        let path = output.stdout.trim_end_matches(['\r', '\n']);
        return Ok(PathBuf::from(path));
    }
    let (kind, message) = if output.stderr.contains("dubious ownership") {
        (
            ErrorKind::UntrustedOwner,
            "This folder belongs to another user of this computer, so Git won't open it.",
        )
    } else if output.stderr.contains("must be run in a work tree") {
        (
            ErrorKind::NotARepository,
            "This folder holds only Git's own data. Open the folder with the project's files.",
        )
    } else {
        (ErrorKind::NotARepository, "This folder isn't a Git project yet.")
    };
    Err(Error::new(kind, message).with_detail(&output.stderr))
}
