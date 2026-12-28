//! What answers each import, and how one call of it is made.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use nl_guest::{Guest, Library, Memory};
use nl_gx2::{Replayed, Shared, call_display_list, is_gx2_gpu_command};
use nl_machine::Context;
use nl_ppc::Access;

use crate::calls::Action;
use crate::fault::{Failure, GuestFault};
use crate::title::{Core, new_context};

const GX2: &str = "gx2";
const DISPLAY_LIST_CALLS: [&str; 2] = ["GX2CallDisplayList", "GX2DirectCallDisplayList"];

#[derive(Clone, Copy)]
enum Work {
    /// The call `call` of the library at `library`.
    Library {
        library: usize,
        call: usize,
    },
    CallDisplayList,
}

fn traces_display_lists() -> bool {
    static TRACES: LazyLock<bool> = LazyLock::new(|| std::env::var_os("NWIIU_DL_TRACE").is_some());
    *TRACES
}

struct Handler {
    work: Work,
    /// Set for the graphics calls a display list may record.
    command: Option<u32>,
    symbol: String,
}

#[derive(Default)]
pub struct Handlers {
    libraries: Vec<RefCell<Box<dyn Library>>>,
    list: Vec<Handler>,
    names: BTreeMap<(String, String), usize>,
    /// The handler of each display list command, the first being command 1.
    commands: Vec<usize>,
}

impl Handlers {
    fn add(&mut self, module: &str, symbol: &str, work: Work, gx2: &Shared) -> Result<(), Failure> {
        let index = self.list.len();
        let recorded = module == GX2 && is_gx2_gpu_command(symbol);
        let command = recorded.then(|| {
            self.commands.push(index);
            gx2.borrow_mut().register_command(symbol)
        });
        let name = (module.to_owned(), symbol.to_owned());
        if self.names.insert(name, index).is_some() {
            return Err(Failure::Error(format!(
                "Cafe handler pair already registered: {module}::{symbol}"
            )));
        }
        self.list.push(Handler {
            work,
            command,
            symbol: symbol.to_owned(),
        });
        Ok(())
    }

    pub fn add_library(&mut self, library: Box<dyn Library>, gx2: &Shared) -> Result<(), Failure> {
        let place = self.libraries.len();
        for call in 0..library.len() {
            let name = library.name(call);
            let work = Work::Library {
                library: place,
                call,
            };
            self.add(name.module, name.symbol, work, gx2)?;
        }
        self.libraries.push(RefCell::new(library));
        Ok(())
    }

    pub fn add_display_list_calls(&mut self, gx2: &Shared) -> Result<(), Failure> {
        for symbol in DISPLAY_LIST_CALLS {
            self.add(GX2, symbol, Work::CallDisplayList, gx2)?;
        }
        Ok(())
    }

    /// The handler of an import, if it has one.
    pub fn find(&self, module: &[u8], symbol: &[u8]) -> Option<usize> {
        let text = |bytes| std::str::from_utf8(bytes).ok().map(str::to_owned);
        self.names.get(&(text(module)?, text(symbol)?)).copied()
    }
}

impl Core {
    /// Answers a call of an import, or records it in a display list.
    ///
    /// # Safety
    /// `cpu` must be the context of the running thread.
    pub unsafe fn call_handler(&self, index: usize, cpu: *mut Context) -> Result<Action, Failure> {
        let handler = &self.handlers.list[index];
        // SAFETY: the caller vouches for the context.
        unsafe {
            if let Some(command) = handler.command
                && self.record(command, cpu)?
            {
                return Ok(Action::Return);
            }
            self.run_handler(index, cpu)
        }
    }

    /// # Safety
    /// As for `call_handler`.
    unsafe fn record(&self, command: u32, cpu: *mut Context) -> Result<bool, Failure> {
        let core = self.scheduler().and_then(|scheduler| scheduler.core().ok());
        let core = core.unwrap_or(0) as usize;
        // SAFETY: the caller vouches for the context, which recording only
        // reads.
        let (cpu, pc) = unsafe { (&(*cpu).cpu, (*cpu).cpu.pc) };
        let registers = (&cpu.gpr, &cpu.fpr);
        // SAFETY: the call gets no context.
        let (recorded, _) = unsafe {
            self.with_console(std::ptr::null_mut(), pc, |mut caller| {
                let mut gx2 = self.gx2.borrow_mut();
                gx2.record(&mut caller, core, command, registers, (pc, cpu.lr))
            })
        }?;
        Ok(recorded)
    }

    /// # Safety
    /// As for `call_handler`.
    unsafe fn run_handler(&self, index: usize, cpu: *mut Context) -> Result<Action, Failure> {
        // SAFETY: the caller vouches for the context.
        unsafe {
            match self.handlers.list[index].work {
                Work::Library { library, call } => self.run_library(library, call, cpu),
                Work::CallDisplayList => self.run_display_list(cpu),
            }
        }
    }

    /// # Safety
    /// As for `call_handler`.
    unsafe fn run_library(
        &self,
        library: usize,
        call: usize,
        cpu: *mut Context,
    ) -> Result<Action, Failure> {
        // SAFETY: the registers are reached through the pointer alone, because
        // the scheduler's requests of the same call write them too.
        unsafe {
            let (pc, lr) = ((*cpu).cpu.pc, (*cpu).cpu.lr);
            let (_, action) = self.with_console(cpu, pc, |caller| {
                let (mut memory, mut console) = (caller, caller);
                let mut guest = Guest {
                    gpr: &mut (*cpu).cpu.gpr,
                    fpr: &mut (*cpu).cpu.fpr,
                    lr,
                    memory: &mut memory,
                    console: &mut console,
                };
                let mut library = self.handlers.libraries[library].borrow_mut();
                library.call(call, &mut guest)
            })?;
            Ok(action)
        }
    }

    /// Makes the calls of the display list at r3, r4 bytes long.
    ///
    /// # Safety
    /// As for `call_handler`.
    unsafe fn run_display_list(&self, cpu: *mut Context) -> Result<Action, Failure> {
        // SAFETY: the caller vouches for the context.
        let (address, size, pc) = unsafe { ((*cpu).cpu.gpr[3], (*cpu).cpu.gpr[4], (*cpu).cpu.pc) };
        self.memory()
            .validate_range(address, size, pc, Access::Read)?;
        if traces_display_lists() {
            eprintln!("DLCALL address={address:08X} size={size}");
        }
        // A command's own failure is kept here, past the console's.
        let mut failed = None;
        let mut run = |command: Replayed| match self.replay(&command, pc) {
            Ok(()) => true,
            Err(failure) => {
                failed = Some(failure);
                false
            }
        };
        // SAFETY: the call gets no context.
        let walked = unsafe {
            self.with_console(std::ptr::null_mut(), pc, |mut caller| {
                let memory: &mut dyn Memory = &mut caller;
                call_display_list(&self.gx2, memory, address, size, &mut run)
            })
        };
        match failed {
            Some(failure) => Err(failure),
            None => walked.map(|_| Action::Return),
        }
    }

    fn replay(&self, command: &Replayed, pc: u32) -> Result<(), Failure> {
        let index = self.handlers.commands[command.command as usize - 1];
        let mut context = new_context();
        let cpu = &mut context.cpu;
        cpu.pc = pc;
        cpu.gpr[1] = command.stack_pointer;
        cpu.gpr[3..11].copy_from_slice(command.gpr);
        for (register, &value) in cpu.fpr[1..9].iter_mut().zip(command.fpr) {
            register[0] = value;
        }
        // SAFETY: the context is this call's own.
        let action = unsafe { self.run_handler(index, &mut context) };
        match action {
            Ok(Action::Return) => Ok(()),
            Ok(_) => Err(Failure::Error(
                "GX2 display list command requested control transfer".to_owned(),
            )),
            Err(Failure::Fault(fault)) => {
                let symbol = &self.handlers.list[index].symbol;
                Err(Failure::Fault(GuestFault {
                    reason: format!("GX2 display list {symbol}: {}", fault.reason),
                    pc,
                    ..fault
                }))
            }
            Err(failure) => Err(failure),
        }
    }
}

#[cfg(test)]
mod tests;
