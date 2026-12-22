//! Looking at the files in a working folder, without ever leaving it.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;

use crate::{Error, ErrorKind, Repository, Result};

const MAX_TEXT: u64 = 1024 * 1024;
const MAX_IMAGE: u64 = 10 * 1024 * 1024;
const MAX_FOUND: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    /// From the top of the project, with `/` between the parts.
    pub path: String,
    pub kind: EntryKind,
    pub size: u64,
    /// Seconds since 1970, if the system knows.
    pub modified: Option<u64>,
    /// Hidden from Git by an ignore rule.
    pub ignored: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Folder,
    File,
    /// Listed, but never followed: it may lead outside the project.
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FilePreview {
    Text {
        text: String,
    },
    /// A `data:` address.
    Image {
        source: String,
    },
    TooLarge {
        size: u64,
    },
    Binary {
        size: u64,
    },
}

impl Repository {
    /// The contents of a folder. An empty path means the top of the project.
    pub fn list_folder(&self, path: &str) -> Result<Vec<Entry>> {
        let folder = self.inside(path)?;
        let ignored = self.ignored_in(path)?;
        let mut entries = Vec::new();
        for item in fs::read_dir(&folder).map_err(unreadable)? {
            let item = item.map_err(unreadable)?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            // Describes a link itself, not what it leads to.
            let details = item.metadata().map_err(unreadable)?;
            let path = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            };
            entries.push(Entry {
                kind: if details.is_symlink() {
                    EntryKind::Link
                } else if details.is_dir() {
                    EntryKind::Folder
                } else {
                    EntryKind::File
                },
                size: details.len(),
                modified: details
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|time| time.as_secs()),
                ignored: ignored.contains(&path),
                name,
                path,
            });
        }
        entries.sort_by_cached_key(|e| (e.kind != EntryKind::Folder, e.name.to_lowercase()));
        Ok(entries)
    }

    pub fn preview_file(&self, path: &str) -> Result<FilePreview> {
        let file = self.inside(path)?;
        let size = fs::metadata(&file).map_err(unreadable)?.len();
        let image = file.extension().and_then(|extension| {
            Some(match extension.to_str()?.to_lowercase().as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "svg" => "image/svg+xml",
                "ico" => "image/x-icon",
                "bmp" => "image/bmp",
                _ => return None,
            })
        });
        if size > if image.is_some() { MAX_IMAGE } else { MAX_TEXT } {
            return Ok(FilePreview::TooLarge { size });
        }
        let bytes = self.read_inside(path, MAX_IMAGE)?;
        Ok(match image {
            Some(kind) => FilePreview::Image {
                source: format!("data:{kind};base64,{}", STANDARD.encode(bytes)),
            },
            None if is_binary(&bytes) => FilePreview::Binary { size },
            None => FilePreview::Text {
                text: String::from_utf8_lossy(&bytes).into_owned(),
            },
        })
    }

    /// Files whose path contains `text`, leaving out ignored ones.
    pub fn find_files(&self, text: &str) -> Result<Vec<String>> {
        let wanted = text.to_lowercase();
        let list = self.ask(&[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])?;
        let mut found: Vec<String> = list
            .split_terminator('\0')
            .filter(|path| path.to_lowercase().contains(&wanted))
            .map(Into::into)
            .collect();
        // Matches in the file name itself are most likely what was meant.
        found.sort_by_cached_key(|path| {
            let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
            (!name.contains(&wanted), path.len(), path.clone())
        });
        found.dedup();
        found.truncate(MAX_FOUND);
        Ok(found)
    }

    fn ignored_in(&self, path: &str) -> Result<HashSet<String>> {
        let folder = if path.is_empty() {
            ".".to_owned()
        } else {
            format!("{path}/")
        };
        let list = self.ask(&[
            "--literal-pathspecs",
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
            "--",
            &folder,
        ])?;
        let ignored: HashSet<String> = list
            .split_terminator('\0')
            .map(|item| item.trim_end_matches('/').into())
            .collect();
        // Inside an ignored folder, Git only names the folder itself.
        if !path.is_empty() && ignored.contains(path) {
            let folder = self.inside(path)?;
            return fs::read_dir(folder)
                .map_err(unreadable)?
                .map(|item| {
                    let item = item.map_err(unreadable)?;
                    Ok(format!("{path}/{}", item.file_name().to_string_lossy()))
                })
                .collect();
        }
        Ok(ignored)
    }

    pub(crate) fn read_inside(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        File::open(self.inside(path)?)
            .and_then(|file| file.take(limit).read_to_end(&mut bytes))
            .map_err(unreadable)?;
        Ok(bytes)
    }

    /// Deletes one file. A link is removed itself, and never what it leads to.
    pub(crate) fn delete_inside(&self, path: &str) -> Result<()> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = self.inside(folder)?;
        if name.is_empty() || name == "." || name == ".." || name.eq_ignore_ascii_case(".git") {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "That is outside this project.",
            ));
        }
        fs::remove_file(folder.join(name)).map_err(crate::error::unwritable)
    }

    /// The real location of something in this working folder. Refuses anything outside
    /// it, including by way of a link, and Git's own data.
    pub(crate) fn inside(&self, path: &str) -> Result<PathBuf> {
        let refused = || Error::new(ErrorKind::InvalidInput, "That is outside this project.");
        let relative = Path::new(path);
        let ordinary = relative.components().all(|part| match part {
            Component::Normal(name) => !name.eq_ignore_ascii_case(".git"),
            _ => false,
        });
        if !ordinary {
            return Err(refused());
        }
        let top = self.folder.canonicalize().map_err(unreadable)?;
        let real = top.join(relative).canonicalize().map_err(unreadable)?;
        if real.starts_with(&top) && !real.starts_with(top.join(".git")) {
            Ok(real)
        } else {
            Err(refused())
        }
    }
}

/// The same test that Git uses.
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&byte| byte == 0)
}

fn unreadable(error: std::io::Error) -> Error {
    Error::new(
        ErrorKind::FolderUnavailable,
        "This could not be read. It may have been moved or deleted.",
    )
    .with_detail(&error.to_string())
}
