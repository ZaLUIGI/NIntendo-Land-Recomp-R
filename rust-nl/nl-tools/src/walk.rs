//! Looks for shaders in a folder of game files, through compression and
//! archives.

use std::fs;
use std::io;
use std::path::{MAIN_SEPARATOR, Path};

use crate::containers::{parse_gfd, parse_sharcfb, sarc_entries, yaz0_decompress};
use crate::shader::RawShader;

/// Damaged archives could nest without end.
const DEEPEST: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WalkStats {
    pub files: usize,
    pub containers: usize,
    pub shaders: usize,
    pub skipped: usize,
    pub errors: usize,
}

#[derive(Default)]
struct Walk {
    stats: WalkStats,
    shaders: Vec<RawShader>,
}

fn is_container(data: &[u8]) -> bool {
    data.starts_with(b"Gfx2") || data.starts_with(b"BAHS")
}

impl Walk {
    fn read(&mut self, data: &[u8], origin: &[u8], depth: usize) {
        if depth > DEEPEST || data.len() < 4 {
            return;
        }
        if data.starts_with(b"Yaz0") {
            match yaz0_decompress(data) {
                Some(plain) => self.read(&plain, &[origin, b"|yaz0"].concat(), depth + 1),
                None => self.stats.errors += 1,
            }
        } else if data.starts_with(b"SARC") {
            let Some(entries) = sarc_entries(data) else {
                self.stats.errors += 1;
                return;
            };
            for entry in entries {
                let inner = [origin, b"/", &entry.name].concat();
                self.read(&data[entry.range], &inner, depth + 1);
            }
        } else if data.starts_with(b"FRES") || data.starts_with(b"SPBD") {
            self.read_embedded(data, origin, depth);
        } else {
            let parsed = if data.starts_with(b"Gfx2") {
                parse_gfd(data, origin)
            } else {
                parse_sharcfb(data, origin)
            };
            let Some(shaders) = parsed else {
                self.stats.skipped += 1;
                return;
            };
            self.stats.containers += 1;
            self.stats.shaders += shaders.len();
            self.shaders.extend(shaders);
        }
    }

    /// Model and particle files carry whole containers, the particle ones at
    /// any byte offset.
    fn read_embedded(&mut self, data: &[u8], origin: &[u8], depth: usize) {
        let offsets: Vec<usize> = (4..data.len().saturating_sub(3))
            .filter(|&at| is_container(&data[at..]))
            .collect();
        if offsets.is_empty() {
            self.stats.skipped += 1;
        }
        let ends = offsets.iter().skip(1).copied().chain([data.len()]);
        for (&start, end) in offsets.iter().zip(ends) {
            let inner = RawShader::origin_at(origin, b'@', start);
            self.read(&data[start..end], &inner, depth + 1);
        }
    }

    /// Visits a folder's entries as they come, each subfolder at once. Links to
    /// folders are not followed.
    fn visit(&mut self, folder: &Path, prefix: &[u8]) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            let mut relative = prefix.to_vec();
            relative.extend_from_slice(entry.file_name().as_encoded_bytes());
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                relative.push(MAIN_SEPARATOR as u8);
                self.visit(&path, &relative)?;
            } else if fs::metadata(&path).is_ok_and(|kind| kind.is_file()) {
                self.stats.files += 1;
                match fs::read(&path) {
                    Ok(bytes) => self.read(&bytes, &relative, 0),
                    Err(_) => self.stats.errors += 1,
                }
            }
        }
        Ok(())
    }
}

/// The shaders under `root`. What cannot be read is counted, and a folder that
/// cannot be listed ends the walk.
pub fn walk_content(root: &Path) -> (WalkStats, Vec<RawShader>) {
    let mut walk = Walk::default();
    if walk.visit(root, b"").is_err() {
        walk.stats.errors += 1;
    }
    (walk.stats, walk.shaders)
}
