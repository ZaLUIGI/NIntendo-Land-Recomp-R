//! Colour and depth buffers. They live on the GPU, found again by the address,
//! format and size of the guest surface.

use crate::api::{NlImage, NlTextureKey};
use crate::convert::{FIRST, differ_in_srgb};
use crate::fast_hash::FastMap;
use crate::gpu::{TextureShape, View};
use crate::renderer::{Renderer, Texture, TextureId};
use crate::sdl;
use crate::state::{
    Blocks, color_format, depth_format, drawn_blocks, has_stencil, select_is_identity,
};
use crate::textures::KIND_DEPTH_COMPARE;
use std::ptr::null_mut;

const IDENTITY: [u8; 4] = [0, 1, 2, 3];
const SMALL_TARGET_SIDE: u32 = 64;
const INTEGER_FORMAT_FLAG: u32 = 0x100;

/// Scales one target dimension by a percentage, keeping 100% exact.
pub(crate) fn scale_dim(size: u32, percent: u32) -> u32 {
    let size = size.max(1);
    if percent == 100 {
        return size;
    }
    ((u64::from(size) * u64::from(percent) + 50) / 100).max(1) as u32
}

fn is_raw_bit_format(format: u32) -> bool {
    format & INTEGER_FORMAT_FLAG != 0 || matches!(format, 0x11F | 0x122 | 0x823)
}

fn is_gamepad_target(width: u32, height: u32) -> bool {
    matches!((width, height), (854, 480) | (864, 480) | (427, 240))
}

pub(crate) fn target_scale_percent(image: &NlImage, tv_scale: u32, pad_scale: u32) -> u32 {
    let width = image.width.max(1);
    let height = image.height.max(1);
    if width <= SMALL_TARGET_SIDE && height <= SMALL_TARGET_SIDE {
        return 100;
    }
    if !image.depth && is_raw_bit_format(image.format) {
        return 100;
    }
    if image.depth && width == height {
        return 100;
    }
    if is_gamepad_target(width, height) {
        pad_scale
    } else {
        tv_scale
    }
}

/// Shared scale factor for the colour and depth targets of one draw.
pub(crate) fn pair_scale_percent(
    colors: &[NlImage],
    depth: Option<&NlImage>,
    tv_scale: u32,
    pad_scale: u32,
) -> u32 {
    let mut first_size = None;
    for image in colors.iter().filter(|image| image.bound) {
        let width = image.width.max(1);
        let height = image.height.max(1);
        if (width <= SMALL_TARGET_SIDE && height <= SMALL_TARGET_SIDE)
            || is_raw_bit_format(image.format)
        {
            return 100;
        }
        if first_size.is_none() {
            first_size = Some((width, height));
        }
    }
    if let Some((width, height)) = first_size {
        return if is_gamepad_target(width, height) {
            pad_scale
        } else {
            tv_scale
        };
    }
    depth.map_or(100, |image| {
        target_scale_percent(image, tv_scale, pad_scale)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TargetKey {
    address: u32,
    mip: u32,
    slice: u32,
    format: i32,
    width: u32,
    height: u32,
}

#[derive(Clone, Copy)]
pub struct Target {
    pub texture: TextureId,
    /// When its contents last changed, in `Targets::clock` steps.
    pub written: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewKey {
    pub source: TextureId,
    pub format: i32,
    pub width: u32,
    pub height: u32,
    pub select: [u8; 4],
    /// What the source's texels hold, if not colours.
    pub blocks: Option<Blocks>,
}

#[derive(Default)]
pub struct Targets {
    targets: FastMap<TargetKey, Target>,
    by_texture: FastMap<TextureId, TargetKey>,
    by_place: FastMap<(u32, u32, u32), Target>,
    /// Copies of textures in another format, size or channel order.
    views: FastMap<ViewKey, (TextureId, u64)>,
    /// Cubes, arrays and volumes put together from their slices.
    pub composed: FastMap<NlTextureKey, (TextureId, u64)>,
    /// Scale factor remembered for targets paired or constrained in a draw.
    pub(crate) paired_scales: FastMap<(u32, u32, u32, u32, u32), u32>,
    clock: u64,
}

impl Targets {
    /// The target written last among those at this place.
    #[inline]
    pub fn latest(&self, address: u32, mip: u32, slice: u32) -> Option<Target> {
        self.by_place.get(&(address, mip, slice)).copied()
    }

    pub fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub fn mark_written(&mut self, texture: TextureId) {
        self.clock += 1;
        if let Some(&key) = self.by_texture.get(&texture)
            && let Some(target) = self.targets.get_mut(&key)
        {
            target.written = self.clock;
            self.by_place
                .insert((key.address, key.mip, key.slice), *target);
        }
    }

    fn insert(&mut self, key: TargetKey, target: Target) {
        let place = (key.address, key.mip, key.slice);
        self.by_texture.insert(target.texture, key);
        self.targets.insert(key, target);
        if self
            .by_place
            .get(&place)
            .is_none_or(|prev| target.written >= prev.written)
        {
            self.by_place.insert(place, target);
        }
    }

    fn remove(&mut self, key: &TargetKey) -> Option<Target> {
        let removed = self.targets.remove(key)?;
        self.by_texture.remove(&removed.texture);
        let place = (key.address, key.mip, key.slice);
        if self
            .by_place
            .get(&place)
            .is_some_and(|cur| cur.texture == removed.texture)
        {
            let replacement = self
                .targets
                .iter()
                .filter(|(k, _)| {
                    k.address == key.address && k.mip == key.mip && k.slice == key.slice
                })
                .map(|(_, t)| *t)
                .max_by_key(|t| t.written);
            match replacement {
                Some(t) => {
                    self.by_place.insert(place, t);
                }
                None => {
                    self.by_place.remove(&place);
                }
            }
        }
        Some(removed)
    }
}

fn scale_by(size: u32, real: u32, guest: u32) -> u32 {
    if real == guest {
        return size;
    }
    let guest = u64::from(guest.max(1));
    ((u64::from(size) * u64::from(real.max(1)) + guest / 2) / guest).max(1) as u32
}

fn view_size(
    key: &NlTextureKey,
    source_guest: (u32, u32),
    source_real: (u32, u32),
    unpacked: bool,
) -> (u32, u32) {
    let wanted = (
        (key.width >> key.first_mip).max(1),
        (key.height >> key.first_mip).max(1),
    );
    if unpacked {
        wanted
    } else {
        (
            scale_by(wanted.0, source_real.0, source_guest.0),
            scale_by(wanted.1, source_real.1, source_guest.1),
        )
    }
}

impl Renderer {
    fn scale_key(image: &NlImage) -> (u32, u32, u32, u32, u32) {
        (
            image.address,
            image.mip,
            image.slice,
            image.width.max(1),
            image.height.max(1),
        )
    }

    pub(crate) fn forced_scale(&self, image: &NlImage) -> Option<u32> {
        self.targets
            .paired_scales
            .get(&Self::scale_key(image))
            .copied()
    }

    /// The GPU texture of a colour or depth buffer, made cleared if new.
    pub fn target(&mut self, image: &NlImage) -> Result<TextureId, String> {
        let pct = self.forced_scale(image).unwrap_or_else(|| {
            target_scale_percent(
                image,
                self.settings.graphics.render_scale_percent,
                self.settings.graphics.gamepad_render_scale_percent,
            )
        });
        let size = (scale_dim(image.width, pct), scale_dim(image.height, pct));
        self.target_with_size(image, size)
    }

    /// Returns a target sized with `pct`, remembering `pct` for future clears
    /// and recreating the texture if an earlier pass created it at another size.
    pub(crate) fn target_scaled(
        &mut self,
        image: &NlImage,
        pct: u32,
        remember: bool,
    ) -> Result<TextureId, String> {
        if remember {
            self.targets
                .paired_scales
                .insert(Self::scale_key(image), pct);
        }
        let size = (scale_dim(image.width, pct), scale_dim(image.height, pct));
        self.target_with_size(image, size)
    }

    fn target_with_size(
        &mut self,
        image: &NlImage,
        (width, height): (u32, u32),
    ) -> Result<TextureId, String> {
        let format = if image.depth {
            depth_format(image.format, self.has_d24)
        } else {
            color_format(image.format)
        }
        .ok_or_else(|| format!("unsupported target format {:#x}", image.format))?;
        let key = TargetKey {
            address: image.address,
            mip: image.mip,
            slice: image.slice,
            format,
            width: image.width.max(1),
            height: image.height.max(1),
        };
        let newest = self.targets.latest(image.address, image.mip, image.slice);
        if let Some(&target) = self.targets.targets.get(&key) {
            let same_size = self
                .store
                .get(target.texture)
                .is_some_and(|t| t.width == width && t.height == height);
            if same_size {
                self.catch_up(target, newest)?;
                return Ok(target.texture);
            }
            if let Some(old) = self.targets.remove(&key) {
                self.release_views(old.texture);
                self.release_texture(old.texture);
            }
        }
        let newest = self.targets.latest(image.address, image.mip, image.slice);
        let attachment = if image.depth {
            sdl::USAGE_DEPTH_TARGET
        } else {
            sdl::USAGE_COLOR_TARGET
        };
        let texture = self.create_texture(&TextureShape {
            format,
            usage: sdl::USAGE_SAMPLER | attachment,
            width,
            height,
            levels: 1,
            view: View::Flat,
        })?;
        if image.depth {
            self.clear_depth_texture(texture, 1.0, 0, true, true);
        } else {
            self.clear_color_texture(texture, sdl::Color::default());
        }
        let target = Target {
            texture,
            written: 0,
        };
        self.targets.insert(key, target);
        self.early.mark_target(image.address);
        self.catch_up(target, newest)?;
        self.targets.mark_written(texture);
        Ok(texture)
    }

    /// The game may go on drawing in the same memory with the other of the
    /// plain and sRGB formats; each is a texture of its own here.
    fn catch_up(&mut self, target: Target, newest: Option<Target>) -> Result<(), String> {
        let Some(newest) = newest.filter(|newest| newest.written > target.written) else {
            return Ok(());
        };
        let (Some(from), Some(to)) = (
            self.store.get(newest.texture),
            self.store.get(target.texture),
        ) else {
            return Ok(());
        };
        if differ_in_srgb(&from, &to) && from.width == to.width && from.height == to.height {
            self.convert(newest.texture, target.texture, IDENTITY)?;
            self.targets.mark_written(target.texture);
        }
        Ok(())
    }

    pub fn clear_color(&mut self, image: &NlImage, color: [f32; 4]) -> Result<(), String> {
        let texture = self.target(image)?;
        let [r, g, b, a] = color;
        self.clear_color_texture(texture, sdl::Color { r, g, b, a });
        self.targets.mark_written(texture);
        Ok(())
    }

    pub fn clear_color_texture(&mut self, id: TextureId, color: sdl::Color) {
        if let Some(recording) = self.recorder() {
            recording.clear_color(id, color);
        }
        let Some(texture) = self.store.get(id) else {
            return;
        };
        self.batch.end_pass();
        let commands = self.batch.commands();
        let info = color_attachment(texture.raw, 0, sdl::CLEAR, color);
        unsafe {
            let pass = sdl::SDL_BeginGPURenderPass(commands, &info, 1, null_mut());
            sdl::SDL_EndGPURenderPass(pass);
        }
    }

    pub fn clear_depth(
        &mut self,
        image: &NlImage,
        depth: f32,
        stencil: u8,
        flags: (bool, bool),
    ) -> Result<(), String> {
        let texture = self.target(image)?;
        self.clear_depth_texture(texture, depth, stencil, flags.0, flags.1);
        self.targets.mark_written(texture);
        Ok(())
    }

    pub fn clear_depth_texture(
        &mut self,
        id: TextureId,
        depth: f32,
        stencil: u8,
        clear_depth: bool,
        clear_stencil: bool,
    ) {
        if let Some(recording) = self.recorder() {
            recording.clear_depth(id, depth, stencil, (clear_depth, clear_stencil));
        }
        let Some(texture) = self.store.get(id) else {
            return;
        };
        self.batch.end_pass();
        let commands = self.batch.commands();
        let op = |clear| if clear { sdl::CLEAR } else { sdl::LOAD };
        let mut info = depth_attachment(texture);
        info.clear_depth = depth.clamp(0.0, 1.0);
        info.clear_stencil = stencil;
        info.load_op = op(clear_depth);
        if has_stencil(texture.format) {
            info.stencil_load_op = op(clear_stencil);
        }
        unsafe {
            let pass = sdl::SDL_BeginGPURenderPass(commands, null_mut(), 0, &info);
            sdl::SDL_EndGPURenderPass(pass);
        }
    }

    /// Copies between buffers when the source lives on the GPU. Otherwise the
    /// destination's GPU copy is dropped, as guest memory holds the newer one.
    pub fn copy_surface(&mut self, source: &NlImage, destination: &NlImage) -> Result<(), String> {
        let Some(from) = self
            .targets
            .latest(source.address, source.mip, source.slice)
        else {
            let place = (destination.address, destination.mip, destination.slice);
            self.drop_targets(|key| (key.address, key.mip, key.slice) == place);
            return Ok(());
        };
        let mut wanted = *destination;
        let from_tex = self.store.get(from.texture);
        wanted.depth = from_tex.is_some_and(|t| t.depth);
        let same_guest = destination.width.max(1) == source.width.max(1)
            && destination.height.max(1) == source.height.max(1);
        let keep_guest = !wanted.depth && is_raw_bit_format(wanted.format);
        let to = match from_tex.filter(|_| same_guest && !keep_guest) {
            Some(tex) => self.target_with_size(&wanted, (tex.width, tex.height))?,
            None => self.target(&wanted)?,
        };
        if to != from.texture {
            self.convert(from.texture, to, IDENTITY)?;
            self.targets.mark_written(to);
        }
        Ok(())
    }

    /// Memory holds something newer than what was drawn at this address.
    pub fn forget_targets(&mut self, address: u32) {
        self.early.unmark_target(address);
        self.targets
            .paired_scales
            .retain(|&(addr, _, _, _, _), _| addr != address);
        self.drop_targets(|key| key.address == address);
    }

    fn drop_targets(&mut self, is_stale: impl Fn(&TargetKey) -> bool) {
        let targets = &self.targets.targets;
        let stale: Vec<TargetKey> = targets
            .keys()
            .filter(|key| is_stale(key))
            .copied()
            .collect();
        for key in stale {
            if let Some(target) = self.targets.remove(&key) {
                self.release_views(target.texture);
                self.release_texture(target.texture);
            }
        }
    }

    fn release_views(&mut self, source: TextureId) {
        let stale: Vec<ViewKey> = self
            .targets
            .views
            .keys()
            .filter(|key| key.source == source)
            .copied()
            .collect();
        for key in stale {
            if let Some((texture, _)) = self.targets.views.remove(&key) {
                self.release_texture(texture);
            }
        }
    }

    /// What a texture unit sees when a buffer lives at the texture's address.
    pub fn target_texture(&mut self, key: &NlTextureKey) -> Option<TextureId> {
        let target = self
            .targets
            .latest(key.image, key.first_mip, key.first_slice)?;
        let source = self.store.get(target.texture)?;
        if source.depth {
            return Some(target.texture);
        }
        if key.kind == KIND_DEPTH_COMPARE {
            return Some(0);
        }
        let unpacked = drawn_blocks(key.format, source.format);
        let source_real = (source.width, source.height);
        let source_guest = self
            .targets
            .by_texture
            .get(&target.texture)
            .map_or(source_real, |tk| (tk.width, tk.height));
        let (width, height) = view_size(key, source_guest, source_real, unpacked.is_some());
        let view = ViewKey {
            source: target.texture,
            format: unpacked
                .map(|(_, format)| format)
                .or(color_format(key.format))
                .unwrap_or(source.format),
            width,
            height,
            select: key.select,
            blocks: unpacked.map(|(blocks, _)| blocks),
        };
        if view.format == source.format
            && view.width == source.width
            && view.height == source.height
            && select_is_identity(view.format, view.select)
        {
            return Some(target.texture);
        }
        self.view(view, target.written).ok()
    }

    /// A converted copy of `key.source`, redone when `written` has moved on.
    pub fn view(&mut self, key: ViewKey, written: u64) -> Result<TextureId, String> {
        let existing = self.targets.views.get(&key).copied();
        if let Some((texture, at)) = existing
            && at == written
        {
            return Ok(texture);
        }
        let texture = match existing {
            Some((texture, _)) => texture,
            None => self.create_texture(&TextureShape {
                format: key.format,
                usage: sdl::USAGE_SAMPLER | sdl::USAGE_COLOR_TARGET,
                width: key.width,
                height: key.height,
                levels: 1,
                view: View::Flat,
            })?,
        };
        if let Some(blocks) = key.blocks {
            if let Some(recording) = self.recorder() {
                recording.convert(key.source, texture, key.select, Some(blocks));
            }
            self.unpack_blocks(key.source, blocks, texture, FIRST, key.select)?;
        } else {
            self.convert(key.source, texture, key.select)?;
        }
        self.targets.views.insert(key, (texture, written));
        Ok(texture)
    }
}

pub fn color_attachment(
    texture: sdl::Handle,
    level: u32,
    load_op: i32,
    clear_color: sdl::Color,
) -> sdl::ColorTargetInfo {
    sdl::ColorTargetInfo {
        texture,
        mip_level: level,
        layer_or_depth_plane: 0,
        clear_color,
        load_op,
        store_op: sdl::STORE,
        resolve_texture: null_mut(),
        resolve_mip_level: 0,
        resolve_layer: 0,
        cycle: false,
        cycle_resolve_texture: false,
        padding1: 0,
        padding2: 0,
    }
}

/// Keeps what the buffer holds.
pub fn depth_attachment(texture: Texture) -> sdl::DepthStencilTargetInfo {
    let stencil = has_stencil(texture.format);
    sdl::DepthStencilTargetInfo {
        texture: texture.raw,
        clear_depth: 1.0,
        load_op: sdl::LOAD,
        store_op: sdl::STORE,
        stencil_load_op: if stencil { sdl::LOAD } else { sdl::DONT_CARE },
        stencil_store_op: if stencil {
            sdl::STORE
        } else {
            sdl::STORE_DONT_CARE
        },
        cycle: false,
        clear_stencil: 0,
        mip_level: 0,
        layer: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(width: u32, height: u32, format: u32, depth: bool) -> NlImage {
        NlImage {
            width,
            height,
            format,
            depth,
            bound: true,
            ..Default::default()
        }
    }

    #[test]
    fn scale_dim_keeps_100_exact_and_rounds_others() {
        assert_eq!(scale_dim(1280, 100), 1280);
        assert_eq!(scale_dim(854, 100), 854);
        assert_eq!(scale_dim(1280, 200), 2560);
        assert_eq!(scale_dim(854, 200), 1708);
        assert_eq!(scale_dim(854, 50), 427);
        assert_eq!(scale_dim(1, 50), 1);
        assert_eq!(scale_dim(0, 200), 2);
    }

    #[test]
    fn exclusions_stay_at_guest_size() {
        assert_eq!(
            target_scale_percent(&img(1280, 720, 0x1A, false), 200, 150),
            200
        );
        assert_eq!(
            target_scale_percent(&img(1280, 720, 0x11, true), 200, 150),
            200
        );
        assert_eq!(
            target_scale_percent(&img(854, 480, 0x1A, false), 200, 150),
            150
        );
        assert_eq!(
            target_scale_percent(&img(854, 480, 0x11, true), 200, 100),
            100
        );
        // Small targets, raw-bit targets, and square shadow maps stay at 100%.
        assert_eq!(
            target_scale_percent(&img(64, 64, 0x1A, false), 200, 150),
            100
        );
        assert_eq!(
            target_scale_percent(&img(32, 64, 0x1A, false), 200, 150),
            100
        );
        assert_eq!(
            target_scale_percent(&img(128, 64, 0x1A, false), 200, 150),
            200
        );
        assert_eq!(
            target_scale_percent(&img(1280, 720, 0x11F, false), 200, 150),
            100
        );
        assert_eq!(
            target_scale_percent(&img(1280, 720, 0x122, false), 200, 150),
            100
        );
        assert_eq!(
            target_scale_percent(&img(1280, 720, 0x823, false), 200, 150),
            100
        );
        assert_eq!(
            target_scale_percent(&img(1024, 1024, 0x11, true), 200, 150),
            100
        );
    }

    #[test]
    fn view_size_scales_requested_size_by_source_factor() {
        let key = NlTextureKey {
            width: 1280,
            height: 720,
            first_mip: 0,
            ..Default::default()
        };
        assert_eq!(
            view_size(&key, (1280, 720), (2560, 1440), false),
            (2560, 1440)
        );
        assert_eq!(
            view_size(&key, (1280, 720), (2560, 1440), true),
            (1280, 720)
        );

        // When the requested view differs from the source target's guest size,
        // keep 100% exact and scale proportionally at other factors.
        let smaller = NlTextureKey {
            width: 640,
            height: 360,
            first_mip: 0,
            ..Default::default()
        };
        assert_eq!(
            view_size(&smaller, (1280, 720), (1280, 720), false),
            (640, 360)
        );
        assert_eq!(
            view_size(&smaller, (1280, 720), (2560, 1440), false),
            (1280, 720)
        );
        assert_eq!(
            view_size(&smaller, (1280, 720), (640, 360), false),
            (320, 180)
        );

        let mip1 = NlTextureKey {
            width: 1280,
            height: 720,
            first_mip: 1,
            ..Default::default()
        };
        assert_eq!(
            view_size(&mip1, (1280, 720), (1280, 720), false),
            (640, 360)
        );
        assert_eq!(
            view_size(&mip1, (1280, 720), (2560, 1440), false),
            (1280, 720)
        );
    }

    #[test]
    fn paired_targets_share_one_scale_factor() {
        let sq_color = img(256, 256, 0x1A, false);
        let sq_depth = img(256, 256, 0x80E, true);
        assert_eq!(
            pair_scale_percent(&[sq_color], Some(&sq_depth), 200, 100),
            200
        );
        // Standalone square depth (shadow map) stays at 100%.
        assert_eq!(pair_scale_percent(&[], Some(&sq_depth), 200, 100), 100);
        // Raw-bit or small colour targets keep their paired depth at 100%.
        let raw_color = img(1280, 720, 0x11F, false);
        let tv_depth = img(1280, 720, 0x11, true);
        assert_eq!(
            pair_scale_percent(&[raw_color], Some(&tv_depth), 200, 100),
            100
        );
        let small_color = img(64, 64, 0x1A, false);
        let small_depth = img(64, 64, 0x11, true);
        assert_eq!(
            pair_scale_percent(&[small_color], Some(&small_depth), 200, 100),
            100
        );
        // GamePad colour+depth pair uses the GamePad factor.
        let pad_color = img(854, 480, 0x1A, false);
        let pad_depth = img(854, 480, 0x11, true);
        assert_eq!(
            pair_scale_percent(&[pad_color], Some(&pad_depth), 200, 150),
            150
        );
    }
}
