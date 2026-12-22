use std::fs;
use std::path::Path;

use branchboard_core::{Error, ErrorKind, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads saved settings. A damaged file is put aside, so that it can't block the app.
pub fn read_or_default<T: DeserializeOwned + Default>(file: &Path) -> Result<T> {
    let failed = |error: std::io::Error| {
        Error::new(ErrorKind::NotWritable, "The app's settings could not be read.")
            .with_detail(&error.to_string())
    };
    match fs::read(file) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(saved) => Ok(saved),
            Err(_) => {
                fs::rename(file, file.with_extension("damaged")).map_err(failed)?;
                Ok(T::default())
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(failed(error)),
    }
}

/// Replaces the file in one go, so that a crash can't leave half of it.
pub fn write(file: &Path, value: &impl Serialize) -> Result<()> {
    let write = || {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let partial = file.with_extension("partial");
        fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
        fs::rename(partial, file)
    };
    write().map_err(|error| {
        Error::new(ErrorKind::NotWritable, "The app's settings could not be saved.")
            .with_detail(&error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_reads_and_survives_damage() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("app/list.json");
        assert!(read_or_default::<Vec<u8>>(&file).unwrap().is_empty());
        write(&file, &[1, 2]).unwrap();
        assert_eq!(read_or_default::<Vec<u8>>(&file).unwrap(), [1, 2]);
        fs::write(&file, "{ not json").unwrap();
        assert!(read_or_default::<Vec<u8>>(&file).unwrap().is_empty());
        assert!(file.with_extension("damaged").exists());
    }
}
