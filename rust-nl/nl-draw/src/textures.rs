//! Textures and samplers as the game describes them.

use crate::fixed::read_surface;
use crate::guest::read_words;
use nl_guest::Memory;
use nl_render::api::{NlSampler, NlTextureKey};
use nl_surface::{NlSurface, SURFACE_BYTES};

const LAST_SELECT: u8 = 5;
const LOD_STEPS: f32 = 64.0;
const LINEAR_MIPS: u32 = 2;
const MOST_ANISOTROPY: u32 = 4;

/// A surface and the part of it a shader sees.
pub struct View {
    pub surface: NlSurface,
    pub key: NlTextureKey,
}

impl View {
    /// One level and slice with its channels in place.
    pub fn of_target(surface: NlSurface, mip: u32, slice: u32) -> Self {
        let part = Part {
            first_mip: mip,
            mip_count: 1,
            first_slice: slice,
            select: [0, 1, 2, 3],
            kind: 0,
        };
        Self {
            key: part.of(&surface),
            surface,
        }
    }
}

struct Part {
    first_mip: u32,
    mip_count: u32,
    first_slice: u32,
    select: [u8; 4],
    kind: u8,
}

impl Part {
    fn of(self, surface: &NlSurface) -> NlTextureKey {
        let shape = &surface.description;
        NlTextureKey {
            image: surface.image_address,
            mips: surface.mip_address,
            format: shape.format,
            dim: shape.dim,
            width: shape.width,
            height: shape.height,
            depth: shape.depth,
            pitch: surface.pitch,
            tile_mode: shape.tile_mode,
            tile_swizzle: shape.swizzle,
            first_mip: self.first_mip,
            mip_count: self.mip_count,
            first_slice: self.first_slice,
            select: self.select,
            kind: self.kind.into(),
        }
    }
}

pub const TEXTURE_BYTES: usize = 0x9C;
pub const SAMPLER_BYTES: usize = 0x0C;

pub fn read_view(memory: &dyn Memory, address: u32, kind: u8) -> Result<View, String> {
    let surface = read_surface(memory, address)?;
    let fields = address.wrapping_add(SURFACE_BYTES as u32);
    let words = read_words(memory, fields, "texture view")?;
    build_view(surface, words, kind)
}

pub fn parse_view(bytes: &[u8; TEXTURE_BYTES], kind: u8) -> Result<View, String> {
    let surface_bytes: &[u8; SURFACE_BYTES] = bytes[..SURFACE_BYTES].try_into().unwrap();
    let surface = NlSurface::from_guest(surface_bytes)?;
    let word = |offset: usize| {
        u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
    };
    let words = [
        word(SURFACE_BYTES),
        word(SURFACE_BYTES + 4),
        word(SURFACE_BYTES + 8),
        word(SURFACE_BYTES + 12),
        word(SURFACE_BYTES + 16),
    ];
    build_view(surface, words, kind)
}

fn build_view(surface: NlSurface, words: [u32; 5], kind: u8) -> Result<View, String> {
    let [first_mip, mip_count, first_slice, _, components] = words;
    let mips = surface.description.mip_levels.max(1);
    if first_mip >= mips || first_slice >= surface.description.depth.max(1) {
        return Err("texture view is outside its surface".into());
    }
    let select = components.to_be_bytes();
    if select.iter().any(|&select| select > LAST_SELECT) {
        return Err("invalid texture component map".into());
    }
    let part = Part {
        first_mip,
        // A view may name more than the surface has; it ends where that does.
        mip_count: mip_count.clamp(1, mips - first_mip),
        first_slice,
        select,
        kind,
    };
    Ok(View {
        key: part.of(&surface),
        surface,
    })
}

/// The sampler at `address`, or a plain one for a unit that has none.
pub fn read_sampler(memory: &dyn Memory, address: u32) -> Result<NlSampler, String> {
    if address == 0 {
        return Ok(NlSampler {
            max_anisotropy: 1,
            ..Default::default()
        });
    }
    let words = read_words(memory, address, "sampler")?;
    Ok(decode_sampler(words))
}

pub fn parse_sampler(bytes: &[u8; SAMPLER_BYTES]) -> NlSampler {
    let word = |offset: usize| u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap());
    decode_sampler([word(0), word(4), word(8)])
}

fn decode_sampler([filters, lods, _]: [u32; 3]) -> NlSampler {
    let field = |shift: u32, width: u32| filters >> shift & ((1 << width) - 1);
    let lod = |shift: u32| (lods >> shift & 0x3FF) as f32 / LOD_STEPS;
    NlSampler {
        clamp: [0, 3, 6].map(|shift| field(shift, 3) as u8),
        mag_linear: field(9, 1) != 0,
        min_linear: field(12, 1) != 0,
        mip_filter: field(17, 2).min(LINEAR_MIPS) as u8,
        max_anisotropy: 1 << field(19, 3).min(MOST_ANISOTROPY),
        compare: field(26, 3) as u8,
        min_lod: lod(0),
        max_lod: lod(10),
        // The bias is the signed top twelve bits.
        lod_bias: (lods as i32 >> 20) as f32 / LOD_STEPS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{DATA, TEXTURE, TestGame, UNMAPPED};

    #[test]
    fn a_view_ends_with_its_surface() {
        let mut game = TestGame::new();
        game.surface(TEXTURE, 0x1A);
        game.write_words(TEXTURE + 0x74, &[0, 5, 0, 1, 0x0201_0005]);
        let view = read_view(&game.ram, TEXTURE, 2).unwrap();
        assert_eq!((view.key.mip_count, view.key.kind), (1, 2));
        assert_eq!(view.key.select, [2, 1, 0, 5]);
        assert_eq!((view.key.width, view.key.height), (64, 32));
    }

    #[test]
    fn bad_views_are_refused() {
        let mut game = TestGame::new();
        let error = |game: &TestGame, address| read_view(&game.ram, address, 0).err().unwrap();
        assert_eq!(error(&game, UNMAPPED), "surface structure is not readable");
        game.surface(TEXTURE, 0x1A);
        game.write_words(TEXTURE + 0x84, &[0x0001_0206]);
        assert_eq!(error(&game, TEXTURE), "invalid texture component map");
        game.write_words(TEXTURE + 0x74, &[1]);
        assert_eq!(error(&game, TEXTURE), "texture view is outside its surface");
    }

    #[test]
    fn sampler_registers_are_decoded() {
        let mut game = TestGame::new();
        let filters = 1 | 2 << 3 | 6 << 6 | 1 << 9 | 2 << 17 | 2 << 19 | 3 << 26;
        let lods = 64 | 160 << 10 | 0xFC0 << 20;
        game.write_words(DATA, &[filters, lods, 0]);
        let sampler = read_sampler(&game.ram, DATA).unwrap();
        assert_eq!(sampler.clamp, [1, 2, 6]);
        assert!(sampler.mag_linear && !sampler.min_linear);
        let numbers = (sampler.mip_filter, sampler.max_anisotropy, sampler.compare);
        assert_eq!(numbers, (2, 4, 3));
        let lods = (sampler.min_lod, sampler.max_lod, sampler.lod_bias);
        assert_eq!(lods, (1.0, 2.5, -1.0));
        assert_eq!(read_sampler(&game.ram, 0).unwrap().max_anisotropy, 1);
        assert!(read_sampler(&game.ram, UNMAPPED).is_err());
    }
}
