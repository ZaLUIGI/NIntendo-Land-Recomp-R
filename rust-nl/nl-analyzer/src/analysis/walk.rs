//! Follows the control flow of one function.

use std::collections::{BTreeSet, VecDeque};
use std::ops::Bound;

use nl_recompiler::Instruction;

use super::{
    Analysis, DiscoveryReason, DynamicTransfer, Function, Program, Roots, TransferKind, Unresolved,
    UnresolvedCategory, blocks, is_branch_to_ctr, is_branch_to_lr, is_conditional,
    is_direct_branch, jump_table,
};
use crate::rpx::Section;

const BOUNDARY_BRANCH: &str = "direct branch target outside root-owned interval";

/// How many instructions back a jump table's setup is looked for.
const HISTORY: usize = 33;

struct Walk<'a, 'b> {
    program: &'b Program<'a>,
    roots: &'b mut Roots,
    analysis: &'b mut Analysis,
    function: Function,
    section_index: usize,
    /// The next root of the same section, or the section's end.
    end: u64,
    /// Block starts still to read.
    blocks: BTreeSet<u32>,
    decoded: BTreeSet<u32>,
    history: VecDeque<u32>,
}

/// What follows an instruction on the straight path.
#[derive(PartialEq)]
enum Flow {
    Next,
    Stop,
}

impl Walk<'_, '_> {
    fn owns(&self, address: u32) -> bool {
        address >= self.function.start
            && u64::from(address) < self.end
            && self
                .program
                .code_at(address)
                .is_some_and(|(index, ..)| index == self.section_index)
    }

    fn add_root(&mut self, address: u32, reason: DiscoveryReason) -> bool {
        self.roots.add(self.program, self.analysis, address, reason)
    }

    fn unresolved(&mut self, address: u32, category: UnresolvedCategory, reason: &'static str) {
        self.analysis.unresolved.push(Unresolved {
            address,
            category,
            reason,
        });
    }

    fn transfer(&mut self, address: u32, kind: TransferKind) {
        let transfer = DynamicTransfer { address, kind };
        self.function.dynamic_transfers.push(transfer);
    }

    fn direct_branch(&mut self, instruction: Instruction, address: u32) -> Flow {
        let (target, relocated) = self.program.branch_target(instruction, address);
        let boundary = UnresolvedCategory::FunctionBoundary;
        if instruction.record() {
            if self.add_root(target, DiscoveryReason::DirectCall) || relocated {
                self.function.callees.insert(target);
            } else {
                self.unresolved(address, boundary, BOUNDARY_BRANCH);
            }
            return Flow::Next;
        }
        let fallthrough = address.wrapping_add(4);
        if instruction.opcode() == 16 && is_conditional(instruction) && self.owns(fallthrough) {
            self.blocks.insert(fallthrough);
        }
        if self.owns(target) {
            self.blocks.insert(target);
        } else if self.roots.reasons.contains_key(&target)
            || relocated
            // A branch target is an entry point even outside this function,
            // like the register save helpers entered at many offsets.
            || self.add_root(target, DiscoveryReason::DirectBranch)
        {
            self.function.callees.insert(target);
        } else {
            self.unresolved(address, boundary, BOUNDARY_BRANCH);
        }
        Flow::Stop
    }

    /// Takes a run of branches right after a `bctr` as its inline table, which
    /// nothing else points at. Returns whether there was one.
    fn branch_table(&mut self, mut entry: u32) -> bool {
        let mut found = false;
        while let Some((.., candidate)) = self.program.code_at(entry) {
            if candidate.opcode() != 18 || candidate.record() {
                break;
            }
            self.add_root(entry, DiscoveryReason::BranchTable);
            self.function.jump_table_targets.insert(entry);
            entry = entry.wrapping_add(4);
            found = true;
        }
        found
    }

    fn data_table(&mut self, address: u32) {
        let indirect = UnresolvedCategory::IndirectBranch;
        let Some(base) = jump_table::table_base(&self.history) else {
            return self.unresolved(address, indirect, "jump table base not recovered");
        };
        let Some(entries) = jump_table::table_data(self.program.image, base) else {
            return self.unresolved(address, indirect, "jump table data out of bounds");
        };
        let table = jump_table::read_table(
            entries,
            |target| self.program.code_at(target).is_some(),
            |target| self.owns(target),
        );
        if !table.targets.is_empty() {
            self.transfer(address, TransferKind::JumpTable);
            self.function.jump_table_targets.extend(&table.targets);
            self.blocks.extend(&table.targets);
        }
        match table.end {
            jump_table::TableEnd::Complete => {}
            jump_table::TableEnd::Failed(reason) => self.unresolved(address, indirect, reason),
            jump_table::TableEnd::Boundary => self.unresolved(
                address,
                UnresolvedCategory::FunctionBoundary,
                "jump table target outside root-owned interval",
            ),
        }
    }

    fn step(&mut self, instruction: Instruction, address: u32) -> Flow {
        let fallthrough = address.wrapping_add(4);
        let link = instruction.record();
        if is_direct_branch(instruction) {
            return self.direct_branch(instruction, address);
        }
        if is_branch_to_lr(instruction) {
            let kind = if link {
                TransferKind::IndirectCall
            } else {
                TransferKind::Return
            };
            self.transfer(address, kind);
            if link || is_conditional(instruction) {
                return Flow::Next;
            }
            return Flow::Stop;
        }
        if is_branch_to_ctr(instruction) {
            if link {
                self.transfer(address, TransferKind::IndirectCall);
                return Flow::Next;
            }
            if is_conditional(instruction) && self.owns(fallthrough) {
                self.blocks.insert(fallthrough);
            }
            if !self.branch_table(fallthrough) {
                self.data_table(address);
            }
            return Flow::Stop;
        }
        Flow::Next
    }

    fn run(&mut self, section: &Section) {
        while let Some(mut address) = self.blocks.pop_first() {
            self.history.clear();
            while self.owns(address) && self.decoded.insert(address) {
                let Some(instruction) = super::instruction_in(section, address) else {
                    break;
                };
                if self.history.len() == HISTORY {
                    self.history.pop_front();
                }
                self.history.push_back(instruction.0);
                if self.step(instruction, address) == Flow::Stop {
                    break;
                }
                address = address.wrapping_add(4);
            }
        }
    }
}

/// Reads the function at `start`, which must be code, into the analysis.
pub(super) fn read_function(
    program: &Program,
    roots: &mut Roots,
    analysis: &mut Analysis,
    start: u32,
) {
    let Some((section_index, section, _)) = program.code_at(start) else {
        return;
    };
    let next_root = roots
        .reasons
        .range((Bound::Excluded(start), Bound::Unbounded))
        .map(|(&address, _)| address)
        .find(|&address| {
            program
                .code_at(address)
                .is_some_and(|(index, ..)| index == section_index)
        });
    let section_end = u64::from(section.address) + section.data.len() as u64;
    let mut walk = Walk {
        program,
        roots,
        analysis,
        function: Function {
            start,
            ..Function::default()
        },
        section_index,
        end: next_root.map_or(section_end, u64::from),
        blocks: BTreeSet::from([start]),
        decoded: BTreeSet::new(),
        history: VecDeque::with_capacity(HISTORY),
    };
    walk.run(section);

    let Walk {
        mut function,
        decoded,
        roots,
        analysis,
        ..
    } = walk;
    function.basic_blocks = blocks::split(program, section, &decoded, &function);
    function.discovery_reasons = roots.reasons.get(&start).cloned().unwrap_or_default();
    function.instruction_count = decoded.len() as u32;
    function.end = decoded.last().map_or(start, |last| last.wrapping_add(4));
    function.dynamic_transfers.sort_unstable();
    analysis.functions.insert(start, function);
}
