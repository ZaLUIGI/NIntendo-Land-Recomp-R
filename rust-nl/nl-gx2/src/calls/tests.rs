//! Behaviour of the calls.

mod context;
mod display_lists;
mod draw;
mod samplers;
mod scan_out;
mod shaders;
mod state;
mod surfaces;
mod system;

use std::ffi::c_void;
use std::ops::Range;

use nl_guest::testing::{BASE, Game, Ram};
use nl_guest::{Fault, Guest, Library, Memory, NlAccess, NlHook};

use super::Gx2Calls;
use crate::display_list::Replayed;
use crate::gpu_state::NlGx2State;
use crate::runtime::{Shared, Subscriber, call_display_list};

const LIST: u32 = BASE + 0x1000;
const DATA: u32 = BASE + 0x4000;

const ARENA: u32 = 0x5000_0000;

/// The test memory and the start of the arena that replayed data goes to.
struct WithArena<'a> {
    game: &'a mut Ram,
    arena: Vec<u8>,
}

impl Memory for WithArena<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        let Some(start) = address.checked_sub(ARENA) else {
            return self.game.read(address, bytes);
        };
        bytes.copy_from_slice(&self.arena[start as usize..][..bytes.len()]);
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        let Some(start) = address.checked_sub(ARENA) else {
            return self.game.write(address, bytes);
        };
        self.arena[start as usize..][..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        if address >= ARENA {
            return Ok(());
        }
        self.game.check(address, length, access)
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.game.refuse(reason, address, access)
    }
}

/// What stopped a call: where, how many bytes, and why when it says.
#[derive(Debug, PartialEq)]
struct Refusal {
    address: u32,
    length: u32,
    access: NlAccess,
    reason: String,
}

/// Memory with parts that are missing or read-only, which keeps the first refusal.
struct Watched {
    ram: Ram,
    unmapped: Vec<Range<u32>>,
    read_only: Vec<Range<u32>>,
    refusal: std::cell::RefCell<Option<Refusal>>,
}

impl Default for Watched {
    fn default() -> Self {
        Self {
            ram: Ram(Vec::new()),
            unmapped: Vec::new(),
            read_only: Vec::new(),
            refusal: Default::default(),
        }
    }
}

impl Watched {
    fn note(&self, address: u32, length: u32, access: NlAccess, reason: &str) -> Fault {
        self.refusal.borrow_mut().get_or_insert(Refusal {
            address,
            length,
            access,
            reason: reason.to_owned(),
        });
        Fault
    }

    fn allow(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        let end = address.saturating_add(length);
        let hits = |range: &Range<u32>| address < range.end && range.start < end;
        let denied = self.unmapped.iter().any(hits)
            || access == NlAccess::Write && self.read_only.iter().any(hits)
            || self.ram.check(address, length, access).is_err();
        if denied {
            Err(self.note(address, length, access, ""))
        } else {
            Ok(())
        }
    }

    fn refusal(&self) -> Refusal {
        self.refusal.borrow_mut().take().expect("a refusal")
    }
}

impl Memory for Watched {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        self.allow(address, bytes.len() as u32, NlAccess::Read)?;
        self.ram.read(address, bytes)
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        self.allow(address, bytes.len() as u32, NlAccess::Write)?;
        self.ram.write(address, bytes)
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.allow(address, length, access)
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.note(address, 0, access, reason)
    }
}

fn invoke(calls: &mut Gx2Calls, mut guest: Guest, symbol: &str) -> Result<u32, Fault> {
    let index = (0..calls.len())
        .find(|&index| calls.name(index).symbol == symbol)
        .expect("the library has the call");
    calls.call(index, &mut guest)?;
    Ok(guest.gpr[3])
}

struct Title {
    game: Game,
    calls: Gx2Calls,
    /// The calls registered for display lists, in command order.
    symbols: Vec<&'static str>,
}

impl Title {
    fn new() -> Self {
        Self {
            game: Game::default(),
            calls: Gx2Calls(Shared::default()),
            symbols: Vec::new(),
        }
    }

    fn call(&mut self, symbol: &str, arguments: &[u32]) -> Result<u32, Fault> {
        self.game.call(&mut self.calls, symbol, arguments)
    }

    fn state<T>(&self, read: impl FnOnce(&NlGx2State) -> T) -> T {
        read(&self.calls.0.borrow().state)
    }

    fn listen(&self) {
        extern "C" fn unused(_: *mut c_void, _: u32) {}
        let hook = NlHook {
            context: std::ptr::null_mut(),
            run: unused,
        };
        self.calls.0.borrow_mut().events = Some(Subscriber::Hook(hook));
    }

    /// Grows the memory to reach `length` bytes past its start.
    fn grow(&mut self, length: usize) {
        self.game.ram.0.resize(length, 0);
    }

    fn set_words(&mut self, address: u32, words: &[u32]) {
        for (index, &word) in words.iter().enumerate() {
            self.game.set_word(address + index as u32 * 4, word);
        }
    }

    fn words<const N: usize>(&mut self, address: u32) -> [u32; N] {
        std::array::from_fn(|index| self.game.word(address + index as u32 * 4))
    }

    fn set_floats(&mut self, values: &[f32]) {
        for (register, &value) in self.game.fpr[1..].iter_mut().zip(values) {
            register[0] = f64::from(value).to_bits();
        }
    }

    /// Calls `symbol` with the memory behind `watched`.
    fn call_watched(
        &mut self,
        watched: &mut Watched,
        symbol: &str,
        arguments: &[u32],
    ) -> Result<u32, Fault> {
        let game = &mut self.game;
        game.gpr[3..3 + arguments.len()].copy_from_slice(arguments);
        std::mem::swap(&mut watched.ram, &mut game.ram);
        let guest = Guest {
            gpr: &mut game.gpr,
            fpr: &mut game.fpr,
            lr: game.lr,
            memory: watched,
            console: &mut game.clock,
        };
        let result = invoke(&mut self.calls, guest, symbol);
        std::mem::swap(&mut watched.ram, &mut game.ram);
        result
    }

    /// Binds `symbol` as a command that display lists can hold.
    fn register(&mut self, symbol: &'static str) -> u32 {
        self.symbols.push(symbol);
        self.calls.0.borrow_mut().register_command(symbol)
    }

    /// Calls the list at `address` and runs the commands it holds.
    fn replay(&mut self, address: u32, size: u32) -> (u32, Vec<u8>) {
        let mut data = (0, Vec::new());
        let mut memory = WithArena {
            game: &mut self.game.ram,
            arena: vec![0; 0x20_0000],
        };
        let mut commands = Vec::new();
        let mut collect = |replayed: Replayed| {
            commands.push((
                replayed.command,
                *replayed.gpr,
                *replayed.fpr,
                replayed.stack_pointer,
            ));
            true
        };
        call_display_list(&self.calls.0, &mut memory, address, size, &mut collect).unwrap();
        for (command, gpr, fpr, stack_pointer) in commands {
            let mut registers = [0; 32];
            let mut floats = [[0; 2]; 32];
            registers[1] = stack_pointer;
            registers[3..11].copy_from_slice(&gpr);
            for (register, value) in floats[1..9].iter_mut().zip(fpr) {
                register[0] = value;
            }
            let guest = Guest {
                gpr: &mut registers,
                fpr: &mut floats,
                lr: 0,
                memory: &mut memory,
                console: &mut self.game.clock,
            };
            let symbol = self.symbols[command as usize - 1];
            invoke(&mut self.calls, guest, symbol).unwrap();
            // The first argument or the fourth points at what the list copied.
            if let Some(&pointer) = [gpr[0], gpr[3]].iter().find(|&&word| word >= ARENA) {
                let start = (pointer - ARENA) as usize;
                data = (pointer, memory.arena[start..][..0x40].to_vec());
            }
        }
        data
    }

    fn record(&mut self, command: u32) -> bool {
        let game = &mut self.game;
        let mut gx2 = self.calls.0.borrow_mut();
        gx2.record(&mut game.ram, 0, command, (&game.gpr, &game.fpr), (0, 0))
            .unwrap()
    }
}

#[test]
fn init_applies_the_default_state() {
    let mut title = Title::new();
    title.call("GX2Init", &[0]).expect_err("no command buffer");
    assert!(!title.state(|state| state.initialized));
    title.game.set_word(DATA, 1);
    title.game.set_word(DATA + 4, BASE);
    title.game.set_word(DATA + 8, 2);
    title.game.set_word(DATA + 12, 0x2000);
    title.call("GX2Init", &[DATA]).unwrap();
    title.state(|state| {
        assert!(state.initialized && state.default_state_initialized);
        assert_eq!(state.flush_count, 1);
        assert_eq!(state.color_control.args, [0xCC, 0, 0, 1]);
    });
}

#[test]
fn vsync_sleeps_one_frame() {
    let mut title = Title::new();
    title.game.clock.ticks = 7;
    title.call("GX2WaitForVsync", &[]).unwrap();
    assert_eq!(title.game.clock.slept, [248_625_000 / 60]);
    assert_eq!(title.state(|state| state.last_vsync), 7);
}

#[test]
fn swap_counts_the_flip_and_tells_the_runtime() {
    let mut title = Title::new();
    title.listen();
    title.call("GX2SwapScanBuffers", &[]).unwrap();
    title
        .call("GX2GetSwapStatus", &[DATA, DATA + 4, 0, 0])
        .unwrap();
    assert_eq!((title.game.word(DATA), title.game.word(DATA + 4)), (1, 1));
    assert_eq!(title.game.clock.hooked, [3]);
}

#[test]
fn clearing_both_buffers_tells_the_runtime_twice() {
    let mut title = Title::new();
    title.listen();
    title.calls.0.borrow_mut().gpu_surfaces = true;
    title
        .call("GX2ClearBuffersEx", &[DATA, DATA + 0x100, 0x1FF, 3])
        .unwrap();
    assert_eq!(title.game.clock.hooked, [0, 4]);
    let clear = title.state(|state| state.last_depth_stencil_clear.args);
    assert_eq!(clear, [DATA + 0x100, 0, 0xFF, 3]);
}

#[test]
fn ninth_argument_comes_from_the_stack() {
    let mut title = Title::new();
    title.game.gpr[1] = DATA;
    title.game.set_word(DATA + 8, 42);
    title
        .call("GX2SetPolygonControl", &[1, 2, 3, 4, 5, 6, 7, 8])
        .unwrap();
    let control = title.state(|state| state.polygon_control.args);
    assert_eq!(control, [1, 2, 3, 4, 5, 6, 7, 8, 42]);
}

#[test]
fn depth_only_control_clears_the_stencil_fields() {
    let mut title = Title::new();
    title.call("GX2SetDefaultState", &[]).unwrap();
    title.call("GX2SetDepthOnlyControl", &[1, 1, 3]).unwrap();
    let control = title.state(|state| state.depth_stencil.args);
    assert_eq!(control, [1, 1, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn context_state_brings_its_shader_back() {
    let mut title = Title::new();
    let (first, second) = (BASE, BASE + 0xA800);
    title.game.ram.0.resize(0x20000, 0);
    title.call("GX2SetupContextStateEx", &[first, 1]).unwrap();
    title.call("GX2SetPixelShader", &[DATA]).unwrap();
    title.call("GX2SetContextState", &[second]).unwrap();
    title.call("GX2SetPixelShader", &[DATA + 0x200]).unwrap();
    title.call("GX2SetContextState", &[first]).unwrap();
    assert_eq!(title.state(|state| state.pixel_shader_address), DATA);
}

#[test]
fn texture_unit_past_the_last_is_refused() {
    let mut title = Title::new();
    assert_eq!(title.call("GX2SetPixelTexture", &[0, 32]), Err(Fault));
}

#[test]
fn empty_attribute_buffer_unbinds_the_slot() {
    let mut title = Title::new();
    title.call("GX2SetAttribBuffer", &[2, 16, 4, DATA]).unwrap();
    title.call("GX2SetAttribBuffer", &[2, 0, 4, DATA]).unwrap();
    assert!(!title.state(|state| state.attribute_buffers[2].valid));
}

#[test]
fn invalidated_ranges_wait_for_the_runtime() {
    let mut title = Title::new();
    title.call("GX2Invalidate", &[2, DATA, 0x100]).unwrap();
    let gx2 = title.calls.0.borrow();
    assert_eq!(gx2.state.last_invalidate.count, 1);
    assert_eq!(gx2.invalidates, [(DATA, 0x100)]);
    assert!(gx2.texture_invalidates.is_empty());
}

#[test]
fn cpu_texture_invalidations_queue_separately() {
    let mut title = Title::new();
    title.call("GX2Invalidate", &[0x0F, DATA, 0x100]).unwrap();
    title.call("GX2Invalidate", &[0x41, DATA, 0x100]).unwrap();
    title.call("GX2Invalidate", &[0x42, DATA, 0x200]).unwrap();
    title.call("GX2Invalidate", &[0x40, DATA, 0x300]).unwrap();
    let gx2 = title.calls.0.borrow();
    assert_eq!(gx2.texture_invalidates, [(DATA, 0x200), (DATA, 0x300)]);
}

#[test]
fn ended_list_holds_its_number_in_every_word() {
    let mut title = Title::new();
    let command = title.calls.0.borrow_mut().register_command("GX2Flush");
    assert!(!title.record(command));
    title
        .call("GX2BeginDisplayListEx", &[LIST, 0x40, 0])
        .unwrap();
    assert!(title.record(command) && title.record(command));
    assert_eq!(title.call("GX2EndDisplayList", &[]).unwrap(), 8);
    let id = title.game.word(LIST);
    assert!(id != 0 && title.game.word(LIST + 4) == id);
}

#[test]
fn replay_points_a_command_at_the_copied_structure() {
    let mut title = Title::new();
    let command = title
        .calls
        .0
        .borrow_mut()
        .register_command("GX2SetBlendControlReg");
    title
        .call("GX2BeginDisplayListEx", &[LIST, 0x40, 0])
        .unwrap();
    title.game.set_word(DATA, 9);
    title.game.gpr[3] = DATA;
    title.record(command);
    title.call("GX2EndDisplayList", &[]).unwrap();
    title.game.set_word(DATA, 0);
    let mut memory = WithArena {
        game: &mut title.game.ram,
        arena: vec![0; 0x2000],
    };
    let mut seen = Vec::new();
    let mut run = |replayed: Replayed| {
        seen.push(replayed.gpr[0]);
        true
    };
    call_display_list(&title.calls.0, &mut memory, LIST, 4, &mut run).unwrap();
    assert_eq!(seen, [ARENA + 0x1000]);
    assert_eq!(memory.arena[0x1000..0x1004], 9u32.to_be_bytes());
}

#[test]
fn nested_list_resumes_the_outer_one() {
    let mut title = Title::new();
    title
        .call("GX2BeginDisplayListEx", &[LIST, 0x40, 0])
        .unwrap();
    title
        .call("GX2BeginDisplayListEx", &[LIST + 0x100, 0x20, 0])
        .unwrap();
    title.call("GX2EndDisplayList", &[]).unwrap();
    assert_eq!(
        title
            .call("GX2GetCurrentDisplayList", &[DATA, DATA + 4])
            .unwrap(),
        1
    );
    assert_eq!(
        (title.game.word(DATA), title.game.word(DATA + 4)),
        (LIST, 0x40)
    );
}

#[test]
fn scan_buffer_of_the_wrong_size_is_refused() {
    let mut title = Title::new();
    assert_eq!(
        title.call("GX2SetTVBuffer", &[BASE, 4, 3, 0x1A, 2]),
        Err(Fault)
    );
    assert!(!title.state(|state| state.tv_scan_buffer.valid));
}

#[test]
fn surface_of_nonsense_is_not_copied() {
    let mut title = Title::new();
    title.listen();
    title
        .call("GX2CopySurface", &[DATA, 0, 0, DATA, 0, 0])
        .expect_err("empty");
    assert!(title.game.clock.hooked.is_empty());
}
