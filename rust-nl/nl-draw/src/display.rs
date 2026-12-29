//! Everything behind the game's windows: each thing it asks of GX2 becomes
//! work for the renderer, and what cannot be done is counted.

use crate::drawer::Drawer;
use crate::fixed::{image, read_surface};
use crate::guest::read_words;
use crate::shaders::ShaderCache;
use crate::stages::renderer_shader;
use crate::state::NlDrawState;
use crate::tally::Tally;
use crate::textures::View;
use nl_guest::Memory;
use nl_render::api::{NlImage, NlRenderConfig};
use nl_render::{REFRESH, Renderer};
use nl_shader::ProgramId;
use nl_shader::pack::{STAGE_PIXEL, STAGE_VERTEX, ShaderPack};
use nl_surface::{NlSurface, SURFACE_BYTES};
use std::path::Path;
use std::time::{Duration, Instant};

const CLEAR_DEPTH_FLAG: u32 = 1;
const CLEAR_STENCIL_FLAG: u32 = 2;

/// Far below the time after which Windows calls a window unresponsive.
const LONGEST_SILENCE: Duration = Duration::from_millis(100);

pub struct Display {
    pub renderer: Renderer,
    drawer: Drawer,
    pack: ShaderPack,
    shaders: ShaderCache,
    tally: Tally,
    frame: u64,
    /// Until a window is closed.
    open: bool,
    events_taken: Instant,
}

/// The list of pipelines lies beside the pack that has their shaders.
fn make_pipelines_ahead(renderer: &mut Renderer, pack: &ShaderPack, shader_pack: &str) {
    let path = Path::new(shader_pack).with_extension("pipelines");
    let find = |id: &ProgramId, is_vertex| {
        let stage = if is_vertex { STAGE_VERTEX } else { STAGE_PIXEL };
        let found = pack.find(id, stage)?;
        Some(renderer_shader(*id, found.spirv, found.interface))
    };
    // SAFETY: the shaders found lie in the pack.
    unsafe { renderer.make_pipelines_ahead(&path, pack.words(), find) };
}

impl Display {
    /// # Safety
    /// Every pointer in `config` must be valid for its length.
    pub unsafe fn new(shader_pack: &str, config: &NlRenderConfig) -> Result<Self, String> {
        let pack = ShaderPack::load(shader_pack)
            .map_err(|why| format!("cannot load the shader pack: {why}"))?;
        let mut renderer = unsafe { Renderer::new(config) }
            .map_err(|why| format!("cannot start the renderer: {why}"))?;
        if config.windows {
            make_pipelines_ahead(&mut renderer, &pack, shader_pack);
        }
        Ok(Self {
            renderer,
            drawer: Drawer::default(),
            pack,
            shaders: ShaderCache::default(),
            tally: Tally::default(),
            frame: 1,
            open: true,
            events_taken: Instant::now(),
        })
    }

    /// Answers the windows. False from the moment one was closed.
    pub fn take_events(&mut self) -> bool {
        self.open &= self.renderer.pump_events();
        self.events_taken = Instant::now();
        self.open
    }

    /// Answers the windows if they have waited for long, as while a new scene
    /// is drawn for the first time.
    pub fn keep_answering(&mut self) {
        if self.events_taken.elapsed() > LONGEST_SILENCE {
            self.take_events();
        }
    }

    pub fn skip(&mut self, reason: &str) {
        self.tally.skip(reason);
    }

    pub fn summary(&self) -> String {
        self.tally.summary(self.frame - 1)
    }

    /// A shader address of zero means the game set none.
    ///
    /// # Safety
    /// The pointers in `state` must be as their fields say.
    pub unsafe fn draw(
        &mut self,
        memory: &dyn Memory,
        state: &NlDrawState,
        (vertex, pixel): (u32, u32),
    ) {
        self.tally.draws += 1;
        if vertex == 0 {
            self.skip("no vertex shader is set");
            return;
        }
        let pack = &self.pack;
        let mut find = |stage, address| {
            let at = (stage, address);
            self.shaders
                .find(pack, self.frame, memory, at, &mut self.tally)
        };
        let vertex = find(STAGE_VERTEX, vertex);
        let has_pixel = pixel != 0;
        let pixel = has_pixel.then(|| find(STAGE_PIXEL, pixel)).flatten();
        let Some(vertex) = vertex else {
            return;
        };
        if has_pixel && pixel.is_none() {
            return;
        }
        let tally = &mut self.tally;
        let drawn = unsafe {
            self.drawer.draw(
                &mut self.renderer,
                memory,
                state,
                (&vertex, pixel.as_ref()),
                &mut |reason| tally.skip(reason),
            )
        };
        match drawn {
            Ok(true) => self.tally.drawn += 1,
            Ok(false) => {}
            Err(why) => self.skip(&why),
        }
    }

    /// `args` are those of GX2ClearColor: the buffer and four floats.
    pub fn clear_color(&mut self, memory: &dyn Memory, args: [u32; 5]) {
        let [buffer, color @ ..] = args;
        let cleared = read_target(memory, buffer).and_then(|target| {
            let color = color.map(f32::from_bits);
            let cleared = target.images().try_for_each(|image| {
                let frame = self.renderer.frame;
                self.drawer.note_drawn(frame, memory, &image);
                self.renderer.clear_color(&image, color)
            });
            cleared.map_err(|why| format!("clear: {why}"))
        });
        self.count(cleared);
    }

    /// `args` are those of GX2ClearDepthStencilEx: the buffer, the depth, the
    /// stencil and which of the two to clear.
    pub fn clear_depth(&mut self, memory: &dyn Memory, args: [u32; 4]) {
        let [buffer, depth, stencil, flags] = args;
        let cleared = read_target(memory, buffer).and_then(|target| {
            let which = (
                flags & CLEAR_DEPTH_FLAG != 0,
                flags & CLEAR_STENCIL_FLAG != 0,
            );
            let depth = f32::from_bits(depth);
            let cleared = target.images().try_for_each(|image| {
                let image = NlImage {
                    depth: true,
                    ..image
                };
                let frame = self.renderer.frame;
                self.drawer.note_drawn(frame, memory, &image);
                self.renderer
                    .clear_depth(&image, depth, stencil as u8, which)
            });
            cleared.map_err(|why| format!("clear: {why}"))
        });
        self.count(cleared);
    }

    /// `args` are those of GX2CopySurface: surface, level and slice of the
    /// source, then of the destination.
    pub fn copy_surface(&mut self, memory: &dyn Memory, args: [u32; 6]) {
        let [from, from_mip, from_slice, to, to_mip, to_slice] = args;
        let copied = read_surface(memory, from)
            .and_then(|from| Ok((from, read_surface(memory, to)?)))
            .and_then(|(from, to)| {
                let from = image(&from, from_mip, from_slice);
                let to = image(&to, to_mip, to_slice);
                let frame = self.renderer.frame;
                self.drawer.note_drawn(frame, memory, &to);
                self.renderer.copy_surface(&from, &to)
            });
        self.count(copied.map_err(|why| format!("copy: {why}")));
    }

    /// The colour buffer is looked up as a texture, whether it was drawn on
    /// the GPU or filled by the game.
    pub fn scan_out(
        &mut self,
        memory: &dyn Memory,
        color_buffer: u32,
        screen: u32,
        size: (u32, u32),
    ) {
        let shown = read_target(memory, color_buffer).and_then(|target| {
            let view = View::of_target(target.surface, target.mip, target.slice);
            let tally = &mut self.tally;
            let texture = self
                .drawer
                .texture(&mut self.renderer, memory, &view, &mut |reason| {
                    tally.skip(reason)
                });
            let shown = self
                .renderer
                .scan_out(screen as usize, texture, size.0, size.1);
            shown.map_err(|why| format!("scan-out: {why}"))
        });
        self.count(shown);
    }

    /// Presents both screens and ends a frame that stays for `refreshes`.
    pub fn swap(&mut self, refreshes: u32) {
        self.renderer.swap(REFRESH * refreshes.max(1));
        self.frame += 1;
    }

    fn count(&mut self, done: Result<(), String>) {
        if let Err(why) = done {
            self.skip(&why);
        }
    }
}

/// The surface, level and slices a colour or depth buffer names.
struct Target {
    surface: NlSurface,
    mip: u32,
    slice: u32,
    slice_count: u32,
}

impl Target {
    /// One for each slice, and never none.
    fn images(&self) -> impl Iterator<Item = NlImage> + '_ {
        let after_first = self.slice.saturating_add(1);
        let end = self.slice.saturating_add(self.slice_count);
        let end = end.min(self.surface.description.depth).max(after_first);
        (self.slice..end).map(|slice| image(&self.surface, self.mip, slice))
    }
}

fn read_target(memory: &dyn Memory, address: u32) -> Result<Target, String> {
    let surface = read_surface(memory, address)?;
    // The view fields follow the surface in both kinds of buffer.
    let view = address.wrapping_add(SURFACE_BYTES as u32);
    let [mip, slice, slice_count] = read_words(memory, view, "render target view")?;
    Ok(Target {
        surface,
        mip,
        slice,
        slice_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    fn memory(length: usize, words: &[(u32, u32)]) -> Ram {
        let mut ram = Ram(vec![0; length]);
        for &(offset, value) in words {
            ram.write(BASE + offset, &value.to_be_bytes()).unwrap();
        }
        ram
    }

    /// A surface of 64 by 32 whose buffer names level 2 and slice 5.
    const BUFFER: [(u32, u32); 4] = [(0x04, 64), (0x08, 32), (0x74, 2), (0x78, 5)];

    #[test]
    fn a_buffer_names_its_level_and_slice() {
        let target = read_target(&memory(0x80, &BUFFER), BASE).unwrap();
        assert_eq!((target.mip, target.slice), (2, 5));
        let image = target.images().next().unwrap();
        assert_eq!((image.mip, image.slice), (2, 5));
        assert_eq!((image.width, image.height), (16, 8));
    }

    #[test]
    fn a_buffer_of_several_slices_names_each_that_exists() {
        for (count, slices) in [(0, 5..6), (1, 5..6), (2, 5..7), (u32::MAX, 5..8)] {
            let words = [&BUFFER[..], &[(0x0C, 8), (0x7C, count)]].concat();
            let target = read_target(&memory(0x80, &words), BASE).unwrap();
            let named = target.images().map(|image| image.slice);
            assert!(named.eq(slices), "{count}");
        }
    }

    #[test]
    fn a_buffer_cut_off_by_the_end_of_memory_is_refused() {
        let surface = read_target(&memory(0x70, &BUFFER[..2]), BASE).err();
        assert_eq!(surface.unwrap(), "surface structure is not readable");
        let view = read_target(&memory(0x78, &BUFFER[..2]), BASE).err();
        assert_eq!(view.unwrap(), "render target view is not readable");
    }
}
