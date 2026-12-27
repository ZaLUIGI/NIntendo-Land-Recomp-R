//! Finds the functions of a program: from the entry point and the relocated
//! addresses, following branches until nothing new turns up.

mod blocks;
mod jump_table;
mod walk;

use std::collections::{BTreeMap, BTreeSet};

use nl_recompiler::Instruction;

use crate::rpx::{RelocationKind, RpxImage, Section};

/// Why an address starts a function. The order is that of the names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiscoveryReason {
    BranchTable,
    DirectBranch,
    DirectCall,
    EntryPoint,
    Relocation,
}

impl DiscoveryReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::BranchTable => "branch_table",
            Self::DirectBranch => "direct_branch",
            Self::DirectCall => "direct_call",
            Self::EntryPoint => "entry_point",
            Self::Relocation => "relocation",
        }
    }
}

/// A branch through a register. The order is that of the names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransferKind {
    IndirectCall,
    JumpTable,
    Return,
}

impl TransferKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::IndirectCall => "indirect_call",
            Self::JumpTable => "jump_table",
            Self::Return => "return",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnresolvedCategory {
    FunctionBoundary,
    IndirectBranch,
}

impl UnresolvedCategory {
    pub fn name(self) -> &'static str {
        match self {
            Self::FunctionBoundary => "function_boundary",
            Self::IndirectBranch => "indirect_branch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DynamicTransfer {
    pub address: u32,
    pub kind: TransferKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unresolved {
    pub address: u32,
    pub category: UnresolvedCategory,
    pub reason: &'static str,
}

/// Instructions from `start` up to `end` that run one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasicBlock {
    pub start: u32,
    pub end: u32,
    pub instruction_count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Function {
    pub start: u32,
    pub end: u32,
    pub instruction_count: u32,
    pub basic_blocks: Vec<BasicBlock>,
    pub callers: BTreeSet<u32>,
    pub callees: BTreeSet<u32>,
    pub jump_table_targets: BTreeSet<u32>,
    pub discovery_reasons: BTreeSet<DiscoveryReason>,
    pub dynamic_transfers: Vec<DynamicTransfer>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    pub functions: BTreeMap<u32, Function>,
    pub unresolved: Vec<Unresolved>,
}

/// The big-endian word at `offset`, if the data holds all of it.
fn word_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes))
}

/// The instruction at `address` of a section.
fn instruction_in(section: &Section, address: u32) -> Option<Instruction> {
    let offset = address.checked_sub(section.address)?;
    word_at(&section.data, offset as usize).map(Instruction)
}

fn is_branch_to_lr(instruction: Instruction) -> bool {
    instruction.opcode() == 19 && instruction.extended() == 16
}

fn is_branch_to_ctr(instruction: Instruction) -> bool {
    instruction.opcode() == 19 && instruction.extended() == 528
}

fn is_direct_branch(instruction: Instruction) -> bool {
    matches!(instruction.opcode(), 16 | 18)
}

/// Whether the branch options let execution fall through.
fn is_conditional(instruction: Instruction) -> bool {
    instruction.t() & 0x14 != 0x14
}

struct Program<'a> {
    image: &'a RpxImage,
    /// Where the relocated direct branches go.
    relocated_branches: BTreeMap<u32, u32>,
}

impl<'a> Program<'a> {
    fn new(image: &'a RpxImage) -> Self {
        let mut relocated_branches = BTreeMap::new();
        for relocation in &image.relocations {
            if relocation.kind == RelocationKind::Rel24
                && let Some(target) = relocation.target_address
            {
                relocated_branches
                    .entry(relocation.source_address)
                    .or_insert(target);
            }
        }
        Self {
            image,
            relocated_branches,
        }
    }

    /// The first code section with a whole instruction at `address`.
    fn code_at(&self, address: u32) -> Option<(usize, &'a Section, Instruction)> {
        if !address.is_multiple_of(4) {
            return None;
        }
        self.image
            .sections
            .iter()
            .enumerate()
            .filter(|(_, section)| section.is_code())
            .find_map(|(index, section)| {
                instruction_in(section, address).map(|word| (index, section, word))
            })
    }

    /// Where the direct branch at `address` goes, and whether a relocation
    /// says so.
    fn branch_target(&self, instruction: Instruction, address: u32) -> (u32, bool) {
        match self.relocated_branches.get(&address) {
            Some(&target) => (target, true),
            None => (instruction.branch_target(address).unwrap_or(0), false),
        }
    }
}

/// The addresses known to start a function, and what is left to read.
#[derive(Default)]
struct Roots {
    reasons: BTreeMap<u32, BTreeSet<DiscoveryReason>>,
    pending: BTreeSet<u32>,
}

impl Roots {
    /// Takes `address` as the start of a function, if it is code.
    fn add(
        &mut self,
        program: &Program,
        analysis: &mut Analysis,
        address: u32,
        reason: DiscoveryReason,
    ) -> bool {
        if program.code_at(address).is_none() {
            return false;
        }
        self.reasons.entry(address).or_default().insert(reason);
        match analysis.functions.get_mut(&address) {
            Some(function) => {
                function.discovery_reasons.insert(reason);
            }
            None => {
                self.pending.insert(address);
            }
        }
        true
    }
}

pub fn analyze(image: &RpxImage) -> Analysis {
    let program = Program::new(image);
    let mut analysis = Analysis::default();
    let mut roots = Roots::default();

    let entry = DiscoveryReason::EntryPoint;
    roots.add(&program, &mut analysis, image.entry_point, entry);
    for relocation in &image.relocations {
        if let Some(target) = relocation.target_address {
            let reason = DiscoveryReason::Relocation;
            roots.add(&program, &mut analysis, target, reason);
        }
    }

    // A root found late shortens the function before it, so read everything
    // again until a pass finds no new one.
    loop {
        let known = roots.reasons.len();
        analysis = Analysis::default();
        roots.pending = roots.reasons.keys().copied().collect();
        while let Some(start) = roots.pending.pop_first() {
            if !analysis.functions.contains_key(&start) {
                walk::read_function(&program, &mut roots, &mut analysis, start);
            }
        }
        if roots.reasons.len() == known {
            break;
        }
    }

    let calls: Vec<(u32, u32)> = analysis
        .functions
        .iter()
        .flat_map(|(&caller, function)| function.callees.iter().map(move |&to| (caller, to)))
        .collect();
    for (caller, callee) in calls {
        if let Some(function) = analysis.functions.get_mut(&callee) {
            function.callers.insert(caller);
        }
    }
    analysis.unresolved.sort_unstable();
    analysis
}
