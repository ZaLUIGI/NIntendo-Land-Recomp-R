//! Surfaces for the tests, filled pixel by pixel through the tiling rules.

use crate::format::element_bits;
use crate::layout::{Level, levels};
use crate::surface::*;
use crate::texture::{Texture, decode, tiling};

pub fn flat(width: u32, height: u32, format: u32) -> NlSurfaceShape {
    NlSurfaceShape {
        dim: DIM_2D,
        width,
        height,
        depth: 1,
        mip_levels: 1,
        format,
        usage: 1,
        tile_mode: TILE_LINEAR_ALIGNED,
        ..Default::default()
    }
}

/// Different for near pixels, slices and levels.
fn sample(level: usize, slice: u32, x: u32, y: u32, byte: usize) -> u8 {
    let place = level as u32 * 101 + slice * 53 + y * 17 + x * 3;
    (place + (x >> 4) * 7 + byte as u32 * 29) as u8
}

pub struct Stored {
    pub surface: NlSurface,
    pub levels: Vec<Level>,
    pub image: Vec<u8>,
    pub mips: Vec<u8>,
}

impl Stored {
    pub fn new(shape: NlSurfaceShape, swizzle_in_mip_pointer: u32) -> Self {
        let bits = element_bits(shape.format).unwrap();
        let (layout, levels) = levels(&shape).unwrap();
        let mut image = vec![0; layout.image_size as usize];
        let mut mips = vec![0; layout.mip_size as usize];
        for (number, level) in levels.iter().enumerate() {
            let swizzled = number == 0 || level.tile_mode == TILE_2D_THIN;
            let swizzle = if swizzled { shape.swizzle } else { 0 };
            let tiling = tiling(&shape, level, bits, swizzle);
            let target = if number == 0 { &mut image } else { &mut mips };
            for slice in 0..level.slices {
                for (y, x) in (0..level.height).flat_map(|y| (0..level.pitch).map(move |x| (y, x)))
                {
                    let start = (level.offset + tiling.offset(x, y, slice).unwrap()) as usize;
                    let element = &mut target[start..start + bits as usize / 8];
                    for (byte, value) in element.iter_mut().enumerate() {
                        *value = sample(number, slice, x, y, byte);
                    }
                }
            }
        }
        let surface = NlSurface {
            description: shape,
            pitch: layout.pitch,
            image_size: layout.image_size,
            image_address: 0x1000_0000,
            mip_size: layout.mip_size,
            mip_address: 0x2000_0000 | swizzle_in_mip_pointer,
        };
        Self {
            surface,
            levels,
            image,
            mips,
        }
    }

    pub fn decode(&self) -> Result<Texture, String> {
        decode(&self.surface, &self.image, &self.mips)
    }
}

pub fn check_picture(stored: &Stored, element_bytes: u32) -> Texture {
    let texture = stored.decode().unwrap();
    assert_eq!(texture.levels.len(), stored.levels.len());
    for (number, level) in texture.levels.iter().enumerate() {
        let columns = level.row_bytes / element_bytes;
        assert_eq!(
            level.data.len() as u32,
            level.row_bytes * level.rows * level.slices
        );
        for (index, element) in level.data.chunks_exact(element_bytes as usize).enumerate() {
            let index = index as u32;
            let (row, x) = (index / columns, index % columns);
            let (slice, y) = (row / level.rows, row % level.rows);
            for (byte, value) in element.iter().enumerate() {
                assert_eq!(*value, sample(number, slice, x, y, byte));
            }
        }
    }
    texture
}
