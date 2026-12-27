//! Tables of addresses in data that a `bctr` jumps through.

use std::collections::VecDeque;

use nl_recompiler::Instruction;

use super::word_at;
use crate::rpx::{RpxImage, SHF_ALLOC};

const MAX_ENTRIES: usize = 4096;
/// Fewer instructions cannot load an address, read the table and jump.
const SHORTEST_SETUP: usize = 5;

/// The `mtctr` of any register, and the bits that tell it apart.
const MTCTR: (u32, u32) = (0x7C09_03A6, 0xFC1F_FFFF);
/// The `lwzx` of any registers.
const LWZX: (u32, u32) = (0x7C00_002E, 0xFC00_07FF);
const ADDI: u32 = 14;
const ADDIS: u32 = 15;

fn matches(word: u32, (pattern, mask): (u32, u32)) -> bool {
    word & mask == pattern
}

/// The address of the table, from the instructions that end in the `bctr`:
/// backwards, `mtctr`, `lwzx`, `addi` and `lis` of one register.
pub(super) fn table_base(history: &VecDeque<u32>) -> Option<u32> {
    if history.len() < SHORTEST_SETUP {
        return None;
    }
    let mut before = history.iter().rev().skip(1).map(|&word| Instruction(word));
    let register = before.find(|word| matches(word.0, MTCTR))?.t();
    before.find(|word| matches(word.0, LWZX) && word.t() == register && word.a() == register)?;
    let low = before
        .find(|word| word.opcode() == ADDI && word.t() == register && word.a() == register)?
        .signed();
    let high =
        before.find(|word| word.opcode() == ADDIS && word.t() == register && word.a() == 0)?;
    Some((high.unsigned() << 16).wrapping_add(low as u32))
}

/// The bytes from `address` to the end of the data section that holds it.
pub(super) fn table_data(image: &RpxImage, address: u32) -> Option<&[u8]> {
    image
        .sections
        .iter()
        .filter(|s| s.flags & SHF_ALLOC != 0 && !s.is_executable())
        .find_map(|section| {
            let offset = address.checked_sub(section.address)? as usize;
            section.data.get(offset..).filter(|rest| !rest.is_empty())
        })
}

pub(super) enum TableEnd {
    Complete,
    /// The next entry belongs to another function.
    Boundary,
    Failed(&'static str),
}

pub(super) struct Table {
    pub targets: Vec<u32>,
    pub end: TableEnd,
}

/// Reads entries up to the first that is not code of this function.
pub(super) fn read_table(
    data: &[u8],
    is_code: impl Fn(u32) -> bool,
    owns: impl Fn(u32) -> bool,
) -> Table {
    let mut targets = Vec::new();
    let mut end = TableEnd::Failed("jump table entry limit reached");
    for entry in 0..MAX_ENTRIES {
        let Some(target) = word_at(data, entry * 4) else {
            end = TableEnd::Failed("jump table data out of bounds");
            break;
        };
        if !is_code(target) {
            end = if targets.is_empty() {
                TableEnd::Failed("jump table first entry is not an aligned executable address")
            } else {
                TableEnd::Complete
            };
            break;
        }
        if !owns(target) {
            end = TableEnd::Boundary;
            break;
        }
        targets.push(target);
    }
    Table { targets, end }
}
