//! Textures that come from guest memory, cached by what describes them and a
//! hash of their bytes.

use crate::api::{NlTextureAnswer, NlTextureData, NlTextureKey, NlTextureState};
use crate::early::{DecodedTexture, Outcome, SurfaceKey, range_overlaps};
use crate::fast_hash::FastMap;
use crate::gpu::{TextureShape, View};
use crate::layered::Place;
use crate::renderer::{Renderer, TextureId, slice};
use crate::sdl;
use crate::signed_blocks::{unpack_levels, unpacked_format};
use crate::state::{host_format, select_is_identity, swizzled_format};
use std::time::{Duration, Instant};

const PRE_UPLOAD_LIMIT_BYTES: usize = 80 << 20;
const PRE_UPLOAD_STALE: Duration = Duration::from_secs(20);

pub const KIND_DEPTH_COMPARE: u32 = 1;
pub const KIND_CUBE: u32 = 2;
pub const KIND_CUBE_ARRAY: u32 = 3;
pub const KIND_VOLUME: u32 = 4;
pub const KIND_ARRAY: u32 = 5;
pub const CUBE_FACES: u32 = 6;

pub fn view_of(kind: u32, layers: u32) -> View {
    match kind {
        KIND_CUBE => View::Cube,
        KIND_CUBE_ARRAY => View::CubeArray(layers.max(CUBE_FACES)),
        KIND_VOLUME => View::Volume(layers.max(1)),
        KIND_ARRAY => View::Array(layers.max(1)),
        _ => View::Flat,
    }
}

/// Whether a shader can read such a texture through a sampler of this kind.
pub fn suits_kind(view: View, kind: u32) -> bool {
    match view {
        View::Flat => kind < KIND_CUBE,
        View::Cube => kind == KIND_CUBE,
        View::CubeArray(_) => kind == KIND_CUBE_ARRAY,
        View::Volume(_) => kind == KIND_VOLUME,
        View::Array(_) => kind == KIND_ARRAY,
    }
}

struct Cached {
    texture: TextureId,
    hash: u64,
    image_size: u64,
    mip_size: u64,
    checked: u64,
    dirty: bool,
}

pub struct PreUploaded {
    pub texture: TextureId,
    pub format: i32,
    pub view: View,
    pub hash: u64,
    pub mip_count: u32,
    bytes: usize,
    created: Instant,
}

#[derive(Default)]
pub struct Cache {
    entries: FastMap<NlTextureKey, Cached>,
    /// Hashes and byte lengths of textures asked for and not yet decoded.
    pending: FastMap<NlTextureKey, (u64, u64, u64)>,
    /// Textures uploaded ahead of their first draw, keyed by surface fields only.
    pre_uploaded: FastMap<SurfaceKey, PreUploaded>,
    pre_uploaded_bytes: usize,
    next_pre_stale: Option<Instant>,
    /// Surfaces already present in `entries` with their latest live hash.
    cached_surfaces: FastMap<SurfaceKey, u64>,
    /// Stand-ins for units without a usable texture, by sampler kind.
    pub fallbacks: [TextureId; 6],
}

/// A quick 64-bit mix; it only has to notice that bytes changed.
pub fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    const P0: u64 = 0x9E37_79B9_7F4A_7C15;
    const P1: u64 = 0xC2B2_AE3D_27D4_EB4F;
    const P2: u64 = 0x1656_67B1_9E37_79F9;
    const P3: u64 = 0x85EB_CA77_C2B2_AE63;
    let mix = |hash: u64, word: u64, prime: u64| (hash ^ word).wrapping_mul(prime).rotate_left(29);
    let len = bytes.len() as u64;
    let (stripes, tail) = bytes.as_chunks::<32>();
    let mut h0 = seed ^ len;
    let mut h1 = seed.wrapping_add(P1);
    let mut h2 = seed.wrapping_add(P2);
    let mut h3 = seed.wrapping_add(P3);
    for s in stripes {
        h0 = mix(h0, u64::from_le_bytes(s[0..8].try_into().unwrap()), P0);
        h1 = mix(h1, u64::from_le_bytes(s[8..16].try_into().unwrap()), P1);
        h2 = mix(h2, u64::from_le_bytes(s[16..24].try_into().unwrap()), P2);
        h3 = mix(h3, u64::from_le_bytes(s[24..32].try_into().unwrap()), P3);
    }
    let mut hash = h0 ^ h1.rotate_left(13) ^ h2.rotate_left(27) ^ h3.rotate_left(41);
    let (chunks, rest) = tail.as_chunks::<8>();
    for chunk in chunks {
        hash = mix(hash, u64::from_le_bytes(*chunk), P0);
    }
    rest.iter()
        .fold(hash, |hash, &byte| mix(hash, u64::from(byte), P0))
}

fn ready(handle: TextureId) -> NlTextureAnswer {
    NlTextureAnswer {
        state: NlTextureState::Ready,
        handle,
    }
}

fn need(state: NlTextureState) -> NlTextureAnswer {
    NlTextureAnswer { state, handle: 0 }
}

impl Renderer {
    pub fn invalidate_texture_range(&mut self, address: u32, size: u32) {
        if size == 0 {
            return;
        }
        self.early.invalidate_range(address, size);
        let start = u64::from(address);
        let end = start + u64::from(size);
        let mut stale_pre = Vec::new();
        for (&key, entry) in &self.cache.pre_uploaded {
            if range_overlaps(
                key.image,
                u64::from(key.image_size),
                key.mips,
                u64::from(key.mip_size),
                start,
                end,
            ) {
                stale_pre.push((key, entry.texture, entry.bytes));
            }
        }
        for (key, texture, bytes) in stale_pre {
            self.cache.pre_uploaded.remove(&key);
            self.cache.pre_uploaded_bytes -= bytes;
            self.release_texture(texture);
            self.early.record(Outcome::Dropped);
        }
        self.refresh_pre_stale();
        self.cache.cached_surfaces.retain(|key, _| {
            !range_overlaps(
                key.image,
                u64::from(key.image_size),
                key.mips,
                u64::from(key.mip_size),
                start,
                end,
            )
        });
        for (key, cached) in &mut self.cache.entries {
            if range_overlaps(
                key.image,
                cached.image_size,
                key.mips,
                cached.mip_size,
                start,
                end,
            ) {
                cached.dirty = true;
                cached.checked = 0;
            }
        }
    }

    pub fn find_texture(&mut self, key: &NlTextureKey) -> NlTextureAnswer {
        let drawn = if key.kind < KIND_CUBE {
            self.target_texture(key)
        } else {
            self.composed_texture(key)
        };
        if let Some(view) = drawn {
            return ready(view);
        }
        if key.kind == KIND_DEPTH_COMPARE {
            // Comparing needs a depth texture, which only a target is.
            return ready(0);
        }
        match self.cache.entries.get(key) {
            Some(cached) if !cached.dirty => ready(cached.texture),
            _ => need(NlTextureState::NeedBytes),
        }
    }

    pub fn check_texture(
        &mut self,
        key: &NlTextureKey,
        image: &[u8],
        mips: &[u8],
    ) -> NlTextureAnswer {
        let hash = hash_bytes(hash_bytes(0, image), mips);
        let (image_size, mip_size) = (image.len() as u64, mips.len() as u64);
        if let Some(cached) = self.cache.entries.get_mut(key) {
            if cached.hash == hash {
                cached.checked = self.frame;
                cached.dirty = false;
                return ready(cached.texture);
            }
            cached.dirty = false;
        }
        self.cache
            .pending
            .insert(*key, (hash, image_size, mip_size));
        need(NlTextureState::NeedData)
    }

    pub(crate) fn pending_hash(&self, key: &NlTextureKey) -> Option<u64> {
        self.cache.pending.get(key).map(|&(hash, _, _)| hash)
    }

    pub(crate) fn note_cached_surface(&mut self, surface_key: SurfaceKey, hash: u64) {
        self.cache.cached_surfaces.insert(surface_key, hash);
        self.early.mark_cached(surface_key);
    }

    fn surface_view_of(dim: u32, slices: u32) -> View {
        match dim {
            3 => {
                if slices <= CUBE_FACES {
                    View::Cube
                } else {
                    View::CubeArray(slices.max(CUBE_FACES))
                }
            }
            2 => View::Volume(slices.max(1)),
            5 => View::Array(slices.max(1)),
            _ => View::Flat,
        }
    }

    fn upload_surface_ahead(
        &mut self,
        surface_key: SurfaceKey,
        decoded: DecodedTexture,
    ) -> Result<(TextureId, i32, View, u32), String> {
        let format = decoded
            .gpu_format
            .or_else(|| host_format(decoded.texture.format as u32))
            .ok_or("no matching GPU format")?;
        let base = decoded.texture.levels.first().ok_or("no levels")?;
        let view = Self::surface_view_of(surface_key.dim, base.slices);
        let shape = TextureShape {
            format,
            usage: sdl::USAGE_SAMPLER,
            width: base.width,
            height: base.height,
            levels: decoded.texture.levels.len() as u32,
            view,
        };
        let texture = self.create_texture(&shape)?;
        let uploads: Vec<(u32, u32, u32, &[u8])> = decoded
            .texture
            .levels
            .iter()
            .enumerate()
            .map(|(n, level)| (n as u32, level.width, level.height, level.data.as_slice()))
            .collect();
        if let Err(err) = self.upload_levels(texture, &uploads) {
            self.release_texture(texture);
            return Err(err);
        }
        Ok((texture, format, view, shape.levels))
    }

    fn refresh_pre_stale(&mut self) {
        self.cache.next_pre_stale = self
            .cache
            .pre_uploaded
            .values()
            .map(|entry| entry.created + PRE_UPLOAD_STALE)
            .min();
    }

    /// Moves a few decoded textures from the background queue to the GPU each frame.
    pub fn drain_early_textures(&mut self, max_count: usize, max_time: Duration) {
        let has_ready = self.early.has_ready();
        if self.cache.pre_uploaded.is_empty() && !has_ready {
            return;
        }
        if !self.cache.pre_uploaded.is_empty() {
            let now = Instant::now();
            if self.cache.next_pre_stale.is_none_or(|at| now >= at) {
                let stale: Vec<(SurfaceKey, TextureId, usize)> = self
                    .cache
                    .pre_uploaded
                    .iter()
                    .filter_map(|(&key, entry)| {
                        (now.saturating_duration_since(entry.created) >= PRE_UPLOAD_STALE)
                            .then_some((key, entry.texture, entry.bytes))
                    })
                    .collect();
                for (key, texture, bytes) in stale {
                    self.cache.pre_uploaded.remove(&key);
                    self.cache.pre_uploaded_bytes -= bytes;
                    self.release_texture(texture);
                    self.early.record(Outcome::Dropped);
                }
                self.refresh_pre_stale();
            }
        }
        if !has_ready {
            return;
        }
        let started = Instant::now();
        for _ in 0..max_count {
            if started.elapsed() >= max_time {
                break;
            }
            let Some((surface_key, hash, decoded, bytes)) = self.early.pop_ready() else {
                break;
            };
            if self.cache.cached_surfaces.get(&surface_key) == Some(&hash)
                || self
                    .cache
                    .pre_uploaded
                    .get(&surface_key)
                    .is_some_and(|e| e.hash == hash)
            {
                self.early.mark_cached(surface_key);
                continue;
            }
            if self.targets.latest(surface_key.image, 0, 0).is_some() {
                self.early.mark_target(surface_key.image);
                continue;
            }
            if self.cache.pre_uploaded_bytes + bytes > PRE_UPLOAD_LIMIT_BYTES {
                self.early.record(Outcome::Dropped);
                continue;
            }
            let Ok((texture, format, view, mip_count)) =
                self.upload_surface_ahead(surface_key, decoded)
            else {
                self.early.record(Outcome::Dropped);
                continue;
            };
            let created = Instant::now();
            let expires = created + PRE_UPLOAD_STALE;
            if let Some(old) = self.cache.pre_uploaded.insert(
                surface_key,
                PreUploaded {
                    texture,
                    format,
                    view,
                    hash,
                    mip_count,
                    bytes,
                    created,
                },
            ) {
                self.cache.pre_uploaded_bytes -= old.bytes;
                self.release_texture(old.texture);
                self.early.record(Outcome::Dropped);
            }
            self.cache.pre_uploaded_bytes += bytes;
            self.cache.next_pre_stale = Some(
                self.cache
                    .next_pre_stale
                    .map_or(expires, |cur| cur.min(expires)),
            );
        }
    }

    /// Uses a pre-uploaded texture when its hash, view kind, and full mip chain match.
    pub(crate) fn take_pre_uploaded(
        &mut self,
        key: &NlTextureKey,
        surface_key: &SurfaceKey,
        live_hash: u64,
    ) -> Option<TextureId> {
        let entry = self.cache.pre_uploaded.remove(surface_key)?;
        self.cache.pre_uploaded_bytes -= entry.bytes;
        self.refresh_pre_stale();
        if entry.hash != live_hash {
            self.release_texture(entry.texture);
            self.early.record(Outcome::Wrong);
            return None;
        }
        let full_chain = key.first_mip == 0
            && key.mip_count == entry.mip_count
            && key.first_slice == 0
            && suits_kind(entry.view, key.kind);
        if !full_chain {
            self.release_texture(entry.texture);
            self.early.record(Outcome::Dropped);
            return None;
        }
        let texture = if select_is_identity(entry.format, key.select) {
            entry.texture
        } else if entry.view == View::Flat {
            let Some(base) = self.store.get(entry.texture) else {
                self.release_texture(entry.texture);
                self.early.record(Outcome::Dropped);
                return None;
            };
            let shape = TextureShape {
                format: swizzled_format(entry.format),
                usage: sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET,
                width: base.width,
                height: base.height,
                levels: base.levels,
                view: View::Flat,
            };
            let Ok(target) = self.create_texture(&shape) else {
                self.release_texture(entry.texture);
                self.early.record(Outcome::Dropped);
                return None;
            };
            for level in 0..shape.levels {
                if self
                    .swizzle_level(
                        entry.texture,
                        level,
                        target,
                        Place { level, layer: 0 },
                        key.select,
                    )
                    .is_err()
                {
                    self.release_texture(entry.texture);
                    self.release_texture(target);
                    self.early.record(Outcome::Dropped);
                    return None;
                }
            }
            self.release_texture(entry.texture);
            target
        } else {
            self.release_texture(entry.texture);
            self.early.record(Outcome::Dropped);
            return None;
        };
        let (hash, image_size, mip_size) = self.cache.pending.remove(key).unwrap_or_default();
        let cached = Cached {
            texture,
            hash,
            image_size,
            mip_size,
            checked: self.frame,
            dirty: false,
        };
        if let Some(old) = self.cache.entries.insert(*key, cached) {
            self.release_texture(old.texture);
        }
        self.cache.cached_surfaces.insert(*surface_key, live_hash);
        self.early.mark_cached(*surface_key);
        self.early.record(Outcome::Used);
        Some(texture)
    }

    /// Makes the texture; one that cannot be made is remembered as none, so it
    /// is not decoded again until its bytes change.
    ///
    /// # Safety
    /// The levels and their data must be readable.
    pub unsafe fn upload_texture(&mut self, key: &NlTextureKey, data: &NlTextureData) -> TextureId {
        unsafe { self.upload_decoded_texture(key, data, None) }
    }

    /// Uploads levels whose signed BC4/BC5 unpacking may already be complete.
    ///
    /// # Safety
    /// The levels and their data must be readable.
    pub(crate) unsafe fn upload_decoded_texture(
        &mut self,
        key: &NlTextureKey,
        data: &NlTextureData,
        gpu_format: Option<i32>,
    ) -> TextureId {
        let (hash, image_size, mip_size) = self.cache.pending.remove(key).unwrap_or_default();
        let texture = unsafe { self.make_texture(key, data, gpu_format) }.unwrap_or_else(|error| {
            eprintln!("renderer: texture format {}: {error}", data.format);
            0
        });
        let cached = Cached {
            texture,
            hash,
            image_size,
            mip_size,
            checked: self.frame,
            dirty: false,
        };
        if let Some(old) = self.cache.entries.insert(*key, cached) {
            self.release_texture(old.texture);
        }
        texture
    }

    /// Remembers a texture that failed to decode before upload, without
    /// attempting to create a GPU texture from empty levels.
    pub fn cache_failed_texture(&mut self, key: &NlTextureKey) {
        let (hash, image_size, mip_size) = self.cache.pending.remove(key).unwrap_or_default();
        let cached = Cached {
            texture: 0,
            hash,
            image_size,
            mip_size,
            checked: self.frame,
            dirty: false,
        };
        if let Some(old) = self.cache.entries.insert(*key, cached) {
            self.release_texture(old.texture);
        }
    }

    unsafe fn make_texture(
        &mut self,
        key: &NlTextureKey,
        data: &NlTextureData,
        pre_unpacked: Option<i32>,
    ) -> Result<TextureId, String> {
        let mut levels = unsafe { slice(data.levels, data.level_count as usize) };
        let unpacked;
        let format = if let Some(format) = pre_unpacked {
            format
        } else if let Some((format, channels)) = unpacked_format(data.format) {
            unpacked = unsafe { unpack_levels(levels, channels) };
            levels = &unpacked.1;
            format
        } else {
            host_format(data.format).ok_or("no matching GPU format")?
        };
        let base = levels.first().ok_or("no levels")?;
        let view = view_of(key.kind, data.layers);
        let mut shape = TextureShape {
            format,
            usage: sdl::USAGE_SAMPLER,
            width: base.width,
            height: base.height,
            levels: levels.len() as u32,
            view,
        };
        let identity = select_is_identity(format, key.select);
        if view != View::Flat && !identity {
            return unsafe { self.make_reordered(&shape, levels, key.select) };
        }
        let source = self.create_texture(&shape)?;
        let uploads: Vec<(u32, u32, u32, &[u8])> = levels
            .iter()
            .enumerate()
            .map(|(number, level)| {
                (number as u32, level.width, level.height, unsafe {
                    slice(level.data, level.length)
                })
            })
            .collect();
        self.upload_levels(source, &uploads)?;
        if identity {
            return Ok(source);
        }
        shape.format = swizzled_format(format);
        shape.usage = sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET;
        let target = self.create_texture(&shape)?;
        for level in 0..shape.levels {
            self.swizzle_level(source, level, target, Place { level, layer: 0 }, key.select)?;
        }
        self.release_texture(source);
        Ok(target)
    }

    /// Fills one level, every layer following the one before.
    pub fn upload_level(
        &mut self,
        id: TextureId,
        level: u32,
        width: u32,
        height: u32,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.upload_levels(id, &[(level, width, height, bytes)])
    }

    /// Fills multiple levels in one copy pass from the slot's staging buffer.
    pub fn upload_levels(
        &mut self,
        id: TextureId,
        levels: &[(u32, u32, u32, &[u8])],
    ) -> Result<(), String> {
        let texture = self.store.get(id).ok_or("no such texture")?;
        if levels.is_empty() {
            return Ok(());
        }
        let slices: Vec<&[u8]> = levels.iter().map(|&(_, _, _, bytes)| bytes).collect();
        let (staging, offsets) = self.batch.stage_texture(&slices)?;
        let commands = self.batch.uploads();
        unsafe {
            let copy = sdl::SDL_BeginGPUCopyPass(commands);
            for (&(level, width, height, bytes), offset) in levels.iter().zip(offsets) {
                // The slices of a volume go up as one box, layers one at a time.
                let (layers, depth) = match texture.view {
                    View::Volume(depth) => (1, (depth >> level).max(1)),
                    view => (view.layers(), 1),
                };
                for layer in 0..layers {
                    let source = sdl::TextureTransferInfo {
                        transfer_buffer: staging,
                        offset: offset + (bytes.len() / layers as usize) as u32 * layer,
                        pixels_per_row: 0,
                        rows_per_layer: 0,
                    };
                    let destination = sdl::TextureRegion {
                        texture: texture.raw,
                        mip_level: level,
                        layer,
                        x: 0,
                        y: 0,
                        z: 0,
                        w: width,
                        h: height,
                        d: depth,
                    };
                    sdl::SDL_UploadToGPUTexture(copy, &source, &destination, false);
                }
            }
            sdl::SDL_EndGPUCopyPass(copy);
        }
        Ok(())
    }

    /// A unit the game left empty reads as zero.
    pub fn create_fallbacks(&mut self) -> Result<(), String> {
        let mut shape = TextureShape {
            format: sdl::FORMAT_RGBA8,
            usage: sdl::USAGE_SAMPLER,
            width: 1,
            height: 1,
            levels: 1,
            view: View::Flat,
        };
        let plain = self.create_texture(&shape)?;
        self.upload_level(plain, 0, 1, 1, &[0; 4])?;
        let mut blank = |kind| -> Result<TextureId, String> {
            shape.view = view_of(kind, 1);
            let texture = self.create_texture(&shape)?;
            self.upload_level(
                texture,
                0,
                1,
                1,
                &[0; 24][..shape.view.layers() as usize * 4],
            )?;
            Ok(texture)
        };
        let cube = blank(KIND_CUBE)?;
        let cubes = blank(KIND_CUBE_ARRAY)?;
        let volume = blank(KIND_VOLUME)?;
        let array = blank(KIND_ARRAY)?;
        shape.view = View::Flat;
        shape.format = sdl::FORMAT_D32F;
        shape.usage = sdl::USAGE_SAMPLER | sdl::USAGE_DEPTH_TARGET;
        let depth = self.create_texture(&shape)?;
        self.clear_depth_texture(depth, 1.0, 0, true, false);
        self.cache.fallbacks = [plain, depth, cube, cubes, volume, array];
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_notices_a_changed_byte_and_length() {
        let data = [7u8; 27];
        let mut changed = data;
        changed[26] = 8;
        assert_ne!(hash_bytes(0, &data), hash_bytes(0, &changed));
        assert_ne!(hash_bytes(0, &data), hash_bytes(0, &data[..26]));
        assert_eq!(hash_bytes(0, &data), hash_bytes(0, &[7u8; 27]));
    }

    #[test]
    fn each_sampler_kind_takes_only_its_own_view() {
        for kind in 0..=KIND_ARRAY {
            let view = view_of(kind, 12);
            assert!(suits_kind(view, kind));
            for other in KIND_CUBE..=KIND_ARRAY {
                assert_eq!(suits_kind(view, other), kind == other);
            }
        }
        assert_eq!(view_of(KIND_CUBE_ARRAY, 12).layers(), 12);
        assert_eq!(view_of(KIND_CUBE, 12).layers(), 6);
    }

    #[test]
    fn keys_tell_views_of_one_surface_apart() {
        let key = NlTextureKey {
            image: 0x1000,
            select: [0, 1, 2, 3],
            ..Default::default()
        };
        let mut other = key;
        other.select = [0, 0, 0, 0];
        let mut set = std::collections::HashSet::new();
        set.insert(key);
        set.insert(other);
        set.insert(key);
        assert_eq!(set.len(), 2);
    }
}
