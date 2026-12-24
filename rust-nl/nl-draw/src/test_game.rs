//! A small game for the tests: some memory and a draw that uses it.

use crate::state::*;
use nl_guest::Memory;
use nl_guest::testing::{BASE, Ram};
use nl_render::api::NlSpirv;
use std::ptr::null;

pub const COLOR: u32 = BASE + 0x100;
pub const DEPTH: u32 = BASE + 0x200;
pub const TEXTURE: u32 = BASE + 0x300;
pub const DATA: u32 = BASE + 0x400;
pub const UNMAPPED: u32 = 0x2000_0000;

const REGISTER_WORDS: usize = 1024;
static NO_WORDS: [u32; REGISTER_WORDS] = [0; REGISTER_WORDS];
/// 0, 0, 64, 32, 0, 1 as floats.
static VIEWPORT: [u32; 6] = [0, 0, 0x4280_0000, 0x4200_0000, 0, 0x3F80_0000];

pub struct TestGame {
    pub ram: Ram,
    pub state: NlDrawState,
}

impl TestGame {
    pub fn new() -> Self {
        let stage = NlStageState {
            registers: NO_WORDS.as_ptr(),
            textures: NO_WORDS.as_ptr(),
            samplers: NO_WORDS.as_ptr(),
            blocks: Default::default(),
        };
        let state = NlDrawState {
            primitive: 4,
            count: 3,
            indexed: false,
            index_type: 0,
            indices: 0,
            base_vertex: 0,
            instances: 1,
            fetch_shader: 0,
            depth_buffer: 0,
            restart_index: null(),
            depth_stencil: null(),
            stencil_mask: null(),
            polygon_control: null(),
            polygon_offset: NO_WORDS.as_ptr(),
            color_control: null(),
            blend_controls: [null(); TARGETS],
            color_buffers: [null(); TARGETS],
            channel_masks: null(),
            blend_constant: null(),
            alpha_test: null(),
            viewport: VIEWPORT.as_ptr(),
            scissor: null(),
            attribute_buffers: Default::default(),
            vertex: stage,
            pixel: stage,
        };
        let ram = Ram(vec![0; 0x1000]);
        Self { ram, state }
    }

    pub fn write(&mut self, address: u32, bytes: &[u8]) {
        self.ram.write(address, bytes).unwrap();
    }

    pub fn write_words(&mut self, address: u32, words: &[u32]) {
        for (at, word) in (address..).step_by(4).zip(words) {
            self.write(at, &word.to_be_bytes());
        }
    }

    /// A surface of 64 by 32 with one level.
    pub fn surface(&mut self, address: u32, format: u32) {
        self.write_words(address, &[1, 64, 32, 1, 1, format]);
    }
}

pub fn shader() -> NlStageShader {
    NlStageShader {
        code: NlSpirv {
            words: null(),
            count: 0,
        },
        id: [0; 16],
        inputs: null(),
        input_count: 0,
        samplers: null(),
        sampler_count: 0,
        blocks: null(),
        block_count: 0,
        outputs: null(),
        output_count: 0,
    }
}
