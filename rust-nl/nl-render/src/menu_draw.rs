//! Renders the Graphics settings page into a 1280x720 RGBA8 buffer matching
//! the approved game menu layout. The static background layer is built once on
//! first open; only the dynamic row layer is redrawn when focus or values move.

use std::f32::consts::PI;

use crate::menu_assets::{MenuAssets, MenuFont, RgbaImage, fallback_glyph};
use nl_settings::GraphicsSettings;

pub const MENU_W: u32 = 1280;
pub const MENU_H: u32 = 720;

pub const PANEL_X: i32 = 118;
pub const PANEL_Y: i32 = 84;
pub const PANEL_W: i32 = 1044;
pub const PANEL_H: i32 = 464;
const HEADER_H: i32 = 62;

pub const ROW_COUNT: usize = 4;
pub const ROW_START_Y: i32 = PANEL_Y + 102;
pub const ROW_STEP: i32 = 62;
pub const CTRL_CX: i32 = PANEL_X + PANEL_W - 246;
pub const CTRL_W: i32 = 368;
pub const CTRL_H: i32 = 48;
pub const SLIDER_X0: i32 = CTRL_CX - CTRL_W / 2;
pub const SLIDER_X1: i32 = CTRL_CX + CTRL_W / 2 - 78;

pub const APPLY_CX: i32 = 640;
pub const APPLY_CY: i32 = 654;
pub const APPLY_W: i32 = 492;
pub const APPLY_H: i32 = 84;
pub const BACK_TAB_W: i32 = 172;
pub const BACK_TAB_H: i32 = 102;
pub const BACK_TAB_Y0: i32 = 696 - BACK_TAB_H - 8;

/// Focus slots: 0..4 are the Graphics rows, 4 is the Apply button.
pub const FOCUS_APPLY: usize = 4;
pub const FOCUS_COUNT: usize = 5;

const TEXT_SLATE: [u8; 4] = [58, 72, 76, 255];
const ROW_PILLS: [[u8; 4]; ROW_COUNT] = [
    [214, 230, 248, 235],
    [214, 230, 248, 235],
    [226, 238, 224, 235],
    [242, 232, 214, 235],
];
const ROW_LABELS: [&str; ROW_COUNT] = [
    "TV Resolution",
    "GamePad Resolution",
    "Sharpness",
    "Anisotropic Filtering",
];

pub struct MenuCanvas {
    pub static_bg: Vec<u8>,
    pub frame: Vec<u8>,
}

impl MenuCanvas {
    pub fn build(assets: &MenuAssets) -> Self {
        let mut bg = RgbaImage::new(MENU_W, MENU_H);
        draw_bead_background(&mut bg, assets.bead_tile.as_ref());
        draw_milky_panel(
            &mut bg,
            PANEL_X,
            PANEL_Y,
            PANEL_W,
            PANEL_H,
            assets.panel_pattern.as_ref(),
        );
        draw_header_bar(&mut bg, assets.font.as_ref());
        draw_ribbon_and_seal(&mut bg, assets);
        draw_page_cards(&mut bg, assets);
        draw_back_tab(&mut bg, assets);
        let static_bg = bg.pixels;
        let frame = static_bg.clone();
        Self { static_bg, frame }
    }

    #[cfg(test)]
    pub fn byte_size(&self) -> usize {
        self.static_bg.len() + self.frame.len()
    }

    pub fn redraw(&mut self, assets: &MenuAssets, draft: &GraphicsSettings, focus: usize) {
        self.frame.copy_from_slice(&self.static_bg);
        let mut img = RgbaImage {
            width: MENU_W,
            height: MENU_H,
            pixels: std::mem::take(&mut self.frame),
        };
        let values = [
            format!("{}%", draft.render_scale_percent),
            format!("{}%", draft.gamepad_render_scale_percent),
            format!("{}%", draft.sharpening_percent),
            format!("{}x", draft.anisotropy),
        ];
        for i in 0..ROW_COUNT {
            let ry = ROW_START_Y + i as i32 * ROW_STEP;
            let chosen = focus == i;
            if chosen {
                fill_round_rect(
                    &mut img,
                    PANEL_X + 30,
                    ry - 28,
                    PANEL_W - 60,
                    56,
                    24,
                    [255, 240, 184, 150],
                );
                draw_triangle_right(&mut img, PANEL_X + 38, ry, 10, [238, 152, 34, 255]);
            }
            fill_round_rect(&mut img, PANEL_X + 62, ry - 23, 336, 46, 23, ROW_PILLS[i]);
            stroke_round_rect(
                &mut img,
                PANEL_X + 62,
                ry - 23,
                336,
                46,
                23,
                2,
                [255, 255, 255, 220],
            );
            draw_text(
                &mut img,
                assets.font.as_ref(),
                ROW_LABELS[i],
                (PANEL_X + 62 + 168) as f32,
                (ry + 1) as f32,
                28.0,
                TEXT_SLATE,
                1.1,
                Align::Center,
                0.0,
            );
            if i == 2 {
                let frac = draft.sharpening_percent.min(100) as f32 / 100.0;
                draw_slider(
                    &mut img, assets, frac, &values[i], SLIDER_X0, SLIDER_X1, ry, chosen,
                );
            } else {
                draw_selector_pill(
                    &mut img, assets, CTRL_CX, ry, CTRL_W, CTRL_H, &values[i], chosen,
                );
            }
            if i + 1 < ROW_COUNT {
                let sy = ry + ROW_STEP / 2;
                let mut sx = PANEL_X + 54;
                while sx < PANEL_X + PANEL_W - 50 {
                    fill_circle(&mut img, sx, sy, 2, [192, 198, 200, 190]);
                    sx += 12;
                }
            }
        }
        draw_apply_pill(&mut img, assets, focus == FOCUS_APPLY);
        self.frame = img.pixels;
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

#[inline]
fn blend_px(img: &mut RgbaImage, x: i32, y: i32, src: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 || src[3] == 0 {
        return;
    }
    let idx = ((y as u32 * img.width + x as u32) * 4) as usize;
    let a = src[3] as f32 / 255.0;
    let inv = 1.0 - a;
    img.pixels[idx] = (src[0] as f32 * a + img.pixels[idx] as f32 * inv).round() as u8;
    img.pixels[idx + 1] = (src[1] as f32 * a + img.pixels[idx + 1] as f32 * inv).round() as u8;
    img.pixels[idx + 2] = (src[2] as f32 * a + img.pixels[idx + 2] as f32 * inv).round() as u8;
    img.pixels[idx + 3] = 255;
}

fn fill_rect(img: &mut RgbaImage, x0: i32, y0: i32, w: i32, h: i32, col: [u8; 4]) {
    for y in y0.max(0)..(y0 + h).min(img.height as i32) {
        for x in x0.max(0)..(x0 + w).min(img.width as i32) {
            blend_px(img, x, y, col);
        }
    }
}

fn fill_circle(img: &mut RgbaImage, cx: i32, cy: i32, r: i32, col: [u8; 4]) {
    let rr = (r * r) as f32;
    for y in (cy - r)..=(cy + r) {
        for x in (cx - r)..=(cx + r) {
            let d2 = ((x - cx) * (x - cx) + (y - cy) * (y - cy)) as f32;
            if d2 <= rr {
                blend_px(img, x, y, col);
            }
        }
    }
}

fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    outside + qx.max(qy).min(0.0) - r
}

fn fill_round_rect(img: &mut RgbaImage, x0: i32, y0: i32, w: i32, h: i32, r: i32, col: [u8; 4]) {
    let (cx, cy) = (x0 as f32 + w as f32 * 0.5, y0 as f32 + h as f32 * 0.5);
    let (hw, hh, rf) = (w as f32 * 0.5, h as f32 * 0.5, r as f32);
    for y in (y0 - 1).max(0)..(y0 + h + 1).min(img.height as i32) {
        for x in (x0 - 1).max(0)..(x0 + w + 1).min(img.width as i32) {
            let d = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, rf);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (col[3] as f32 * cov).round() as u8;
                blend_px(img, x, y, [col[0], col[1], col[2], a]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_round_rect(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    r: i32,
    stroke_w: i32,
    col: [u8; 4],
) {
    let (cx, cy) = (x0 as f32 + w as f32 * 0.5, y0 as f32 + h as f32 * 0.5);
    let (hw, hh, rf) = (w as f32 * 0.5, h as f32 * 0.5, r as f32);
    let sw = stroke_w as f32 * 0.5;
    for y in (y0 - 2).max(0)..(y0 + h + 2).min(img.height as i32) {
        for x in (x0 - 2).max(0)..(x0 + w + 2).min(img.width as i32) {
            let d = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hw, hh, rf);
            let edge = d.abs() - sw;
            let cov = (0.5 - edge).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (col[3] as f32 * cov).round() as u8;
                blend_px(img, x, y, [col[0], col[1], col[2], a]);
            }
        }
    }
}

fn draw_bead_background(img: &mut RgbaImage, bead_tile: Option<&RgbaImage>) {
    const BEAD: usize = 12;
    let gw = (MENU_W as usize).div_ceil(BEAD) + 1;
    let gh = (MENU_H as usize).div_ceil(BEAD) + 1;
    let mut grid = vec![[0u8; 3]; gw * gh];
    let set = |grid: &mut [[u8; 3]], x: i32, y: i32, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < gw && (y as usize) < gh {
            grid[y as usize * gw + x as usize] = c;
        }
    };
    for y in 0..gh {
        let t = (y as f32 / (gh as f32 * 0.72)).min(1.0);
        let sky = [
            (4.0 + 8.0 * t) as u8,
            (148.0 - 44.0 * t) as u8,
            (180.0 - 46.0 * t) as u8,
        ];
        for x in 0..gw {
            let jit = (((x * 73 + y * 151) % 15) as i32 - 7) / 2;
            grid[y * gw + x] = [
                (sky[0] as i32 + jit).clamp(0, 255) as u8,
                (sky[1] as i32 + jit).clamp(0, 255) as u8,
                (sky[2] as i32 + jit).clamp(0, 255) as u8,
            ];
        }
    }
    let cloud = |grid: &mut [[u8; 3]], cx: i32, cy: i32, w: i32, h: i32| {
        for dy in -h..=h {
            for dx in -w..=w {
                let nx = dx as f32 / (w as f32 + 0.3);
                let ny = dy as f32 / (h as f32 + 0.25);
                if nx * nx + ny * ny <= 1.0 {
                    let c = if dy >= h - 1 {
                        [202, 224, 232]
                    } else {
                        [244, 249, 250]
                    };
                    set(grid, cx + dx, cy + dy, c);
                }
            }
        }
    };
    cloud(&mut grid, 14, 12, 5, 2);
    cloud(&mut grid, 52, 8, 6, 2);
    cloud(&mut grid, 54, 6, 3, 2);
    cloud(&mut grid, 89, 14, 7, 2);
    for x in 0..gw as i32 {
        let top = (38.0 - 3.0 * (x as f32 * 0.08 + 0.5).sin()) as i32;
        for y in top..45 {
            let c = if y < top + 2 {
                [22, 112, 104]
            } else {
                [16, 92, 86]
            };
            set(&mut grid, x, y, c);
        }
    }
    let bush = |grid: &mut [[u8; 3]], cx: i32, by: i32, rw: i32, rh: i32| {
        for dy in -rh..=0 {
            for dx in -rw..=rw {
                let nx = dx as f32 / (rw as f32 + 0.35);
                let ny = (dy as f32 + 0.5) / (rh as f32 + 0.3);
                if nx * nx + ny * ny <= 1.0 {
                    let c = if ny < -0.45 {
                        [66, 186, 62]
                    } else if ny < 0.0 {
                        [30, 148, 46]
                    } else {
                        [14, 104, 34]
                    };
                    set(grid, cx + dx, by + dy, c);
                }
            }
        }
    };
    for (tx, ty) in [(6, 43), (94, 43)] {
        for y in ty - 3..=ty {
            set(&mut grid, tx, y, [118, 66, 22]);
            set(&mut grid, tx - 1, y, [86, 48, 16]);
            set(&mut grid, tx + 1, y, [86, 48, 16]);
        }
        bush(&mut grid, tx, ty - 3, 4, 5);
    }
    bush(&mut grid, 15, 43, 5, 4);
    bush(&mut grid, 101, 43, 5, 4);
    for (bx, by) in [(34, 18), (99, 25)] {
        for dy in 0..3 {
            for dx in 0..3 {
                let c = if dx < 2 && dy < 2 {
                    [242, 198, 36]
                } else {
                    [196, 134, 12]
                };
                set(&mut grid, bx + dx, by + dy, c);
            }
        }
        set(&mut grid, bx + 1, by + 1, [255, 236, 130]);
    }
    for x in 0..gw as i32 {
        set(&mut grid, x, 43, [84, 194, 48]);
        set(&mut grid, x, 44, [38, 152, 34]);
        set(&mut grid, x, 45, [20, 112, 28]);
    }
    for y in 46..gh as i32 {
        let sh = (y - 46) as f32 / (gh - 46).max(1) as f32;
        for x in 0..gw as i32 {
            let c = if y == 46 {
                [140, 74, 8]
            } else if (x + y * 3) % 7 == 0 {
                [(224.0 - 24.0 * sh) as u8, (136.0 - 18.0 * sh) as u8, 18]
            } else {
                [(202.0 - 28.0 * sh) as u8, (116.0 - 18.0 * sh) as u8, 10]
            };
            set(&mut grid, x, y, c);
        }
    }
    let tile_lum: Vec<f32> = if let Some(t) = bead_tile {
        let r = t.resized(BEAD as u32, BEAD as u32);
        (0..BEAD * BEAD)
            .map(|i| r.pixels[i * 4] as f32 / 255.0)
            .collect()
    } else {
        (0..BEAD * BEAD)
            .map(|i| {
                let bx = (i % BEAD) as f32 / (BEAD - 1) as f32;
                let by = (i / BEAD) as f32 / (BEAD - 1) as f32;
                let d = (bx - 0.5).abs().max((by - 0.5).abs());
                if d > 0.45 {
                    0.05
                } else {
                    let spec = (-(((bx - 0.3) * 3.5).powi(2) + ((by - 0.28) * 3.5).powi(2))).exp();
                    0.50 + 0.45 * spec
                }
            })
            .collect()
    };
    for y in 0..MENU_H as usize {
        let vig = 1.0 - 0.08 * ((y as f32 / MENU_H as f32 - 0.42).abs() * 2.0);
        for x in 0..MENU_W as usize {
            let base = grid[(y / BEAD) * gw + (x / BEAD)];
            let tl = tile_lum[(y % BEAD) * BEAD + (x % BEAD)];
            let mult = 0.42 + 0.78 * (tl / 0.52).clamp(0.0, 1.0);
            let spec = ((tl - 0.58) / 0.42).clamp(0.0, 1.0).powf(1.45) * 74.0;
            let dst = (y * MENU_W as usize + x) * 4;
            for c in 0..3 {
                let v = (base[c] as f32 * mult + spec) * vig;
                img.pixels[dst + c] = v.clamp(0.0, 255.0) as u8;
            }
            img.pixels[dst + 3] = 255;
        }
    }
}

fn draw_milky_panel(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    pat: Option<&RgbaImage>,
) {
    fill_round_rect(img, x0 + 2, y0 + 6, w, h, 30, [8, 32, 42, 95]);
    let pat_small = pat.map(|p| p.resized(120, 120));
    let (cx, cy) = (x0 as f32 + w as f32 * 0.5, y0 as f32 + h as f32 * 0.5);
    for y in y0..(y0 + h) {
        let t = (y - y0) as f32 / h as f32;
        for x in x0..(x0 + w) {
            let d = sd_round_rect(
                x as f32 + 0.5,
                y as f32 + 0.5,
                cx,
                cy,
                w as f32 * 0.5,
                h as f32 * 0.5,
                30.0,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let p_val = pat_small.as_ref().map_or(0.0, |p| {
                let px = ((x - x0) as u32) % p.width;
                let py = ((y - y0) as u32) % p.height;
                p.pixel(px, py)[0] as f32 / 255.0
            });
            let r = (248.0 - 8.0 * t - p_val * 10.0).clamp(0.0, 255.0) as u8;
            let g = (250.0 - 11.0 * t - p_val * 8.0).clamp(0.0, 255.0) as u8;
            let b = (249.0 - 15.0 * t - p_val * 4.0).clamp(0.0, 255.0) as u8;
            let a = (228.0 * cov).round() as u8;
            blend_px(img, x, y, [r, g, b, a]);
        }
    }
    stroke_round_rect(img, x0, y0, w, h, 30, 3, [255, 255, 255, 240]);
    stroke_round_rect(
        img,
        x0 + 3,
        y0 + 3,
        w - 6,
        h - 6,
        27,
        2,
        [196, 206, 208, 175],
    );
    // Stitched dashed inner seam.
    let mut sx = x0 + 40;
    while sx < x0 + w - 40 {
        fill_rect(img, sx, y0 + 10, 7, 2, [255, 255, 255, 205]);
        fill_rect(img, sx, y0 + h - 12, 7, 2, [255, 255, 255, 205]);
        sx += 13;
    }
    let mut sy = y0 + 40;
    while sy < y0 + h - 40 {
        fill_rect(img, x0 + 10, sy, 2, 7, [255, 255, 255, 205]);
        fill_rect(img, x0 + w - 12, sy, 2, 7, [255, 255, 255, 205]);
        sy += 13;
    }
}

fn draw_header_bar(img: &mut RgbaImage, font: Option<&MenuFont>) {
    let x0 = PANEL_X + 3;
    let y0 = PANEL_Y + 3;
    let w = PANEL_W - 6;
    let cx = x0 as f32 + w as f32 * 0.5;
    let cy = y0 as f32 + (HEADER_H + 24) as f32 * 0.5;
    for y in y0..(y0 + HEADER_H) {
        let t = (y - y0) as f32 / HEADER_H as f32;
        let sheen = (-((t - 0.16) / 0.18).powi(2)).exp();
        for x in x0..(x0 + w) {
            let d = sd_round_rect(
                x as f32 + 0.5,
                y as f32 + 0.5,
                cx,
                cy,
                w as f32 * 0.5,
                (HEADER_H + 24) as f32 * 0.5,
                27.0,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let tw = 0.94 + 0.06 * (((x - x0) as f32 + t * 42.0) * (2.0 * PI / 9.0)).sin();
            let r = ((46.0 - 20.0 * t + 32.0 * sheen) * tw).clamp(0.0, 255.0) as u8;
            let g = ((104.0 - 38.0 * t + 40.0 * sheen) * tw).clamp(0.0, 255.0) as u8;
            let b = ((182.0 - 48.0 * t + 34.0 * sheen) * tw).clamp(0.0, 255.0) as u8;
            blend_px(img, x, y, [r, g, b, (255.0 * cov) as u8]);
        }
    }
    fill_rect(img, x0, y0 + HEADER_H - 3, w, 3, [22, 46, 102, 235]);
    draw_text(
        img,
        font,
        "Graphics",
        (PANEL_X + PANEL_W - 36) as f32,
        (PANEL_Y + 34) as f32,
        36.0,
        [14, 24, 58, 175],
        2.0,
        Align::Right,
        0.16,
    );
    draw_text(
        img,
        font,
        "Graphics",
        (PANEL_X + PANEL_W - 37) as f32,
        (PANEL_Y + 32) as f32,
        36.0,
        [250, 248, 242, 255],
        2.0,
        Align::Right,
        0.16,
    );
}

fn draw_ribbon_and_seal(img: &mut RgbaImage, assets: &MenuAssets) {
    let angle = -3.3_f32.to_radians();
    let (ca, sa) = (angle.cos(), angle.sin());
    let (ox, oy) = (10.0_f32, 24.0_f32);
    let (rw, rh) = (412.0_f32, 82.0_f32);
    for y in 0..150i32 {
        for x in 0..470i32 {
            let lx = (x as f32 - ox) * ca + (y as f32 - oy) * sa;
            let ly = -(x as f32 - ox) * sa + (y as f32 - oy) * ca;
            if !(0.0..=rw).contains(&lx) || !(0.0..=rh).contains(&ly) {
                continue;
            }
            let notch = 28.0 * (1.0 - ((ly - rh * 0.5).abs() / (rh * 0.5)));
            if lx > rw - notch {
                continue;
            }
            let is_edge = ly < 11.0 || ly > rh - 12.0;
            let twill = 0.88 + 0.14 * ((lx + ly * 1.1) * (2.0 * PI / 7.5)).sin();
            let shade = 1.06 - 0.16 * (ly / rh);
            let base = if is_edge {
                [44.0, 62.0, 168.0]
            } else {
                [196.0, 36.0, 44.0]
            };
            let r = (base[0] * twill * shade).clamp(0.0, 255.0) as u8;
            let g = (base[1] * twill * shade).clamp(0.0, 255.0) as u8;
            let b = (base[2] * twill * shade).clamp(0.0, 255.0) as u8;
            blend_px(img, x, y, [r, g, b, 255]);
        }
    }
    draw_text(
        img,
        assets.font.as_ref(),
        "Settings",
        142.0,
        54.0,
        38.0,
        [48, 8, 12, 165],
        1.6,
        Align::Left,
        0.16,
    );
    draw_text(
        img,
        assets.font.as_ref(),
        "Settings",
        141.0,
        52.0,
        38.0,
        [250, 244, 224, 255],
        1.6,
        Align::Left,
        0.16,
    );
    draw_gold_seal(img, 70, 64, 56, assets.option_icon.as_ref());
}

fn draw_gold_seal(img: &mut RgbaImage, cx: i32, cy: i32, r_outer: i32, icon: Option<&RgbaImage>) {
    for y in (cy - r_outer - 6)..=(cy + r_outer + 8) {
        for x in (cx - r_outer - 6)..=(cx + r_outer + 6) {
            let dx = (x - cx) as f32;
            let dy = (y - cy) as f32;
            let dist = dx.hypot(dy);
            let ang = dy.atan2(dx);
            let edge = r_outer as f32 * (0.94 + 0.06 * (16.0 * ang).cos());
            if dist <= edge + 2.0 && dy > -r_outer as f32 + 4.0 {
                let sh_cov = (1.0 - (dist - edge + 0.0) / 3.0).clamp(0.0, 1.0);
                if sh_cov > 0.0 && dist > edge {
                    blend_px(img, x, y + 3, [24, 14, 4, (110.0 * sh_cov) as u8]);
                }
            }
            if dist <= edge {
                let nx = dx / r_outer as f32;
                let ny = dy / r_outer as f32;
                let sheen = (-((nx * 0.72 + ny * 0.72 + 0.25) / 0.42).powi(2)).exp() * 58.0;
                let grad = (1.0 - (nx * 0.25 + ny * 0.35) * 0.48).clamp(0.55, 1.25);
                let inner = r_outer as f32 - 22.0;
                let c = if dist < inner {
                    [182, 134, 30, 255]
                } else if (dist - (r_outer as f32 - 11.0)).abs() < 2.2 {
                    [146, 102, 18, 255]
                } else {
                    [
                        (218.0 * grad + sheen).clamp(0.0, 255.0) as u8,
                        (174.0 * grad + sheen * 0.9).clamp(0.0, 255.0) as u8,
                        (56.0 * grad + sheen * 0.5).clamp(0.0, 255.0) as u8,
                        255,
                    ]
                };
                blend_px(img, x, y, c);
            }
        }
    }
    if let Some(ic) = icon {
        let small = ic.resized(48, 48);
        for y in 0..small.height {
            for x in 0..small.width {
                let a = small.pixel(x, y)[3];
                if a > 0 {
                    blend_px(
                        img,
                        cx - 24 + x as i32,
                        cy - 24 + y as i32,
                        [255, 236, 148, a],
                    );
                }
            }
        }
    } else {
        fill_circle(img, cx, cy, 12, [255, 236, 148, 255]);
        fill_circle(img, cx, cy, 6, [182, 134, 30, 255]);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pearl_pill(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    focused: bool,
    edge_left: bool,
    ref_tex: Option<&RgbaImage>,
) {
    let r = h / 2;
    let cx = if edge_left {
        x0 as f32 + (w - r) as f32
    } else {
        x0 as f32 + w as f32 * 0.5
    };
    let cy = y0 as f32 + h as f32 * 0.5;
    fill_round_rect(
        img,
        x0 - if edge_left { r } else { 0 },
        y0 + 5,
        w + if edge_left { r } else { 0 },
        h,
        r,
        [14, 34, 42, 95],
    );
    if focused {
        fill_round_rect(
            img,
            x0 - 4,
            y0 - 4,
            w + 8,
            h + 8,
            r + 4,
            [255, 224, 128, 120],
        );
    }
    let rx0 = x0 - if edge_left { r } else { 0 };
    let rw = w + if edge_left { r } else { 0 };
    for y in y0.max(0)..(y0 + h).min(img.height as i32) {
        let ny = (y - y0) as f32 / (h - 1).max(1) as f32;
        for x in x0.max(0)..(x0 + w).min(img.width as i32) {
            let d = sd_round_rect(
                x as f32 + 0.5,
                y as f32 + 0.5,
                if edge_left {
                    rx0 as f32 + rw as f32 * 0.5
                } else {
                    cx
                },
                cy,
                rw as f32 * 0.5,
                h as f32 * 0.5,
                r as f32,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let nx = (x - x0) as f32 / (w - 1).max(1) as f32;
            let rim = ((-d) / r as f32).clamp(0.0, 1.0);
            let rim_inv = (1.0 - rim).clamp(0.0, 1.0);
            let base = 255.0 - 24.0 * rim_inv.powf(1.45);
            let phase = nx * 4.6 + ny * 1.4 + (ny * PI).sin() * 0.8;
            let caustic = rim_inv.powf(1.1) * if focused { 0.58 } else { 0.50 };
            let spec = (-((ny - 0.24) / 0.19).powi(2)).exp() * (1.0 - rim_inv * 0.45) * 30.0;
            let mut rr = base + (phase * 1.7).sin() * 34.0 * caustic + spec;
            let mut gg = base + (phase * 1.7 + 2.1).sin() * 30.0 * caustic + spec;
            let mut bb = base + (phase * 1.7 + 4.2).sin() * 36.0 * caustic + spec;
            if focused {
                rr += 8.0 * rim_inv;
                gg += 3.0 * rim_inv;
                bb -= 12.0 * rim_inv;
            }
            blend_px(
                img,
                x,
                y,
                [
                    rr.clamp(0.0, 255.0) as u8,
                    gg.clamp(0.0, 255.0) as u8,
                    bb.clamp(0.0, 255.0) as u8,
                    (255.0 * cov) as u8,
                ],
            );
        }
    }
    if let Some(rt) = ref_tex {
        let corner = rt.resized(r.max(8) as u32, r.max(8) as u32);
        for y in 0..corner.height {
            for x in 0..corner.width {
                let a = (corner.pixel(x, y)[3] as f32 * 0.26) as u8;
                if a > 0 {
                    if !edge_left {
                        blend_px(img, x0 + x as i32, y0 + y as i32, [255, 255, 255, a]);
                    }
                    blend_px(
                        img,
                        x0 + w - 1 - x as i32,
                        y0 + y as i32,
                        [255, 255, 255, a],
                    );
                }
            }
        }
    }
    let outer = if focused {
        [196, 178, 134, 235]
    } else {
        [164, 174, 180, 230]
    };
    stroke_round_rect(img, rx0, y0, rw, h, r, 3, outer);
    stroke_round_rect(
        img,
        rx0 + 3,
        y0 + 3,
        rw - 6,
        h - 6,
        (r - 3).max(2),
        2,
        [255, 254, 248, 255],
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_selector_pill(
    img: &mut RgbaImage,
    assets: &MenuAssets,
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    value: &str,
    focused: bool,
) {
    draw_pearl_pill(
        img,
        cx - w / 2,
        cy - h / 2,
        w,
        h,
        focused,
        false,
        assets.pause_ref.as_ref(),
    );
    let cap_r = h / 2 - 6;
    let lx = cx - w / 2 + h / 2 - 1;
    let rx = cx + w / 2 - h / 2 + 1;
    let ac = if focused {
        [156, 108, 22, 255]
    } else {
        [68, 82, 86, 255]
    };
    for cap_x in [lx, rx] {
        fill_circle(img, cap_x, cy, cap_r, [232, 236, 239, 215]);
    }
    draw_arrow(img, assets.arrow_right.as_ref(), lx - 1, cy, true, ac);
    draw_arrow(img, assets.arrow_right.as_ref(), rx + 1, cy, false, ac);
    draw_text(
        img,
        assets.font.as_ref(),
        value,
        cx as f32,
        (cy + 1) as f32,
        27.0,
        TEXT_SLATE,
        1.4,
        Align::Center,
        0.0,
    );
}

fn draw_arrow(
    img: &mut RgbaImage,
    tex: Option<&RgbaImage>,
    cx: i32,
    cy: i32,
    left: bool,
    col: [u8; 4],
) {
    if let Some(t) = tex {
        let s = t.resized(16, 24);
        for y in 0..s.height {
            for x in 0..s.width {
                let sx = if left { s.width - 1 - x } else { x };
                let a = s.pixel(sx, y)[3];
                if a > 0 {
                    blend_px(
                        img,
                        cx - 8 + x as i32,
                        cy - 12 + y as i32,
                        [col[0], col[1], col[2], a],
                    );
                }
            }
        }
    } else if left {
        draw_triangle_left(img, cx + 4, cy, 9, col);
    } else {
        draw_triangle_right(img, cx - 4, cy, 9, col);
    }
}

fn draw_triangle_right(img: &mut RgbaImage, x0: i32, cy: i32, size: i32, col: [u8; 4]) {
    for dy in -size..=size {
        let len = ((size - dy.abs()) as f32 * 1.15) as i32;
        for dx in 0..=len {
            blend_px(img, x0 + dx, cy + dy, col);
        }
    }
}

fn draw_triangle_left(img: &mut RgbaImage, x0: i32, cy: i32, size: i32, col: [u8; 4]) {
    for dy in -size..=size {
        let len = ((size - dy.abs()) as f32 * 1.15) as i32;
        for dx in 0..=len {
            blend_px(img, x0 - dx, cy + dy, col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slider(
    img: &mut RgbaImage,
    assets: &MenuAssets,
    frac: f32,
    value: &str,
    x0: i32,
    x1: i32,
    cy: i32,
    focused: bool,
) {
    let tr = 11;
    fill_round_rect(img, x0, cy - tr, x1 - x0, tr * 2, tr, [192, 202, 206, 220]);
    stroke_round_rect(
        img,
        x0,
        cy - tr,
        x1 - x0,
        tr * 2,
        tr,
        2,
        [255, 255, 255, 240],
    );
    let inner_w = x1 - x0 - 4;
    let fw = ((inner_w as f32 * frac).round() as i32).max(tr * 2);
    fill_round_rect(
        img,
        x0 + 2,
        cy - tr + 2,
        fw,
        tr * 2 - 4,
        tr - 2,
        [110, 198, 230, 255],
    );
    let kx = x0 + 2 + fw - 4;
    let kr = 17;
    draw_pearl_pill(img, kx - kr, cy - kr, kr * 2, kr * 2, focused, false, None);
    draw_text(
        img,
        assets.font.as_ref(),
        value,
        (x1 + 14) as f32,
        (cy + 1) as f32,
        28.0,
        TEXT_SLATE,
        1.0,
        Align::Left,
        0.0,
    );
}

fn draw_page_cards(img: &mut RgbaImage, assets: &MenuAssets) {
    let labels = ["Display", "Graphics", "Audio", "Controls", "Game"];
    let (cw, ch, gap) = (152, 88, 22);
    let total = labels.len() as i32 * cw + (labels.len() as i32 - 1) * gap;
    let sx0 = 640 - total / 2;
    let cy = PANEL_Y + PANEL_H - 52;
    for (i, label) in labels.iter().enumerate() {
        let x0 = sx0 + i as i32 * (cw + gap);
        let selected = i == 1;
        fill_round_rect(img, x0, cy + 4, cw, ch, 10, [10, 30, 38, 110]);
        if selected {
            fill_round_rect(img, x0 - 4, cy - 4, cw + 8, ch + 8, 13, [244, 184, 72, 165]);
            fill_round_rect(img, x0, cy, cw, ch, 9, [252, 248, 236, 255]);
            stroke_round_rect(img, x0, cy, cw, ch, 9, 4, [214, 168, 72, 255]);
            let tx = x0 + cw / 2;
            for dy in 0..14 {
                let half = (14 - dy) * 12 / 14;
                fill_rect(
                    img,
                    tx - half,
                    cy - 13 + dy,
                    half * 2,
                    1,
                    [238, 178, 56, 255],
                );
            }
            draw_card_icon(
                img,
                i,
                tx,
                cy + 34,
                [186, 132, 34, 255],
                [252, 248, 236, 255],
                assets,
            );
            draw_text(
                img,
                assets.font.as_ref(),
                label,
                tx as f32,
                (cy + 70) as f32,
                21.0,
                [74, 62, 34, 255],
                0.8,
                Align::Center,
                0.0,
            );
        } else {
            // Other cards are greyed out and cannot be chosen yet.
            fill_round_rect(img, x0, cy, cw, ch, 9, [216, 222, 226, 228]);
            stroke_round_rect(img, x0, cy, cw, ch, 9, 3, [170, 178, 182, 220]);
            draw_card_icon(
                img,
                i,
                x0 + cw / 2,
                cy + 34,
                [146, 154, 160, 215],
                [216, 222, 226, 255],
                assets,
            );
            draw_text(
                img,
                assets.font.as_ref(),
                label,
                (x0 + cw / 2) as f32,
                (cy + 70) as f32,
                21.0,
                [132, 140, 146, 220],
                0.8,
                Align::Center,
                0.0,
            );
        }
    }
}

fn draw_card_icon(
    img: &mut RgbaImage,
    index: usize,
    cx: i32,
    cy: i32,
    col: [u8; 4],
    bg: [u8; 4],
    assets: &MenuAssets,
) {
    match index {
        0 => {
            // Display: monitor outline and stand
            stroke_round_rect(img, cx - 22, cy - 17, 44, 29, 3, 3, col);
            fill_rect(img, cx - 4, cy + 12, 8, 6, col);
            fill_rect(img, cx - 12, cy + 17, 24, 3, col);
        }
        1 => {
            // Graphics: diamond with three small sparkles
            for dy in -13i32..=13 {
                let half = 13 - dy.abs();
                fill_rect(img, cx - half, cy + dy, half * 2 + 1, 1, col);
            }
            for dy in -6i32..=6 {
                let half = 6 - dy.abs();
                fill_rect(img, cx - half, cy + dy, half * 2 + 1, 1, bg);
            }
            for (sx, sy, r) in [
                (cx + 15, cy - 12, 3),
                (cx + 18, cy + 2, 2),
                (cx - 16, cy + 10, 2),
            ] {
                fill_circle(img, sx, sy, r, col);
            }
        }
        2 => {
            // Audio: speaker cone and sound waves
            fill_rect(img, cx - 16, cy - 7, 8, 14, col);
            for dx in 0..10 {
                let hh = 7 + dx;
                fill_rect(img, cx - 8 + dx, cy - hh, 1, hh * 2, col);
            }
            for (rad, y_span) in [(10.0f32, 8i32), (16.0f32, 13i32)] {
                for dy in -y_span..=y_span {
                    let xf = (rad * rad - (dy as f32) * (dy as f32)).max(0.0).sqrt();
                    let px = cx + 4 + xf.round() as i32;
                    fill_rect(img, px, cy + dy, 3, 1, col);
                }
            }
        }
        3 => {
            // Controls: rounded gamepad with D-pad and two buttons
            stroke_round_rect(img, cx - 22, cy - 12, 44, 24, 12, 3, col);
            fill_rect(img, cx - 13, cy - 2, 10, 4, col);
            fill_rect(img, cx - 10, cy - 5, 4, 10, col);
            fill_circle(img, cx + 8, cy - 3, 2, col);
            fill_circle(img, cx + 13, cy + 3, 2, col);
        }
        _ => {
            // Game: wrench icon from game assets when available
            if let Some(ic) = &assets.option_icon {
                let small = ic.resized(34, 34);
                for y in 0..small.height {
                    for x in 0..small.width {
                        let a = small.pixel(x, y)[3];
                        if a > 0 {
                            blend_px(
                                img,
                                cx - 17 + x as i32,
                                cy - 17 + y as i32,
                                [
                                    col[0],
                                    col[1],
                                    col[2],
                                    (u16::from(a) * u16::from(col[3]) / 255) as u8,
                                ],
                            );
                        }
                    }
                }
            } else {
                fill_circle(img, cx, cy, 10, col);
                fill_circle(img, cx, cy, 5, bg);
            }
        }
    }
}

fn draw_back_tab(img: &mut RgbaImage, assets: &MenuAssets) {
    draw_pearl_pill(
        img,
        0,
        BACK_TAB_Y0,
        BACK_TAB_W,
        BACK_TAB_H,
        false,
        true,
        assets.pause_ref.as_ref(),
    );
    if let Some(ic) = &assets.back_icon {
        let small = ic.resized(68, 68);
        for y in 0..small.height {
            for x in 0..small.width {
                let p = small.pixel(x, y);
                if p[3] > 0 {
                    let lum = p[0] as f32 / 255.0;
                    blend_px(
                        img,
                        42 + x as i32,
                        BACK_TAB_Y0 + 18 + y as i32,
                        [
                            (66.0 * lum) as u8,
                            (80.0 * lum) as u8,
                            (84.0 * lum) as u8,
                            p[3],
                        ],
                    );
                }
            }
        }
    } else {
        draw_triangle_left(img, 74, BACK_TAB_Y0 + 54, 18, [66, 80, 84, 255]);
    }
    fill_circle(img, 108, BACK_TAB_Y0 + 36, 17, [66, 80, 84, 255]);
    fill_circle(img, 108, BACK_TAB_Y0 + 36, 15, [252, 253, 254, 255]);
    draw_text(
        img,
        assets.font.as_ref(),
        "B",
        108.0,
        (BACK_TAB_Y0 + 37) as f32,
        24.0,
        [66, 80, 84, 255],
        0.0,
        Align::Center,
        0.0,
    );
}

fn draw_apply_pill(img: &mut RgbaImage, assets: &MenuAssets, focused: bool) {
    draw_pearl_pill(
        img,
        APPLY_CX - APPLY_W / 2,
        APPLY_CY - APPLY_H / 2,
        APPLY_W,
        APPLY_H,
        focused,
        false,
        assets.pause_ref.as_ref(),
    );
    let tw = measure_text(assets.font.as_ref(), "Apply", 36.0, 2.0);
    let lx = APPLY_CX as f32 - (50.0 + tw) * 0.5;
    let cx = (lx + 18.0) as i32;
    fill_circle(img, cx, APPLY_CY, 18, TEXT_SLATE);
    fill_circle(img, cx, APPLY_CY, 15, [252, 253, 254, 255]);
    fill_rect(img, cx - 9, APPLY_CY - 1, 18, 3, TEXT_SLATE);
    fill_rect(img, cx - 1, APPLY_CY - 9, 3, 18, TEXT_SLATE);
    draw_text(
        img,
        assets.font.as_ref(),
        "Apply",
        lx + 50.0,
        (APPLY_CY + 1) as f32,
        36.0,
        TEXT_SLATE,
        2.0,
        Align::Left,
        0.0,
    );
}

fn measure_text(font: Option<&MenuFont>, text: &str, size_px: f32, tracking: f32) -> f32 {
    let Some(font) = font else {
        let adv = size_px * 0.62;
        return text.chars().count() as f32 * adv
            + text.chars().count().saturating_sub(1) as f32 * tracking;
    };
    let scale = size_px / font.cell_h.max(1) as f32;
    let mut w = 0.0;
    let count = text.chars().count();
    for (i, ch) in text.chars().enumerate() {
        let adv = font
            .cmap
            .get(&(ch as u32))
            .and_then(|gi| font.cwdh.get(gi))
            .map_or(font.cell_w as f32 * 0.45, |m| m.advance as f32)
            * scale;
        w += adv + if i + 1 < count { tracking } else { 0.0 };
    }
    w
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    img: &mut RgbaImage,
    font: Option<&MenuFont>,
    text: &str,
    x: f32,
    y: f32,
    size_px: f32,
    color: [u8; 4],
    tracking: f32,
    align: Align,
    italic: f32,
) {
    let total_w = measure_text(font, text, size_px, tracking);
    let mut cx = match align {
        Align::Left => x,
        Align::Center => x - total_w * 0.5,
        Align::Right => x - total_w,
    };
    let top_y = y - size_px * 0.52;
    let Some(font) = font else {
        let px = (size_px / 8.0).max(1.0);
        for ch in text.chars() {
            let rows = fallback_glyph(ch);
            for (ry, &bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if (bits >> (4 - rx)) & 1 != 0 {
                        let gx = (cx + rx as f32 * px).round() as i32;
                        let gy = (top_y + ry as f32 * px).round() as i32;
                        let sz = px.ceil() as i32;
                        fill_rect(img, gx, gy, sz, sz, color);
                    }
                }
            }
            cx += size_px * 0.62 + tracking;
        }
        return;
    };
    let scale = size_px / font.cell_h.max(1) as f32;
    let per_sheet = font.cols * font.rows;
    let nw = (font.cell_w as f32 * scale).round().max(1.0) as i32;
    let nh = (font.cell_h as f32 * scale).round().max(1.0) as i32;
    for ch in text.chars() {
        let Some(&gi) = font.cmap.get(&(ch as u32)) else {
            cx += font.cell_w as f32 * 0.45 * scale + tracking;
            continue;
        };
        let metrics = font.cwdh.get(&gi).copied();
        let left = metrics.map_or(0.0, |m| m.left as f32) * scale;
        let adv = metrics.map_or(font.cell_w as f32, |m| m.advance as f32) * scale;
        if ch != ' ' {
            let s_idx = gi as u32 / per_sheet;
            if let Some(sheet) = font.sheets.get(s_idx as usize) {
                let li = gi as u32 % per_sheet;
                let gx0 = (li % font.cols) * (font.cell_w + 1) + 1;
                let gy0 = (li / font.cols) * (font.cell_h + 1) + 1;
                let stride = font.sheet_w as usize;
                for dy in 0..nh {
                    let sy = gy0 + ((dy as f32 + 0.5) / scale) as u32;
                    if sy >= font.sheet_h {
                        continue;
                    }
                    let shear = italic * (nh as f32 * 0.6 - dy as f32);
                    for dx in 0..nw {
                        let sx = gx0 + ((dx as f32 + 0.5) / scale) as u32;
                        if sx >= font.sheet_w {
                            continue;
                        }
                        let raw_a = sheet[sy as usize * stride + sx as usize];
                        if raw_a > 8 {
                            let boost = ((raw_a as f32 - 8.0) * 1.12).clamp(0.0, 255.0);
                            let a = (boost * (color[3] as f32 / 255.0)).round() as u8;
                            let px = (cx + left + dx as f32 + shear).round() as i32;
                            let py = (top_y + dy as f32).round() as i32;
                            blend_px(img, px, py, [color[0], color[1], color[2], a]);
                        }
                    }
                }
            }
        }
        cx += adv + tracking;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_draws_with_no_game_assets_and_fits_memory_limit() {
        let assets = MenuAssets::default();
        let mut canvas = MenuCanvas::build(&assets);
        canvas.redraw(&assets, &GraphicsSettings::default(), 0);
        assert_eq!(canvas.frame.len(), (MENU_W * MENU_H * 4) as usize);
        assert!(canvas.byte_size() < 10 << 20);
        assert!(canvas.frame.chunks(4).any(|p| p[3] == 255));
    }
}
