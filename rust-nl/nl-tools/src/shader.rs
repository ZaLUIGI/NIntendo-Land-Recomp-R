//! A shader as it was found in a game's files.

/// The bytes of a descriptor that hold registers and no pointers. Only these
/// take part in a program id.
pub const VERTEX_REGS_SIZE: usize = 0xD0;
pub const PIXEL_REGS_SIZE: usize = 0xA4;
pub const VERTEX_DESCRIPTOR_SIZE: usize = 0x134;
pub const PIXEL_DESCRIPTOR_SIZE: usize = 0x0E8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Vertex = 0,
    Geometry = 1,
    Pixel = 2,
    Fetch = 3,
}

impl Stage {
    pub fn from_code(code: u8) -> Option<Self> {
        [Self::Vertex, Self::Geometry, Self::Pixel, Self::Fetch]
            .into_iter()
            .find(|&stage| stage as u8 == code)
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Vertex => "VS",
            Self::Geometry => "GS",
            Self::Pixel => "PS",
            Self::Fetch => "FS",
        }
    }
}

/// One reflection record. The meaning of the numbers depends on its table:
/// blocks hold a binding index and a size in bytes; variables a type, an array
/// count, a byte offset and a block index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShaderVar {
    pub name: Vec<u8>,
    pub kind: u32,
    pub count: u32,
    pub location: u32,
    pub block: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reflection {
    pub blocks: Vec<ShaderVar>,
    pub vars: Vec<ShaderVar>,
    pub samplers: Vec<ShaderVar>,
    pub attribs: Vec<ShaderVar>,
}

impl Reflection {
    pub fn total(&self) -> usize {
        self.blocks.len() + self.vars.len() + self.samplers.len() + self.attribs.len()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawShader {
    pub stage: Stage,
    /// Big-endian, as the console holds them, whatever the container does.
    pub regs: Vec<u8>,
    /// Little-endian microcode.
    pub program: Vec<u8>,
    /// Empty when the container has none.
    pub reflection: Reflection,
    /// Where it was found, such as `path/to/file.sharcfb#6400`.
    pub origin: Vec<u8>,
}

impl RawShader {
    /// The name under which a renderer finds the shader, the same on every
    /// machine and in every run.
    pub fn id(&self) -> [u8; 16] {
        nl_shader::program_id(self.stage as u8, &self.regs, &self.program)
    }

    pub fn id_hex(&self) -> String {
        self.id().iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The origin of a shader that lies at `offset` in the file at `base`.
    pub fn origin_at(base: &[u8], separator: u8, offset: usize) -> Vec<u8> {
        let mut origin = base.to_vec();
        origin.push(separator);
        origin.extend_from_slice(offset.to_string().as_bytes());
        origin
    }
}
