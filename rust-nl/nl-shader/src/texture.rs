//! Texture and buffer fetch clauses, and the functions the emitted body calls.

use std::fmt::Write;

use crate::emitter::{
    CHANNELS, Emitter, SELECT_ONE, SELECT_ZERO, ShaderError, Stage, add_unique, selected,
    write_selected,
};
use crate::stage::{NlSamplerEntry, NlSamplerKind};

const TEX_VERTEX_FETCH: u32 = 0x00;
const TEX_LD: u32 = 0x03;
const TEX_GET_TEXTURE_INFO: u32 = 0x04;
const TEX_GET_GRADIENTS_H: u32 = 0x07;
const TEX_GET_GRADIENTS_V: u32 = 0x08;
const TEX_SET_CUBE_INDEX: u32 = 0x0E;
const TEX_FETCH4: u32 = 0x0F;
const TEX_SAMPLE: u32 = 0x10;
const TEX_SAMPLE_LEVEL: u32 = 0x11;
const TEX_SAMPLE_LEVEL_BIAS: u32 = 0x12;
const TEX_SAMPLE_LEVEL_ZERO: u32 = 0x13;
const TEX_SAMPLE_COMPARE: u32 = 0x18;

const BLOCK_RESOURCE_FIRST: u32 = 0x80;
const BLOCK_RESOURCE_LAST: u32 = 0x8F;
const FETCH_TYPE_NO_INDEX_OFFSET: u32 = 2;
const BLOCK_ELEMENT_BYTES: u32 = 16;
const MEGA_FETCH_COUNT_SIXTEEN_BYTES: u32 = 15;
const FORMAT_32X4: u32 = 34;
const FORMAT_32X4_FLOAT: u32 = 35;
const NUM_FORMAT_INT: u32 = 1;
const ENDIAN_NONE: u32 = 0;
const ENDIAN_SWAP16: u32 = 1;
const ENDIAN_SWAP32: u32 = 2;

const HELPER_BYTE_SWAP: u32 = 1 << 0;
pub(crate) const HELPER_LEGACY_MULTIPLY: u32 = 1 << 1;
pub(crate) const HELPER_FLUSH_INFINITY: u32 = 1 << 2;
pub(crate) const HELPER_CUBE_LANES: u32 = 1 << 3;
const HELPER_CUBE_DIRECTION: u32 = 1 << 4;

const BYTE_SWAP: &str = "vec4 swap32(vec4 f) {
  uvec4 bits = floatBitsToUint(f);
  return uintBitsToFloat((bits << 24) | ((bits & 0xFF00u) << 8) | ((bits >> 8) & 0xFF00u) | (bits >> 24));
}
vec4 swap16(vec4 f) {
  uvec4 bits = floatBitsToUint(f);
  return uintBitsToFloat(((bits << 8) & 0xFF00FF00u) | ((bits >> 8) & 0x00FF00FFu));
}
";
const LEGACY_MULTIPLY: &str = "float mulLegacy(float a, float b) {
  return (a == 0.0 || b == 0.0) ? 0.0 : a * b;
}
";
const FLUSH_INFINITY: &str = "float flushInfinity(float r) {
  return isinf(r) ? uintBitsToFloat(floatBitsToUint(r) & 0x80000000u) : r;
}
";
const CUBE_LANES: &str = "vec4 cubeLanes(vec3 r) {
  vec3 a = abs(r);
  float face, s, t, major;
  if (a.x > a.y && a.x > a.z) {
    face = r.x >= 0.0 ? 0.0 : 1.0;
    s = r.x >= 0.0 ? -r.z : r.z; t = -r.y; major = r.x;
  } else if (a.y > a.x && a.y > a.z) {
    face = r.y >= 0.0 ? 2.0 : 3.0;
    s = r.x; t = r.y >= 0.0 ? r.z : -r.z; major = r.y;
  } else {
    face = r.z >= 0.0 ? 4.0 : 5.0;
    s = r.z >= 0.0 ? r.x : -r.x; t = -r.y; major = r.z;
  }
  return vec4(t, s, 2.0 * major, face);
}
";
const CUBE_DIRECTION: &str = "vec3 cubeDirection(float s, float t, float face) {
  float a = (s - 1.5) * 2.0;
  float b = (t - 1.5) * 2.0;
  switch (int(face)) {
  case 0: return vec3(1.0, -b, -a);
  case 1: return vec3(-1.0, -b, a);
  case 2: return vec3(a, 1.0, b);
  case 3: return vec3(a, -1.0, -b);
  case 4: return vec3(a, -b, 1.0);
  default: return vec3(-a, -b, -1.0);
  }
}
";

/// The three words of one instruction of a fetch clause.
#[derive(Clone, Copy)]
struct Fetch {
    stage: Stage,
    offset: usize,
    w0: u32,
    w1: u32,
    w2: u32,
}

impl Fetch {
    fn fail(&self, reason: impl Into<String>) -> ShaderError {
        self.stage.fail(reason, self.offset, self.w0, self.w1)
    }

    fn opcode(&self) -> u32 {
        self.w0 & 0x1F
    }

    fn resource(&self) -> u32 {
        (self.w0 >> 8) & 0xFF
    }

    fn sampler(&self) -> u32 {
        (self.w2 >> 15) & 0x1F
    }

    fn source(&self) -> String {
        format!("R[{}]", self.source_gpr())
    }

    fn source_gpr(&self) -> u32 {
        (self.w0 >> 16) & 0x7F
    }

    fn destination(&self) -> String {
        format!("R[{}]", self.w1 & 0x7F)
    }

    fn destination_selects(&self) -> u32 {
        (self.w1 >> 9) & 0xFFF
    }

    fn coordinate_select(&self, axis: u32) -> u32 {
        (self.w2 >> (20 + axis * 3)) & 7
    }

    fn has_offset(&self) -> bool {
        self.w2 & 0x3FF != 0
    }

    fn check_relative(&self) -> Result<(), ShaderError> {
        if (self.w0 >> 23) & 1 != 0 || (self.w1 >> 7) & 1 != 0 {
            return Err(self.fail("relative texture register"));
        }
        Ok(())
    }

    fn check_sample(&self) -> Result<(), ShaderError> {
        self.check_relative()?;
        if (self.w1 >> 28) & 3 != 3 {
            return Err(self.fail("unnormalized texture coordinates"));
        }
        Ok(())
    }

    /// The signed 7-bit LOD bias with four fractional bits, if there is one.
    fn lod_bias(&self) -> Option<String> {
        let field = (self.w1 >> 21) as i32;
        let sixteenths = (field << 25) >> 25;
        (sixteenths != 0).then(|| format!("{:?}", sixteenths as f32 / 16.0))
    }

    /// Half-texel offsets; the sampling function takes whole texels.
    fn texel_offset(&self) -> Result<String, ShaderError> {
        let [x, y] = [0, 5].map(|shift| ((self.w2 >> shift) as i32) << 27 >> 27);
        if (x | y) & 1 != 0 {
            let reason = "odd texture offset";
            return Err(self.stage.fail(reason, self.offset, self.w0, self.w2));
        }
        Ok(format!(", ivec2({}, {})", x / 2, y / 2))
    }
}

fn sampler_variable(entry: NlSamplerEntry) -> String {
    let prefix = match entry.kind {
        NlSamplerKind::Plain2D => "tex",
        NlSamplerKind::DepthCompare2D => "shadow",
        NlSamplerKind::Cube => "cube",
        NlSamplerKind::CubeArray => "cubeArray",
        NlSamplerKind::Volume => "volume",
        NlSamplerKind::Array2D => "layers",
    };
    if entry.sampler == entry.unit {
        format!("{prefix}{}", entry.unit)
    } else {
        format!("{prefix}{}_{}", entry.unit, entry.sampler)
    }
}

fn sampler_type(kind: NlSamplerKind) -> &'static str {
    match kind {
        NlSamplerKind::Plain2D => "sampler2D",
        NlSamplerKind::DepthCompare2D => "sampler2DShadow",
        NlSamplerKind::Cube => "samplerCube",
        NlSamplerKind::CubeArray => "samplerCubeArray",
        NlSamplerKind::Volume => "sampler3D",
        NlSamplerKind::Array2D => "sampler2DArray",
    }
}

pub(crate) fn declare_sampler(out: &mut String, set: u32, binding: usize, entry: NlSamplerEntry) {
    let kind = sampler_type(entry.kind);
    let name = sampler_variable(entry);
    _ = writeln!(
        out,
        "layout(set={set}, binding={binding}) uniform {kind} {name};"
    );
}

/// A flat texture leaves the third coordinate constant; an array counts it in
/// whole layers.
fn plain_sampler_kind(w1: u32, select_z: u32) -> NlSamplerKind {
    if select_z >= 4 {
        NlSamplerKind::Plain2D
    } else if (w1 >> 30) & 1 != 0 {
        NlSamplerKind::Volume
    } else {
        NlSamplerKind::Array2D
    }
}

fn is_sample(opcode: u32) -> bool {
    matches!(
        opcode,
        TEX_FETCH4 | TEX_SAMPLE | TEX_SAMPLE_LEVEL | TEX_SAMPLE_LEVEL_BIAS | TEX_SAMPLE_LEVEL_ZERO
    )
}

fn unsupported_opcode(fetch: Fetch) -> ShaderError {
    fetch.fail(format!("unsupported TEX opcode {:#x}", fetch.opcode()))
}

impl Emitter<'_> {
    /// One element of the stage's block buffer: where the block starts, plus
    /// a vec4 index into it.
    pub(crate) fn block_vector(&mut self, block: u32, vector: &str) -> String {
        add_unique(&mut self.block_ids, block);
        let (row, column) = (block / 4, block % 4);
        format!("v[block_base[{row}][{column}] + {vector}]")
    }

    fn sampler_name(&mut self, fetch: Fetch, kind: NlSamplerKind) -> String {
        let entry = NlSamplerEntry {
            unit: fetch.resource(),
            sampler: fetch.sampler(),
            kind,
        };
        add_unique(&mut self.sampler_entries, entry);
        sampler_variable(entry)
    }

    pub(crate) fn emit_texture(
        &mut self,
        out: &mut String,
        address: u32,
        cf: u32,
    ) -> Result<(), ShaderError> {
        if self.stage != Stage::Pixel && !self.per_stage {
            return Err(ShaderError::new("vertex texture fetch"));
        }
        let count = ((cf >> 10) & 7) + (((cf >> 19) & 1) << 3) + 1;
        for i in 0..count as usize {
            let offset = address as usize * 8 + i * 16;
            let fetch = Fetch {
                stage: self.stage,
                offset,
                w0: self.word(offset)?,
                w1: self.word(offset + 4)?,
                w2: self.word(offset + 8)?,
            };
            match fetch.opcode() {
                TEX_VERTEX_FETCH if self.per_stage => self.emit_block_fetch(out, fetch)?,
                TEX_SET_CUBE_INDEX if self.per_stage => self.emit_cube_index(out, fetch)?,
                _ => {
                    let value = if self.per_stage {
                        self.stage_texture_fetch(fetch)?
                    } else {
                        self.combined_texture_fetch(fetch)?
                    };
                    out.push_str("  if (execActive) {\n");
                    let selects = fetch.destination_selects();
                    write_selected(out, &fetch.destination(), &value, selects)?;
                    out.push_str("  }\n");
                }
            }
        }
        Ok(())
    }

    fn combined_texture_fetch(&mut self, fetch: Fetch) -> Result<String, ShaderError> {
        let opcode = fetch.opcode();
        if !is_sample(opcode) {
            return Err(unsupported_opcode(fetch));
        }
        fetch.check_sample()?;
        let unit = fetch.resource();
        add_unique(&mut self.samplers, unit);
        let source = fetch.source();
        let bias = fetch.lod_bias();
        let explicit_level = matches!(opcode, TEX_SAMPLE_LEVEL | TEX_SAMPLE_LEVEL_ZERO);
        let function = if explicit_level {
            "textureLod"
        } else {
            "texture"
        };
        let suffix = if fetch.has_offset() { "Offset" } else { "" };
        let x = selected(&source, fetch.coordinate_select(0))?;
        let y = selected(&source, fetch.coordinate_select(1))?;
        let mut call = format!("{function}{suffix}(tex{unit}, vec2({x}, {y})");
        match opcode {
            TEX_SAMPLE_LEVEL => _ = write!(call, ", {source}.w"),
            TEX_SAMPLE_LEVEL_ZERO => call.push_str(", 0.0"),
            _ => {}
        }
        if fetch.has_offset() {
            call.push_str(&fetch.texel_offset()?);
        }
        if opcode == TEX_SAMPLE_LEVEL_BIAS {
            _ = write!(call, ", {source}.w");
            if let Some(bias) = bias {
                _ = write!(call, " + {bias}");
            }
        } else if let Some(bias) = bias.filter(|_| !explicit_level) {
            _ = write!(call, ", {bias}");
        }
        call.push(')');
        Ok(call)
    }

    /// The difference of a source value between neighbouring pixels of a
    /// quad, across or down.
    fn gradient_fetch(&self, fetch: Fetch) -> Result<String, ShaderError> {
        if self.stage != Stage::Pixel {
            return Err(fetch.fail("gradient in a vertex shader"));
        }
        fetch.check_relative()?;
        let source = fetch.source();
        let components = (0..4)
            .map(|i| selected(&source, fetch.coordinate_select(i)))
            .collect::<Result<Vec<_>, _>>()?
            .join(", ");
        let function = if fetch.opcode() == TEX_GET_GRADIENTS_H {
            "dFdxFine"
        } else {
            "dFdyFine"
        };
        Ok(format!("{function}(vec4({components}))"))
    }

    fn int_coordinate(&self, fetch: Fetch, axis: u32) -> Result<String, ShaderError> {
        let select = fetch.coordinate_select(axis);
        if select < 4 {
            let source = fetch.source();
            Ok(format!("floatBitsToInt({})", selected(&source, select)?))
        } else {
            Ok("0".into())
        }
    }

    fn texel_fetch(&mut self, fetch: Fetch) -> Result<String, ShaderError> {
        fetch.check_relative()?;
        let kind = plain_sampler_kind(fetch.w1, fetch.coordinate_select(2));
        if kind == NlSamplerKind::Volume && fetch.has_offset() {
            return Err(fetch.fail("volume texel fetch with an offset"));
        }
        let x = self.int_coordinate(fetch, 0)?;
        let y = self.int_coordinate(fetch, 1)?;
        let coordinate = if kind == NlSamplerKind::Plain2D {
            format!("ivec2({x}, {y})")
        } else {
            let z = self.int_coordinate(fetch, 2)?;
            format!("ivec3({x}, {y}, {z})")
        };
        let lod = self.int_coordinate(fetch, 3)?;
        let sampler = self.sampler_name(fetch, kind);
        let suffix = if fetch.has_offset() { "Offset" } else { "" };
        let mut call = format!("texelFetch{suffix}({sampler}, {coordinate}, {lod}");
        if fetch.has_offset() {
            call.push_str(&fetch.texel_offset()?);
        }
        call.push(')');
        Ok(call)
    }

    fn texture_info_fetch(&mut self, fetch: Fetch) -> Result<String, ShaderError> {
        fetch.check_relative()?;
        let unit = fetch.resource();
        let kind = self
            .sampler_entries
            .iter()
            .find(|entry| entry.unit == unit)
            .map(|entry| entry.kind)
            .unwrap_or_else(|| {
                if fetch.coordinate_select(2) >= 4 {
                    NlSamplerKind::Plain2D
                } else {
                    NlSamplerKind::Array2D
                }
            });
        let lod = self.int_coordinate(fetch, 3)?;
        let sampler = self.sampler_name(fetch, kind);
        let size = format!("textureSize({sampler}, {lod})");
        let levels = format!("textureQueryLevels({sampler})");
        let info = match kind {
            NlSamplerKind::Plain2D | NlSamplerKind::DepthCompare2D | NlSamplerKind::Cube => {
                format!("ivec4({size}, 1, {levels})")
            }
            NlSamplerKind::Array2D | NlSamplerKind::Volume | NlSamplerKind::CubeArray => {
                format!("ivec4({size}, {levels})")
            }
        };
        Ok(format!("intBitsToFloat({info})"))
    }

    fn stage_texture_fetch(&mut self, fetch: Fetch) -> Result<String, ShaderError> {
        let opcode = fetch.opcode();
        if matches!(opcode, TEX_GET_GRADIENTS_H | TEX_GET_GRADIENTS_V) {
            return self.gradient_fetch(fetch);
        }
        if opcode == TEX_LD {
            return self.texel_fetch(fetch);
        }
        if opcode == TEX_GET_TEXTURE_INFO {
            return self.texture_info_fetch(fetch);
        }
        let compare = opcode == TEX_SAMPLE_COMPARE;
        if !is_sample(opcode) && !compare {
            return Err(unsupported_opcode(fetch));
        }
        fetch.check_sample()?;

        let derived = [0, 1, 2].map(|axis| {
            let select = fetch.coordinate_select(axis);
            self.cube_taint.register(fetch.source_gpr(), select)
        });
        if derived == [true; 3] {
            return self.cube_sample(fetch);
        }
        if derived[0] || derived[1] {
            return Err(fetch.fail("cube coordinate partly derived"));
        }

        let source = fetch.source();
        let x = selected(&source, fetch.coordinate_select(0))?;
        let y = selected(&source, fetch.coordinate_select(1))?;
        if opcode == TEX_FETCH4 {
            if fetch.has_offset() {
                return Err(fetch.fail("fetch4 with a texel offset"));
            }
            // The hardware returns the four texels in a different order than
            // the gather function.
            let sampler = self.sampler_name(fetch, NlSamplerKind::Plain2D);
            return Ok(format!("textureGather({sampler}, vec2({x}, {y})).zxyw"));
        }
        let color_channel =
            |shift: u32| (1..=3).contains(&((fetch.destination_selects() >> shift) & 7));
        if compare && [0, 3, 6, 9].into_iter().any(color_channel) {
            return Err(fetch.fail("depth compare result channel"));
        }
        let vertex = self.stage == Stage::Vertex;
        let bias = fetch.lod_bias();
        if vertex && (opcode == TEX_SAMPLE_LEVEL_BIAS || bias.is_some()) {
            return Err(fetch.fail("vertex texture sample with a bias"));
        }

        let explicit_level = vertex || matches!(opcode, TEX_SAMPLE_LEVEL | TEX_SAMPLE_LEVEL_ZERO);
        let kind = if compare {
            NlSamplerKind::DepthCompare2D
        } else {
            plain_sampler_kind(fetch.w1, fetch.coordinate_select(2))
        };
        if kind == NlSamplerKind::Volume && fetch.has_offset() {
            return Err(fetch.fail("volume sample with a texel offset"));
        }
        let coordinate = if kind == NlSamplerKind::Plain2D {
            format!("vec2({x}, {y})")
        } else {
            let axis = if compare { 3 } else { 2 };
            let third = selected(&source, fetch.coordinate_select(axis))?;
            format!("vec3({x}, {y}, {third})")
        };
        let sampler = self.sampler_name(fetch, kind);
        let function = if explicit_level {
            "textureLod"
        } else {
            "texture"
        };
        let suffix = if fetch.has_offset() { "Offset" } else { "" };
        let mut call = format!("{function}{suffix}({sampler}, {coordinate}");
        if opcode == TEX_SAMPLE_LEVEL {
            _ = write!(call, ", {source}.w");
        } else if explicit_level {
            call.push_str(", 0.0");
        }
        if fetch.has_offset() {
            call.push_str(&fetch.texel_offset()?);
        }
        if opcode == TEX_SAMPLE_LEVEL_BIAS {
            _ = write!(call, ", {source}.w");
            if let Some(bias) = bias {
                _ = write!(call, " + {bias}");
            }
        } else if let Some(bias) = bias.filter(|_| !explicit_level) {
            _ = write!(call, ", {bias}");
        }
        call.push(')');
        Ok(if compare {
            format!("vec4({call})")
        } else {
            call
        })
    }

    /// Chooses the cube map that later samples of the unit read from its
    /// array.
    fn emit_cube_index(&mut self, out: &mut String, fetch: Fetch) -> Result<(), ShaderError> {
        fetch.check_relative()?;
        let unit = fetch.resource();
        self.cube_index_units.insert(unit);
        let index = selected(&fetch.source(), fetch.coordinate_select(0))?;
        _ = writeln!(out, "  if (execActive) {{ cubeIndex{unit} = {index}; }}");
        Ok(())
    }

    /// The coordinate register holds what a CUBE produced, scaled to its
    /// face's two coordinates plus the face number; the direction is rebuilt
    /// from them.
    fn cube_sample(&mut self, fetch: Fetch) -> Result<String, ShaderError> {
        let opcode = fetch.opcode();
        let known = matches!(
            opcode,
            TEX_SAMPLE | TEX_SAMPLE_LEVEL | TEX_SAMPLE_LEVEL_ZERO
        );
        if !known || fetch.has_offset() || fetch.lod_bias().is_some() {
            return Err(fetch.fail("cube sample form"));
        }
        let source = fetch.source();
        let unit = fetch.resource();
        let s = selected(&source, fetch.coordinate_select(0))?;
        let t = selected(&source, fetch.coordinate_select(1))?;
        let face = selected(&source, fetch.coordinate_select(2))?;
        let mut direction = format!("cubeDirection({s}, {t}, {face})");
        let mut kind = NlSamplerKind::Cube;
        if self.cube_index_units.contains(&unit) {
            direction = format!("vec4({direction}, cubeIndex{unit})");
            kind = NlSamplerKind::CubeArray;
        }
        self.helpers_used |= HELPER_CUBE_DIRECTION;
        self.cube_samples += 1;
        let sampler = self.sampler_name(fetch, kind);
        Ok(if opcode == TEX_SAMPLE_LEVEL {
            format!("textureLod({sampler}, {direction}, {source}.w)")
        } else if opcode == TEX_SAMPLE_LEVEL_ZERO || self.stage == Stage::Vertex {
            format!("textureLod({sampler}, {direction}, 0.0)")
        } else {
            format!("texture({sampler}, {direction})")
        })
    }

    fn emit_block_fetch(&mut self, out: &mut String, fetch: Fetch) -> Result<(), ShaderError> {
        let Fetch { w0, w1, w2, .. } = fetch;
        let resource = fetch.resource();
        if !(BLOCK_RESOURCE_FIRST..=BLOCK_RESOURCE_LAST).contains(&resource) {
            return Err(fetch.fail("vertex fetch of a non-block resource"));
        }
        if (w0 >> 5) & 3 != FETCH_TYPE_NO_INDEX_OFFSET {
            return Err(fetch.fail("block fetch with an index offset"));
        }
        if (w0 >> 23) & 1 != 0 || (w1 >> 7) & 1 != 0 {
            return Err(fetch.fail("block fetch with a relative register"));
        }
        if (w2 >> 19) & 1 != 0 && w0 >> 26 != MEGA_FETCH_COUNT_SIXTEEN_BYTES {
            return Err(fetch.fail("block fetch size"));
        }
        let byte_offset = w2 & 0xFFFF;
        if byte_offset % BLOCK_ELEMENT_BYTES != 0 {
            return Err(fetch.fail("block fetch offset"));
        }
        let endian = block_byte_order(fetch)?;

        let channel = CHANNELS[((w0 >> 24) & 3) as usize];
        let index = format!(
            "floatBitsToInt({}.{channel}) + {}",
            fetch.source(),
            byte_offset / BLOCK_ELEMENT_BYTES
        );
        let mut element = self.block_vector(resource - BLOCK_RESOURCE_FIRST, &index);
        let swap = match endian {
            ENDIAN_NONE => None,
            ENDIAN_SWAP32 => Some("swap32"),
            ENDIAN_SWAP16 => Some("swap16"),
            _ => return Err(fetch.fail("block fetch byte order")),
        };
        if let Some(swap) = swap {
            self.helpers_used |= HELPER_BYTE_SWAP;
            element = format!("{swap}({element})");
        }
        self.computed_block_index = true;
        out.push_str("  if (execActive) {\n");
        let selects = fetch.destination_selects();
        write_selected(out, &fetch.destination(), &element, selects)?;
        out.push_str("  }\n");
        Ok(())
    }

    /// GLSL functions and variables the body uses; they go before `main`.
    pub(crate) fn helper_functions(&self) -> String {
        let mut text = String::new();
        for unit in &self.cube_index_units {
            _ = writeln!(text, "float cubeIndex{unit} = 0.0;");
        }
        for (helper, source) in [
            (HELPER_BYTE_SWAP, BYTE_SWAP),
            (HELPER_LEGACY_MULTIPLY, LEGACY_MULTIPLY),
            (HELPER_FLUSH_INFINITY, FLUSH_INFINITY),
            (HELPER_CUBE_LANES, CUBE_LANES),
            (HELPER_CUBE_DIRECTION, CUBE_DIRECTION),
        ] {
            if self.helpers_used & helper != 0 {
                text.push_str(source);
            }
        }
        text
    }
}

/// The byte order a block fetch asks for.
fn block_byte_order(fetch: Fetch) -> Result<u32, ShaderError> {
    let w1 = fetch.w1;
    // With the constant-fields bit set the format comes from the buffer's
    // resource constants, which for a uniform block are four plain words.
    if (w1 >> 21) & 1 != 0 {
        return Ok(ENDIAN_NONE);
    }
    let format = (w1 >> 22) & 0x3F;
    let integer = format == FORMAT_32X4;
    if format != FORMAT_32X4_FLOAT && !(integer && (w1 >> 28) & 3 == NUM_FORMAT_INT) {
        return Err(fetch.fail("block fetch format"));
    }
    let constant = |shift: u32| {
        let select = (w1 >> shift) & 7;
        select == SELECT_ZERO || select == SELECT_ONE
    };
    if integer && [9, 12, 15, 18].into_iter().any(constant) {
        return Err(fetch.fail("block fetch constant in an integer format"));
    }
    Ok((fetch.w2 >> 16) & 3)
}
