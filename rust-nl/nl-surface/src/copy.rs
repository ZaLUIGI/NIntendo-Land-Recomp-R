//! Copies one slice of a surface into another, whatever their tiles.

use crate::format::{block_side, element_bits};
use crate::layout::levels;
use crate::surface::*;
use crate::tiling::{NlTiling, PIPES};

const TILE_SIDE: u32 = 8;

/// One slice of one level, and where its bytes are.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NlSurfaceSlice {
    /// Size in elements.
    pub columns: u32,
    pub rows: u32,
    pub slice: u32,
    pub address: u32,
    pub size: u32,
    pub tiling: NlTiling,
}

pub fn view(surface: &NlSurface, level: u32, slice: u32) -> Result<NlSurfaceSlice, String> {
    let shape = &surface.description;
    let bits = element_bits(shape.format).filter(|_| shape.aa == 0);
    let bits = bits.ok_or_else(|| {
        let (format, aa) = (shape.format, shape.aa);
        format!("unsupported format {format} with sample mode {aa}")
    })?;
    let side = block_side(shape.format);
    let extent = |size: u32| size.checked_shr(level).unwrap_or(0).max(1).div_ceil(side);
    let mut view = NlSurfaceSlice {
        columns: extent(shape.width),
        rows: extent(shape.height),
        slice,
        ..Default::default()
    };
    if level == 0 {
        view.address = surface.image_address;
        view.size = surface.image_size;
        view.tiling = first_level_tiling(surface, view.rows);
        view.tiling.set_swizzle(shape.swizzle);
    } else {
        let stored = levels(shape).map(|(_, levels)| levels).unwrap_or_default();
        let found = stored
            .get(level as usize)
            .ok_or_else(|| format!("no mip level {level}"))?;
        let macro_tiled = stored[1].tile_mode == TILE_2D_THIN;
        view.address = surface.mip_data(macro_tiled).wrapping_add(found.offset);
        view.size = found.size;
        view.tiling.tile_mode = found.tile_mode;
        view.tiling.pitch = found.pitch;
        view.tiling.height = found.height;
        if macro_tiled {
            view.tiling.set_swizzle(surface.mip_swizzle());
        }
    }
    view.tiling.bits = bits;
    view.tiling.depth_order = shape.is_depth_buffer();
    if view.tiling.pitch < view.columns {
        return Err(format!("pitch {} is below the width", view.tiling.pitch));
    }
    Ok(view)
}

/// The first level has the pitch the structure gives, not the usual one.
fn first_level_tiling(surface: &NlSurface, rows: u32) -> NlTiling {
    let tile_mode = surface.description.tile_mode;
    let tile_rows = match tile_mode {
        TILE_1D_THIN => TILE_SIDE,
        TILE_2D_THIN => TILE_SIDE * PIPES,
        _ => 1,
    };
    NlTiling {
        tile_mode,
        pitch: surface.pitch,
        height: rows.next_multiple_of(tile_rows),
        ..Default::default()
    }
}

/// Stretches the picture if the sizes differ.
pub fn copy(
    from: &NlSurfaceSlice,
    input: &[u8],
    to: &NlSurfaceSlice,
    output: &mut [u8],
) -> Result<(), String> {
    let bytes = from.tiling.bits as usize / 8;
    let misfit = || {
        let (from, to) = (from.tiling.tile_mode, to.tiling.tile_mode);
        format!("tile modes {from} and {to} do not fit their image data")
    };
    let scale =
        |at: u32, from: u32, to: u32| (u64::from(from) * u64::from(at) / u64::from(to)) as u32;
    for row in 0..to.rows {
        let from_row = scale(row, from.rows, to.rows);
        for column in 0..to.columns {
            let from_column = scale(column, from.columns, to.columns);
            let read = from.tiling.offset(from_column, from_row, from.slice);
            let write = to.tiling.offset(column, row, to.slice);
            let element = read.and_then(|at| input.get(at as usize..)?.get(..bytes));
            let place = write.and_then(|at| output.get_mut(at as usize..)?.get_mut(..bytes));
            let (Some(element), Some(place)) = (element, place) else {
                return Err(misfit());
            };
            place.copy_from_slice(element);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pictures::{Stored, flat};

    /// Copies a linear picture into a level of a tiled surface and reads the
    /// surface back.
    fn check_copy(linear: NlSurfaceShape, tiled: NlSurfaceShape, level: u32, in_pointer: u32) {
        let source = Stored::new(linear, 0);
        let mut target = Stored::new(tiled, in_pointer);
        let from = view(&source.surface, 0, 0).unwrap();
        let to = view(&target.surface, level, 0).unwrap();
        let bytes = if level == 0 {
            &mut target.image
        } else {
            let start = (to.address - target.surface.mip_data(true)) as usize;
            &mut target.mips[start..]
        };
        copy(&from, &source.image, &to, bytes).unwrap();
        let expected = source.decode().unwrap().levels.remove(0);
        let written = target.decode().unwrap().levels.remove(level as usize);
        assert_eq!(written, expected);
    }

    #[test]
    fn pictures_survive_tiling() {
        let tiled = |shape, tile_mode| NlSurfaceShape { tile_mode, ..shape };
        let bytes = flat(128, 32, 0x01);
        check_copy(bytes, tiled(bytes, TILE_2D_THIN), 0, 0);
        let blocks = flat(64, 64, 0x31);
        check_copy(blocks, tiled(blocks, TILE_1D_THIN), 0, 0);
    }

    #[test]
    fn mip_levels_are_found_with_their_swizzle() {
        let chain = |width, tile_mode, swizzle| NlSurfaceShape {
            mip_levels: 3,
            tile_mode,
            swizzle,
            ..flat(width, width, 0x1A)
        };
        check_copy(flat(32, 32, 0x1A), chain(64, TILE_1D_THIN, 0), 1, 0);
        check_copy(
            flat(64, 64, 0x1A),
            chain(128, TILE_2D_THIN, 0x300),
            1,
            0x300,
        );
        check_copy(flat(64, 64, 0x1A), chain(128, TILE_2D_THIN, 0x30300), 1, 0);
    }

    #[test]
    fn what_cannot_be_copied_is_named() {
        let surface = Stored::new(flat(32, 32, 0x1A), 0).surface;
        assert!(view(&surface, 3, 0).unwrap_err().contains("no mip level 3"));
        let narrow = NlSurface {
            pitch: 8,
            ..surface
        };
        assert!(view(&narrow, 0, 0).unwrap_err().contains("below the width"));
        let whole = view(&surface, 0, 0).unwrap();
        let error = copy(&whole, &[0; 64], &whole, &mut [0; 64]).unwrap_err();
        assert!(error.contains("do not fit"));
    }
}
