use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::error::Error;

const CONTENT_MOUNT: &str = "/vol/content";
const STORAGE_MOUNT: &str = "/vol/storage_mlc01";
const STORAGE_DIRECTORY: &str = "storage_mlc01";

const FLAG_DIRECTORY: u32 = 0x8000_0000;
const FLAG_FILE: u32 = 0x0100_0000;
const FLAG_LINK: u32 = 0x0001_0000;

/// The host folders a title may reach: its own content, which is read-only,
/// and its saves with the storage all titles share beside them.
pub struct Roots {
    content: PathBuf,
    save: Option<PathBuf>,
}

pub struct Resolved {
    pub path: PathBuf,
    pub writable: bool,
}

#[derive(Clone, Default)]
pub struct Entry {
    pub name: String,
    pub flags: u32,
    pub mode: u32,
    pub size: u32,
}

impl Entry {
    fn new(name: String, metadata: &Metadata, link: bool, writable: bool) -> Self {
        let (kind, mode, size) = if metadata.is_dir() {
            (FLAG_DIRECTORY, if writable { 0o777 } else { 0o555 }, 0)
        } else {
            (
                FLAG_FILE,
                if writable { 0o666 } else { 0o444 },
                u32::try_from(metadata.len()).unwrap_or(u32::MAX),
            )
        };
        Self {
            name,
            flags: if link { kind | FLAG_LINK } else { kind },
            mode,
            size,
        }
    }
}

impl Roots {
    pub fn new(title: &Path, save: Option<&Path>) -> Self {
        Self {
            content: canonical_root(&title.join("content")),
            save: save.map(canonical_root),
        }
    }

    pub fn has_saves(&self) -> bool {
        self.save.is_some()
    }

    pub fn in_saves(&self, path: &Path) -> bool {
        self.save
            .as_ref()
            .is_some_and(|root| path.starts_with(root))
    }

    pub fn content(&self, path: &str, allow_missing: bool) -> Result<Resolved, Error> {
        if let Some(relative) = path_below(path, STORAGE_MOUNT) {
            return self.storage(relative, allow_missing);
        }
        let relative = path_below(path, CONTENT_MOUNT).ok_or(Error::InvalidPath)?;
        Ok(Resolved {
            path: resolve_under(&self.content, relative, allow_missing)?,
            writable: false,
        })
    }

    fn storage(&self, relative: &str, allow_missing: bool) -> Result<Resolved, Error> {
        let root = self
            .save
            .as_ref()
            .ok_or(Error::NotFound)?
            .join(STORAGE_DIRECTORY);
        if allow_missing {
            fs::create_dir_all(&root)?;
        }
        if !root.is_dir() {
            return Err(Error::NotFound);
        }
        let path = resolve_under(&root, relative, allow_missing)?;
        if let (true, Some(parent)) = (allow_missing, path.parent()) {
            // On a console the title that owns the folder has already made it.
            fs::create_dir_all(parent)?;
        }
        Ok(Resolved {
            path,
            writable: true,
        })
    }

    pub fn save(&self, slot: u8, path: &str, allow_missing: bool) -> Result<Resolved, Error> {
        let root = self.save_slot(slot)?;
        if !root.is_dir() {
            return Err(Error::NotFound);
        }
        Ok(Resolved {
            path: resolve_under(&root, path, allow_missing)?,
            writable: true,
        })
    }

    pub fn make_save_slot(&self, slot: u8) -> Result<(), Error> {
        fs::create_dir_all(self.save.as_ref().ok_or(Error::NotFound)?)?;
        fs::create_dir_all(self.save_slot(slot)?)?;
        Ok(())
    }

    fn save_slot(&self, slot: u8) -> Result<PathBuf, Error> {
        let root = self.save.as_ref().ok_or(Error::NotFound)?;
        let path = root.join(format!("slot-{slot}"));
        if path.is_symlink() {
            return Err(Error::InvalidPath);
        }
        Ok(path)
    }

    /// What a folder holds, by name. Links that lead out of the title's
    /// folders are left out.
    pub fn list(&self, folder: &Resolved) -> Result<Vec<Entry>, Error> {
        if !fs::metadata(&folder.path)?.is_dir() {
            return Err(Error::NotDirectory);
        }
        let mut entries = Vec::new();
        for item in fs::read_dir(&folder.path)? {
            let item = item?;
            let link = item.file_type()?.is_symlink();
            let metadata = if link {
                match self.linked_file(&item.path(), folder.writable) {
                    Some(metadata) => metadata,
                    None => continue,
                }
            } else {
                item.metadata()?
            };
            if metadata.is_dir() || metadata.is_file() {
                let name = item.file_name().to_string_lossy().into_owned();
                entries.push(Entry::new(name, &metadata, link, folder.writable));
            }
        }
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(entries)
    }

    fn linked_file(&self, path: &Path, writable: bool) -> Option<Metadata> {
        let target = fs::canonicalize(path).ok()?;
        let inside = if writable {
            self.in_saves(&target)
        } else {
            target.starts_with(&self.content)
        };
        let metadata = fs::metadata(target).ok()?;
        (inside && metadata.is_file()).then_some(metadata)
    }
}

pub fn stat(target: &Resolved) -> Result<Entry, Error> {
    let metadata = fs::metadata(&target.path)?;
    let link = target.path.is_symlink();
    Ok(Entry::new(String::new(), &metadata, link, target.writable))
}

/// What follows a mount point in a path, or nothing when the path lies
/// elsewhere.
pub fn path_below<'a>(path: &'a str, mount: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(mount)?;
    (rest.is_empty() || rest.starts_with('/')).then(|| rest.trim_start_matches('/'))
}

/// The absolute path with links followed, also when its end does not exist.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    for existing in path.ancestors() {
        match fs::canonicalize(existing) {
            Ok(found) => {
                let missing = path.strip_prefix(existing).unwrap_or(Path::new(""));
                return Ok(if missing.as_os_str().is_empty() {
                    found
                } else {
                    found.join(missing)
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(path)
}

fn canonical_root(path: &Path) -> PathBuf {
    canonical(path).unwrap_or_else(|_| path.to_path_buf())
}

fn is_drive_path(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

fn resolve_under(root: &Path, relative: &str, allow_missing: bool) -> Result<PathBuf, Error> {
    if relative.contains('\0') || relative.starts_with(['/', '\\']) || is_drive_path(relative) {
        return Err(Error::InvalidPath);
    }
    let mut resolved = root.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(name) => resolved = child(&resolved, &name.to_string_lossy()),
            _ => return Err(Error::InvalidPath),
        }
        if resolved.is_symlink() && fs::metadata(&resolved)?.is_dir() {
            return Err(Error::InvalidPath);
        }
    }
    let path = canonical(&resolved)?;
    if !path.starts_with(root) {
        return Err(Error::InvalidPath);
    }
    if !allow_missing && !path.try_exists()? {
        return Err(Error::NotFound);
    }
    Ok(path)
}

/// Titles do not always spell a name in the case the file has.
fn child(folder: &Path, name: &str) -> PathBuf {
    let exact = folder.join(name);
    if exact.exists() {
        return exact;
    }
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .find(|item| {
            item.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
        })
        .map_or(exact, |item| item.path())
}
