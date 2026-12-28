//! The console's file and save calls, on folders of the host.

mod error;
mod files;
mod host;
#[cfg(test)]
mod tests;

use std::path::Path;

use files::Files;
use host::Roots;
use nl_guest::{Library, NlLibrary, NlText};

/// Opens a title's folder. `save` is null for a title without saves.
///
/// # Safety
/// Both texts must be null or readable for their length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_files_new(title: NlText, save: NlText) -> *mut NlLibrary {
    // SAFETY: the caller vouches for both texts, which are only used here.
    let (title, save) = unsafe { (title.as_str(), save.as_str()) };
    let roots = Roots::new(Path::new(title.unwrap_or_default()), save.map(Path::new));
    NlLibrary::export(vec![Box::new(Files::new(roots))])
}

/// The file and save calls of a title whose content is under `title`.
pub fn library(title: &Path, save: Option<&Path>) -> Box<dyn Library> {
    Box::new(Files::new(Roots::new(title, save)))
}
