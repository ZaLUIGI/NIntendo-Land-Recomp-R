//! The surface structure as the game's memory holds it.

pub const TILE_DEFAULT: u32 = 0;
pub const TILE_LINEAR_ALIGNED: u32 = 1;
pub const TILE_1D_THIN: u32 = 2;
pub const TILE_1D_THICK: u32 = 3;
pub const TILE_2D_THIN: u32 = 4;
pub const TILE_2D_THICK: u32 = 7;
pub const TILE_LINEAR_SPECIAL: u32 = 16;

pub const DIM_1D: u32 = 0;
#[cfg(test)]
pub const DIM_2D: u32 = 1;
pub const DIM_3D: u32 = 2;
pub const DIM_CUBE: u32 = 3;
pub const DIM_1D_ARRAY: u32 = 4;
pub const DIM_2D_ARRAY: u32 = 5;
pub const CUBE_FACES: u32 = 6;

pub const USE_COLOR_BUFFER: u32 = 1 << 1;
pub const USE_DEPTH_BUFFER: u32 = 1 << 2;

pub const SURFACE_BYTES: usize = 0x74;
const MAX_DATA_BYTES: u32 = 256 * 1024 * 1024;
const MAX_DIMENSION: u32 = 16384;
const MAX_LEVELS: u32 = 16;

const SWIZZLE_MASK: u32 = 0x700;
const SWIZZLE_END_LEVEL_SHIFT: u32 = 16;

/// What a layout is worked out from.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NlSurfaceShape {
    pub dim: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_levels: u32,
    pub format: u32,
    pub aa: u32,
    pub usage: u32,
    pub tile_mode: u32,
    pub swizzle: u32,
}

impl NlSurfaceShape {
    pub fn is_depth_buffer(&self) -> bool {
        self.usage & USE_DEPTH_BUFFER != 0
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NlSurface {
    pub description: NlSurfaceShape,
    pub pitch: u32,
    pub image_size: u32,
    pub image_address: u32,
    pub mip_size: u32,
    pub mip_address: u32,
}

impl NlSurface {
    /// The game may have written anything into the structure.
    pub fn from_guest(bytes: &[u8; SURFACE_BYTES]) -> Result<Self, String> {
        let field = |offset: usize| {
            u32::from_be_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };
        let surface = Self {
            description: NlSurfaceShape {
                dim: field(0x00),
                width: field(0x04),
                height: field(0x08),
                depth: field(0x0C),
                mip_levels: field(0x10),
                format: field(0x14),
                aa: field(0x18),
                usage: field(0x1C),
                tile_mode: field(0x30),
                swizzle: field(0x34),
            },
            image_size: field(0x20),
            image_address: field(0x24),
            mip_size: field(0x28),
            mip_address: field(0x2C),
            pitch: field(0x3C),
        };
        let shape = &surface.description;
        let in_range = (1..=MAX_DIMENSION).contains(&shape.width)
            && shape.height <= MAX_DIMENSION
            && shape.depth <= MAX_DIMENSION
            && shape.mip_levels <= MAX_LEVELS
            && surface.image_size <= MAX_DATA_BYTES
            && surface.mip_size <= MAX_DATA_BYTES;
        in_range
            .then_some(surface)
            .ok_or_else(|| "surface size is out of range".into())
    }

    /// GX2 adds the swizzle to the mip pointer if it reaches past the first
    /// level. Only 2D tiled levels have one.
    pub fn mip_swizzle(&self) -> u32 {
        let field = self.description.swizzle;
        let end_level = (field >> SWIZZLE_END_LEVEL_SHIFT) & 0xFF;
        let added = if end_level > 1 { field } else { 0 };
        (self.mip_address ^ added) & SWIZZLE_MASK
    }

    /// Where the levels start once a swizzle is taken out of their pointer.
    pub fn mip_data(&self, macro_tiled: bool) -> u32 {
        if macro_tiled {
            self.mip_address & !SWIZZLE_MASK
        } else {
            self.mip_address
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_with(fields: &[(usize, u32)]) -> [u8; SURFACE_BYTES] {
        let mut bytes = [0; SURFACE_BYTES];
        for &(offset, value) in [(0x04, 8), (0x08, 4)].iter().chain(fields) {
            bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        }
        bytes
    }

    #[test]
    fn reads_the_fields_of_the_structure() {
        let bytes = bytes_with(&[(0x24, 0x1234_5600), (0x30, 4), (0x3C, 32)]);
        let surface = NlSurface::from_guest(&bytes).unwrap();
        assert_eq!(surface.description.width, 8);
        assert_eq!(surface.description.tile_mode, 4);
        assert_eq!((surface.image_address, surface.pitch), (0x1234_5600, 32));
    }

    #[test]
    fn refuses_implausible_sizes() {
        for field in [
            (0x04, 0),
            (0x04, 0x10000),
            (0x08, 0x10000),
            (0x10, 17),
            (0x20, 0x7FFF_FFFF),
            (0x28, 0x7FFF_FFFF),
        ] {
            let error = NlSurface::from_guest(&bytes_with(&[field])).unwrap_err();
            assert!(error.contains("out of range"));
        }
    }

    #[test]
    fn mip_swizzle_comes_from_the_pointer_or_the_field() {
        let mut surface = NlSurface {
            mip_address: 0x2331_8300,
            ..Default::default()
        };
        assert_eq!(surface.mip_swizzle(), 0x300);
        assert_eq!(surface.mip_data(true), 0x2331_8000);
        surface.mip_address = 0x2331_8000;
        surface.description.swizzle = 0x30300;
        assert_eq!(surface.mip_swizzle(), 0x300);
        surface.description.swizzle = 0x10300;
        assert_eq!(surface.mip_swizzle(), 0);
    }
}
