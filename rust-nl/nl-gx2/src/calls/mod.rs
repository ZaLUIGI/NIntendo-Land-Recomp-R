//! The calls of the `gx2` module that the runtime binds.

mod arguments;
mod context;
mod draw;
mod recording;
mod registers;
mod scan_out;
mod shaders;
mod system;
mod targets;
#[cfg(test)]
mod tests;

use nl_guest::{Call, Fault, Guest, Library, Name};

use crate::runtime::Shared;

const GROUPS: &[&[Call<Shared>]] = &[
    system::CALLS,
    context::CALLS,
    registers::CALLS,
    shaders::CALLS,
    targets::CALLS,
    draw::CALLS,
    scan_out::CALLS,
    recording::CALLS,
    IGNORED,
];

/// Calls that change nothing the runtime keeps.
const IGNORED: &[Call<Shared>] = &[
    Call::ignored("GX2ExpandAAColorBuffer"),
    Call::ignored("GX2ExpandColorBuffer"),
    Call::ignored("GX2ExpandDepthBuffer"),
    Call::ignored("GX2GPUTimeToCPUTime"),
    Call::ignored("GX2CPUTimeToGPUTime"),
    Call::ignored("GX2SetGeometryUniformBlock"),
    Call::ignored("GX2SetGeometrySampler"),
    Call::ignored("GX2SetGeometrySamplerBorderColor"),
    Call::ignored("GX2SetGeometryShader"),
    Call::ignored("GX2SetGeometryShaderInputRingBuffer"),
    Call::ignored("GX2SetGeometryShaderOutputRingBuffer"),
    Call::ignored("GX2SetGeometryTexture"),
    Call::ignored("GX2SetLineWidth"),
    Call::ignored("GX2SetMaxTessellationLevel"),
    Call::ignored("GX2SetMinTessellationLevel"),
    Call::ignored("GX2SetPixelSamplerBorderColor"),
    Call::ignored("GX2SetPointLimits"),
    Call::ignored("GX2SetPointSize"),
    Call::ignored("GX2SetRasterizerClipControl"),
    Call::ignored("GX2SetRasterizerClipControlEx"),
    Call::ignored("GX2SetRasterizerClipControlHalfZ"),
    Call::ignored("GX2SetHiStencilInfo"),
    Call::ignored("GX2SetSpecialState"),
    Call::ignored("GX2SetStreamOutEnable"),
    Call::ignored("GX2SetTessellation"),
    Call::ignored("GX2SetTessellationMode"),
    Call::ignored("GX2SetVertexSamplerBorderColor"),
];

pub struct Gx2Calls(pub Shared);

impl Gx2Calls {
    fn find(mut index: usize) -> &'static Call<Shared> {
        for group in GROUPS {
            if let Some(call) = group.get(index) {
                return call;
            }
            index -= group.len();
        }
        panic!("no such gx2 call");
    }
}

impl Library for Gx2Calls {
    fn len(&self) -> usize {
        GROUPS.iter().map(|group| group.len()).sum()
    }

    fn name(&self, index: usize) -> Name {
        Name {
            module: "gx2",
            symbol: Self::find(index).symbol,
        }
    }

    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault> {
        (Self::find(index).run)(&mut self.0, guest)
    }
}
