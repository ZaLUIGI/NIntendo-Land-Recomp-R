//! Where the console's graphics chip keeps each pixel of a tiled picture.

use crate::surface::{
    TILE_1D_THICK, TILE_1D_THIN, TILE_2D_THICK, TILE_2D_THIN, TILE_LINEAR_ALIGNED,
    TILE_LINEAR_SPECIAL,
};

const TILE_SIDE: u32 = 8;
const THICK_TILE_SLICES: u32 = 4;
pub const BANKS: u32 = 4;
pub const PIPES: u32 = 2;
const BANK_PIPE_BITS: u32 = 3;
const PIPE_BITS: u32 = 1;
const PIPE_INTERLEAVE_BITS: u32 = 8;
const BANK_ROTATION: u32 = PIPES * ((BANKS >> 1) - 1);

pub fn tile_thickness(tile_mode: u32) -> u32 {
    match tile_mode {
        TILE_1D_THICK | TILE_2D_THICK => THICK_TILE_SLICES,
        _ => 1,
    }
}

/// One mip level as the addressing sees it. An element is a pixel, or a 4x4
/// block of a compressed format.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NlTiling {
    pub tile_mode: u32,
    pub bits: u32,
    /// Laid out size in elements.
    pub pitch: u32,
    pub height: u32,
    /// Depth buffers order the pixels of a tile in their own way.
    pub depth_order: bool,
    pub pipe_swizzle: u32,
    pub bank_swizzle: u32,
}

impl NlTiling {
    pub fn set_swizzle(&mut self, swizzle: u32) {
        self.pipe_swizzle = (swizzle >> 8) & 1;
        self.bank_swizzle = (swizzle >> 9) & 3;
    }

    /// Byte offset of an element within the level, or nothing for a tile mode
    /// that is not known.
    pub fn offset(&self, x: u32, y: u32, slice: u32) -> Option<u32> {
        match self.tile_mode {
            TILE_LINEAR_ALIGNED | TILE_LINEAR_SPECIAL => {
                let rows = u64::from(slice) * u64::from(self.height) + u64::from(y);
                let elements = rows * u64::from(self.pitch) + u64::from(x);
                Some((elements * u64::from(self.bits) / 8) as u32)
            }
            TILE_1D_THIN | TILE_1D_THICK => Some(self.micro_offset(x, y, slice)),
            TILE_2D_THIN | TILE_2D_THICK => Some(self.macro_offset(x, y, slice)),
            _ => None,
        }
    }

    /// Bytes of one layer of tiles.
    fn tile_slice_bytes(&self) -> u64 {
        u64::from(self.height)
            * u64::from(self.pitch)
            * u64::from(tile_thickness(self.tile_mode) * self.bits)
            / 8
    }

    #[inline(always)]
    pub fn micro_offset(&self, x: u32, y: u32, slice: u32) -> u32 {
        let thickness = tile_thickness(self.tile_mode);
        let tile_bytes = u64::from(TILE_SIDE * TILE_SIDE * thickness * self.bits / 8);
        let tile = u64::from(x >> 3) + u64::from(self.pitch >> 3) * u64::from(y >> 3);
        let layer = if thickness == 1 {
            u64::from(slice)
        } else {
            u64::from(slice >> 2)
        };
        let in_tile_slice = if thickness == 1 { 0 } else { slice & 3 };
        let index = pixel_index(x, y, self.bits, self.depth_order) + in_tile_slice * 64;
        (tile * tile_bytes + layer * self.tile_slice_bytes() + u64::from((index * self.bits) >> 3))
            as u32
    }

    /// The pipe and bank of a tile follow its place in the macro tile, then
    /// rotate with the slice and the swizzle. The slices of a thick tile share
    /// one place.
    #[inline(always)]
    pub fn macro_offset(&self, x: u32, y: u32, slice: u32) -> u32 {
        let thickness = tile_thickness(self.tile_mode);
        let tile_slice = if thickness == 1 { slice } else { slice >> 2 };
        let in_tile_slice = if thickness == 1 { 0 } else { slice & 3 };
        let pipe = ((y >> 3) ^ (x >> 3)) & 1;
        let bank_rows = (y >> 4) & 3;
        let bank = (((bank_rows >> 1) | (bank_rows << 1)) ^ (x >> 3)) & 3;
        let swizzle = self.pipe_swizzle + PIPES * self.bank_swizzle;
        let bank_pipe = ((pipe + PIPES * bank)
            ^ swizzle.wrapping_add(tile_slice.wrapping_mul(BANK_ROTATION)))
            & 7;

        let macro_pitch = TILE_SIDE * BANKS;
        let macro_height = TILE_SIDE * PIPES;
        let macro_bytes = u64::from((self.bits * macro_height * macro_pitch * thickness) >> 3);
        let macro_tile = u64::from(x >> 5) + u64::from(self.pitch >> 5) * u64::from(y >> 4);
        let start = macro_tile * macro_bytes + u64::from(tile_slice) * self.tile_slice_bytes();
        let index = pixel_index(x, y, self.bits, self.depth_order) + in_tile_slice * 64;
        let within = (start >> BANK_PIPE_BITS) + u64::from((index * self.bits) >> 3);

        let low_mask = (1u64 << PIPE_INTERLEAVE_BITS) - 1;
        let spread = ((within & !low_mask) << BANK_PIPE_BITS) | (within & low_mask);
        let place = ((bank_pipe & 1) << PIPE_INTERLEAVE_BITS)
            | ((bank_pipe >> 1) << (PIPE_BITS + PIPE_INTERLEAVE_BITS));
        spread as u32 | place
    }
}

/// The pixel's place inside its 8x8 tile, which depends on its size.
#[inline(always)]
fn pixel_index(x: u32, y: u32, bits: u32, depth_order: bool) -> u32 {
    let (x0, x1, x2) = (x & 1, (x >> 1) & 1, (x >> 2) & 1);
    let (y0, y1, y2) = (y & 1, (y >> 1) & 1, (y >> 2) & 1);
    if depth_order {
        x0 | (y0 << 1) | (x1 << 2) | (y1 << 3) | (x2 << 4) | (y2 << 5)
    } else {
        match bits {
            8 => x0 | (x1 << 1) | (x2 << 2) | (y1 << 3) | (y0 << 4) | (y2 << 5),
            16 => x0 | (x1 << 1) | (x2 << 2) | (y0 << 3) | (y1 << 4) | (y2 << 5),
            64 => x0 | (y0 << 1) | (x1 << 2) | (x2 << 3) | (y1 << 4) | (y2 << 5),
            128 => y0 | (x0 << 1) | (x1 << 2) | (x2 << 3) | (y1 << 4) | (y2 << 5),
            _ => x0 | (x1 << 1) | (y0 << 2) | (x2 << 3) | (y1 << 4) | (y2 << 5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiling(tile_mode: u32, bits: u32, pitch: u32, height: u32) -> NlTiling {
        NlTiling {
            tile_mode,
            bits,
            pitch,
            height,
            ..Default::default()
        }
    }

    // The offsets come from an independent evaluation of the address rules.
    #[test]
    fn macro_tiled_offsets_follow_the_address_rules() {
        for (bits, pitch, height, x, y, slice, pipe, bank, expected) in [
            (32, 64, 64, 0, 0, 0, 0, 0, 0),
            (32, 64, 64, 1, 0, 0, 0, 0, 4),
            (32, 64, 64, 8, 0, 0, 0, 0, 768),
            (32, 64, 64, 0, 8, 0, 0, 0, 256),
            (32, 64, 64, 17, 19, 0, 0, 0, 4180),
            (32, 64, 64, 63, 63, 0, 0, 0, 14588),
            (32, 64, 64, 33, 40, 0, 0, 0, 11012),
            (32, 64, 64, 5, 5, 1, 0, 0, 17076),
            (32, 64, 64, 5, 5, 3, 0, 0, 50868),
            (32, 64, 64, 40, 21, 0, 1, 2, 6800),
            (32, 64, 64, 40, 21, 2, 1, 3, 40080),
            (8, 128, 32, 100, 25, 0, 0, 0, 3540),
            (16, 64, 32, 50, 30, 0, 0, 0, 2532),
            (64, 32, 32, 31, 31, 0, 0, 0, 6904),
            (128, 32, 32, 20, 13, 0, 1, 0, 5264),
            (64, 64, 16, 45, 3, 5, 0, 1, 47064),
        ] {
            let level = NlTiling {
                pipe_swizzle: pipe,
                bank_swizzle: bank,
                ..tiling(TILE_2D_THIN, bits, pitch, height)
            };
            assert_eq!(level.offset(x, y, slice), Some(expected));
        }
    }

    #[test]
    fn micro_tiled_offsets_follow_the_address_rules() {
        for (bits, pitch, height, x, y, slice, expected) in [
            (8, 32, 16, 9, 3, 0, 89),
            (16, 16, 16, 5, 11, 0, 314),
            (32, 16, 16, 13, 2, 0, 356),
            (64, 8, 8, 7, 7, 0, 504),
            (128, 8, 8, 3, 6, 0, 864),
            (32, 16, 16, 9, 9, 2, 2836),
        ] {
            let level = tiling(TILE_1D_THIN, bits, pitch, height);
            assert_eq!(level.offset(x, y, slice), Some(expected));
        }
    }

    #[test]
    fn thick_tiles_hold_four_slices() {
        let micro = tiling(TILE_1D_THICK, 32, 8, 8);
        assert_eq!(micro.offset(0, 0, 1), Some(256));
        assert_eq!(micro.offset(1, 0, 3), Some(772));
        assert_eq!(micro.offset(0, 0, 4), Some(1024));
        let large = tiling(TILE_2D_THICK, 32, 32, 64);
        assert_eq!(large.offset(0, 0, 1), Some(2048));
        assert_eq!(large.offset(0, 0, 4), Some(33280));
    }

    #[test]
    fn other_tile_modes_have_no_offsets() {
        assert_eq!(tiling(5, 32, 8, 8).offset(0, 0, 0), None);
    }
}
