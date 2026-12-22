//! The person's own labels for working folders, such as "Claude". Kept by the app and
//! never written into a project.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use branchboard_core::{Error, ErrorKind, Result};

const LONGEST: usize = 40;

pub type LabelMap = BTreeMap<PathBuf, String>;

pub struct Labels {
    file: PathBuf,
    labels: Mutex<LabelMap>,
}

impl Labels {
    /// A missing or damaged file only means that labels have to be chosen again.
    pub fn open(file: PathBuf) -> Self {
        let labels = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self { file, labels: Mutex::new(labels.unwrap_or_default()) }
    }

    pub fn list(&self) -> LabelMap {
        self.labels.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// An empty label removes it.
    pub fn set(&self, folder: PathBuf, label: &str) -> Result<()> {
        let mut labels = self.labels.lock().unwrap_or_else(PoisonError::into_inner);
        let label: String = label.trim().chars().take(LONGEST).collect();
        if label.is_empty() {
            labels.remove(&folder);
        } else {
            labels.insert(folder, label);
        }
        let write = || {
            if let Some(folder) = self.file.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(&self.file, serde_json::to_vec_pretty(&*labels)?)
        };
        write().map_err(|error| {
            Error::new(ErrorKind::NotWritable, "The label could not be saved.")
                .with_detail(&error.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_and_removes_labels() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("app/labels.json");
        Labels::open(file.clone()).set("/work/a".into(), " Claude ").unwrap();
        let labels = Labels::open(file);
        assert_eq!(labels.list()[&PathBuf::from("/work/a")], "Claude");
        labels.set("/work/a".into(), "").unwrap();
        assert!(labels.list().is_empty());
    }
}
