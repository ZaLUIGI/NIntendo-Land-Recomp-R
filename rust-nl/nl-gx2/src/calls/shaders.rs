//! Shaders and what they read: uniforms, textures, samplers and vertices.

use nl_guest::{Call, Fault, Guest, NlAccess};

use crate::bindings::TEXTURE_UNITS;
use crate::fetch_shader::init_fetch_shader;
use crate::gpu_state::{NlGx2AttribBuffer, NlGx2UniformBlock};
use crate::memory::{TEXTURE_BYTES, refuse};
use crate::runtime::{Shared, state_mut};
use crate::{sampler, state, texture, trace};

/// The kinds of shader structure that `validate_shader_struct` takes.
const VERTEX: u32 = 0;
const PIXEL: u32 = 1;
const FETCH: u32 = 2;

macro_rules! binds_shader {
    ($symbol:literal, $kind:ident, $field:ident) => {
        Call {
            symbol: $symbol,
            run: |shared, guest| {
                state::validate_shader_struct(guest.memory, $kind, guest.gpr[3])?;
                state_mut(shared).$field = guest.gpr[3];
                Ok(())
            },
        }
    };
}

/// A call that answers with a number kept in a shader structure.
macro_rules! reads_shader {
    ($symbol:literal, $read:ident) => {
        Call {
            symbol: $symbol,
            run: |_, guest| {
                let value = state::$read(guest.memory, guest.gpr[3])?;
                guest.answer(value)
            },
        }
    };
}

pub const CALLS: &[Call<Shared>] = &[
    binds_shader!("GX2SetVertexShader", VERTEX, vertex_shader_address),
    binds_shader!("GX2SetPixelShader", PIXEL, pixel_shader_address),
    binds_shader!("GX2SetFetchShader", FETCH, fetch_shader_address),
    reads_shader!("GX2GetPixelShaderGPRs", shader_gprs),
    reads_shader!("GX2GetVertexShaderGPRs", shader_gprs),
    reads_shader!("GX2GetGeometryShaderGPRs", shader_gprs),
    reads_shader!("GX2GetPixelShaderStackEntries", shader_stack_entries),
    reads_shader!("GX2GetVertexShaderStackEntries", shader_stack_entries),
    reads_shader!("GX2GetGeometryShaderStackEntries", shader_stack_entries),
    Call {
        symbol: "GX2CalcFetchShaderSizeEx",
        run: |_, guest| {
            let size = state::calc_fetch_shader_size_ex(guest.memory, guest.gpr[3], guest.gpr[4])?;
            guest.answer(size)
        },
    },
    Call {
        symbol: "GX2InitFetchShaderEx",
        run: |_, guest| {
            let [shader, buffer, count, attribs, kind, tessellation] =
                std::array::from_fn(|index| guest.gpr[3 + index]);
            init_fetch_shader(
                guest.memory,
                shader,
                buffer,
                count,
                attribs,
                kind,
                tessellation,
            )
        },
    },
    Call {
        symbol: "GX2SetVertexUniformReg",
        run: set_vertex_uniforms,
    },
    Call {
        symbol: "GX2SetPixelUniformReg",
        run: set_pixel_uniforms,
    },
    Call {
        symbol: "GX2SetVertexUniformBlock",
        run: |shared, guest| {
            let block = uniform_block(guest)?;
            state_mut(shared).vertex_uniform_blocks[guest.gpr[3] as usize] = block;
            let draw = state_mut(shared).draw_count;
            trace::uniform_block(guest, draw)
        },
    },
    Call {
        symbol: "GX2SetPixelUniformBlock",
        run: |shared, guest| {
            let block = uniform_block(guest)?;
            state_mut(shared).pixel_uniform_blocks[guest.gpr[3] as usize] = block;
            Ok(())
        },
    },
    Call {
        symbol: "GX2SetPixelTexture",
        run: |shared, guest| set_texture(shared, guest, true),
    },
    Call {
        symbol: "GX2SetVertexTexture",
        run: |shared, guest| set_texture(shared, guest, false),
    },
    Call {
        symbol: "GX2SetPixelSampler",
        run: |shared, guest| set_sampler(shared, guest, true),
    },
    Call {
        symbol: "GX2SetVertexSampler",
        run: |shared, guest| set_sampler(shared, guest, false),
    },
    Call {
        symbol: "GX2SetAttribBuffer",
        run: set_attrib_buffer,
    },
    Call {
        symbol: "GX2InitTextureRegs",
        run: |_, guest| texture::init_texture_regs(guest.memory, guest.gpr[3]),
    },
    Call {
        symbol: "GX2InitSampler",
        run: |_, guest| {
            sampler::init_sampler(guest.memory, guest.gpr[3], guest.gpr[4], guest.gpr[5])
        },
    },
    Call {
        symbol: "GX2InitSamplerClamping",
        run: |_, guest| {
            let [address, x, y, z] = std::array::from_fn(|index| guest.gpr[3 + index]);
            sampler::init_sampler_clamping(guest.memory, address, x, y, z)
        },
    },
    Call {
        symbol: "GX2InitSamplerXYFilter",
        run: |_, guest| {
            let [address, mag, min, anisotropy] = std::array::from_fn(|index| guest.gpr[3 + index]);
            sampler::init_sampler_xy_filter(guest.memory, address, mag, min, anisotropy)
        },
    },
    Call {
        symbol: "GX2InitSamplerZMFilter",
        run: |_, guest| {
            sampler::init_sampler_zm_filter(guest.memory, guest.gpr[3], guest.gpr[4], guest.gpr[5])
        },
    },
    Call {
        symbol: "GX2InitSamplerLOD",
        run: |_, guest| {
            let [min, max, bias] =
                std::array::from_fn(|index| f64::from_bits(guest.fpr[1 + index][0]));
            sampler::init_sampler_lod(guest.memory, guest.gpr[3], min, max, bias)
        },
    },
    Call {
        symbol: "GX2InitSamplerDepthCompare",
        run: |_, guest| {
            sampler::init_sampler_depth_compare(guest.memory, guest.gpr[3], guest.gpr[4])
        },
    },
    Call {
        symbol: "GX2InitSamplerBorderType",
        run: |_, guest| sampler::init_sampler_border_type(guest.memory, guest.gpr[3], guest.gpr[4]),
    },
];

fn set_vertex_uniforms(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let mut state = state_mut(shared);
    state::set_uniform_registers(
        guest.memory,
        guest.gpr[3],
        guest.gpr[4],
        guest.gpr[5],
        &mut state.vertex_uniform_registers,
    )?;
    state.vertex_uniforms_valid = true;
    trace::set_uniforms(guest, &state);
    Ok(())
}

fn set_pixel_uniforms(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let mut state = state_mut(shared);
    state::set_uniform_registers(
        guest.memory,
        guest.gpr[3],
        guest.gpr[4],
        guest.gpr[5],
        &mut state.pixel_uniform_registers,
    )?;
    state.pixel_uniforms_valid = true;
    Ok(())
}

fn uniform_block(guest: &mut Guest) -> Result<NlGx2UniformBlock, Fault> {
    let (index, size, address) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
    state::validate_uniform_block(guest.memory, index, size, address)?;
    Ok(NlGx2UniformBlock {
        valid: true,
        address,
        size,
    })
}

fn set_texture(shared: &mut Shared, guest: &mut Guest, pixel: bool) -> Result<(), Fault> {
    let (descriptor, unit) = (guest.gpr[3], guest.gpr[4]);
    if unit as usize >= TEXTURE_UNITS {
        let reason = "invalid GX2 texture unit";
        return Err(refuse(guest.memory, reason, unit, NlAccess::Read));
    }
    if descriptor != 0 {
        guest
            .memory
            .check(descriptor, TEXTURE_BYTES, NlAccess::Read)?;
    }
    let gx2 = &mut *shared.borrow_mut();
    let unit = unit as usize;
    gx2.bindings
        .set_texture(guest.memory, pixel, unit, descriptor)?;
    let addresses = if pixel {
        &mut gx2.state.pixel_texture_addresses
    } else {
        &mut gx2.state.vertex_texture_addresses
    };
    addresses[unit] = descriptor;
    Ok(())
}

fn set_sampler(shared: &mut Shared, guest: &mut Guest, pixel: bool) -> Result<(), Fault> {
    let (descriptor, id) = (guest.gpr[3], guest.gpr[4]);
    state::validate_sampler_binding(guest.memory, pixel, id, descriptor)?;
    let gx2 = &mut *shared.borrow_mut();
    let id = id as usize;
    gx2.bindings
        .set_sampler(guest.memory, pixel, id, descriptor)?;
    let addresses = if pixel {
        &mut gx2.state.pixel_sampler_addresses
    } else {
        &mut gx2.state.vertex_sampler_addresses
    };
    addresses[id] = descriptor;
    Ok(())
}

fn set_attrib_buffer(shared: &mut Shared, guest: &mut Guest) -> Result<(), Fault> {
    let [index, size, stride, address] = std::array::from_fn(|index| guest.gpr[3 + index]);
    state::validate_attrib_buffer(guest.memory, index, size, address)?;
    state_mut(shared).attribute_buffers[index as usize] = if size == 0 {
        NlGx2AttribBuffer::default()
    } else {
        NlGx2AttribBuffer {
            valid: true,
            address,
            size,
            stride,
        }
    };
    Ok(())
}
