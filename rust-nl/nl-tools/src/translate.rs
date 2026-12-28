//! Translates each distinct shader of a corpus and counts what worked.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use nl_shader::{
    NlSamplerEntry, NlSamplerKind, PixelStage, ShaderStage, VertexStage, compile_latte_shader,
    translate_latte_pixel, translate_latte_vertex,
};

use crate::shader::{RawShader, Stage};

const VS_OUT_ID_COUNT: usize = 3;
const VS_OUT_ID_FIRST: usize = 4;
const VS_OUT_ID_WORDS: usize = 10;
const PS_CONTROL: usize = 2;
const PS_INTERPOLANT_MASK: u32 = 0x3F;
const PS_INPUT_FIRST: usize = 5;
const PS_MOST_INPUTS: usize = 32;
const SEMANTIC_LIMIT: u32 = 32;
const UNUSED_SEMANTIC: u32 = 0xFF;
const MOST_EXAMPLES: usize = 3;
const COMPILE_FAILED: &str = "GLSL compile failed";

/// The distinct vertex and pixel shaders, the first of each program id.
pub fn distinct_shaders(shaders: &[RawShader]) -> Vec<&RawShader> {
    let mut seen = BTreeSet::new();
    shaders
        .iter()
        .filter(|shader| matches!(shader.stage, Stage::Vertex | Stage::Pixel))
        .filter(|shader| seen.insert(shader.id()))
        .collect()
}

/// Runs `work` on every job, on `threads` threads or, for 0, one for each the
/// hardware has. The results are in the order of the jobs.
pub fn in_parallel<J: Sync, R: Send>(
    jobs: &[J],
    threads: usize,
    work: impl Fn(&J) -> R + Sync,
) -> Vec<R> {
    let threads = match threads {
        0 => thread::available_parallelism().map_or(1, usize::from),
        given => given,
    };
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(index) else {
                return done;
            };
            done.push((index, work(job)));
        }
    };
    let mut results = thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(run)).collect();
        let mut results = run();
        for other in others {
            match other.join() {
                Ok(done) => results.extend(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        results
    });
    results.sort_by_key(|&(index, _)| index);
    results.into_iter().map(|(_, result)| result).collect()
}

/// A translated shader with its SPIR-V.
pub enum Translated {
    Vertex(VertexStage, Vec<u32>),
    Pixel(PixelStage, Vec<u32>),
}

fn register_words(regs: &[u8]) -> Vec<u32> {
    let words = regs.as_chunks::<4>().0;
    words.iter().map(|&word| u32::from_be_bytes(word)).collect()
}

fn compile(glsl: &str, stage: ShaderStage) -> Result<Vec<u32>, String> {
    compile_latte_shader(glsl.as_bytes(), stage, true).map_err(|_| COMPILE_FAILED.into())
}

/// Translates and compiles, or gives the reason it cannot.
pub fn translate_shader(shader: &RawShader) -> Result<Translated, String> {
    let regs = register_words(&shader.regs);
    if shader.stage == Stage::Vertex {
        let stage = translate_latte_vertex(&regs, &shader.program).map_err(|e| e.reason)?;
        let spirv = compile(&stage.glsl, ShaderStage::Vertex)?;
        Ok(Translated::Vertex(stage, spirv))
    } else {
        let stage = translate_latte_pixel(&regs, &shader.program).map_err(|e| e.reason)?;
        let spirv = compile(&stage.glsl, ShaderStage::Fragment)?;
        Ok(Translated::Pixel(stage, spirv))
    }
}

/// The semantic ids the registers name.
fn declared_semantics(shader: &RawShader) -> Vec<u32> {
    let regs = register_words(&shader.regs);
    let word = |index: usize| regs.get(index).copied().unwrap_or(0);
    if shader.stage == Stage::Vertex {
        let words = (word(VS_OUT_ID_COUNT) as usize).min(VS_OUT_ID_WORDS);
        (0..words * 4)
            .map(|i| (word(VS_OUT_ID_FIRST + i / 4) >> (8 * (i % 4))) & 0xFF)
            .collect()
    } else {
        let count = (word(PS_CONTROL) & PS_INTERPOLANT_MASK) as usize;
        (0..count.min(PS_MOST_INPUTS))
            .map(|i| word(PS_INPUT_FIRST + i) & 0xFF)
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageCoverage {
    pub distinct: usize,
    pub translated: usize,
    pub failed: usize,
    /// Not counting the marker of an unused entry.
    pub highest_semantic: u32,
    /// Shaders that name an id of 32 or more.
    pub semantic_out_of_range: usize,
    /// Shaders that name the unused marker.
    pub unused_semantic: usize,
    // Over the shaders that translated.
    pub most_samplers: usize,
    pub plain_samplers: usize,
    pub depth_compare_samplers: usize,
    pub cube_samplers: usize,
    pub layered_samplers: usize,
    pub most_blocks: usize,
    pub computed_block_shaders: usize,
    pub most_color_outputs: usize,
    pub most_input_slots: usize,
    pub sampling_shaders: usize,
}

impl StageCoverage {
    fn count_semantics(&mut self, semantics: &[u32]) {
        let used = || {
            semantics
                .iter()
                .copied()
                .filter(|&id| id != UNUSED_SEMANTIC)
        };
        self.highest_semantic = used().fold(self.highest_semantic, u32::max);
        self.semantic_out_of_range += usize::from(used().any(|id| id >= SEMANTIC_LIMIT));
        self.unused_semantic += usize::from(semantics.contains(&UNUSED_SEMANTIC));
    }

    fn count_resources(&mut self, samplers: &[NlSamplerEntry], blocks: usize, computed: bool) {
        self.translated += 1;
        self.most_samplers = self.most_samplers.max(samplers.len());
        for sampler in samplers {
            let kind = match sampler.kind {
                NlSamplerKind::Plain2D => &mut self.plain_samplers,
                NlSamplerKind::DepthCompare2D => &mut self.depth_compare_samplers,
                NlSamplerKind::Cube | NlSamplerKind::CubeArray => &mut self.cube_samplers,
                NlSamplerKind::Volume | NlSamplerKind::Array2D => &mut self.layered_samplers,
            };
            *kind += 1;
        }
        self.most_blocks = self.most_blocks.max(blocks);
        self.computed_block_shaders += usize::from(computed);
        self.sampling_shaders += usize::from(!samplers.is_empty());
    }

    fn count(&mut self, translated: &Translated) {
        match translated {
            Translated::Vertex(stage, _) => {
                let blocks = stage.uniform_blocks.len();
                self.count_resources(&stage.samplers, blocks, stage.computed_block_index);
                self.most_input_slots = self.most_input_slots.max(stage.input_slots.len());
            }
            Translated::Pixel(stage, _) => {
                let blocks = stage.uniform_blocks.len();
                self.count_resources(&stage.samplers, blocks, stage.computed_block_index);
                self.most_color_outputs = self.most_color_outputs.max(stage.color_outputs.len());
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FailureGroup {
    pub reason: String,
    pub count: usize,
    pub vertex_count: usize,
    pub pixel_count: usize,
    /// Program ids, at most three.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    pub vertex: StageCoverage,
    pub pixel: StageCoverage,
    /// The most frequent first.
    pub groups: Vec<FailureGroup>,
}

impl Coverage {
    fn add_failure(&mut self, reason: String, shader: &RawShader) {
        let index = match self.groups.iter().position(|group| group.reason == reason) {
            Some(index) => index,
            None => {
                self.groups.push(FailureGroup {
                    reason,
                    ..FailureGroup::default()
                });
                self.groups.len() - 1
            }
        };
        let group = &mut self.groups[index];
        group.count += 1;
        if shader.stage == Stage::Vertex {
            group.vertex_count += 1;
        } else {
            group.pixel_count += 1;
        }
        if group.examples.len() < MOST_EXAMPLES {
            group.examples.push(shader.id_hex());
        }
    }

    pub fn summary(&self) -> String {
        let counts = |stage: &StageCoverage| {
            format!(
                "distinct={} translated={} failed={}",
                stage.distinct, stage.translated, stage.failed
            )
        };
        format!("VS {}  PS {}\n", counts(&self.vertex), counts(&self.pixel))
    }

    pub fn report(&self) -> String {
        let mut text = self.summary() + "\nfailures by reason\n";
        for group in &self.groups {
            let _ = writeln!(
                text,
                "{}  {}  (VS {}, PS {})",
                group.count, group.reason, group.vertex_count, group.pixel_count
            );
            for id in &group.examples {
                let _ = writeln!(text, "    {id}");
            }
        }
        let stages = [("VS", &self.vertex), ("PS", &self.pixel)];
        text += "\nhighest semantic id (0xFF marks an unused entry)\n";
        for (name, stage) in stages {
            let _ = writeln!(
                text,
                "{name} {}, {} shaders with an id >= {SEMANTIC_LIMIT}, {} shaders naming 0xFF",
                stage.highest_semantic, stage.semantic_out_of_range, stage.unused_semantic
            );
        }
        text += "\nresource maxima over translated shaders\n";
        for (name, stage) in stages {
            let _ = writeln!(
                text,
                "{name} most sampler entries in one shader {}; entries by kind: plain {}, \
                 depth compare {}, cube {}, volume or array {}; most uniform blocks in one \
                 shader {}; shaders with a computed block index {}; most colour outputs {}; \
                 most vertex input slots {}; shaders sampling textures {}",
                stage.most_samplers,
                stage.plain_samplers,
                stage.depth_compare_samplers,
                stage.cube_samplers,
                stage.layered_samplers,
                stage.most_blocks,
                stage.computed_block_shaders,
                stage.most_color_outputs,
                stage.most_input_slots,
                stage.sampling_shaders
            );
        }
        text
    }
}

/// Translates every distinct shader once. `threads` of 0 means one for each
/// the hardware has.
pub fn translate_corpus(shaders: &[RawShader], threads: usize) -> Coverage {
    let jobs = distinct_shaders(shaders);
    let outcomes = in_parallel(&jobs, threads, |shader| translate_shader(shader));
    let mut coverage = Coverage::default();
    for (shader, outcome) in jobs.into_iter().zip(outcomes) {
        let stage = if shader.stage == Stage::Vertex {
            &mut coverage.vertex
        } else {
            &mut coverage.pixel
        };
        stage.distinct += 1;
        stage.count_semantics(&declared_semantics(shader));
        match outcome {
            Ok(translated) => stage.count(&translated),
            Err(reason) => {
                stage.failed += 1;
                coverage.add_failure(reason, shader);
            }
        }
    }
    coverage
        .groups
        .sort_by_key(|group| std::cmp::Reverse(group.count));
    coverage
}
