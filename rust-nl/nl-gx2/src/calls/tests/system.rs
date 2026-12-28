//! Timing, buffer swaps and cache invalidation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nl_guest::{Fault, Memory, NlAccess};

use super::{DATA, Title, Watched};
use crate::runtime::{Event, Listener, Shared, Subscriber};

const CPU_AND_SHADER: u32 = 0x48;

#[test]
fn flush_counts_one_batch() {
    let mut title = Title::new();
    title.call("GX2Flush", &[]).unwrap();
    assert_eq!(title.state(|state| state.flush_count), 1);
}

#[test]
fn draw_done_flushes_and_answers_true() {
    let mut title = Title::new();
    assert_eq!(title.call("GX2DrawDone", &[]), Ok(1));
    assert_eq!(title.state(|state| state.flush_count), 1);
}

#[test]
fn cycle_samples_are_the_current_time() {
    let mut title = Title::new();
    title.game.clock.ticks = 0x1_0000_0002;
    title.call("GX2SampleTopGPUCycle", &[DATA]).unwrap();
    title.call("GX2SampleBottomGPUCycle", &[DATA + 8]).unwrap();
    assert_eq!(title.words(DATA), [1, 2, 1, 2]);
}

#[test]
fn every_vsync_wait_is_counted() {
    let mut title = Title::new();
    title.call("GX2WaitForVsync", &[]).unwrap();
    assert_eq!(title.state(|state| state.vsync_wait_count), 1);
}

#[test]
fn swap_status_starts_at_zero_and_skips_null_outputs() {
    let mut title = Title::new();
    title.set_words(DATA, &[u32::MAX; 6]);
    title
        .call("GX2GetSwapStatus", &[DATA, DATA + 4, DATA + 8, DATA + 16])
        .unwrap();
    assert_eq!(title.words(DATA), [0; 6]);
    title.call("GX2GetSwapStatus", &[0; 4]).unwrap();
}

#[test]
fn swap_status_carries_the_flip_and_vsync_times() {
    let mut title = Title::new();
    title.game.clock.ticks = 5;
    title.call("GX2WaitForVsync", &[]).unwrap();
    title.game.clock.ticks = 9;
    title.call("GX2SwapScanBuffers", &[]).unwrap();
    title
        .call("GX2GetSwapStatus", &[DATA, DATA + 4, DATA + 8, DATA + 16])
        .unwrap();
    assert_eq!(title.words(DATA), [1, 1, 0, 9, 0, 5]);
}

#[test]
fn gpu_version_is_the_second_revision() {
    let mut title = Title::new();
    assert_eq!(title.call("GX2TempGetGPUVersion", &[1]), Ok(2));
}

#[test]
fn geometry_ring_buffers_hold_16384_items() {
    for (symbol, item) in [
        ("GX2CalcGeometryShaderInputRingBufferSize", 0x20),
        ("GX2CalcGeometryShaderOutputRingBufferSize", 0x40),
    ] {
        let mut title = Title::new();
        assert_eq!(title.call(symbol, &[item]), Ok(item * 16384), "{symbol}");
        assert_eq!(title.call(symbol, &[0]), Ok(0), "{symbol}");
    }
}

#[test]
fn invalidation_is_kept_with_its_aligned_size() {
    let mut title = Title::new();
    title
        .call("GX2Invalidate", &[CPU_AND_SHADER, DATA, 0x270])
        .unwrap();
    title.state(|state| {
        let kept = &state.last_invalidate;
        assert!(kept.valid);
        assert_eq!(
            [
                kept.count,
                kept.mode,
                kept.buffer,
                kept.size,
                kept.aligned_size
            ],
            [1, CPU_AND_SHADER, DATA, 0x270, 0x300]
        );
    });
}

#[test]
fn invalidating_nothing_ignores_the_buffer() {
    let mut title = Title::new();
    title.call("GX2Invalidate", &[0, 0x10, 0x100]).unwrap();
    assert!(!title.state(|state| state.last_invalidate.valid));
}

#[test]
fn invalidating_an_unmapped_buffer_is_refused() {
    let mut title = Title::new();
    let mut watched = Watched {
        unmapped: std::iter::once(DATA..DATA + 0x300).collect(),
        ..Watched::default()
    };
    let arguments = [CPU_AND_SHADER, DATA, 0x270];
    let result = title.call_watched(&mut watched, "GX2Invalidate", &arguments);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!(
        (refusal.address, refusal.length, refusal.access),
        (DATA, 0x270, NlAccess::Read)
    );
    assert!(!title.state(|state| state.last_invalidate.valid));
}

/// A display that is always behind: it keeps what it was asked for.
#[derive(Default)]
struct Behind {
    stamps: RefCell<Vec<(u32, u64)>>,
    waits: Cell<u32>,
}

impl Listener for Behind {
    fn event(&self, _: &Shared, _: &dyn Memory, _: Event) {}

    fn finish(&self) {
        self.waits.set(self.waits.get() + 1);
    }

    fn stamp(&self, address: u32, cycle: u64) -> bool {
        self.stamps.borrow_mut().push((address, cycle));
        true
    }
}

#[test]
fn a_cycle_stays_in_the_future_until_the_display_gets_there() {
    let mut title = Title::new();
    title.game.clock.ticks = 5;
    let display = Rc::new(Behind::default());
    title.calls.0.borrow_mut().events = Some(Subscriber::Listener(display.clone()));
    title.call("GX2SampleBottomGPUCycle", &[DATA]).unwrap();
    assert_eq!(title.words(DATA), [u32::MAX; 2]);
    assert_eq!(*display.stamps.borrow(), [(DATA, 5)]);
}

#[test]
fn draw_done_waits_for_the_display() {
    let mut title = Title::new();
    let display = Rc::new(Behind::default());
    title.calls.0.borrow_mut().events = Some(Subscriber::Listener(display.clone()));
    assert_eq!(title.call("GX2DrawDone", &[]), Ok(1));
    assert_eq!(display.waits.get(), 1);
}
