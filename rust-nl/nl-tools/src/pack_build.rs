//! Packs the distinct shaders of a corpus that translate.

use nl_shader::pack::{Interface, NewShader, STAGE_PIXEL, STAGE_VERTEX, write_pack};

use crate::shader::RawShader;
use crate::translate::{Translated, distinct_shaders, in_parallel, translate_shader};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackBuild {
    /// The pack file.
    pub bytes: Vec<u8>,
    pub distinct: usize,
    pub written: usize,
    pub failed: usize,
}

impl PackBuild {
    pub fn summary(&self) -> String {
        format!(
            "distinct={} written={} failed={} bytes={}\n",
            self.distinct,
            self.written,
            self.failed,
            self.bytes.len()
        )
    }
}

fn packed(id: [u8; 16], translated: Translated) -> NewShader {
    match translated {
        Translated::Vertex(stage, spirv) => NewShader {
            id,
            stage: STAGE_VERTEX,
            spirv,
            interface: Interface {
                slots: stage.input_slots,
                outputs: stage.output_semantics,
                inputs: Vec::new(),
                samplers: stage.samplers,
                blocks: stage.uniform_blocks,
            },
        },
        Translated::Pixel(stage, spirv) => NewShader {
            id,
            stage: STAGE_PIXEL,
            spirv,
            interface: Interface {
                slots: Vec::new(),
                outputs: stage.color_outputs,
                inputs: stage.inputs,
                samplers: stage.samplers,
                blocks: stage.uniform_blocks,
            },
        },
    }
}

/// `threads` of 0 means one for each the hardware has.
pub fn build_shader_pack(shaders: &[RawShader], threads: usize) -> Result<PackBuild, String> {
    let jobs = distinct_shaders(shaders);
    let results = in_parallel(&jobs, threads, |shader| translate_shader(shader));
    let distinct = jobs.len();
    let translated: Vec<NewShader> = jobs
        .into_iter()
        .zip(results)
        .filter_map(|(shader, result)| Some(packed(shader.id(), result.ok()?)))
        .collect();
    Ok(PackBuild {
        distinct,
        written: translated.len(),
        failed: distinct - translated.len(),
        bytes: write_pack(&translated)?,
    })
}
