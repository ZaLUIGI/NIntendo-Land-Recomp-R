use std::ops::Range;

use crate::bytes::{be16, be32, tag_at};

const BIG_ENDIAN_MARK: u16 = 0xFEFF;
const NODE_SIZE: usize = 16;
const HAS_NAME: u32 = 0x0100_0000;
const NAME_OFFSET: u32 = 0x00FF_FFFF;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SarcEntry {
    /// Empty when the archive gives none.
    pub name: Vec<u8>,
    /// Where the file lies in the archive's bytes.
    pub range: Range<usize>,
}

/// The files of a big-endian SARC. A node whose range leaves the archive is
/// left out, so that it does not cost the others.
pub fn sarc_entries(data: &[u8]) -> Option<Vec<SarcEntry>> {
    let half = |offset| be16(data, offset).unwrap_or(0);
    let word = |offset| be32(data, offset).unwrap_or(0);
    if !tag_at(data, 0, b"SARC") || half(6) != BIG_ENDIAN_MARK {
        return None;
    }
    let file_table = usize::from(half(4));
    let data_offset = be32(data, 12)? as usize;
    if data_offset > data.len() || !tag_at(data, file_table, b"SFAT") {
        return None;
    }
    let node_count = usize::from(half(file_table + 6));
    let nodes = file_table + usize::from(half(file_table + 4));
    let name_table = nodes + node_count * NODE_SIZE;
    if name_table > data.len() || !tag_at(data, name_table, b"SFNT") {
        return None;
    }
    let names = name_table + usize::from(half(name_table + 4));
    if names > data.len() {
        return None;
    }
    let entry = |index| {
        let node = nodes + index * NODE_SIZE;
        let attributes = word(node + 4);
        let (start, end) = (word(node + 8), word(node + 12));
        let length = end.checked_sub(start)? as usize;
        let begin = data_offset + start as usize;
        if begin > data.len() || length > data.len() - begin {
            return None;
        }
        let at = names + (attributes & NAME_OFFSET) as usize * 4;
        let name = data
            .get(at..)
            .filter(|_| attributes & HAS_NAME != 0)
            .and_then(|rest| rest.split(|&byte| byte == 0).next());
        Some(SarcEntry {
            name: name.unwrap_or_default().to_vec(),
            range: begin..begin + length,
        })
    };
    Some((0..node_count).filter_map(entry).collect())
}
