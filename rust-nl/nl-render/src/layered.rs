//! Cubes, arrays and volumes that cannot be used as they were uploaded: the
//! game drew their slices, or their channels are in another order. Both are
//! put together one slice at a time.

use crate::api::{NlTextureKey, NlTextureLevel};
use crate::gpu::{TextureShape, View};
use crate::renderer::{Renderer, TextureId, slice};
use crate::sdl;
use crate::state::{color_format, drawn_blocks, swizzled_format};
use crate::targets::Target;
use crate::textures::view_of;

/// One flat picture inside a texture.
#[derive(Clone, Copy)]
pub struct Place {
    pub level: u32,
    pub layer: u32,
}

/// Slices of one level; only a volume has fewer of them further down.
fn slices_at(view: View, level: u32) -> u32 {
    match view {
        View::Volume(depth) => (depth >> level).max(1),
        view => view.layers(),
    }
}

impl Renderer {
    /// Uploads decoded levels with the channels in the order `select` asks for.
    ///
    /// # Safety
    /// The levels' data must be readable.
    pub unsafe fn make_reordered(
        &mut self,
        shape: &TextureShape,
        levels: &[NlTextureLevel],
        select: [u8; 4],
    ) -> Result<TextureId, String> {
        let target = self.create_texture(&TextureShape {
            format: swizzled_format(shape.format),
            usage: sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET,
            ..*shape
        })?;
        for (level, data) in (0..).zip(levels) {
            let bytes = unsafe { slice(data.data, data.length) };
            let slices = slices_at(shape.view, level);
            let length = (bytes.len() / slices as usize).max(1);
            for (layer, picture) in (0..slices).zip(bytes.chunks_exact(length)) {
                let flat = self.create_texture(&TextureShape {
                    width: data.width,
                    height: data.height,
                    levels: 1,
                    view: View::Flat,
                    ..*shape
                })?;
                self.upload_level(flat, 0, data.width, data.height, picture)?;
                self.swizzle_level(flat, 0, target, Place { level, layer }, select)?;
                self.release_texture(flat);
            }
        }
        Ok(target)
    }

    /// The texture made of the targets at the key's slices, if all of its
    /// first level was drawn. It is redone when one of them has changed.
    pub fn composed_texture(&mut self, key: &NlTextureKey) -> Option<TextureId> {
        let levels = self.drawn_levels(key)?;
        let written = levels.iter().flatten().map(|target| target.written).max()?;
        let drawn_format = self.store.get(levels[0][0].texture)?.format;
        let unpacked = drawn_blocks(key.format, drawn_format);
        let mut existing = self.targets.composed.get(key).copied();
        if let Some((texture, at)) = existing {
            if at == written {
                return Some(texture);
            }
            // The game can draw more levels after the first use.
            if self.store.get(texture)?.levels != levels.len() as u32 {
                self.release_texture(texture);
                existing = None;
            }
        }
        let texture = match existing {
            Some((texture, _)) => texture,
            None => self
                .create_texture(&TextureShape {
                    format: unpacked
                        .map(|(_, format)| format)
                        .or(color_format(key.format))?,
                    usage: sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET,
                    width: (key.width >> key.first_mip).max(1),
                    height: (key.height >> key.first_mip).max(1),
                    levels: levels.len() as u32,
                    view: view_of(key.kind, levels[0].len() as u32),
                })
                .ok()?,
        };
        self.targets.composed.insert(*key, (texture, written));
        for (level, slices) in (0..).zip(&levels) {
            for (layer, target) in (0..).zip(slices) {
                let place = Place { level, layer };
                let drawn = target.texture;
                match unpacked {
                    Some((blocks, _)) => {
                        self.unpack_blocks(drawn, blocks, texture, place, key.select)
                    }
                    None => self.swizzle_level(drawn, 0, texture, place, key.select),
                }
                .ok()?;
            }
        }
        Some(texture)
    }

    /// The targets of every slice, level by level, up to the first level that
    /// is not all drawn.
    fn drawn_levels(&self, key: &NlTextureKey) -> Option<Vec<Vec<Target>>> {
        // Most textures are not drawn, so look at one slice before the rest.
        self.targets
            .latest(key.image, key.first_mip, key.first_slice)?;
        let view = view_of(key.kind, key.depth.saturating_sub(key.first_slice));
        let levels: Vec<Vec<Target>> = (0..key.mip_count.max(1))
            .map_while(|level| {
                (0..slices_at(view, level))
                    .map(|layer| {
                        let mip = key.first_mip + level;
                        let target =
                            self.targets
                                .latest(key.image, mip, key.first_slice + layer)?;
                        let texture = self.store.get(target.texture)?;
                        (!texture.depth).then_some(target)
                    })
                    .collect()
            })
            .collect();
        (!levels.is_empty()).then_some(levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_volume_loses_slices_with_its_levels() {
        assert_eq!(slices_at(View::Volume(8), 2), 2);
        assert_eq!(slices_at(View::Volume(8), 5), 1);
        assert_eq!(slices_at(View::Array(8), 2), 8);
        assert_eq!(slices_at(View::Cube, 3), 6);
    }
}
