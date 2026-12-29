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

    fn end(&self) -> u32 {
        self.start + 4 * self.instructions.len() as u32
    }

    /// Where the last instruction may lead, as far as its bits tell.
    fn next_starts(&self) -> [Option<u32>; 2] {
        let address = self.end().wrapping_sub(4);
        let last = self.instructions.last().copied().unwrap_or(0);
        let moved = self
            .moved_branches
            .iter()
            .find(|branch| branch.0 == address);
        let target = match moved {
            Some(&(_, target)) => Some(target),
            None => Instruction(last).branch_target(address),
        };
        [target, Some(self.end())]
    }
}

/// The source of shard `index`, or the blocks that cannot be recompiled, one
/// per line.
pub fn shard(index: usize, blocks: &[Block]) -> Result<String, String> {
    let mut functions = String::new();
    let mut hooks = String::new();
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
    let body = dispatcher(blocks);
    Ok(format!(
        "// Few blocks use both parameters.
#![allow(unused_variables)]

use nl_ppc::*;
{hooks}{functions}
#[unsafe(no_mangle)]
extern \"C-unwind\" fn dispatch_recompiled_blocks_{index:04}(cpu: &mut Cpu, memory: &mut Memory) {{
    let flat = &mut memory.flat(cpu);
    let original = cpu.runs_original(0x{first:08X}, 0x{end:08X});
    'table: loop {{
{body}    }}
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

/// The blocks in the order of their addresses, each in a label that ends where
/// its code begins. A block jumps right to a later one that it names, a call
/// comes back behind itself, and a return leaves. All other ways go through
/// the table at the top.
fn dispatcher(blocks: &[Block]) -> String {
    let mut blocks: Vec<_> = blocks.iter().collect();
    blocks.sort_by_key(|block| block.start);
    let mut body = String::new();
    for block in blocks.iter().rev() {
        writeln!(body, "'b{:08x}: {{", block.start).unwrap();
    }
    body += "match cpu.pc {\n";
    for block in &blocks {
        let start = block.start;
        writeln!(body, "    0x{start:08X} => break 'b{start:08x},").unwrap();
    }
    body += "    _ => return,\n}\n";
    for (index, block) in blocks.iter().enumerate() {
        body += "}\n";
        body += &case(block, &blocks[index + 1..]);
    }
    body
}

fn case(block: &Block, later: &[&Block]) -> String {
    let (start, count) = (block.start, block.instructions.len());
    let words: Vec<_> = block
        .checked_words
        .iter()
        .map(|(address, word)| format!("(0x{address:08X}, 0x{word:08X})"))
        .collect();
    let words = words.join(", ");
    let check = format!(
        "if !(cpu.has_time({count}) && (original || cpu.may_run(flat, 0x{start:08X}, {count}, &[{words}]))) {{
    return;
}}
"
    );
    if block.hooked {
        return format!(
            "{check}if !HOOK_{start:08X}.run(cpu, memory) {{
    block_{start:08x}(cpu, flat);
}}
continue 'table;
"
        );
    }
    let last = Instruction(block.instructions.last().copied().unwrap_or(0));
    if last.is_call() {
        let after = block.end();
        let come_back = if later.iter().any(|block| block.start == after) {
            format!("break 'b{after:08x};")
        } else {
            String::new()
        };
        return format!(
            "{check}block_{start:08x}(cpu, flat);
if cpu.call(memory, 0x{after:08X}) {{
    {come_back}
}}
return;
"
        );
    }
    // The caller goes on behind its call.
    let leave = if last.is_return() {
        "return;"
    } else {
        "continue 'table;"
    };
    let nexts = block.next_starts();
    let run = if nexts.contains(&Some(start)) {
        format!(
            "loop {{
{check}block_{start:08x}(cpu, flat);
if cpu.pc != 0x{start:08X} {{
    break;
}}
}}
"
        )
    } else {
        format!("{check}block_{start:08x}(cpu, flat);\n")
    };
    let jumps: String = nexts
        .into_iter()
        .flatten()
        .filter(|next| later.iter().any(|block| block.start == *next))
        .map(|next| format!("if cpu.pc == 0x{next:08X} {{\n    break 'b{next:08x};\n}}\n"))
        .collect();
    format!("{run}{jumps}{leave}\n")
}
