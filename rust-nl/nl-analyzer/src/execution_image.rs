//! The program as the console's loader leaves it in guest memory.

use std::collections::{BTreeMap, BTreeSet};

use nl_machine::{Context, MemoryState, NlFault, NlPermissions};
use nl_recompiler::Instruction;

use crate::error::{Error, Result};
use crate::rpx::{
    Relocation, RelocationKind, RpxImage, SHF_ALLOC, SHF_EXEC, SHF_WRITE, SHT_NOBITS, SHT_PROGBITS,
    SHT_RPL_IMPORTS, Section,
};

const STACK_TOP: u32 = 0x5000_0000;
const PAGE_SIZE: u32 = 0x1000;
/// Room left after the last import for data a handler maps beside its import.
const IMPORT_TAIL_ROOM: u32 = 0x100;
/// The room below the stack's top that the first frame takes.
const FIRST_FRAME: u32 = 0x20;
const NO_RESERVATION: u32 = 0xFFFF_FFFF;
/// The console starts every thread in the non-IEEE float mode.
const START_FPSCR: u32 = 4;
const SYMBOL_OBJECT: u8 = 1;
const SYMBOL_FUNCTION: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportTarget {
    pub module: Vec<u8>,
    pub symbol: Vec<u8>,
}

pub struct ExecutionImage {
    pub memory: MemoryState,
    pub entry_point: u32,
    pub stack_base: u32,
    pub stack_top: u32,
    pub sda_base: u32,
    pub sda2_base: u32,
    /// Where the branch at an address really goes.
    pub branch_overrides: BTreeMap<u32, u32>,
    /// The addresses that the host answers.
    pub imports: BTreeMap<u32, ImportTarget>,
}

impl ExecutionImage {
    /// Gives a processor the values the program starts with.
    pub fn initialize_cpu(&self, context: &mut Context) {
        // SAFETY: all zeros is a valid processor state, with no executor.
        *context = unsafe { std::mem::zeroed() };
        let cpu = &mut context.cpu;
        cpu.gpr[1] = self.stack_top.wrapping_sub(FIRST_FRAME);
        cpu.gpr[2] = self.sda2_base;
        cpu.gpr[13] = self.sda_base;
        cpu.pc = self.entry_point;
        cpu.reservation_address = NO_RESERVATION;
        cpu.fpscr = START_FPSCR;
        context.running = true;
    }
}

fn fault(fault: NlFault) -> Error {
    // SAFETY: a fault's reason is zero-terminated and never freed.
    let reason = unsafe { std::ffi::CStr::from_ptr(fault.reason) };
    Error::Image(reason.to_str().unwrap_or("guest memory fault"))
}

fn is_mapped_section(section: &Section) -> bool {
    section.flags & SHF_ALLOC != 0
        && section.decompressed_size != 0
        && matches!(section.kind, SHT_PROGBITS | SHT_NOBITS | SHT_RPL_IMPORTS)
}

fn map(
    memory: &mut MemoryState,
    address: u32,
    size: u32,
    permissions: NlPermissions,
    initial: &[u8],
) -> Result<()> {
    memory
        .map(address, size, permissions, initial)
        .map_err(|error| Error::Image(error.message.to_str().unwrap_or("guest memory error")))
}

fn map_section(memory: &mut MemoryState, section: &Section) -> Result<()> {
    let permissions = NlPermissions {
        readable: true,
        writable: section.kind == SHT_RPL_IMPORTS || section.flags & SHF_WRITE != 0,
        executable: section.flags & SHF_EXEC != 0,
    };
    let mut initial: &[u8] = &[];
    if section.kind == SHT_PROGBITS {
        if section.data.len() != section.decompressed_size as usize {
            return Err(Error::Image("PROGBITS initial data size mismatch"));
        }
        initial = &section.data;
    }
    let size = section.decompressed_size;
    map(memory, section.address, size, permissions, initial)
}

impl ExecutionImage {
    fn relocate(&mut self, rpx: &RpxImage) -> Result<()> {
        let mut sources = BTreeSet::new();
        for relocation in &rpx.relocations {
            let section = rpx
                .sections
                .get(relocation.source_section_index as usize)
                .ok_or(Error::Image("invalid relocation source section"))?;
            if !is_mapped_section(section) {
                return Err(Error::Image("ineligible relocation source section"));
            }
            let inside = relocation
                .source_address
                .checked_sub(section.address)
                .zip(
                    section
                        .decompressed_size
                        .checked_sub(relocation.kind.width()),
                )
                .is_some_and(|(offset, last)| offset <= last);
            if !inside {
                let message = "relocation source outside declared source section";
                return Err(Error::Image(message));
            }
            if !sources.insert(relocation.source_address) {
                return Err(Error::Image("duplicate relocation source"));
            }
            self.apply(relocation)?;
        }
        Ok(())
    }

    fn apply(&mut self, relocation: &Relocation) -> Result<()> {
        let source = relocation.source_address;
        let target = relocation
            .target_address
            .ok_or(Error::Image("relocation target is absent"))?;
        let patch16 = |half: u32| self.memory.patch16(source, half as u16).map_err(fault);
        match relocation.kind {
            RelocationKind::Addr32 => self.memory.patch32(source, target).map_err(fault),
            RelocationKind::Addr16Lo => patch16(target),
            RelocationKind::Addr16Hi => patch16(target >> 16),
            // The high half that a signed low half adds up to the target with.
            RelocationKind::Addr16Ha => patch16(((u64::from(target) + 0x8000) >> 16) as u32),
            RelocationKind::Rel24 => {
                if !source.is_multiple_of(4) {
                    return Err(Error::Image("REL24 source must be aligned"));
                }
                if !target.is_multiple_of(4) {
                    return Err(Error::Image("REL24 target must be aligned"));
                }
                let word = self.memory.fetch32(source).map_err(fault)?;
                if Instruction(word).opcode() != 18 {
                    return Err(Error::Image("REL24 source must be a direct branch"));
                }
                if self.branch_overrides.insert(source, target).is_some() {
                    return Err(Error::Image("duplicate branch override"));
                }
                Ok(())
            }
        }
    }

    fn add_import(&mut self, address: u32, module: &[u8], symbol: &[u8]) -> Result<()> {
        let target = ImportTarget {
            module: module.to_vec(),
            symbol: symbol.to_vec(),
        };
        if self.imports.insert(address, target).is_some() {
            return Err(Error::Image("duplicate import address"));
        }
        Ok(())
    }

    fn bind_imports(&mut self, rpx: &RpxImage) -> Result<()> {
        let symbol = |index: u32| {
            rpx.symbols
                .get(index as usize)
                .ok_or(Error::Image("invalid import symbol index"))
        };
        for module in &rpx.imports {
            for &index in &module.function_symbols {
                let symbol = symbol(index)?;
                if symbol.elf_type() == SYMBOL_FUNCTION {
                    self.add_import(symbol.value, &module.name, &symbol.name)?;
                }
            }
            for &index in &module.data_symbols {
                let symbol = symbol(index)?;
                if symbol.elf_type() == SYMBOL_OBJECT {
                    // A data import's slot points at itself, so that a call
                    // through it reaches the host.
                    self.memory
                        .patch32(symbol.value, symbol.value)
                        .map_err(fault)?;
                    self.add_import(symbol.value, &module.name, &symbol.name)?;
                }
            }
        }
        Ok(())
    }

    /// The slot a thread's entry function returns into, which must be there
    /// whatever the program imports.
    fn ensure_exit_thread(&mut self) -> Result<()> {
        let exit = |target: &ImportTarget| {
            target.module == b"coreinit" && target.symbol == b"OSExitThread"
        };
        if self.imports.values().any(exit) {
            return Ok(());
        }
        let highest = self.imports.last_key_value().map_or(0, |(&at, _)| at);
        let first = (u64::from(highest) + u64::from(IMPORT_TAIL_ROOM))
            .next_multiple_of(u64::from(PAGE_SIZE));
        let free = (first..1 << 32)
            .step_by(PAGE_SIZE as usize)
            .filter_map(|address| u32::try_from(address).ok())
            .find(|address| {
                self.memory.read32(*address, 0).is_err()
                    && !self.imports.contains_key(address)
                    && !self.branch_overrides.contains_key(address)
            })
            .ok_or(Error::Image("no free address for the OSExitThread slot"))?;
        self.add_import(free, b"coreinit", b"OSExitThread")
    }
}

pub fn make_execution_image(rpx: &RpxImage) -> Result<ExecutionImage> {
    let file_info = rpx
        .file_info
        .as_ref()
        .ok_or(Error::Image("RPX file-info is required"))?;
    let stack_size = file_info.core_stack_size;
    if stack_size == 0 || !stack_size.is_multiple_of(PAGE_SIZE) || stack_size > STACK_TOP {
        return Err(Error::Image("invalid core stack size"));
    }
    let mut image = ExecutionImage {
        memory: MemoryState::default(),
        entry_point: rpx.entry_point,
        stack_base: STACK_TOP - stack_size,
        stack_top: STACK_TOP,
        sda_base: file_info.sda_base,
        sda2_base: file_info.sda2_base,
        branch_overrides: BTreeMap::new(),
        imports: BTreeMap::new(),
    };
    for section in rpx.sections.iter().filter(|s| is_mapped_section(s)) {
        map_section(&mut image.memory, section)?;
    }
    let stack = NlPermissions {
        readable: true,
        writable: true,
        executable: false,
    };
    map(&mut image.memory, image.stack_base, stack_size, stack, &[])?;
    image.relocate(rpx)?;
    image.bind_imports(rpx)?;
    image.ensure_exit_thread()?;
    Ok(image)
}
