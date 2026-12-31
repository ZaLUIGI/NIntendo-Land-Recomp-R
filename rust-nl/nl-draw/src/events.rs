//! What each GX2 event asks of the display, and the state of a draw.

use std::array::from_fn;

use nl_gx2::{Event, NlGx2AttribBuffer, NlGx2Draw, NlGx2Scalar, NlGx2State, NlGx2UniformBlock};

use crate::capture::TargetSnapshots;
use crate::stage_copy::StageCopies;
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

/// The settings a draw reads, as they were at the draw. The registers and
/// bindings are kept apart, in `StageCopies`.
pub struct Settings {
    last_draw: NlGx2Draw,
    fetch_shader_address: u32,
    depth_buffer_address: u32,
    primitive_restart_index: NlGx2Scalar<1>,
    depth_stencil: NlGx2Scalar<13>,
    stencil_mask: NlGx2Scalar<6>,
    polygon_control: NlGx2Scalar<9>,
    polygon_offset: NlGx2Scalar<5>,
    color_control: NlGx2Scalar<4>,
    blend_controls: [NlGx2Scalar<8>; 8],
    color_buffers: [NlGx2Scalar<2>; 8],
    target_channel_masks: NlGx2Scalar<8>,
    blend_constant: NlGx2Scalar<4>,
    alpha_test: NlGx2Scalar<3>,
    viewport: NlGx2Scalar<6>,
    scissor: NlGx2Scalar<4>,
    attribute_buffers: [NlGx2AttribBuffer; 16],
    vertex_uniform_blocks: [NlGx2UniformBlock; 16],
    pixel_uniform_blocks: [NlGx2UniformBlock; 16],
    vertex_texture_addresses: [u32; 32],
    pixel_texture_addresses: [u32; 32],
    vertex_sampler_addresses: [u32; 18],
    pixel_sampler_addresses: [u32; 18],
}

impl Settings {
    pub fn of(state: &NlGx2State) -> Self {
        Self {
            last_draw: state.last_draw,
            fetch_shader_address: state.fetch_shader_address,
            depth_buffer_address: state.depth_buffer_address,
            primitive_restart_index: state.primitive_restart_index,
            depth_stencil: state.depth_stencil,
            stencil_mask: state.stencil_mask,
            polygon_control: state.polygon_control,
            polygon_offset: state.polygon_offset,
            color_control: state.color_control,
            blend_controls: state.blend_controls,
            color_buffers: state.color_buffers,
            target_channel_masks: state.target_channel_masks,
            blend_constant: state.blend_constant,
            alpha_test: state.alpha_test,
            viewport: state.viewport,
            scissor: state.scissor,
            attribute_buffers: state.attribute_buffers,
            vertex_uniform_blocks: state.vertex_uniform_blocks,
            pixel_uniform_blocks: state.pixel_uniform_blocks,
            vertex_texture_addresses: state.vertex_texture_addresses,
            pixel_texture_addresses: state.pixel_texture_addresses,
            vertex_sampler_addresses: state.vertex_sampler_addresses,
            pixel_sampler_addresses: state.pixel_sampler_addresses,
        }
    }

    /// The addresses of the colour and depth buffers that are set.
    pub fn targets(&self) -> impl Iterator<Item = u32> + '_ {
        let colors = self.color_buffers.iter();
        let colors = colors.filter(|call| call.valid).map(|call| call.args[0]);
        let depth = self.depth_buffer_address;
        colors.chain((depth != 0).then_some(depth))
    }

    pub fn color_bindings(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.color_buffers
            .iter()
            .enumerate()
            .filter_map(|(target, call)| call.valid.then_some((target, call.args[0])))
    }

    pub fn depth_binding(&self) -> Option<u32> {
        (self.depth_buffer_address != 0).then_some(self.depth_buffer_address)
    }
}

/// What a draw reads. The pointers lead into all three arguments.
pub fn draw_state(
    state: &Settings,
    stages: &StageCopies,
    targets: &TargetSnapshots,
) -> NlDrawState {
    let StageCopies { vertex, pixel } = stages;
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
        color_target_bytes: from_fn(|target| targets.color_ptr(target)),
        depth_target_bytes: targets.depth_ptr(),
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
            registers: vertex.registers.as_ptr(),
            textures: state.vertex_texture_addresses.as_ptr(),
            samplers: state.vertex_sampler_addresses.as_ptr(),
            texture_bytes: vertex.textures.as_ptr(),
            sampler_bytes: vertex.samplers.as_ptr(),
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
            registers: pixel.registers.as_ptr(),
            textures: state.pixel_texture_addresses.as_ptr(),
            samplers: state.pixel_sampler_addresses.as_ptr(),
            texture_bytes: pixel.textures.as_ptr(),
            sampler_bytes: pixel.samplers.as_ptr(),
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
    use crate::stage_copy::Changes;
    use nl_guest::Memory;
    use nl_guest::testing::{BASE, Ram};
    use nl_gx2::Gx2;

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
        let mut state = NlGx2State::default();
        state.viewport.set([1, 2, 3, 4, 5, 6]);
        let settings = Settings::of(&state);
        let stages = StageCopies::default();
        let targets = TargetSnapshots::default();
        let draw = draw_state(&settings, &stages, &targets);
        assert!(!draw.viewport.is_null());
        assert!(draw.scissor.is_null());
        assert!(!draw.polygon_offset.is_null());
    }

    #[test]
    fn a_draw_reads_each_stages_descriptors() {
        let mut ram = Ram(vec![0; 0x400]);
        ram.write(BASE, &[1; 0x100]).unwrap();
        ram.write(BASE + 0x100, &[2; 0x100]).unwrap();
        let mut gx2 = Gx2::default();
        gx2.set_texture(&ram, false, 0, BASE).unwrap();
        gx2.set_texture(&ram, true, 0, BASE + 0x100).unwrap();
        gx2.set_sampler(&ram, false, 0, BASE + 0x100).unwrap();
        gx2.set_sampler(&ram, true, 0, BASE).unwrap();
        gx2.state.fetch_shader_address = 7;
        let mut stages = StageCopies::default();
        let mut changes = Changes::default();
        changes.take(&mut gx2);
        changes.apply(&mut stages);
        let settings = Settings::of(&gx2.state);
        let targets = TargetSnapshots::default();
        let draw = draw_state(&settings, &stages, &targets);
        assert_eq!(draw.fetch_shader, 7);
        // SAFETY: the pointers lead into the state above.
        let first = |bytes: *const u8| unsafe { *bytes };
        let textures = [draw.vertex, draw.pixel].map(|stage| first(stage.texture_bytes));
        assert_eq!(textures, [1, 2]);
        let samplers = [draw.vertex, draw.pixel].map(|stage| first(stage.sampler_bytes));
        assert_eq!(samplers, [2, 1]);
    }
}
