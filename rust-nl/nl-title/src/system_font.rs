//! The font of the player's own system, for titles that ask for the console's.

use std::path::{Path, PathBuf};

/// From the closest to the console's font to the most common.
const FONTS: [&str; 2] = ["segoeui.ttf", "arial.ttf"];

/// A title that gets no font can draw no letter with it, and Nintendo's
/// library then reads through a null pointer.
pub fn find() -> Option<PathBuf> {
    let system = std::env::var_os("SystemRoot")?;
    find_in(&Path::new(&system).join("Fonts"))
}

fn find_in(folder: &Path) -> Option<PathBuf> {
    FONTS
        .iter()
        .map(|name| folder.join(name))
        .find(|font| font.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_font_that_is_there_is_taken() {
        let folder = std::env::temp_dir().join(format!("nl-title-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(find_in(&folder), None);
        std::fs::write(folder.join("arial.ttf"), b"font").unwrap();
        assert_eq!(find_in(&folder), Some(folder.join("arial.ttf")));
        std::fs::write(folder.join("segoeui.ttf"), b"font").unwrap();
        assert_eq!(find_in(&folder), Some(folder.join("segoeui.ttf")));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
