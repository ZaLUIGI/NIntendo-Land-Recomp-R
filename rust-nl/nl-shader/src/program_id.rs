//! The identity of a shader program: a hash of its stage, register block and
//! microcode that does not depend on where the game loaded it.

use sha2::{Digest, Sha256};

pub type ProgramId = [u8; 16];

// Packs are keyed by this encoding, so a change needs another version byte.
const TAG: &[u8] = b"NWIIU-GPU7-SHADER";
const SCHEME_VERSION: u8 = 1;

/// `regs` is the pointer-free start of the shader structure, big-endian as the
/// game stores it.
pub fn program_id(stage: u8, regs: &[u8], program: &[u8]) -> ProgramId {
    let mut hash = Sha256::new();
    hash.update(TAG);
    hash.update([SCHEME_VERSION, stage]);
    for part in [regs, program] {
        hash.update((part.len() as u32).to_le_bytes());
        hash.update(part);
    }
    let mut id = ProgramId::default();
    let length = id.len();
    id.copy_from_slice(&hash.finalize()[..length]);
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{STAGE_PIXEL, STAGE_VERTEX};

    fn bytes(length: usize, step: usize, first: usize) -> Vec<u8> {
        (0..length).map(|at| (at * step + first) as u8).collect()
    }

    fn id(stage: u8, regs: usize, program: usize) -> ProgramId {
        program_id(stage, &bytes(regs, 5, 1), &bytes(program, 7, 3))
    }

    #[test]
    fn empty_programs_keep_their_ids() {
        assert_eq!(
            id(STAGE_VERTEX, 0, 0),
            [
                0xea, 0x72, 0xce, 0x4a, 0x16, 0x49, 0x45, 0x9f, 0x4c, 0x18, 0x61, 0x6c, 0x18, 0x3c,
                0xa1, 0xe1
            ]
        );
        assert_eq!(
            id(STAGE_PIXEL, 0, 0),
            [
                0x2a, 0x97, 0x0c, 0xff, 0x2a, 0x0b, 0x73, 0x65, 0x81, 0x79, 0xba, 0x74, 0x19, 0xcb,
                0xfc, 0x35
            ]
        );
        assert_eq!(
            id(STAGE_VERTEX, 0xD0, 0),
            [
                0x82, 0x9e, 0x5b, 0x1c, 0xf8, 0x95, 0xea, 0xda, 0x52, 0xb0, 0x65, 0x00, 0x43, 0xbf,
                0x4c, 0x95
            ]
        );
    }

    #[test]
    fn programs_of_both_stages_keep_their_ids() {
        assert_eq!(
            id(STAGE_VERTEX, 0xD0, 48),
            [
                0xba, 0x04, 0x8f, 0x11, 0x60, 0xdc, 0x61, 0xa9, 0x79, 0x7e, 0x4e, 0x81, 0x83, 0xad,
                0xb4, 0xd7
            ]
        );
        assert_eq!(
            id(STAGE_PIXEL, 0xA4, 48),
            [
                0xcf, 0x0e, 0x32, 0x5b, 0xac, 0x05, 0xf8, 0x55, 0xe8, 0xc5, 0x16, 0x92, 0xb3, 0x5f,
                0xa8, 0x09
            ]
        );
    }
}
