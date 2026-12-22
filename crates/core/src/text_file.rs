//! Text files that the app itself writes.

use std::fs;
use std::io::ErrorKind::NotFound;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::unwritable;
use crate::{Error, ErrorKind, Repository, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TextFile {
    /// Somewhere in the working folder.
    Project(String),
    /// Git's own list of ignored files for this computer only.
    PrivateIgnore,
}

impl Repository {
    /// `None` if the file doesn't exist. Refuses text that could not be written back intact.
    pub(crate) fn read_text(&self, file: &TextFile) -> Result<Option<String>> {
        match fs::read(self.locate(file)?) {
            Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "This file uses an unusual text format, so the app won't change it.",
                )
            }),
            Err(error) if error.kind() == NotFound => Ok(None),
            Err(error) => Err(unwritable(error)),
        }
    }

    /// Deletes the file if `text` is `None`.
    pub(crate) fn write_text(&self, file: &TextFile, text: Option<&str>) -> Result<()> {
        let path = self.locate(file)?;
        match text {
            Some(text) => {
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder).map_err(unwritable)?;
                }
                fs::write(path, text).map_err(unwritable)
            }
            None => fs::remove_file(path).map_err(unwritable),
        }
    }

    fn locate(&self, file: &TextFile) -> Result<PathBuf> {
        match file {
            TextFile::PrivateIgnore => Ok(self.shared_data.join("info/exclude")),
            TextFile::Project(path) => {
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
                let path = self.inside(folder)?.join(name);
                // Writing through a link could change something outside the project.
                let ordinary = path.symlink_metadata().map_or(true, |details| details.is_file());
                if ordinary
                    && !name.is_empty()
                    && !name.eq_ignore_ascii_case(".git")
                    && name != ".."
                {
                    Ok(path)
                } else {
                    Err(Error::new(ErrorKind::InvalidInput, "The app can't write to that file."))
                }
            }
        }
    }
}
