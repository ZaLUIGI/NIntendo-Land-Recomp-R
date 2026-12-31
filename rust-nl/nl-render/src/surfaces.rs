//! Textures from the console's own surfaces.

use crate::api::{NlTextureData, NlTextureKey, NlTextureLevel};
use crate::early::SurfaceKey;
use crate::renderer::{Renderer, TextureId};
use crate::textures::{CUBE_FACES, KIND_ARRAY, KIND_CUBE, KIND_CUBE_ARRAY, KIND_VOLUME};
use nl_surface::{NlSurface, Texture, TextureLevel, decode};

impl Renderer {
    /// Decodes a surface and makes its texture. What cannot be decoded is
    /// remembered as none, and the reason comes back with it.
    pub fn decode_texture(
        &mut self,
        key: &NlTextureKey,
        surface: &NlSurface,
        image: &[u8],
        mips: &[u8],
    ) -> (TextureId, Result<(), String>) {
        let surface_key = SurfaceKey::of(surface);
        let live_hash = self.pending_hash(key);
        if let Some(hash) = live_hash
            && let Some(handle) = self.take_pre_uploaded(key, &surface_key, hash)
        {
            return (handle, Ok(()));
        }
        let early = live_hash.and_then(|hash| self.early.take(&surface_key, hash));
        let (texture, gpu_format) = match early {
            Some(decoded) => (decoded.texture, decoded.gpu_format),
            None => match decode(surface, image, mips) {
                Ok(texture) => (texture, None),
                Err(why) => {
                    self.cache_failed_texture(key);
                    return (0, Err(why));
                }
            },
        };
        let levels = levels_read(&texture, key);
        let data = NlTextureData {
            format: texture.format as u32,
            levels: levels.as_ptr(),
            level_count: levels.len() as u32,
            layers: if !levels.is_empty() {
                layers_read(key, &texture.levels[key.first_mip as usize])
            } else {
                1
            },
        };
        let handle = unsafe { self.upload_decoded_texture(key, &data, gpu_format) };
        if let Some(hash) = live_hash {
            self.note_cached_surface(surface_key, hash);
        }
        (handle, Ok(()))
    }
}

/// The levels the sampler sees, with as many slices as it reads.
fn levels_read(texture: &Texture, key: &NlTextureKey) -> Vec<NlTextureLevel> {
    let seen = texture.levels.iter().skip(key.first_mip as usize);
    seen.take(key.mip_count.max(1) as usize)
        .map_while(|level| {
            let slice_bytes = level.rows as usize * level.row_bytes as usize;
            let start = key.first_slice as usize * slice_bytes;
            let length = layers_read(key, level) as usize * slice_bytes;
            let data = level.data.get(start..)?.get(..length)?;
            Some(NlTextureLevel {
                width: level.width,
                height: level.height,
                data: data.as_ptr(),
                length,
            })
        })
        .collect()
}

fn layers_read(key: &NlTextureKey, level: &TextureLevel) -> u32 {
    let visible = level.slices.saturating_sub(key.first_slice);
    match key.kind {
        KIND_CUBE => CUBE_FACES,
        KIND_CUBE_ARRAY => (visible / CUBE_FACES).max(1) * CUBE_FACES,
        KIND_VOLUME | KIND_ARRAY => visible.max(1),
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_surface::HostFormat;

    fn texture(slices: u32) -> Texture {
        let level = |size: u32| TextureLevel {
            width: size,
            height: size,
            slices,
            row_bytes: size,
            rows: size,
            data: (0..size * size * slices)
                .map(|at| (at / (size * size)) as u8)
                .collect(),
        };
        Texture {
            format: HostFormat::R8Unorm,
            levels: vec![level(8), level(4), level(2)],
        }
    }

    #[test]
    fn a_sampler_gets_only_its_levels_and_slices() {
        let texture = texture(4);
        let key = NlTextureKey {
            first_mip: 1,
            mip_count: 9,
            first_slice: 3,
            ..Default::default()
        };
        let levels = levels_read(&texture, &key);
        let sizes: Vec<_> = levels.iter().map(|l| (l.width, l.length)).collect();
        assert_eq!(sizes, [(4, 16), (2, 4)]);
        assert_eq!(unsafe { *levels[0].data }, 3);
        let past_the_end = NlTextureKey {
            first_slice: 4,
            ..key
        };
        assert!(levels_read(&texture, &past_the_end).is_empty());
    }

    #[test]
    fn each_sampler_kind_reads_its_layers() {
        let texture = texture(12);
        let layers = |kind, first_slice| {
            let key = NlTextureKey {
                kind,
                first_slice,
                ..Default::default()
            };
            layers_read(&key, &texture.levels[0])
        };
        assert_eq!(layers(0, 0), 1);
        assert_eq!(layers(KIND_CUBE, 0), 6);
        assert_eq!(layers(KIND_CUBE_ARRAY, 0), 12);
        assert_eq!(layers(KIND_CUBE_ARRAY, 6), 6);
        assert_eq!(layers(KIND_ARRAY, 2), 10);
    }

    // The renderer's format table goes by number.
    #[test]
    fn format_numbers_stay_in_place() {
        assert_eq!(HostFormat::Bc1Unorm as u32, 40);
        assert_eq!(HostFormat::Depth32FloatStencil8 as u32, 53);
    }
}
