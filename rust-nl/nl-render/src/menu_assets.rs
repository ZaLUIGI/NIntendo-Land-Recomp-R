//! Reads optional menu artwork and fonts from the player's own title folder
//! when the settings menu opens for the first time. Missing parts stay `None`
//! so the renderer falls back to plain shapes in the same colours.

use std::collections::HashMap;
use std::path::Path;

use nl_surface::{NlTiling, TILE_1D_THIN, TILE_2D_THIN};

/// Archive paths and member names supplied by the game profile.
#[derive(Clone, Debug, Default)]
pub struct MenuAssetPaths {
    pub font_archive: String,
    pub font_file: String,
    pub ui_pack: String,
    pub icon_pack: String,
    pub pause_btn_archive: String,
    pub pause_btn_ref: String,
    pub back_btn_archive: String,
    pub back_btn_icon: String,
    pub icon_archive: String,
    pub icon_option: String,
    pub panel_archive: String,
    pub panel_pattern: String,
    pub arrow_archive: String,
    pub arrow_icon: String,
    pub bead_archive: String,
    pub bead_tile: String,
}

impl MenuAssetPaths {
    pub fn from_map(map: &std::collections::BTreeMap<String, String>) -> Self {
        let get = |key: &str| map.get(key).cloned().unwrap_or_default();
        Self {
            font_archive: get("font_archive"),
            font_file: get("font_file"),
            ui_pack: get("ui_pack"),
            icon_pack: get("icon_pack"),
            pause_btn_archive: get("pause_btn_archive"),
            pause_btn_ref: get("pause_btn_ref"),
            back_btn_archive: get("back_btn_archive"),
            back_btn_icon: get("back_btn_icon"),
            icon_archive: get("icon_archive"),
            icon_option: get("icon_option"),
            panel_archive: get("panel_archive"),
            panel_pattern: get("panel_pattern"),
            arrow_archive: get("arrow_archive"),
            arrow_icon: get("arrow_icon"),
            bead_archive: get("bead_archive"),
            bead_tile: get("bead_tile"),
        }
    }
}

/// Plain premultiplied-free RGBA8 image in host memory.
#[derive(Clone)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    pub fn byte_size(&self) -> usize {
        self.pixels.len()
    }

    /// Resizes using bilinear sampling into a new image.
    pub fn resized(&self, dst_w: u32, dst_h: u32) -> Self {
        let mut out = Self::new(dst_w.max(1), dst_h.max(1));
        if self.width == 0 || self.height == 0 {
            return out;
        }
        let sx = self.width as f32 / out.width as f32;
        let sy = self.height as f32 / out.height as f32;
        for dy in 0..out.height {
            let fy = ((dy as f32 + 0.5) * sy - 0.5).clamp(0.0, (self.height - 1) as f32);
            let y0 = fy.floor() as u32;
            let y1 = (y0 + 1).min(self.height - 1);
            let wy = fy - y0 as f32;
            for dx in 0..out.width {
                let fx = ((dx as f32 + 0.5) * sx - 0.5).clamp(0.0, (self.width - 1) as f32);
                let x0 = fx.floor() as u32;
                let x1 = (x0 + 1).min(self.width - 1);
                let wx = fx - x0 as f32;
                let p00 = self.pixel(x0, y0);
                let p10 = self.pixel(x1, y0);
                let p01 = self.pixel(x0, y1);
                let p11 = self.pixel(x1, y1);
                let dst = ((dy * out.width + dx) * 4) as usize;
                for c in 0..4 {
                    let top = p00[c] as f32 * (1.0 - wx) + p10[c] as f32 * wx;
                    let bot = p01[c] as f32 * (1.0 - wx) + p11[c] as f32 * wx;
                    out.pixels[dst + c] = (top * (1.0 - wy) + bot * wy).round() as u8;
                }
            }
        }
        out
    }

    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }
}

#[derive(Clone, Copy)]
pub struct GlyphMetrics {
    pub left: i8,
    pub advance: u8,
}

/// Decoded single-channel bitmap font (flipped to top-left origin).
pub struct MenuFont {
    pub cell_w: u32,
    pub cell_h: u32,
    pub cols: u32,
    pub rows: u32,
    pub sheet_w: u32,
    pub sheet_h: u32,
    pub sheets: Vec<Vec<u8>>,
    pub cmap: HashMap<u32, u16>,
    pub cwdh: HashMap<u16, GlyphMetrics>,
}

impl MenuFont {
    pub fn byte_size(&self) -> usize {
        self.sheets.iter().map(Vec::len).sum::<usize>() + self.cmap.len() * 8 + self.cwdh.len() * 6
    }
}

/// Decoded optional artwork loaded lazily from the player's title directory.
#[derive(Default)]
pub struct MenuAssets {
    pub font: Option<MenuFont>,
    pub pause_ref: Option<RgbaImage>,
    pub back_icon: Option<RgbaImage>,
    pub option_icon: Option<RgbaImage>,
    pub panel_pattern: Option<RgbaImage>,
    pub arrow_right: Option<RgbaImage>,
    pub bead_tile: Option<RgbaImage>,
}

impl MenuAssets {
    pub fn load(title_root: &Path, paths: &MenuAssetPaths) -> Self {
        let font = load_font(title_root, &paths.font_archive, &paths.font_file);
        let ui_pack = load_pack(title_root, &paths.ui_pack);
        let icon_pack = load_pack(title_root, &paths.icon_pack);
        let ui_ref = ui_pack.as_deref();
        let icon_ref = icon_pack.as_deref();
        Self {
            font,
            pause_ref: load_nested_bflim(ui_ref, &paths.pause_btn_archive, &paths.pause_btn_ref),
            back_icon: load_nested_bflim(ui_ref, &paths.back_btn_archive, &paths.back_btn_icon),
            option_icon: load_nested_bflim(icon_ref, &paths.icon_archive, &paths.icon_option),
            panel_pattern: load_nested_bflim(ui_ref, &paths.panel_archive, &paths.panel_pattern),
            arrow_right: load_nested_bflim(ui_ref, &paths.arrow_archive, &paths.arrow_icon),
            bead_tile: load_nested_bflim(ui_ref, &paths.bead_archive, &paths.bead_tile),
        }
    }

    pub fn byte_size(&self) -> usize {
        let img = |o: &Option<RgbaImage>| o.as_ref().map_or(0, RgbaImage::byte_size);
        self.font.as_ref().map_or(0, MenuFont::byte_size)
            + img(&self.pause_ref)
            + img(&self.back_icon)
            + img(&self.option_icon)
            + img(&self.panel_pattern)
            + img(&self.arrow_right)
            + img(&self.bead_tile)
    }
}

fn load_pack(title_root: &Path, rel: &str) -> Option<Vec<u8>> {
    if rel.is_empty() {
        return None;
    }
    std::fs::read(title_root.join(rel)).ok()
}

fn load_font(title_root: &Path, archive: &str, member: &str) -> Option<MenuFont> {
    if archive.is_empty() || member.is_empty() {
        return None;
    }
    let raw = std::fs::read(title_root.join(archive)).ok()?;
    let dec = yaz0_decompress(&raw)?;
    let font_bytes = sarc_find(&dec, member)?;
    decode_bffnt(font_bytes)
}

fn load_nested_bflim(pack: Option<&[u8]>, szs_name: &str, bflim_name: &str) -> Option<RgbaImage> {
    let pack = pack?;
    if szs_name.is_empty() || bflim_name.is_empty() {
        return None;
    }
    let szs_raw = sarc_find(pack, szs_name)?;
    let outer_arc = yaz0_decompress(szs_raw)?;
    let inner_arc = first_sarc_member(&outer_arc)?;
    let bflim = sarc_find(inner_arc, bflim_name)?;
    decode_bflim(bflim)
}

fn u16_be(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_be(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Decompresses Yaz0 data, or copies uncompressed bytes through unchanged.
pub fn yaz0_decompress(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 16 || &data[..4] != b"Yaz0" {
        return Some(data.to_vec());
    }
    let size = u32_be(data, 4)? as usize;
    let mut out = Vec::with_capacity(size.min(64 << 20));
    let mut src = 16usize;
    let mut mask = 0u8;
    let mut code = 0u8;
    while out.len() < size {
        if mask == 0 {
            code = *data.get(src)?;
            src += 1;
            mask = 0x80;
        }
        if code & mask != 0 {
            out.push(*data.get(src)?);
            src += 1;
        } else {
            let b1 = *data.get(src)?;
            let b2 = *data.get(src + 1)?;
            src += 2;
            let dist = ((usize::from(b1 & 0x0F) << 8) | usize::from(b2)) + 1;
            let n = if b1 >> 4 == 0 {
                let extra = *data.get(src)?;
                src += 1;
                usize::from(extra) + 18
            } else {
                usize::from(b1 >> 4) + 2
            };
            if dist > out.len() {
                return None;
            }
            for _ in 0..n {
                let byte = out[out.len() - dist];
                out.push(byte);
            }
        }
        mask >>= 1;
    }
    Some(out)
}

fn sarc_entries(data: &[u8]) -> Option<(usize, usize, usize)> {
    if data.len() < 0x20 || &data[..4] != b"SARC" {
        return None;
    }
    let hl = u16_be(data, 4)? as usize;
    let data_off = u32_be(data, 12)? as usize;
    let count = u16_be(data, hl + 6)? as usize;
    Some((hl, data_off, count))
}

fn first_sarc_member(data: &[u8]) -> Option<&[u8]> {
    let (hl, data_off, count) = sarc_entries(data)?;
    if count == 0 {
        return None;
    }
    let start = data_off + u32_be(data, hl + 12 + 8)? as usize;
    let end = data_off + u32_be(data, hl + 12 + 12)? as usize;
    data.get(start..end)
}

/// Finds a SARC member whose path equals or ends with `target`.
pub fn sarc_find<'a>(data: &'a [u8], target: &str) -> Option<&'a [u8]> {
    let (hl, data_off, count) = sarc_entries(data)?;
    let sfat = hl + 12;
    let sfnt = sfat + count * 16 + 8;
    for i in 0..count {
        let entry = sfat + i * 16;
        let flags = u32_be(data, entry + 4)?;
        let name_off = sfnt + ((flags & 0x00FF_FFFF) as usize) * 4;
        let tail = data.get(name_off..)?;
        let end = tail.iter().position(|&b| b == 0)?;
        let name = std::str::from_utf8(&tail[..end]).ok()?;
        if name == target || name.ends_with(target) {
            let start = data_off + u32_be(data, entry + 8)? as usize;
            let stop = data_off + u32_be(data, entry + 12)? as usize;
            return data.get(start..stop);
        }
    }
    None
}

fn untile_surface(
    raw: &[u8],
    w_elem: u32,
    h_elem: u32,
    tile_mode: u32,
    bits: u32,
    pipe_swizzle: u32,
    bank_swizzle: u32,
) -> Vec<u8> {
    let bpe = (bits / 8) as usize;
    let pitch = match tile_mode {
        TILE_1D_THIN => (w_elem + 7) & !7,
        TILE_2D_THIN => (w_elem + 31) & !31,
        _ => w_elem,
    };
    let tiling = NlTiling {
        tile_mode,
        bits,
        pitch,
        height: h_elem,
        depth_order: false,
        pipe_swizzle,
        bank_swizzle,
    };
    let mut out = vec![0u8; (w_elem * h_elem) as usize * bpe];
    let max_off = raw.len().saturating_sub(bpe);
    for y in 0..h_elem {
        for x in 0..w_elem {
            let off = tiling.offset(x, y, 0).unwrap_or(0) as usize;
            if off <= max_off {
                let dst = ((y * w_elem + x) as usize) * bpe;
                out[dst..dst + bpe].copy_from_slice(&raw[off..off + bpe]);
            }
        }
    }
    out
}

fn dec_bc4_block(b: &[u8]) -> [u8; 16] {
    let a0 = b[0];
    let a1 = b[1];
    let mut lut = [0u8; 8];
    lut[0] = a0;
    lut[1] = a1;
    if a0 > a1 {
        for i in 1..7 {
            lut[i + 1] = (((7 - i) as u32 * u32::from(a0) + i as u32 * u32::from(a1)) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            lut[i + 1] = (((5 - i) as u32 * u32::from(a0) + i as u32 * u32::from(a1)) / 5) as u8;
        }
        lut[6] = 0;
        lut[7] = 255;
    }
    let mut bits = 0u64;
    for i in 0..6 {
        bits |= u64::from(b[2 + i]) << (i * 8);
    }
    std::array::from_fn(|k| lut[((bits >> (k * 3)) & 7) as usize])
}

fn rgb565(v: u16) -> [u8; 3] {
    [
        (((v >> 11) & 31) * 255 / 31) as u8,
        (((v >> 5) & 63) * 255 / 63) as u8,
        ((v & 31) * 255 / 31) as u8,
    ]
}

fn dec_bc4_plane(blocks: &[u8], w: u32, h: u32) -> Vec<u8> {
    let cw = w.div_ceil(4);
    let ch = h.div_ceil(4);
    let mut out = vec![0u8; (w * h) as usize];
    for by in 0..ch {
        for bx in 0..cw {
            let o = ((by * cw + bx) * 8) as usize;
            let vals = dec_bc4_block(&blocks[o..o + 8]);
            for k in 0..16u32 {
                let px = bx * 4 + (k & 3);
                let py = by * 4 + (k >> 2);
                if px < w && py < h {
                    out[(py * w + px) as usize] = vals[k as usize];
                }
            }
        }
    }
    out
}

fn dec_bc5_la(blocks: &[u8], w: u32, h: u32) -> RgbaImage {
    let cw = w.div_ceil(4);
    let ch = h.div_ceil(4);
    let mut img = RgbaImage::new(w, h);
    for by in 0..ch {
        for bx in 0..cw {
            let o = ((by * cw + bx) * 16) as usize;
            let lum = dec_bc4_block(&blocks[o..o + 8]);
            let alp = dec_bc4_block(&blocks[o + 8..o + 16]);
            for k in 0..16u32 {
                let px = bx * 4 + (k & 3);
                let py = by * 4 + (k >> 2);
                if px < w && py < h {
                    let dst = ((py * w + px) * 4) as usize;
                    let l = lum[k as usize];
                    img.pixels[dst..dst + 4].copy_from_slice(&[l, l, l, alp[k as usize]]);
                }
            }
        }
    }
    img
}

fn dec_bc3(blocks: &[u8], w: u32, h: u32) -> RgbaImage {
    let cw = w.div_ceil(4);
    let ch = h.div_ceil(4);
    let mut img = RgbaImage::new(w, h);
    for by in 0..ch {
        for bx in 0..cw {
            let o = ((by * cw + bx) * 16) as usize;
            let alp = dec_bc4_block(&blocks[o..o + 8]);
            let c0 = u16::from_le_bytes([blocks[o + 8], blocks[o + 9]]);
            let c1 = u16::from_le_bytes([blocks[o + 10], blocks[o + 11]]);
            let idx = u32::from_le_bytes(blocks[o + 12..o + 16].try_into().unwrap());
            let p0 = rgb565(c0);
            let p1 = rgb565(c1);
            let p2 = std::array::from_fn(|k| ((u16::from(p0[k]) * 2 + u16::from(p1[k])) / 3) as u8);
            let p3 = std::array::from_fn(|k| ((u16::from(p0[k]) + u16::from(p1[k]) * 2) / 3) as u8);
            let pal = [p0, p1, p2, p3];
            for k in 0..16u32 {
                let px = bx * 4 + (k & 3);
                let py = by * 4 + (k >> 2);
                if px < w && py < h {
                    let [r, g, b] = pal[((idx >> (2 * k)) & 3) as usize];
                    let dst = ((py * w + px) * 4) as usize;
                    img.pixels[dst..dst + 4].copy_from_slice(&[r, g, b, alp[k as usize]]);
                }
            }
        }
    }
    img
}

/// Decodes a Wii U BFLIM image into RGBA8.
pub fn decode_bflim(data: &[u8]) -> Option<RgbaImage> {
    if data.len() < 0x28 {
        return None;
    }
    let flim = &data[data.len() - 0x28..data.len() - 0x14];
    let imag = &data[data.len() - 0x14..];
    if &flim[..4] != b"FLIM" || &imag[..4] != b"imag" {
        return None;
    }
    let w = u16_be(imag, 8)? as u32;
    let h = u16_be(imag, 10)? as u32;
    let fmt = *imag.get(14)?;
    let sw_byte = *imag.get(15)?;
    let img_sz = u32_be(imag, 16)? as usize;
    let raw = data.get(..img_sz)?;
    let tm = u32::from(sw_byte & 0x1F);
    let swc = u32::from(sw_byte >> 5);
    let ps = swc & 1;
    let bs = (swc >> 1) & 3;
    let cw = w.div_ceil(4);
    let ch = h.div_ceil(4);
    match fmt {
        14 => Some(dec_bc3(&untile_surface(raw, cw, ch, tm, 128, ps, bs), w, h)),
        15 => {
            let g = dec_bc4_plane(&untile_surface(raw, cw, ch, tm, 64, ps, bs), w, h);
            let mut img = RgbaImage::new(w, h);
            for (i, &v) in g.iter().enumerate() {
                img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
            Some(img)
        }
        16 => {
            let a = dec_bc4_plane(&untile_surface(raw, cw, ch, tm, 64, ps, bs), w, h);
            let mut img = RgbaImage::new(w, h);
            for (i, &v) in a.iter().enumerate() {
                img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[255, 255, 255, v]);
            }
            Some(img)
        }
        17 => Some(dec_bc5_la(
            &untile_surface(raw, cw, ch, tm, 128, ps, bs),
            w,
            h,
        )),
        3 => {
            let lin = untile_surface(raw, w, h, tm, 8, ps, bs);
            let mut img = RgbaImage::new(w, h);
            for (i, &b) in lin.iter().enumerate() {
                let l = (b >> 4) * 17;
                let a = (b & 0x0F) * 17;
                img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[l, l, l, a]);
            }
            Some(img)
        }
        1 => {
            let lin = untile_surface(raw, w, h, tm, 8, ps, bs);
            let mut img = RgbaImage::new(w, h);
            for (i, &a) in lin.iter().enumerate() {
                img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[255, 255, 255, a]);
            }
            Some(img)
        }
        9 => {
            let pixels = untile_surface(raw, w, h, tm, 32, ps, bs);
            Some(RgbaImage {
                width: w,
                height: h,
                pixels,
            })
        }
        _ => None,
    }
}

/// Decodes a Wii U BC4-sheet BFFNT font into flipped alpha sheets and metrics.
pub fn decode_bffnt(data: &[u8]) -> Option<MenuFont> {
    if data.len() < 20 || &data[..4] != b"FFNT" {
        return None;
    }
    let hl = u16_be(data, 6)? as usize;
    let mut pos = hl;
    let mut cmap = HashMap::new();
    let mut cwdh = HashMap::new();
    let mut tglp = None;
    while pos + 8 <= data.len() {
        let sig = &data[pos..pos + 4];
        let bsz = u32_be(data, pos + 4)? as usize;
        if bsz < 8 || pos + bsz > data.len() {
            break;
        }
        match sig {
            b"TGLP" => {
                let cw = u32::from(*data.get(pos + 8)?);
                let ch = u32::from(*data.get(pos + 9)?);
                let n_sheets = usize::from(*data.get(pos + 10)?);
                let sheet_sz = u32_be(data, pos + 12)? as usize;
                let fmt = u16_be(data, pos + 18)?;
                let cols = u32::from(u16_be(data, pos + 20)?);
                let rows = u32::from(u16_be(data, pos + 22)?);
                let sw = u32::from(u16_be(data, pos + 24)?);
                let sh = u32::from(u16_be(data, pos + 26)?);
                let data_off = u32_be(data, pos + 28)? as usize;
                tglp = Some((
                    cw, ch, n_sheets, sheet_sz, fmt, cols, rows, sw, sh, data_off,
                ));
            }
            b"CWDH" => {
                let start = u16_be(data, pos + 8)?;
                let end = u16_be(data, pos + 10)?;
                for i in 0..=(end.saturating_sub(start)) {
                    let o = pos + 16 + usize::from(i) * 3;
                    if o + 3 <= pos + bsz {
                        let left = data[o] as i8;
                        let advance = data[o + 2];
                        cwdh.insert(start + i, GlyphMetrics { left, advance });
                    }
                }
            }
            b"CMAP" => {
                let c_start = u16_be(data, pos + 8)?;
                let c_end = u16_be(data, pos + 10)?;
                let method = u16_be(data, pos + 12)?;
                match method {
                    0 => {
                        let base = u16_be(data, pos + 20)?;
                        for c in c_start..=c_end {
                            cmap.insert(u32::from(c), base + (c - c_start));
                        }
                    }
                    1 => {
                        for (i, c) in (c_start..=c_end).enumerate() {
                            if let Some(gi) = u16_be(data, pos + 20 + i * 2)
                                && gi != u16::MAX
                            {
                                cmap.insert(u32::from(c), gi);
                            }
                        }
                    }
                    2 => {
                        let cnt = u16_be(data, pos + 20)? as usize;
                        for i in 0..cnt {
                            let o = pos + 22 + i * 4;
                            if let (Some(cc), Some(gi)) = (u16_be(data, o), u16_be(data, o + 2)) {
                                cmap.insert(u32::from(cc), gi);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        pos += bsz;
    }
    let (cw, ch, n_sheets, sheet_sz, fmt, cols, rows, sw, sh, data_off) = tglp?;
    if fmt != 0x0C || sw == 0 || sh == 0 || cols == 0 || rows == 0 {
        return None;
    }
    let cbw = sw.div_ceil(4);
    let cbh = sh.div_ceil(4);
    let mut sheets = Vec::with_capacity(n_sheets);
    for s in 0..n_sheets {
        let start = data_off + s * sheet_sz;
        let raw = data.get(start..start + sheet_sz)?;
        let lin = untile_surface(raw, cbw, cbh, TILE_2D_THIN, 64, 0, 0);
        let plane = dec_bc4_plane(&lin, sw, sh);
        // Flip vertically because Wii U font UVs start at the bottom.
        let mut flipped = vec![0u8; plane.len()];
        let stride = sw as usize;
        for y in 0..sh as usize {
            let src_row = (sh as usize - 1 - y) * stride;
            let dst_row = y * stride;
            flipped[dst_row..dst_row + stride].copy_from_slice(&plane[src_row..src_row + stride]);
        }
        sheets.push(flipped);
    }
    Some(MenuFont {
        cell_w: cw,
        cell_h: ch,
        cols,
        rows,
        sheet_w: sw,
        sheet_h: sh,
        sheets,
        cmap,
        cwdh,
    })
}

/// Built-in 5x7 ASCII glyph rows used only when the game's font is missing.
pub fn fallback_glyph(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_root_falls_back_gracefully() {
        let paths = MenuAssetPaths::default();
        let assets = MenuAssets::load(Path::new("no-such-title-dir"), &paths);
        assert!(assets.font.is_none());
        assert!(assets.bead_tile.is_none());
        assert_eq!(assets.byte_size(), 0);
    }

    #[test]
    fn uncompressed_bytes_pass_through_yaz0() {
        let sample = b"SARCtest".to_vec();
        assert_eq!(yaz0_decompress(&sample), Some(sample));
    }

    #[test]
    fn malformed_bflim_returns_none() {
        assert!(decode_bflim(b"short").is_none());
        assert!(decode_bffnt(b"nope").is_none());
    }
}
