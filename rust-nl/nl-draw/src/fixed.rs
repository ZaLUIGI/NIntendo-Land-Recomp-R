//! The state a draw takes from registers: tests, blending, targets and the
//! part of the screen. Registers no call has set hold GX2's defaults.

use crate::capture::TARGET_BYTES;
use crate::guest::{read_words, slice_or_read};
use crate::state::{NlDrawState, TARGETS, arguments};
use nl_guest::Memory;
use nl_render::api::{NlBlend, NlDepthBias, NlImage, NlPipelineState, NlStencilFace};
use nl_surface::{NlSurface, SURFACE_BYTES};

const ALWAYS: u8 = 7;
const FILL_FACES: u8 = 2;
const ALL_CHANNELS: u32 = 0xF;
const INTEGER_FORMAT_FLAG: u32 = 0x100;
const LAST_BLEND_FACTOR: u32 = 20;
const LAST_BLEND_OP: u32 = 4;
const LARGEST_TARGET: u32 = 16384;
/// The scale register counts sixteenths of a pixel.
const BIAS_SCALE_PER_PIXEL: f32 = 16.0;

/// GX2 clips depth to -w..w, PC APIs to 0..w. The vertex shader ends with
/// z = z * x + w * y.
pub const DEPTH_ADJUSTMENT: [f32; 4] = [0.5, 0.5, 0.0, 0.0];

/// The registers of one draw, already set apart from the pointers.
pub struct Fixed {
    pub pipeline: NlPipelineState,
    pub colors: [NlImage; TARGETS],
    pub depth: NlImage,
    pub viewport: [f32; 6],
    pub scissor: [u32; 4],
    pub blend_constant: [f32; 4],
    pub stencil_reference: u8,
    /// Function and reference, the pixel stage's parameters.
    pub alpha_test: [f32; 4],
}

/// `outputs` are the colour targets the pixel shader writes.
///
/// # Safety
/// The pointers in `state` must be as its fields say.
pub unsafe fn read(
    memory: &dyn Memory,
    state: &NlDrawState,
    topology: u8,
    outputs: &[u32],
) -> Result<Fixed, String> {
    let mut pipeline = NlPipelineState {
        topology,
        fill: FILL_FACES,
        depth_compare: ALWAYS,
        ..Default::default()
    };
    unsafe {
        let stencil_reference = set_depth_stencil(state, &mut pipeline);
        set_polygons(state, &mut pipeline);
        set_colors(state, &mut pipeline)?;
        let colors = color_targets(memory, state, &pipeline, outputs)?;
        for (blend, target) in pipeline.color.iter_mut().zip(&colors) {
            // Integer colour targets hold raw bits (for example compressed blocks)
            // and hardware never blends them, even when mapped to a float target.
            if target.format & INTEGER_FORMAT_FLAG != 0 {
                blend.enabled = false;
            }
        }
        Ok(Fixed {
            colors,
            depth: depth_target(memory, state, &pipeline)?,
            pipeline,
            viewport: viewport(state)?,
            scissor: arguments(state.scissor).unwrap_or([0, 0, LARGEST_TARGET, LARGEST_TARGET]),
            blend_constant: arguments(state.blend_constant)
                .unwrap_or([0; 4])
                .map(f32::from_bits),
            stencil_reference,
            alpha_test: match arguments(state.alpha_test) {
                Some([enabled, compare, reference]) if enabled != 0 => {
                    [(compare & 7) as f32, f32::from_bits(reference), 0.0, 0.0]
                }
                _ => [f32::from(ALWAYS), 0.0, 0.0, 0.0],
            },
        })
    }
}

/// Returns the stencil reference. The PC APIs have one for both faces.
unsafe fn set_depth_stencil(state: &NlDrawState, pipeline: &mut NlPipelineState) -> u8 {
    const DEFAULTS: [u32; 13] = [1, 1, 1, 0, 0, 7, 2, 2, 2, 7, 2, 2, 2];
    let args = unsafe { arguments(state.depth_stencil) }.unwrap_or(DEFAULTS);
    let [depth, write, compare, stencil, two_sided, faces @ ..] = args;
    if depth != 0 {
        pipeline.depth_test = true;
        pipeline.depth_write = write != 0;
        pipeline.depth_compare = (compare & 7) as u8;
    }
    let unused = NlStencilFace {
        compare: ALWAYS,
        ..Default::default()
    };
    (pipeline.stencil_front, pipeline.stencil_back) = (unused, unused);
    if stencil == 0 {
        return 0;
    }
    let face = |[compare, pass, depth_fail, fail]: [u32; 4]| NlStencilFace {
        compare: (compare & 7) as u8,
        pass: (pass & 7) as u8,
        depth_fail: (depth_fail & 7) as u8,
        fail: (fail & 7) as u8,
    };
    let [a, b, c, d, back @ ..] = faces;
    pipeline.stencil_test = true;
    pipeline.stencil_front = face([a, b, c, d]);
    pipeline.stencil_back = if two_sided != 0 {
        face(back)
    } else {
        pipeline.stencil_front
    };
    let masks: [u32; 6] =
        unsafe { arguments(state.stencil_mask) }.unwrap_or([0xFF, 0xFF, 1, 0xFF, 0xFF, 1]);
    pipeline.stencil_compare_mask = masks[0] as u8;
    pipeline.stencil_write_mask = masks[1] as u8;
    masks[2] as u8
}

/// PC APIs have one fill mode and one bias, so they come from a face that is
/// not culled.
unsafe fn set_polygons(state: &NlDrawState, pipeline: &mut NlPipelineState) {
    let Some(args) = (unsafe { arguments::<8>(state.polygon_control) }) else {
        return;
    };
    let [
        front_face,
        cull_front,
        cull_back,
        set_modes,
        modes @ ..,
        front_bias,
        back_bias,
    ] = args;
    let culls_front = usize::from(cull_front != 0);
    pipeline.front_face = u8::from(front_face != 0);
    pipeline.cull = culls_front as u8 | u8::from(cull_back != 0) << 1;
    if set_modes != 0 {
        pipeline.fill = modes[culls_front].min(FILL_FACES.into()) as u8;
    }
    if [front_bias, back_bias][culls_front] != 0
        && let Some(offsets) = unsafe { arguments::<5>(state.polygon_offset) }
    {
        let offsets = offsets.map(f32::from_bits);
        pipeline.depth_bias = NlDepthBias {
            constant: offsets[culls_front * 2 + 1],
            slope: offsets[culls_front * 2] / BIAS_SCALE_PER_PIXEL,
            clamp: offsets[4],
        };
    }
}

unsafe fn set_colors(state: &NlDrawState, pipeline: &mut NlPipelineState) -> Result<(), String> {
    let (control, channels) = unsafe {
        (
            arguments(state.color_control),
            arguments(state.channel_masks),
        )
    };
    let [_, blended, _, writes] = control.unwrap_or([0, 0, 0, 1]);
    let channels: [u32; TARGETS] = channels.unwrap_or([ALL_CHANNELS; TARGETS]);
    for (index, color) in pipeline.color.iter_mut().enumerate() {
        color.color_source = 1;
        color.alpha_source = 1;
        if writes == 0 || state.color_buffers[index].is_null() {
            continue;
        }
        color.write_mask = (channels[index] & ALL_CHANNELS) as u8;
        if color.write_mask != 0 && blended >> index & 1 != 0 {
            let args = unsafe { arguments(state.blend_controls[index]) };
            *color = blend(args, color.write_mask)?;
        }
    }
    Ok(())
}

fn blend(args: Option<[u32; 8]>, write_mask: u8) -> Result<NlBlend, String> {
    const SOURCE_OVER: [u32; 8] = [0, 4, 5, 0, 1, 4, 5, 0];
    let [_, source, destination, op, separate, alpha @ ..] = args.unwrap_or(SOURCE_OVER);
    let color = [source, destination, op];
    let alpha = if separate != 0 { alpha } else { color };
    let valid = |[source, destination, op]: [u32; 3]| {
        source.max(destination) <= LAST_BLEND_FACTOR && op <= LAST_BLEND_OP
    };
    if !valid(color) || !valid(alpha) {
        return Err("invalid blend control".into());
    }
    let [color, alpha] = [color, alpha].map(|part| part.map(|value| value as u8));
    Ok(NlBlend {
        enabled: true,
        color_source: color[0],
        color_destination: color[1],
        color_op: color[2],
        alpha_source: alpha[0],
        alpha_destination: alpha[1],
        alpha_op: alpha[2],
        write_mask,
    })
}

/// A target nothing can be written to may be a stale binding, so it is left
/// out unread.
unsafe fn color_targets(
    memory: &dyn Memory,
    state: &NlDrawState,
    pipeline: &NlPipelineState,
    outputs: &[u32],
) -> Result<[NlImage; TARGETS], String> {
    let mut images = [NlImage::default(); TARGETS];
    for (index, image) in images.iter_mut().enumerate() {
        if pipeline.color[index].write_mask == 0 || !outputs.contains(&(index as u32)) {
            continue;
        }
        if let Some([address]) = unsafe { arguments(state.color_buffers[index]) } {
            *image = target(memory, address, state.color_target_bytes[index])
                .map_err(|why| format!("colour target {index}: {why}"))?;
        }
    }
    Ok(images)
}

fn depth_target(
    memory: &dyn Memory,
    state: &NlDrawState,
    pipeline: &NlPipelineState,
) -> Result<NlImage, String> {
    if state.depth_buffer == 0 || !(pipeline.depth_test || pipeline.stencil_test) {
        return Ok(NlImage::default());
    }
    let image = target(memory, state.depth_buffer, state.depth_target_bytes)
        .map_err(|why| format!("depth target: {why}"))?;
    Ok(NlImage {
        depth: true,
        ..image
    })
}

fn target(memory: &dyn Memory, address: u32, snapshot: *const u8) -> Result<NlImage, String> {
    let (surface, mip, first_slice, slice_count) = if !snapshot.is_null() {
        // SAFETY: `snapshot` points to `TARGET_BYTES` valid for the draw call.
        let bytes = unsafe { std::slice::from_raw_parts(snapshot, TARGET_BYTES) };
        let surface = NlSurface::from_guest(bytes.first_chunk().expect("surface bytes"))?;
        let view = &bytes[SURFACE_BYTES..SURFACE_BYTES + 12];
        let word = |i: usize| u32::from_be_bytes(view[i * 4..i * 4 + 4].try_into().unwrap());
        (surface, word(0), word(1), word(2))
    } else {
        let surface = read_surface(memory, address)?;
        let view = address.wrapping_add(SURFACE_BYTES as u32);
        let [mip, first_slice, slice_count] = read_words(memory, view, "render target view")?;
        (surface, mip, first_slice, slice_count)
    };
    let mips = surface.description.mip_levels.max(1);
    let slices = surface.description.depth.max(1);
    let last_slice = u64::from(first_slice) + u64::from(slice_count);
    if mip >= mips || slice_count == 0 || last_slice > slices.into() {
        return Err("render target view is outside its surface".into());
    }
    Ok(image(&surface, mip, first_slice))
}

pub fn read_surface(memory: &dyn Memory, address: u32) -> Result<NlSurface, String> {
    let bytes = slice_or_read(memory, address, SURFACE_BYTES, "surface structure")?;
    NlSurface::from_guest(bytes.first_chunk().expect("all bytes were read"))
}

/// A level and slice of a surface as something to draw to.
pub fn image(surface: &NlSurface, mip: u32, slice: u32) -> NlImage {
    let side = |size: u32| size.checked_shr(mip).unwrap_or(0).max(1);
    NlImage {
        address: surface.image_address,
        mip,
        slice,
        format: surface.description.format,
        width: side(surface.description.width),
        height: side(surface.description.height),
        bound: true,
        depth: false,
    }
}

unsafe fn viewport(state: &NlDrawState) -> Result<[f32; 6], String> {
    let viewport = unsafe { arguments(state.viewport) }.ok_or("no viewport is set")?;
    let viewport = viewport.map(f32::from_bits);
    if viewport.iter().all(|value| value.is_finite()) {
        Ok(viewport)
    } else {
        Err("viewport is not finite".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::{COLOR, DEPTH, TestGame, UNMAPPED};

    fn fixed(game: &TestGame) -> Result<Fixed, String> {
        unsafe { read(&game.ram, &game.state, 2, &[0, 1, 2, 3, 4, 5, 6, 7]) }
    }

    fn game() -> TestGame {
        let mut game = TestGame::new();
        game.surface(COLOR, 0x1A);
        game.write_words(COLOR + 0x7C, &[1]);
        game.surface(DEPTH, 0x11);
        game.write_words(DEPTH + 0x7C, &[1]);
        game.state.color_buffers[0] = [COLOR].as_ptr();
        game.state.color_buffers[1] = [COLOR].as_ptr();
        game.state.depth_buffer = DEPTH;
        game
    }

    #[test]
    fn registers_nobody_set_hold_the_defaults() {
        let fixed = fixed(&game()).unwrap();
        let pipeline = &fixed.pipeline;
        assert!(pipeline.depth_test && pipeline.depth_write && !pipeline.stencil_test);
        assert_eq!((pipeline.depth_compare, pipeline.fill), (1, FILL_FACES));
        assert_eq!(pipeline.color[0].write_mask, 0xF);
        assert!(!pipeline.color[0].enabled);
        assert_eq!(fixed.scissor, [0, 0, 16384, 16384]);
        assert_eq!(fixed.alpha_test, [7.0, 0.0, 0.0, 0.0]);
        assert!(fixed.colors[1].bound && !fixed.colors[2].bound);
        assert!(fixed.depth.bound && fixed.depth.depth);
        assert_eq!((fixed.depth.width, fixed.depth.height), (64, 32));
    }

    #[test]
    fn depth_and_stencil_are_read() {
        let mut game = game();
        let control = [1, 0, 3, 1, 0, 2, 2, 3, 5, 0, 0, 0, 0];
        let masks = [0x0F, 0xF0, 0x80, 1, 2, 3];
        game.state.depth_stencil = control.as_ptr();
        game.state.stencil_mask = masks.as_ptr();
        let one_sided = fixed(&game).unwrap();
        let pipeline = &one_sided.pipeline;
        assert!(pipeline.depth_test && !pipeline.depth_write);
        let front = NlStencilFace {
            compare: 2,
            pass: 2,
            depth_fail: 3,
            fail: 5,
        };
        assert!(pipeline.depth_compare == 3 && pipeline.stencil_front == front);
        assert!(pipeline.stencil_back == front);
        let masks = (pipeline.stencil_compare_mask, pipeline.stencil_write_mask);
        assert_eq!((masks, one_sided.stencil_reference), ((0x0F, 0xF0), 0x80));
        let control = [1, 0, 3, 1, 1, 2, 2, 3, 5, 4, 0, 1, 2];
        game.state.depth_stencil = control.as_ptr();
        let back = fixed(&game).unwrap().pipeline.stencil_back;
        assert_eq!(
            (back.compare, back.pass, back.depth_fail, back.fail),
            (4, 0, 1, 2)
        );
    }

    #[test]
    fn the_face_that_is_drawn_gives_fill_and_bias() {
        let mut game = game();
        let offsets = [-40f32, -3.0, 16.0, 5.0, 0.5].map(f32::to_bits);
        game.state.polygon_offset = offsets.as_ptr();
        let polygons = |game: &mut TestGame, control: [u32; 8]| {
            game.state.polygon_control = control.as_ptr();
            fixed(game).unwrap().pipeline
        };
        let front = polygons(&mut game, [1, 0, 1, 1, 1, 2, 1, 1]);
        assert_eq!((front.cull, front.front_face, front.fill), (2, 1, 1));
        let bias = front.depth_bias;
        assert_eq!((bias.constant, bias.slope, bias.clamp), (-3.0, -2.5, 0.5));
        let back = polygons(&mut game, [0, 1, 0, 1, 1, 2, 1, 1]);
        assert_eq!((back.cull, back.front_face, back.fill), (1, 0, 2));
        assert_eq!(
            (back.depth_bias.constant, back.depth_bias.slope),
            (5.0, 1.0)
        );
        let both = polygons(&mut game, [0, 1, 1, 0, 1, 1, 0, 0]);
        assert_eq!((both.cull, both.fill), (3, 2));
        assert!(both.depth_bias == NlDepthBias::default());
    }

    #[test]
    fn each_target_has_its_blending_and_channels() {
        let mut game = game();
        let (control, masks) = ([0xCC, 2, 0, 1], [7, 0xF, 0, 0, 0, 0, 0, 0]);
        let blend = [1, 4, 5, 0, 0, 1, 1, 3];
        game.state.color_control = control.as_ptr();
        game.state.channel_masks = masks.as_ptr();
        game.state.blend_controls[1] = blend.as_ptr();
        let [first, second, ..] = fixed(&game).unwrap().pipeline.color;
        assert!(first.write_mask == 7 && !first.enabled && second.enabled);
        let alpha = (
            second.alpha_source,
            second.alpha_destination,
            second.alpha_op,
        );
        assert_eq!(alpha, (4, 5, 0));
        let blend = [1, 4, 5, 0, 1, 1, 1, 9];
        game.state.blend_controls[1] = blend.as_ptr();
        assert_eq!(fixed(&game).err().unwrap(), "invalid blend control");
    }

    #[test]
    fn integer_color_targets_never_blend() {
        let mut game = game();
        game.surface(COLOR, 0x11F);
        game.write_words(COLOR + 0x7C, &[1]);
        let control = [0xCC, 3, 0, 1];
        let blend = [1, 4, 5, 0, 0, 1, 1, 3];
        game.state.color_control = control.as_ptr();
        game.state.blend_controls[0] = blend.as_ptr();
        game.state.blend_controls[1] = blend.as_ptr();
        let [first, second, ..] = fixed(&game).unwrap().pipeline.color;
        assert!(!first.enabled && first.write_mask == ALL_CHANNELS as u8);
        assert!(!second.enabled && second.write_mask == ALL_CHANNELS as u8);

        game.surface(COLOR, 0x122);
        game.write_words(COLOR + 0x7C, &[1]);
        let [first, ..] = fixed(&game).unwrap().pipeline.color;
        assert!(!first.enabled && first.write_mask == ALL_CHANNELS as u8);
    }

    #[test]
    fn a_target_without_writes_is_not_read() {
        let mut game = game();
        let (control, unmapped) = ([0xCC, 0, 0, 0], [UNMAPPED]);
        game.state.color_buffers[0] = unmapped.as_ptr();
        let error = fixed(&game).err().unwrap();
        assert_eq!(error, "colour target 0: surface structure is not readable");
        game.state.color_control = control.as_ptr();
        let fixed = fixed(&game).unwrap();
        assert!(!fixed.colors[0].bound && fixed.pipeline.color[1].write_mask == 0);
    }

    #[test]
    fn a_target_the_shader_leaves_alone_is_not_read() {
        let mut game = game();
        let unmapped = [UNMAPPED];
        game.state.color_buffers[1] = unmapped.as_ptr();
        let read = |outputs: &[u32]| unsafe { read(&game.ram, &game.state, 0, outputs) };
        let colors = read(&[0]).unwrap().colors;
        assert!(colors[0].bound && !colors[1].bound);
        assert!(!read(&[]).unwrap().colors[0].bound);
        assert!(read(&[0, 1]).is_err());
    }

    #[test]
    fn bad_views_and_viewports_are_refused() {
        let mut game = game();
        game.write_words(DEPTH + 0x78, &[1, 1]);
        let error = fixed(&game).err().unwrap();
        assert_eq!(
            error,
            "depth target: render target view is outside its surface"
        );
        game.state.depth_buffer = 0;
        assert!(!fixed(&game).unwrap().depth.bound);
        let endless = [f32::INFINITY.to_bits(); 6];
        game.state.viewport = endless.as_ptr();
        assert_eq!(fixed(&game).err().unwrap(), "viewport is not finite");
        game.state.viewport = std::ptr::null();
        assert_eq!(fixed(&game).err().unwrap(), "no viewport is set");
    }
}
