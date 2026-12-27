//! What each GX2 event asks of the display, and the state of a draw.

use std::array::from_fn;

use nl_gx2::{Event, Gx2, NlGx2Scalar, NlGx2State};

use crate::state::{NlAttributeBuffer, NlDrawState, NlStageState, NlUniformBlock};

const TV_SCAN_TARGET: u32 = 1;
const TV_SCREEN: u32 = 0;
const GAMEPAD_SCREEN: u32 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// A shader address of zero means the game set none.
    Draw {
        vertex_shader: u32,
        pixel_shader: u32,
    },
    ClearColor([u32; 5]),
    ClearDepth([u32; 4]),
    CopySurface([u32; 6]),
    ScanOut {
        color_buffer: u32,
        screen: u32,
        size: (u32, u32),
    },
    Swap,
}

/// Nothing for a copy to a screen that has no scan buffer.
pub fn action(state: &NlGx2State, event: Event) -> Option<Action> {
    Some(match event {
        Event::Draw => Action::Draw {
            vertex_shader: state.vertex_shader_address,
            pixel_shader: state.pixel_shader_address,
        },
        Event::ClearColor => Action::ClearColor(state.last_color_clear.args),
        Event::ClearDepthStencil => Action::ClearDepth(state.last_depth_stencil_clear.args),
        Event::CopySurface => Action::CopySurface(state.last_surface_copy.args),
        Event::CopyScanBuffer => {
            let [color_buffer, target] = state.last_scan_copy.args;
            let (scan, screen) = if target == TV_SCAN_TARGET {
                (&state.tv_scan_buffer, TV_SCREEN)
            } else {
                (&state.drc_scan_buffer, GAMEPAD_SCREEN)
            };
            if !scan.valid {
                return None;
            }
            Action::ScanOut {
                color_buffer,
                screen,
                size: (scan.width, scan.height),
            }
        }
        Event::SwapScanBuffers => Action::Swap,
    })
}

/// The descriptors bound to one stage.
#[derive(Default)]
pub struct Descriptors {
    pub textures: Vec<u8>,
    pub samplers: Vec<u8>,
}

/// A copy of what a draw reads, so that nothing of the graphics library stays
/// borrowed while the game's memory is read.
#[derive(Default)]
pub struct Snapshot {
    pub state: Box<NlGx2State>,
    pub vertex: Descriptors,
    pub pixel: Descriptors,
}

impl Snapshot {
    pub fn take(&mut self, gx2: &Gx2) {
        *self.state = gx2.state;
        for (descriptors, pixel) in [(&mut self.vertex, false), (&mut self.pixel, true)] {
            descriptors.textures.clear();
            descriptors
                .textures
                .extend_from_slice(gx2.bindings.texture_bytes(pixel));
            descriptors.samplers.clear();
            descriptors
                .samplers
                .extend_from_slice(gx2.bindings.sampler_bytes(pixel));
        }
    }

    /// The pointers lead into the snapshot.
    pub fn draw_state(&self) -> NlDrawState {
        let state = &*self.state;
        let last = &state.last_draw;
        NlDrawState {
            primitive: last.mode,
            count: last.count,
            indexed: last.indexed,
            index_type: last.index_type,
            indices: last.indices,
            base_vertex: last.offset,
            instances: last.instances,
            fetch_shader: state.fetch_shader_address,
            depth_buffer: state.depth_buffer_address,
            restart_index: arguments(&state.primitive_restart_index),
            depth_stencil: arguments(&state.depth_stencil),
            stencil_mask: arguments(&state.stencil_mask),
            polygon_control: arguments(&state.polygon_control),
            polygon_offset: state.polygon_offset.args.as_ptr(),
            color_control: arguments(&state.color_control),
            blend_controls: from_fn(|target| arguments(&state.blend_controls[target])),
            color_buffers: from_fn(|target| arguments(&state.color_buffers[target])),
            channel_masks: arguments(&state.target_channel_masks),
            blend_constant: arguments(&state.blend_constant),
            alpha_test: arguments(&state.alpha_test),
            viewport: arguments(&state.viewport),
            scissor: arguments(&state.scissor),
            attribute_buffers: from_fn(|slot| {
                let buffer = &state.attribute_buffers[slot];
                NlAttributeBuffer {
                    address: buffer.address,
                    size: buffer.size,
                    stride: buffer.stride,
                }
            }),
            vertex: NlStageState {
                registers: state.vertex_uniform_registers.as_ptr(),
                textures: state.vertex_texture_addresses.as_ptr(),
                samplers: state.vertex_sampler_addresses.as_ptr(),
                texture_bytes: self.vertex.textures.as_ptr(),
                sampler_bytes: self.vertex.samplers.as_ptr(),
                blocks: from_fn(|slot| {
                    let block = &state.vertex_uniform_blocks[slot];
                    NlUniformBlock {
                        valid: block.valid,
                        address: block.address,
                        size: block.size,
                    }
                }),
            },
            pixel: NlStageState {
                registers: state.pixel_uniform_registers.as_ptr(),
                textures: state.pixel_texture_addresses.as_ptr(),
                samplers: state.pixel_sampler_addresses.as_ptr(),
                texture_bytes: self.pixel.textures.as_ptr(),
                sampler_bytes: self.pixel.samplers.as_ptr(),
                blocks: from_fn(|slot| {
                    let block = &state.pixel_uniform_blocks[slot];
                    NlUniformBlock {
                        valid: block.valid,
                        address: block.address,
                        size: block.size,
                    }
                }),
            },
        }
    }
}

/// Null until the game has made the call.
fn arguments<const N: usize>(call: &NlGx2Scalar<N>) -> *const u32 {
    if call.valid {
        call.args.as_ptr()
    } else {
        std::ptr::null()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::Memory;
    use nl_guest::testing::{BASE, Ram};

    fn scanning(target: u32) -> NlGx2State {
        let mut state = NlGx2State::default();
        state.last_scan_copy.set([0x1000, target]);
        state.tv_scan_buffer.valid = true;
        state.tv_scan_buffer.width = 1280;
        state.tv_scan_buffer.height = 720;
        state
    }

    #[test]
    fn a_copy_to_the_tv_shows_the_tv_scan_buffer_size() {
        let shown = action(&scanning(TV_SCAN_TARGET), Event::CopyScanBuffer);
        let expected = Action::ScanOut {
            color_buffer: 0x1000,
            screen: TV_SCREEN,
            size: (1280, 720),
        };
        assert_eq!(shown, Some(expected));
    }

    #[test]
    fn a_copy_to_a_screen_without_a_scan_buffer_does_nothing() {
        assert_eq!(action(&scanning(4), Event::CopyScanBuffer), None);
    }

    #[test]
    fn a_draw_names_the_shaders_that_are_set() {
        let state = NlGx2State {
            vertex_shader_address: 0x100,
            ..NlGx2State::default()
        };
        let draw = Action::Draw {
            vertex_shader: 0x100,
            pixel_shader: 0,
        };
        assert_eq!(action(&state, Event::Draw), Some(draw));
    }

    #[test]
    fn a_call_the_game_never_made_has_no_arguments() {
        let mut snapshot = Snapshot::default();
        snapshot.state.viewport.set([1, 2, 3, 4, 5, 6]);
        let draw = snapshot.draw_state();
        assert!(!draw.viewport.is_null());
        assert!(draw.scissor.is_null());
        assert!(!draw.polygon_offset.is_null());
    }

    #[test]
    fn a_snapshot_keeps_each_stages_descriptors() {
        let mut ram = Ram(vec![0; 0x400]);
        ram.write(BASE, &[1; 0x100]).unwrap();
        ram.write(BASE + 0x100, &[2; 0x100]).unwrap();
        let mut gx2 = Gx2::default();
        let bindings = &mut gx2.bindings;
        bindings.set_texture(&ram, false, 0, BASE).unwrap();
        bindings.set_texture(&ram, true, 0, BASE + 0x100).unwrap();
        bindings.set_sampler(&ram, false, 0, BASE + 0x100).unwrap();
        bindings.set_sampler(&ram, true, 0, BASE).unwrap();
        gx2.state.fetch_shader_address = 7;
        let mut snapshot = Snapshot::default();
        snapshot.take(&gx2);
        gx2.state.fetch_shader_address = 8;
        assert_eq!(snapshot.draw_state().fetch_shader, 7);
        assert_eq!(
            (snapshot.vertex.textures[0], snapshot.pixel.textures[0]),
            (1, 2)
        );
        assert_eq!(
            (snapshot.vertex.samplers[0], snapshot.pixel.samplers[0]),
            (2, 1)
        );
    }
}
