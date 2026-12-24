//! Sizes and places of a surface's mip levels, as the console's own graphics
//! library works them out. The numbers follow Decaf's address library for the
//! Wii U's chip: 2 pipes, 4 banks, 256 bytes to a pipe, 2048 to a split.

use crate::format::{block_side, element_bits};
use crate::surface::*;
use crate::tiling::{BANKS, PIPES, tile_thickness};

const PIPE_INTERLEAVE_BYTES: u32 = 256;
const SAMPLE_SPLIT_BYTES: u32 = 2048;
const TILE_SIDE: u32 = 8;
const MAX_LEVELS: u32 = 14;
const SWIZZLE_LEVEL_MASK: u32 = 0x00FF_0000;
const SWIZZLE_ALL_LEVELS: u32 = 0x000D_0000;

/// What the console's library writes back into the structure.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NlSurfaceLayout {
    pub tile_mode: u32,
    pub swizzle: u32,
    pub image_size: u32,
    pub mip_size: u32,
    pub alignment: u32,
    pub pitch: u32,
    pub mip_levels: u32,
    pub mip_offsets: [u32; 13],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlLayoutError {
    Dimension,
    Format,
    Samples,
    TileMode,
    Overflow,
}

/// How one level is stored. The first starts at the image pointer; the others
/// are `offset` bytes past the mip pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub tile_mode: u32,
    /// Laid out size in elements.
    pub pitch: u32,
    pub height: u32,
    pub slices: u32,
    pub size: u32,
    pub offset: u32,
}

/// The layout of a new surface, for which the default tile mode is still to be
/// settled.
pub fn new_surface(shape: &NlSurfaceShape) -> Result<NlSurfaceLayout, NlLayoutError> {
    Ok(compute(shape)?.0)
}

impl NlSurface {
    /// Where the bytes of the mip levels start.
    pub fn mip_start(&self) -> u32 {
        let macro_tiled = self.mip_data(true) != self.mip_address
            && levels(&self.description).is_ok_and(|(_, levels)| {
                levels.get(1).is_some_and(|l| l.tile_mode == TILE_2D_THIN)
            });
        self.mip_data(macro_tiled)
    }
}

/// The layout of a surface that has its tile mode, with every level's place.
pub fn levels(shape: &NlSurfaceShape) -> Result<(NlSurfaceLayout, Vec<Level>), NlLayoutError> {
    if shape.aa == 0 && shape.dim <= DIM_2D_ARRAY && shape.tile_mode == TILE_DEFAULT {
        return Err(NlLayoutError::TileMode);
    }
    compute(shape)
}

#[derive(Clone, Copy)]
struct Stored {
    tile_mode: u32,
    pitch: u32,
    height: u32,
    slices: u32,
    size: u32,
    base_align: u32,
    pitch_align: u32,
    height_align: u32,
}

impl Stored {
    fn at(&self, offset: u32) -> Level {
        Level {
            tile_mode: self.tile_mode,
            pitch: self.pitch,
            height: self.height,
            slices: self.slices,
            size: self.size,
            offset,
        }
    }
}

fn is_macro_tiled(tile_mode: u32) -> bool {
    tile_mode == TILE_2D_THIN || tile_mode == TILE_2D_THICK
}

fn micro_tiled(tile_mode: u32) -> u32 {
    if tile_mode == TILE_2D_THICK {
        TILE_1D_THICK
    } else {
        TILE_1D_THIN
    }
}

fn align(value: u32, to: u32) -> Result<u32, NlLayoutError> {
    value
        .checked_next_multiple_of(to)
        .ok_or(NlLayoutError::Overflow)
}

fn byte_size(factors: [u32; 3], bits: u32) -> Result<u32, NlLayoutError> {
    let elements = factors
        .iter()
        .try_fold(1u64, |size, &factor| size.checked_mul(factor.into()));
    elements
        .and_then(|size| size.checked_mul((bits / 8).into()))
        .and_then(|size| size.try_into().ok())
        .ok_or(NlLayoutError::Overflow)
}

/// Alignment of the start, the pitch and the height.
fn alignments(tile_mode: u32, bits: u32) -> (u32, u32, u32) {
    let thickness = tile_thickness(tile_mode);
    match tile_mode {
        TILE_1D_THIN | TILE_1D_THICK => {
            let pitch = (PIPE_INTERLEAVE_BYTES / bits / thickness).max(TILE_SIDE);
            (PIPE_INTERLEAVE_BYTES, pitch, TILE_SIDE)
        }
        TILE_2D_THIN | TILE_2D_THICK => {
            let macro_width = TILE_SIDE * BANKS;
            let macro_height = TILE_SIDE * PIPES;
            let tiles_across = PIPE_INTERLEAVE_BYTES / bits / (TILE_SIDE * thickness);
            let pitch = macro_width * tiles_across.max(1);
            let base = thickness * macro_height * bits * pitch / 8;
            let tile_bytes = thickness * bits * TILE_SIDE * TILE_SIDE / 8;
            let splits = (tile_bytes / SAMPLE_SPLIT_BYTES).max(1);
            (
                base.max(PIPE_INTERLEAVE_BYTES) / splits,
                pitch,
                macro_height,
            )
        }
        _ => {
            let pitch = (TILE_SIDE * PIPE_INTERLEAVE_BYTES / bits).max(64);
            (PIPE_INTERLEAVE_BYTES, pitch, 1)
        }
    }
}

/// Width and height of a level in pixels, and its slices.
pub fn level_extent(shape: &NlSurfaceShape, level: u32) -> (u32, u32, u32) {
    let halved = |size: u32| (size >> level).max(1);
    let height = match shape.dim {
        DIM_1D | DIM_1D_ARRAY => 1,
        _ => halved(shape.height),
    };
    let slices = match shape.dim {
        DIM_3D => halved(shape.depth),
        DIM_CUBE => shape.depth.max(CUBE_FACES),
        DIM_1D_ARRAY | DIM_2D_ARRAY => shape.depth.max(1),
        _ => 1,
    };
    (halved(shape.width), height, slices)
}

fn store_level(
    shape: &NlSurfaceShape,
    bits: u32,
    tile_mode: u32,
    level: u32,
) -> Result<Stored, NlLayoutError> {
    let side = block_side(shape.format);
    let (width, height, mut slices) = level_extent(shape, level);
    let mut width = width.div_ceil(side);
    let mut height = height.div_ceil(side);
    let (base_align, pitch_align, height_align) = if tile_mode == TILE_LINEAR_SPECIAL {
        (1, 1, 1)
    } else {
        // The chip stores every level below the first in powers of two.
        if level != 0 {
            width = width.next_power_of_two();
            height = height.next_power_of_two();
            if shape.dim != DIM_CUBE {
                slices = slices.next_power_of_two();
            }
        }
        slices = align(slices, tile_thickness(tile_mode))?;
        alignments(tile_mode, bits)
    };
    let pitch = align(width, pitch_align)?;
    let height = align(height, height_align)?;
    Ok(Stored {
        tile_mode,
        pitch,
        height,
        slices,
        size: byte_size([pitch, height, slices], bits)?,
        base_align,
        pitch_align,
        height_align,
    })
}

fn level_count(shape: &NlSurfaceShape) -> u32 {
    let mut largest = shape.width.max(1);
    if shape.dim != DIM_1D && shape.dim != DIM_1D_ARRAY {
        largest = largest.max(shape.height);
    }
    if shape.dim == DIM_3D {
        largest = largest.max(shape.depth);
    }
    shape
        .mip_levels
        .clamp(1, MAX_LEVELS)
        .min(largest.ilog2() + 1)
}

fn default_tile_mode(shape: &NlSurfaceShape) -> u32 {
    if shape.dim == DIM_1D && !shape.is_depth_buffer() {
        TILE_LINEAR_ALIGNED
    } else if shape.dim == DIM_3D && shape.usage & USE_COLOR_BUFFER == 0 {
        TILE_2D_THICK
    } else {
        TILE_2D_THIN
    }
}

fn check(shape: &NlSurfaceShape) -> Result<u32, NlLayoutError> {
    if shape.aa != 0 {
        return Err(NlLayoutError::Samples);
    }
    if shape.dim > DIM_2D_ARRAY {
        return Err(NlLayoutError::Dimension);
    }
    match shape.tile_mode {
        TILE_DEFAULT | TILE_LINEAR_ALIGNED | TILE_1D_THIN | TILE_1D_THICK | TILE_2D_THIN
        | TILE_2D_THICK | TILE_LINEAR_SPECIAL => {}
        _ => return Err(NlLayoutError::TileMode),
    }
    element_bits(shape.format).ok_or(NlLayoutError::Format)
}

fn compute(shape: &NlSurfaceShape) -> Result<(NlSurfaceLayout, Vec<Level>), NlLayoutError> {
    let bits = check(shape)?;
    let chosen = shape.tile_mode == TILE_DEFAULT;
    let mut tile_mode = if chosen {
        default_tile_mode(shape)
    } else {
        shape.tile_mode
    };
    let mut swizzle = shape.swizzle & !SWIZZLE_LEVEL_MASK;
    let mut first = store_level(shape, bits, tile_mode, 0)?;
    if is_macro_tiled(tile_mode) {
        let small = shape.width < first.pitch_align && shape.height < first.height_align;
        if chosen && small {
            tile_mode = micro_tiled(tile_mode);
            first = store_level(shape, bits, tile_mode, 0)?;
        } else {
            swizzle |= SWIZZLE_ALL_LEVELS;
        }
    }
    let mut layout = NlSurfaceLayout {
        tile_mode,
        swizzle,
        image_size: first.size,
        alignment: first.base_align,
        pitch: first.pitch,
        mip_levels: level_count(shape),
        ..Default::default()
    };
    let mut levels = vec![first.at(0)];
    place_mips(shape, bits, &mut layout, &mut levels)?;
    Ok((layout, levels))
}

/// Puts the levels below the first one after another. Those smaller than a
/// macro tile, and all after them, have plain tiles.
fn place_mips(
    shape: &NlSurfaceShape,
    bits: u32,
    layout: &mut NlSurfaceLayout,
    levels: &mut Vec<Level>,
) -> Result<(), NlLayoutError> {
    let mut tile_mode = layout.tile_mode;
    let mut end = u64::from(layout.image_size);
    for level in 1..layout.mip_levels {
        let mut stored = store_level(shape, bits, tile_mode, level)?;
        let mut pad = 0;
        if is_macro_tiled(tile_mode) {
            let side = block_side(shape.format);
            let extent = |size: u32| (size >> level).max(1).div_ceil(side).next_power_of_two();
            if extent(shape.width) < stored.pitch_align
                || extent(shape.height) < stored.height_align
            {
                tile_mode = micro_tiled(tile_mode);
                stored = store_level(shape, bits, tile_mode, level)?;
                layout.swizzle = (level << 16) | (layout.swizzle & !SWIZZLE_LEVEL_MASK);
                if level > 1 {
                    pad = u64::from(layout.swizzle & 0xFFFF);
                }
            }
        }
        // The first of these levels lies at the mip pointer, but its offset
        // counts from the image.
        let previous = u64::from(levels[level as usize - 1].size);
        let align = u64::from(stored.base_align);
        let offset = end + pad + (align - previous % align) % align;
        let field = u32::try_from(offset).map_err(|_| NlLayoutError::Overflow)?;
        layout.mip_offsets[level as usize - 1] = field;
        let start = if level == 1 { 0 } else { field };
        levels.push(stored.at(start));
        end = u64::from(start) + u64::from(stored.size);
    }
    if layout.mip_levels > 1 {
        let last = levels[levels.len() - 1].size;
        layout.mip_size = layout.mip_offsets[layout.mip_levels as usize - 2]
            .checked_add(last)
            .ok_or(NlLayoutError::Overflow)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(fields: [u32; 10]) -> NlSurfaceShape {
        let [
            dim,
            width,
            height,
            depth,
            mip_levels,
            format,
            aa,
            usage,
            tile_mode,
            swizzle,
        ] = fields;
        NlSurfaceShape {
            dim,
            width,
            height,
            depth,
            mip_levels,
            format,
            aa,
            usage,
            tile_mode,
            swizzle,
        }
    }

    fn layout(fields: [u32; 10]) -> NlSurfaceLayout {
        new_surface(&shape(fields)).unwrap()
    }

    fn single(
        tile_mode: u32,
        swizzle: u32,
        size: u32,
        alignment: u32,
        pitch: u32,
    ) -> NlSurfaceLayout {
        NlSurfaceLayout {
            tile_mode,
            swizzle,
            image_size: size,
            alignment,
            pitch,
            mip_levels: 1,
            ..Default::default()
        }
    }

    // The expected layouts were taken from Decaf's address library.
    #[test]
    fn single_level_layouts_match_the_console() {
        let small_2d = [1, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(small_2d), single(2, 0, 256, 256, 8));
        let small_byte = [1, 4, 4, 1, 1, 0x01, 0, 1, 0, 0];
        assert_eq!(layout(small_byte), single(2, 0, 256, 256, 32));
        let large = [1, 64, 64, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(large), single(4, 0xD0000, 16384, 2048, 64));
        let line = [0, 4, 1, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(line), single(1, 0, 256, 256, 64));
        let line_array = [4, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(line_array), single(2, 0, 256, 256, 8));
        let array = [5, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(array), single(2, 0, 256, 256, 8));
        let volume = [2, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0];
        assert_eq!(layout(volume), single(3, 0, 1024, 256, 8));
        let micro = [1, 16, 8, 1, 1, 0x1A, 0, 1, 2, 0];
        assert_eq!(layout(micro), single(2, 0, 512, 256, 16));
        let packed = [1, 16, 8, 1, 1, 0x1A, 0, 1, 16, 0xD1234];
        assert_eq!(layout(packed), single(16, 0x1234, 512, 1, 16));
    }

    #[test]
    fn a_cube_has_at_least_six_faces() {
        let cube = |depth| layout([3, 4, 4, depth, 1, 0x1A, 0, 1, 0, 0]);
        assert_eq!(cube(6), single(2, 0, 1536, 256, 8));
        assert_eq!(cube(1), cube(6));
    }

    #[test]
    fn mip_chains_match_the_console() {
        let small = layout([1, 4, 4, 1, 13, 0x07, 0, 1, 2, 0]);
        assert_eq!(
            (small.image_size, small.mip_size, small.mip_levels),
            (256, 512, 3)
        );
        assert_eq!(small.mip_offsets[0], 256);

        let blocks = layout([1, 512, 512, 1, 10, 0x34, 0, 1, 4, 0]);
        assert_eq!((blocks.image_size, blocks.mip_size), (131072, 46080));
        assert_eq!((blocks.alignment, blocks.pitch), (4096, 128));
        assert_eq!((blocks.mip_levels, blocks.swizzle), (10, 0x30000));
        assert_eq!(blocks.mip_offsets[0], 131072);
        assert_eq!(blocks.mip_offsets[2], 40960);
        assert_eq!(blocks.mip_offsets[8], 45568);

        let flat = layout([1, 256, 2, 1, 13, 0x080E, 0, 1, 4, 0]);
        assert_eq!((flat.tile_mode, flat.image_size), (4, 16384));
        assert_eq!(
            (flat.alignment, flat.pitch, flat.mip_levels),
            (2048, 256, 9)
        );
    }

    #[test]
    fn levels_below_the_first_are_padded_to_powers_of_two() {
        let (_, levels) = levels(&shape([1, 3072, 256, 1, 12, 0x31, 0, 1, 4, 0])).unwrap();
        assert_eq!(
            [levels[0].pitch, levels[1].pitch, levels[2].pitch],
            [768, 512, 256]
        );
        assert_eq!(levels[2].tile_mode, TILE_2D_THIN);
    }

    #[test]
    fn unknown_surfaces_are_refused() {
        let error = |fields| new_surface(&shape(fields)).unwrap_err();
        assert_eq!(
            error([1, 4, 4, 1, 1, 0x1A, 1, 1, 0, 0]),
            NlLayoutError::Samples
        );
        assert_eq!(
            error([1, 4, 4, 1, 1, 0x1A, 0, 1, 5, 0]),
            NlLayoutError::TileMode
        );
        assert_eq!(
            error([1, 4, 4, 1, 1, 0x24, 0, 1, 0, 0]),
            NlLayoutError::Format
        );
        assert_eq!(
            error([6, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0]),
            NlLayoutError::Dimension
        );
        let endless = [1, u32::MAX, u32::MAX, 1, 1, 0x1A, 0, 1, 1, 0];
        assert_eq!(error(endless), NlLayoutError::Overflow);
    }

    #[test]
    fn a_stored_surface_must_have_its_tile_mode() {
        let unsettled = shape([1, 4, 4, 1, 1, 0x1A, 0, 1, 0, 0]);
        assert_eq!(levels(&unsettled), Err(NlLayoutError::TileMode));
    }
}
