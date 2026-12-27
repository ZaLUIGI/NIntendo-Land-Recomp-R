//! Cuts a function's instructions into basic blocks.

use std::collections::BTreeSet;

use super::{
    BasicBlock, Function, Program, instruction_in, is_branch_to_ctr, is_branch_to_lr,
    is_conditional, is_direct_branch,
};
use crate::rpx::Section;

/// The addresses where a block has to start.
fn boundaries(
    program: &Program,
    section: &Section,
    decoded: &BTreeSet<u32>,
    function: &Function,
) -> BTreeSet<u32> {
    let mut starts = BTreeSet::from([function.start]);
    let mut previous: Option<u32> = None;
    for &address in decoded {
        if previous.is_some_and(|previous| address != previous.wrapping_add(4)) {
            starts.insert(address);
        }
        previous = Some(address);
        let Some(instruction) = instruction_in(section, address) else {
            continue;
        };
        let fallthrough = address.wrapping_add(4);
        let falls_through = if is_direct_branch(instruction) {
            let (target, _) = program.branch_target(instruction, address);
            if decoded.contains(&target) {
                starts.insert(target);
            }
            instruction.record() || (instruction.opcode() == 16 && is_conditional(instruction))
        } else {
            (is_branch_to_lr(instruction) || is_branch_to_ctr(instruction))
                && (instruction.record() || is_conditional(instruction))
        };
        if falls_through && decoded.contains(&fallthrough) {
            starts.insert(fallthrough);
        }
    }
    starts.extend(
        function
            .jump_table_targets
            .iter()
            .filter(|target| decoded.contains(target)),
    );
    starts
}

pub(super) fn split(
    program: &Program,
    section: &Section,
    decoded: &BTreeSet<u32>,
    function: &Function,
) -> Vec<BasicBlock> {
    let starts = boundaries(program, section, decoded, function);
    let mut blocks = Vec::new();
    let mut open: Option<BasicBlock> = None;
    for &address in decoded {
        if let Some(block) = open.take_if(|b| b.end != address || starts.contains(&address)) {
            blocks.push(block);
        }
        let block = open.get_or_insert(BasicBlock {
            start: address,
            end: address,
            instruction_count: 0,
        });
        block.end = address.wrapping_add(4);
        block.instruction_count += 1;
        if instruction_in(section, address).is_some_and(|word| word.is_branch()) {
            blocks.extend(open.take());
        }
    }
    blocks.extend(open);
    blocks
}
