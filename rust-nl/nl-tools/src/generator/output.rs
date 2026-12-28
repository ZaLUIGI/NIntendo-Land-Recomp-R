//! Puts the files in place all at once, so that a failure leaves the folder as
//! it was.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf, is_separator};

use super::Message;

pub fn check_names_a_directory(directory: &OsStr) -> Result<(), Message> {
    let bytes = directory.as_encoded_bytes();
    let ends_in_separator = bytes.last().is_none_or(|&b| is_separator(char::from(b)));
    let drive_alone = cfg!(windows) && bytes.len() == 2 && bytes[1] == b':';
    if ends_in_separator || drive_alone {
        return Err(b"output directory must name a directory".to_vec());
    }
    Ok(())
}

fn failed(operation: &str, error: &io::Error, paths: &[&Path]) -> Message {
    let text = error.to_string();
    let reason = text.split(" (os error").next().unwrap_or(&text);
    let mut message = format!("{operation}: {reason}");
    for (index, path) in paths.iter().enumerate() {
        let separator = if index == 0 { ": " } else { ", " };
        message += &format!("{separator}\"{}\"", path.display());
    }
    message.into_bytes()
}

/// The first of `directory` + `suffix` + a number that does not exist.
fn free_sibling(directory: &OsStr, suffix: &str) -> PathBuf {
    let mut index = 0u32;
    loop {
        let mut name = OsString::from(directory);
        name.push(format!("{suffix}{index}"));
        let path = PathBuf::from(name);
        if !path.exists() {
            return path;
        }
        index += 1;
    }
}

fn write_file(path: &Path, contents: &[u8]) -> Result<(), Message> {
    let message = |what: &str| format!("{what}: {}", path.display()).into_bytes();
    let mut file = fs::File::create(path).map_err(|_| message("cannot create generated file"))?;
    file.write_all(contents)
        .map_err(|_| message("cannot write generated file"))
}

/// Removes a file, a link or a folder with all it holds.
fn remove(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn rename(from: &Path, to: &Path) -> Result<(), Message> {
    fs::rename(from, to).map_err(|error| failed("rename", &error, &[from, to]))
}

fn move_into_place(temporary: &Path, directory: &OsStr) -> Result<(), Message> {
    let output = Path::new(directory);
    if !output.exists() {
        return rename(temporary, output);
    }
    let backup = free_sibling(directory, ".nwiiu-backup-");
    rename(output, &backup)?;
    if let Err(message) = rename(temporary, output) {
        rename(&backup, output)?;
        return Err(message);
    }
    // The project is in place; a backup that stays behind harms nothing.
    let _ = remove(&backup);
    Ok(())
}

pub fn replace_with(directory: &OsStr, files: &[(String, Vec<u8>)]) -> Result<(), Message> {
    let parent = Path::new(directory)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| failed("create_directories", &error, &[parent]))?;
    let temporary = free_sibling(directory, ".nwiiu-tmp-");
    fs::create_dir(&temporary)
        .map_err(|error| failed("create_directory", &error, &[&temporary]))?;
    let placed = files
        .iter()
        .try_for_each(|(name, contents)| write_file(&temporary.join(name), contents))
        .and_then(|()| move_into_place(&temporary, directory));
    if placed.is_err() {
        let _ = remove(&temporary);
    }
    placed
}
