//! Descriptions the console reads during a call, kept for when the display
//! gets to it.

use nl_guest::{Fault, Memory, NlAccess};
use nl_gx2::{BindingState, TARGET_SNAPSHOT_BYTES};

use crate::events::Settings;

/// A surface and the three view fields of a colour or depth buffer.
pub const TARGET_BYTES: usize = TARGET_SNAPSHOT_BYTES;

/// Snapshots of bound colour and depth buffers for one draw, kept per slot
/// so reused stack addresses never shadow one another or guest data.
#[derive(Clone, Default)]
pub struct TargetSnapshots {
    colors: [Option<[u8; TARGET_BYTES]>; 8],
    depth: Option<[u8; TARGET_BYTES]>,
}

impl TargetSnapshots {
    pub fn take(&mut self, bindings: &BindingState, settings: &Settings, memory: &dyn Memory) {
        self.colors = [None; 8];
        for (target, address) in settings.color_bindings() {
            if let Some(bytes) = bindings.color_target_bytes(target, address) {
                self.colors[target] = Some(*bytes);
            } else {
                let mut bytes = [0; TARGET_BYTES];
                if memory.read(address, &mut bytes).is_ok() {
                    self.colors[target] = Some(bytes);
                }
            }
        }
        self.depth = settings.depth_binding().and_then(|address| {
            if let Some(bytes) = bindings.depth_target_bytes(address) {
                Some(*bytes)
            } else {
                let mut bytes = [0; TARGET_BYTES];
                memory.read(address, &mut bytes).ok().map(|()| bytes)
            }
        });
    }

    pub fn color_ptr(&self, target: usize) -> *const u8 {
        self.colors
            .get(target)
            .and_then(|slot| slot.as_ref())
            .map_or(std::ptr::null(), |bytes| bytes.as_ptr())
    }

    pub fn depth_ptr(&self) -> *const u8 {
        self.depth
            .as_ref()
            .map_or(std::ptr::null(), |bytes| bytes.as_ptr())
    }
}

#[derive(Clone, Default)]
pub struct Capture(Vec<(u32, [u8; TARGET_BYTES])>);

impl Capture {
    pub fn of(memory: &dyn Memory, targets: impl IntoIterator<Item = u32>) -> Self {
        let mut capture = Self::default();
        capture.take(memory, targets);
        capture
    }

    /// Keeps the targets in place of what was kept. One that is not readable
    /// is left out, so that using it fails as it would have.
    pub fn take(&mut self, memory: &dyn Memory, targets: impl IntoIterator<Item = u32>) {
        self.0.clear();
        for address in targets {
            let mut bytes = [0; TARGET_BYTES];
            if memory.read(address, &mut bytes).is_ok() {
                self.0.push((address, bytes));
            }
        }
    }

    fn find(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.0.iter().find_map(|(start, bytes)| {
            let from = address.checked_sub(*start)? as usize;
            bytes.get(from..from.checked_add(length)?)
        })
    }
}

/// The game's memory with what was captured in front of it.
pub struct Captured<'a> {
    capture: &'a Capture,
    memory: &'a dyn Memory,
}

impl<'a> Captured<'a> {
    pub fn new(capture: &'a Capture, memory: &'a dyn Memory) -> Self {
        Self { capture, memory }
    }
}

impl Memory for Captured<'_> {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Fault> {
        match self.capture.find(address, bytes.len()) {
            Some(kept) => {
                bytes.copy_from_slice(kept);
                Ok(())
            }
            None => self.memory.read(address, bytes),
        }
    }

    fn write(&mut self, _: u32, _: &[u8]) -> Result<(), Fault> {
        Err(Fault)
    }

    fn check(&self, address: u32, length: u32, access: NlAccess) -> Result<(), Fault> {
        self.memory.check(address, length, access)
    }

    fn refuse(&mut self, _: &str, _: u32, _: NlAccess) -> Fault {
        Fault
    }

    fn slice(&self, address: u32, length: usize) -> Option<&[u8]> {
        self.capture
            .find(address, length)
            .or_else(|| self.memory.slice(address, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    fn word(memory: &dyn Memory, address: u32) -> [u8; 4] {
        let mut bytes = [0; 4];
        memory.read(address, &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_target_stays_as_it_was_and_the_rest_does_not() {
        let after = BASE + TARGET_BYTES as u32;
        let mut ram = Ram(vec![1; 0x200]);
        let capture = Capture::of(&ram, [BASE]);
        ram.write(BASE, &[2; 0x200]).unwrap();
        let memory = Captured::new(&capture, &ram);
        assert_eq!(word(&memory, BASE), [1; 4]);
        assert_eq!(word(&memory, after - 4), [1; 4]);
        assert_eq!(word(&memory, after), [2; 4]);
        assert_eq!(memory.slice(BASE + 8, 4), Some(&[1; 4][..]));
    }

    #[test]
    fn a_target_that_is_not_readable_is_left_out() {
        let ram = Ram(vec![0; 0x10]);
        let capture = Capture::of(&ram, [BASE]);
        assert!(capture.find(BASE, 4).is_none());
    }

    #[test]
    fn target_snapshots_keep_reused_addresses_apart_per_slot() {
        use nl_gx2::{NlGx2State, StageBindings};
        let mut ram = Ram(vec![0; 0x200]);
        let mut bindings = StageBindings::new();
        ram.write(BASE, &[3; TARGET_BYTES]).unwrap();
        bindings.set_color_target(&ram, 0, BASE).unwrap();
        ram.write(BASE, &[7; TARGET_BYTES]).unwrap();
        bindings.set_depth_target(&ram, BASE).unwrap();
        ram.write(BASE, &[9; TARGET_BYTES]).unwrap();
        ram.write(BASE + 0x88, &0x3F00_0000u32.to_be_bytes())
            .unwrap();

        let mut state = NlGx2State {
            depth_buffer_address: BASE,
            ..NlGx2State::default()
        };
        state.color_buffers[0].set([BASE, 0]);
        let settings = Settings::of(&state);
        let mut targets = TargetSnapshots::default();
        targets.take(bindings.current(), &settings, &ram);

        // SAFETY: pointers reference `targets` which stays alive here.
        unsafe {
            assert_eq!(std::slice::from_raw_parts(targets.color_ptr(0), 4), &[3; 4]);
            assert_eq!(std::slice::from_raw_parts(targets.depth_ptr(), 4), &[7; 4]);
        }
        assert_eq!(word(&ram, BASE + 0x88), 0x3F00_0000u32.to_be_bytes());
    }
}
