//! Writes the project of a recompiled game: its code and program as Rust, a
//! loadable module in C++ and the CMake file that builds them.

mod output;
mod sources;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;

use nl_analyzer::{
    Analysis, BasicBlock, ExecutionImage, GameConfig, RelocationKind, RpxImage,
    make_execution_image,
};
use nl_recompiler::{Block, shard};

const BLOCKS_PER_SHARD: usize = 128;
const INSTRUCTION_SIZE: u32 = 4;

/// The names a profile can bind with `[hle_hooks]`; the runtime has a routine
/// for each.
pub const NATIVE_HOOKS: &[&str] = &[
    "Yaz0Decode",
    #[cfg(feature = "core-hooks")]
    "nl_frame_tick",
    #[cfg(feature = "core-hooks")]
    "nl_padscore_hook",
    #[cfg(feature = "core-hooks")]
    "nl_vpad_hook",
];

/// The text of an error, byte for byte: it may quote a profile or a path.
pub type Message = Vec<u8>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectSummary {
    pub block_count: usize,
    pub instruction_count: u64,
    pub shard_count: usize,
    pub files: Vec<String>,
}

struct TranslatedBlock {
    block: BasicBlock,
    instructions: Vec<u32>,
    /// Branches that a loader may move, with their targets in this image.
    moved_branches: Vec<(u32, u32)>,
    /// Instructions that an external host has to agree on before the block may
    /// run.
    checked_words: Vec<(u32, u32)>,
}

fn hex32(value: u32) -> String {
    format!("0x{value:08X}")
}

fn ordered_blocks(analysis: &Analysis) -> Vec<BasicBlock> {
    let functions = analysis.functions.values();
    let mut blocks: Vec<BasicBlock> = functions
        .flat_map(|function| function.basic_blocks.iter().copied())
        .collect();
    blocks.sort_by_key(|block| (block.start, block.end, block.instruction_count));
    blocks
}

fn fetch(image: &ExecutionImage, address: u32) -> Result<u32, String> {
    image.memory.fetch32(address).map_err(|fault| {
        // SAFETY: a fault's reason is zero-terminated and never freed.
        let reason = unsafe { std::ffi::CStr::from_ptr(fault.reason) };
        reason.to_string_lossy().into_owned()
    })
}

fn extract_instructions(
    rpx: &RpxImage,
    image: &ExecutionImage,
    block: &BasicBlock,
) -> Result<Vec<u32>, String> {
    if block.instruction_count == 0 {
        return Err("block has no instructions".into());
    }
    let size = u64::from(block.instruction_count) * u64::from(INSTRUCTION_SIZE);
    if u64::from(block.start) + size != u64::from(block.end) {
        return Err("block range does not match instruction count".into());
    }
    let section = rpx
        .section_containing(block.start)
        .filter(|section| section.is_code())
        .ok_or("block is outside executable code")?;
    if u64::from(block.start - section.address) + size > section.data.len() as u64 {
        return Err("block extends beyond executable section data".into());
    }
    (block.start..block.end)
        .step_by(INSTRUCTION_SIZE as usize)
        .map(|address| fetch(image, address))
        .collect()
}

/// The loader's relocations are applied already, so the code is right as long
/// as the host loaded the same image. A block with relocated words checks
/// those, any other its first instruction.
fn checked_words(
    relocations: &BTreeSet<u32>,
    image: &ExecutionImage,
    block: &BasicBlock,
    moved_branches: &[(u32, u32)],
) -> Result<Vec<(u32, u32)>, String> {
    let mut words: Vec<(u32, u32)> = Vec::new();
    for &source in relocations.range(block.start..block.end.max(block.start)) {
        let address = source & !(INSTRUCTION_SIZE - 1);
        if words.last().is_none_or(|last| last.0 != address) {
            words.push((address, fetch(image, address)?));
        }
    }
    let starts_moved = moved_branches
        .first()
        .is_some_and(|branch| branch.0 == block.start);
    if words.is_empty() && !starts_moved {
        words.push((block.start, fetch(image, block.start)?));
    }
    Ok(words)
}

fn translated_block(
    rpx: &RpxImage,
    image: &ExecutionImage,
    relocations: &BTreeSet<u32>,
    block: BasicBlock,
) -> Result<TranslatedBlock, String> {
    let instructions = extract_instructions(rpx, image, &block)?;
    let moved_branches: Vec<(u32, u32)> = image
        .branch_overrides
        .range(block.start..block.end)
        .map(|(&address, &target)| (address, target))
        .collect();
    let checked_words = checked_words(relocations, image, &block, &moved_branches)?;
    Ok(TranslatedBlock {
        block,
        instructions,
        moved_branches,
        checked_words,
    })
}

/// A hook is called on the way into a block, so it must sit on the first
/// instruction of one. An address outside the code is left alone: one profile
/// may serve several images.
fn hooks_on_block_starts(
    hooks: &BTreeMap<u32, Vec<u8>>,
    blocks: &[TranslatedBlock],
) -> Result<BTreeMap<u32, Vec<u8>>, Message> {
    let mut bound = BTreeMap::new();
    for (&address, name) in hooks {
        if !NATIVE_HOOKS.iter().any(|hook| hook.as_bytes() == name) {
            return Err([b"unknown HLE hook '".as_slice(), name, b"'"].concat());
        }
        let after = blocks.partition_point(|block| block.block.start <= address);
        let Some(found) = blocks[..after].last() else {
            continue;
        };
        if found.block.start == address {
            bound.insert(address, name.clone());
        } else if address < found.block.end {
            let text = format!(
                "HLE hook address {} is inside the block at {}",
                hex32(address),
                hex32(found.block.start)
            );
            return Err(text.into_bytes());
        }
    }
    Ok(bound)
}

fn shard_text(
    index: usize,
    blocks: &[TranslatedBlock],
    hooks: &BTreeMap<u32, Vec<u8>>,
) -> Result<String, String> {
    let list: Vec<Block> = blocks
        .iter()
        .map(|block| Block {
            start: block.block.start,
            instructions: &block.instructions,
            moved_branches: &block.moved_branches,
            checked_words: &block.checked_words,
            hooked: hooks.contains_key(&block.block.start),
        })
        .collect();
    shard(index, &list)
}

/// Writes the project into `directory`, which it replaces as a whole. The
/// profile names the targets and the title and says which build the runner
/// accepts; all of it is part of the sources, so the built program never reads
/// the profile.
pub fn generate_native_project(
    rpx: &RpxImage,
    analysis: &Analysis,
    directory: &OsStr,
    config: &GameConfig,
) -> Result<ProjectSummary, Message> {
    output::check_names_a_directory(directory)?;
    let image = make_execution_image(rpx).map_err(|error| error.message())?;
    let relocations: BTreeSet<u32> = rpx
        .relocations
        .iter()
        .filter(|relocation| relocation.kind != RelocationKind::Rel24)
        .map(|relocation| relocation.source_address)
        .collect();

    let mut translated = Vec::new();
    let mut diagnostics = String::new();
    let mut instruction_count = 0;
    for block in ordered_blocks(analysis) {
        match translated_block(rpx, &image, &relocations, block) {
            Ok(done) => {
                translated.push(done);
                instruction_count += u64::from(block.instruction_count);
            }
            Err(why) => diagnostics += &format!("  {}: {why}\n", hex32(block.start)),
        }
    }
    let hooks = hooks_on_block_starts(&config.hle_hooks, &translated)?;

    let shard_count = translated.len().div_ceil(BLOCKS_PER_SHARD);
    let mut files = Vec::with_capacity(shard_count + 5);
    for (index, blocks) in translated.chunks(BLOCKS_PER_SHARD).enumerate() {
        match shard_text(index, blocks, &hooks) {
            Ok(text) => files.push((sources::shard_name(index), text.into_bytes())),
            Err(reasons) => diagnostics += &reasons,
        }
    }
    if !diagnostics.is_empty() {
        return Err(format!("unsupported blocks:\n{diagnostics}").into_bytes());
    }
    let starts: Vec<u32> = translated.iter().map(|block| block.block.start).collect();
    let registry = sources::registry(&starts, BLOCKS_PER_SHARD, &hooks);
    let prefix = config.target_prefix();
    for (name, text) in [
        ("registry.cpp", registry),
        ("main.rs", sources::program(config)),
        ("registry.rs", sources::shard_list(shard_count)),
        ("module.cpp", sources::module(config)),
        (
            "program.cmake",
            sources::cmake(shard_count, &prefix).into_bytes(),
        ),
    ] {
        files.push((name.to_string(), text));
    }
    output::replace_with(directory, &files)?;

    Ok(ProjectSummary {
        block_count: translated.len(),
        instruction_count,
        shard_count,
        files: files.into_iter().map(|(name, _)| name).collect(),
    })
}
