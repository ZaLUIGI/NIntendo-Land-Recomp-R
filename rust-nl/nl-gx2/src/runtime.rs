//! The graphics library's state, shared by the title's calls and the runtime.

use std::cell::{RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use nl_guest::{Console, Fault, Memory, NlHook};

use crate::bindings::StageBindings;
use crate::display_list::{CommandShape, DisplayLists, Replayed};
use crate::gpu_state::NlGx2State;
use crate::memory::refuse;
use crate::state;
use crate::trace;
use crate::written::Written;

const COMMAND_TOKEN_SIZE: u32 = 4;
const STACK_ARGUMENT_OFFSET: u32 = 8;

/// What the runtime is told about. The values match its own list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ClearColor = 0,
    Draw,
    CopyScanBuffer,
    SwapScanBuffers,
    ClearDepthStencil,
    CopySurface,
}

/// A listener in Rust, which may read the state while it is told.
pub trait Listener {
    fn event(&self, gx2: &Shared, memory: &dyn Memory, event: Event);
    /// Returns once everything the listener was told of is done.
    fn finish(&self) {}
    /// Writes `cycle` to `address` once everything told of so far is done.
    /// False leaves that to the caller.
    fn stamp(&self, _address: u32, _cycle: u64) -> bool {
        false
    }
}

/// Who is told about events. There is one at a time.
#[derive(Clone)]
pub enum Subscriber {
    Hook(NlHook),
    Listener(Rc<dyn Listener>),
}

#[derive(Default)]
pub struct Gx2 {
    pub state: NlGx2State,
    pub bindings: StageBindings,
    pub written: Written,
    pub lists: DisplayLists,
    /// Command `n` has the shape at `n - 1`.
    shapes: Vec<CommandShape>,
    pub contexts: HashMap<u32, NlGx2State>,
    pub invalidates: VecDeque<(u32, u32)>,
    /// Ranges invalidated by CPU writes that may affect RAM-backed textures.
    pub texture_invalidates: VecDeque<(u32, u32)>,
    /// Surface descriptors initialized via `GX2InitTextureRegs` for early decode.
    pub texture_inits: VecDeque<[u8; nl_surface::SURFACE_BYTES]>,
    pub events: Option<Subscriber>,
    /// The runtime holds colour, depth and scan buffers on the GPU, so their
    /// guest memory is left alone.
    pub gpu_surfaces: bool,
}

pub type Shared = Rc<RefCell<Gx2>>;

pub fn state_mut(shared: &Shared) -> RefMut<'_, NlGx2State> {
    RefMut::map(shared.borrow_mut(), |gx2| &mut gx2.state)
}

/// Tells the subscriber, which may read the state while it is told.
pub fn notify(
    shared: &Shared,
    memory: &dyn Memory,
    console: &mut dyn Console,
    event: Event,
) -> Result<(), Fault> {
    // Nothing stays borrowed while the listener runs.
    let subscriber = shared.borrow().events.clone();
    match subscriber {
        Some(Subscriber::Hook(hook)) => console.run_hook(hook, event as u32),
        Some(Subscriber::Listener(listener)) => {
            listener.event(shared, memory, event);
            Ok(())
        }
        None => Ok(()),
    }
}

impl Gx2 {
    pub fn listener(&self) -> Option<Rc<dyn Listener>> {
        match &self.events {
            Some(Subscriber::Listener(listener)) => Some(listener.clone()),
            _ => None,
        }
    }

    /// `range` is the first register, how many, and where their values are.
    pub fn set_uniforms(
        &mut self,
        memory: &mut dyn Memory,
        pixel: bool,
        range: (u32, u32, u32),
    ) -> Result<(), Fault> {
        let (first, count, data) = range;
        let state = &mut self.state;
        let (registers, valid) = if pixel {
            (
                &mut state.pixel_uniform_registers,
                &mut state.pixel_uniforms_valid,
            )
        } else {
            (
                &mut state.vertex_uniform_registers,
                &mut state.vertex_uniforms_valid,
            )
        };
        state::set_uniform_registers(memory, first, count, data, registers)?;
        *valid = true;
        self.written.stage(pixel).add_registers(first, count);
        Ok(())
    }

    /// `unit` must be one the console has.
    pub fn set_texture(
        &mut self,
        memory: &dyn Memory,
        pixel: bool,
        unit: usize,
        descriptor: u32,
    ) -> Result<(), Fault> {
        self.bindings.set_texture(memory, pixel, unit, descriptor)?;
        let addresses = if pixel {
            &mut self.state.pixel_texture_addresses
        } else {
            &mut self.state.vertex_texture_addresses
        };
        addresses[unit] = descriptor;
        self.written.stage(pixel).textures |= 1 << unit;
        Ok(())
    }

    /// `unit` must be one the console has.
    pub fn set_sampler(
        &mut self,
        memory: &dyn Memory,
        pixel: bool,
        unit: usize,
        descriptor: u32,
    ) -> Result<(), Fault> {
        self.bindings.set_sampler(memory, pixel, unit, descriptor)?;
        let addresses = if pixel {
            &mut self.state.pixel_sampler_addresses
        } else {
            &mut self.state.vertex_sampler_addresses
        };
        addresses[unit] = descriptor;
        self.written.stage(pixel).samplers |= 1 << unit;
        Ok(())
    }

    pub fn register_command(&mut self, symbol: &str) -> u32 {
        self.shapes.push(CommandShape::of(symbol));
        self.shapes.len() as u32
    }

    /// Adds the call to the list `core` is recording. Returns false if it
    /// records none, so that the call takes effect now.
    pub fn record(
        &mut self,
        memory: &mut dyn Memory,
        core: usize,
        command: u32,
        registers: (&[u32; 32], &[[u64; 2]; 32]),
        (pc, lr): (u32, u32),
    ) -> Result<bool, Fault> {
        let list = &mut self.state.display_lists[core];
        if !list.active {
            return Ok(false);
        }
        if list.size > list.capacity || list.capacity - list.size < COMMAND_TOKEN_SIZE {
            return Err(refuse(
                memory,
                "GX2 display list capacity exceeded",
                list.address.wrapping_add(list.size),
                nl_guest::NlAccess::Write,
            ));
        }
        let (gpr, fpr) = registers;
        let arguments: [u32; 8] = std::array::from_fn(|index| gpr[3 + index]);
        let floats: [u64; 8] = std::array::from_fn(|index| fpr[1 + index][0]);
        let shape = self.shapes[command as usize - 1];
        if shape.traced_uniforms {
            trace::recorded_uniforms(pc, lr, &arguments);
        }
        self.lists.record(
            memory,
            core,
            command,
            shape,
            arguments,
            floats,
            gpr[1].wrapping_add(STACK_ARGUMENT_OFFSET),
        )?;
        list.size += COMMAND_TOKEN_SIZE;
        Ok(true)
    }
}

/// Replays the lists at `address`. The game may join copied lists, so one call
/// can run several. A command may call a list itself, so nothing stays
/// borrowed while `run` has it.
pub fn call_display_list(
    shared: &Shared,
    memory: &mut dyn Memory,
    mut address: u32,
    mut size: u32,
    run: &mut dyn FnMut(Replayed) -> bool,
) -> Result<(), Fault> {
    while size != 0 {
        let part = shared.borrow_mut().lists.prepare(memory, address, size)?;
        let Some(part) = part else {
            break;
        };
        part.replay(memory, run)?;
        if part.finished_full_data() {
            shared.borrow_mut().lists.mark_data_written(part.id());
        }
        address = address.wrapping_add(part.len);
        size -= part.len;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use nl_guest::testing::Game;

    use super::*;

    #[derive(Default)]
    struct Told {
        event: Cell<Option<Event>>,
    }

    impl Listener for Told {
        fn event(&self, gx2: &Shared, _memory: &dyn Memory, event: Event) {
            assert!(gx2.try_borrow_mut().is_ok());
            self.event.set(Some(event));
        }
    }

    #[test]
    fn a_listener_is_told_with_nothing_borrowed() {
        let shared = Shared::default();
        let told = Rc::new(Told::default());
        shared.borrow_mut().events = Some(Subscriber::Listener(told.clone()));
        let mut game = Game::default();
        notify(&shared, &game.ram, &mut game.clock, Event::Draw).unwrap();
        assert_eq!(told.event.get(), Some(Event::Draw));
    }
}
