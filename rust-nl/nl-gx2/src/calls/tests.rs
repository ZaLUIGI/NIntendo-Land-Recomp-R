//! Behaviour of the calls.

use std::ffi::c_void;

use nl_guest::testing::{BASE, Game, Ram};
use nl_guest::{Fault, Memory, NlAccess, NlHook};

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
        self.game.read(address, bytes)
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Fault> {
        let Some(start) = address.checked_sub(ARENA) else {
            return self.game.write(address, bytes);
        };
        self.arena[start as usize..][..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.game.check(address, length, access)
    }

    fn refuse(&mut self, reason: &str, address: u32, access: NlAccess) -> Fault {
        self.game.refuse(reason, address, access)
    }
}

struct Title {
    game: Game,
    calls: Gx2Calls,
}

impl Title {
    fn new() -> Self {
        Self {
            game: Game::default(),
            calls: Gx2Calls(Shared::default()),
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
