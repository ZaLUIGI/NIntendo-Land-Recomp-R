//! Numbers and tags in data that may end anywhere.

fn word(data: &[u8], offset: usize) -> Option<[u8; 4]> {
    data.get(offset..)?.first_chunk().copied()
}

pub fn be32(data: &[u8], offset: usize) -> Option<u32> {
    word(data, offset).map(u32::from_be_bytes)
}

pub fn le32(data: &[u8], offset: usize) -> Option<u32> {
    word(data, offset).map(u32::from_le_bytes)
}

pub fn be16(data: &[u8], offset: usize) -> Option<u16> {
    let half = data.get(offset..)?.first_chunk().copied();
    half.map(u16::from_be_bytes)
}

pub fn tag_at(data: &[u8], offset: usize, tag: &[u8; 4]) -> bool {
    word(data, offset) == Some(*tag)
}
