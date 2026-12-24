//! Mii files on disk. `.ffsd` (Wii U) and `.cfsd` (3DS) hold the same 96
//! bytes.

use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::store_data::{Error, StoreData};

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    Data(Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Data(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads one Mii and rejects it unless the game would accept it.
pub fn load(path: &Path) -> Result<StoreData, LoadError> {
    let data = fs::read(path).map_err(LoadError::Io)?;
    let mii = StoreData::from_bytes(&data).map_err(LoadError::Data)?;
    mii.validate().map_err(LoadError::Data)?;
    Ok(mii)
}

pub fn save(path: &Path, mii: &StoreData) -> io::Result<()> {
    fs::write(path, mii.as_bytes())
}

/// Every `.ffsd` and `.cfsd` file directly inside `directory`, in name order.
/// A file that fails to load is reported next to its path, not skipped, so
/// the picker can say why it is missing.
pub fn load_directory(
    directory: &Path,
) -> io::Result<Vec<(PathBuf, Result<StoreData, LoadError>)>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_file() && is_mii_file(&path) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|path| {
            let loaded = load(&path);
            (path, loaded)
        })
        .collect())
}

fn is_mii_file(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("ffsd") || extension.eq_ignore_ascii_case("cfsd")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random_mii;

    fn scratch_directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("nl-mii-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn a_saved_mii_loads_back_unchanged() {
        let directory = scratch_directory("roundtrip");
        let path = directory.join("guest.ffsd");
        let mii = random_mii(7, "Guest").unwrap();
        save(&path, &mii).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), 96);
        assert_eq!(load(&path).unwrap(), mii);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_folder_lists_mii_files_in_name_order() {
        let directory = scratch_directory("folder");
        save(&directory.join("b.CFSD"), &random_mii(1, "Bea").unwrap()).unwrap();
        save(&directory.join("a.ffsd"), &random_mii(2, "Abe").unwrap()).unwrap();
        fs::write(directory.join("c.ffsd"), [0u8; 12]).unwrap();
        fs::write(directory.join("notes.txt"), "not a Mii").unwrap();
        fs::create_dir(directory.join("d.ffsd")).unwrap();

        let listed = load_directory(&directory).unwrap();
        let names: Vec<_> = listed
            .iter()
            .map(|(path, _)| path.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, ["a.ffsd", "b.CFSD", "c.ffsd"]);
        assert_eq!(listed[0].1.as_ref().unwrap().name(), "Abe");
        assert_eq!(listed[1].1.as_ref().unwrap().name(), "Bea");
        assert!(matches!(listed[2].1, Err(LoadError::Data(Error::Size(12)))));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_mii_the_game_would_refuse_does_not_load() {
        let directory = scratch_directory("invalid");
        let path = directory.join("special.ffsd");
        let mut mii = StoreData::new("Special").unwrap();
        mii.set_create_id([0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        save(&path, &mii).unwrap();
        assert!(matches!(load(&path), Err(LoadError::Data(Error::CreateId))));
        fs::remove_dir_all(directory).unwrap();
    }
}
