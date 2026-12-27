//! Writes recompiled game code as Rust. The project generator hands over the
//! blocks that the analyzer found, one shard at a time.

mod instruction;
mod shard;
#[cfg(test)]
mod tests;
mod translate;

use std::slice;

use nl_guest::NlText;

pub use instruction::Instruction;
use shard::Block;

/// An address and the word or the address that belongs to it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlCodeWord {
    pub address: u32,
    pub value: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlBlock {
    pub instructions: *const u32,
    pub instruction_count: usize,
    /// Branches that a loader may move, with their targets in this image.
    pub moved_branches: *const NlCodeWord,
    pub moved_branch_count: usize,
    /// Instructions that must be there for the block to run when another
    /// program loaded the code.
    pub checked_words: *const NlCodeWord,
    pub checked_word_count: usize,
    pub start: u32,
    /// Whether the profile puts a function of the host in the block's place.
    pub hooked: bool,
}

/// The source of a shard, or the reasons why there is none.
pub struct NlShard(Result<String, String>);

/// # Safety
/// `items` must point to `count` items that outlive the result, or `count`
/// must be 0.
unsafe fn list<'a, T>(items: *const T, count: usize) -> &'a [T] {
    if count == 0 {
        return &[];
    }
    // SAFETY: the caller vouches for the pointer and the count.
    unsafe { slice::from_raw_parts(items, count) }
}

/// Free the result with `nl_shard_free`.
///
/// # Safety
/// `blocks` must point to `count` blocks, whose lists must match their counts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shard_new(
    index: usize,
    blocks: *const NlBlock,
    count: usize,
) -> *mut NlShard {
    let pairs = |words: &[NlCodeWord]| -> Vec<_> {
        words
            .iter()
            .map(|word| (word.address, word.value))
            .collect()
    };
    // SAFETY: the caller vouches for the blocks.
    let blocks = unsafe { list(blocks, count) };
    let words: Vec<_> = blocks
        .iter()
        .map(|block| {
            // SAFETY: the caller vouches for the lists of each block.
            let (moved, checked) = unsafe {
                (
                    list(block.moved_branches, block.moved_branch_count),
                    list(block.checked_words, block.checked_word_count),
                )
            };
            (pairs(moved), pairs(checked))
        })
        .collect();
    let blocks: Vec<_> = blocks
        .iter()
        .zip(&words)
        .map(|(block, (moved_branches, checked_words))| Block {
            start: block.start,
            // SAFETY: the caller vouches for the lists of each block.
            instructions: unsafe { list(block.instructions, block.instruction_count) },
            moved_branches,
            checked_words,
            hooked: block.hooked,
        })
        .collect();
    Box::into_raw(Box::new(NlShard(shard::shard(index, &blocks))))
}

/// # Safety
/// `shard` must come from `nl_shard_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shard_failed(shard: *const NlShard) -> bool {
    // SAFETY: the caller vouches for the shard.
    unsafe { &*shard }.0.is_err()
}

/// The source, or one line for each block that cannot be recompiled. Valid
/// until the shard is freed.
///
/// # Safety
/// `shard` must come from `nl_shard_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shard_text(shard: *const NlShard) -> NlText {
    // SAFETY: the caller vouches for the shard.
    let (Ok(text) | Err(text)) = &unsafe { &*shard }.0;
    text.as_str().into()
}

/// # Safety
/// `shard` must come from `nl_shard_new` and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_shard_free(shard: *mut NlShard) {
    // SAFETY: the caller gives the shard back.
    drop(unsafe { Box::from_raw(shard) });
}
