//! Writes the source file for a run of blocks: a function for each block, a
//! dispatcher that runs them until it meets an address that is not among them,
//! and a function that makes them known to the runtime.

use std::fmt::Write;

use crate::instruction::Instruction;
use crate::translate::translate;

pub struct Block<'a> {
    pub start: u32,
    pub instructions: &'a [u32],
    /// Branches that a loader may move, with their targets in this image.
    pub moved_branches: &'a [(u32, u32)],
    /// Addresses with the instructions that must be there for the block to run
    /// when another program loaded the code.
    pub checked_words: &'a [(u32, u32)],
    /// Whether the profile puts a function of the host in the block's place.
    pub hooked: bool,
}

impl Block<'_> {
    fn code(&self) -> Result<String, String> {
        let mut code = String::new();
        let mut address = self.start;
        for (index, &word) in self.instructions.iter().enumerate() {
            let last = index + 1 == self.instructions.len();
            let moved = self
                .moved_branches
                .iter()
                .find(|branch| branch.0 == address)
                .map(|branch| branch.1);
            let call = if !last && Instruction(word).is_branch() {
                Err("branch must end its block")
            } else {
                translate(word, address, moved)
            }
            .map_err(|reason| format!("instruction 0x{address:08X} (0x{word:08X}): {reason}"))?;
            code += &format!("    // 0x{address:08X}: 0x{word:08X}\n");
            code += &format!("    cpu.count();\n    {call}\n");
            address = address.wrapping_add(4);
        }
        Ok(code)
    }
}

/// The source of shard `index`, or the blocks that cannot be recompiled, one
/// per line.
pub fn shard(index: usize, blocks: &[Block]) -> Result<String, String> {
    let mut functions = String::new();
    let mut hooks = String::new();
    let mut cases = String::new();
    let mut entries = String::new();
    let mut refusals = String::new();
    let mut range = (u32::MAX, 0);
    for block in blocks {
        let start = block.start;
        match block.code() {
            // Naming the address again lets the compiler work out the next one.
            Ok(code) => {
                functions += &format!(
                    "\nfn block_{start:08x}(cpu: &mut Cpu, memory: &mut FlatMemory) {{\n    cpu.pc = 0x{start:08X};\n{code}}}\n"
                );
            }
            Err(reason) => {
                writeln!(refusals, "  0x{start:08X}: {reason}").unwrap();
                continue;
            }
        }
        let count = block.instructions.len();
        entries += &format!("        (0x{start:08X}, {count}),\n");
        range = (range.0.min(start), range.1.max(start + 4 * count as u32));
        cases += &case(block);
        if block.hooked {
            hooks += &format!(
                "\nstatic HOOK_{start:08X}: Hook = \
                 Hook::new(0x{start:08X}, || Hook::find(0x{start:08X}));\n"
            );
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    let (first, end) = range;
    Ok(format!(
        "// Few blocks use both parameters.
#![allow(unused_variables)]

use nl_ppc::*;
{hooks}{functions}
#[unsafe(no_mangle)]
extern \"C-unwind\" fn dispatch_recompiled_blocks_{index:04}(cpu: &mut Cpu, memory: &mut Memory) {{
    let flat = &mut memory.flat(cpu);
    let original = cpu.runs_original(0x{first:08X}, 0x{end:08X});
    loop {{
        match cpu.pc {{
{cases}            _ => return,
        }}
    }}
}}

#[unsafe(no_mangle)]
extern \"C-unwind\" fn register_recompiled_blocks_{index:04}(executor: &mut Executor) {{
    for (address, count) in [
{entries}    ] {{
        executor.register(address, count, dispatch_recompiled_blocks_{index:04});
    }}
}}
"
    ))
}

fn case(block: &Block) -> String {
    let (start, count) = (block.start, block.instructions.len());
    let words: Vec<_> = block
        .checked_words
        .iter()
        .map(|(address, word)| format!("(0x{address:08X}, 0x{word:08X})"))
        .collect();
    let words = words.join(", ");
    let run = if block.hooked {
        format!(
            "{{
                if !HOOK_{start:08X}.run(cpu, memory) {{
                    block_{start:08x}(cpu, flat);
                }}
            }}"
        )
    } else {
        format!("block_{start:08x}(cpu, flat),")
    };
    format!(
        "            0x{start:08X} if cpu.has_time({count}) && (original || cpu.may_run(flat, 0x{start:08X}, {count}, &[{words}])) => {run}\n"
    )
}
