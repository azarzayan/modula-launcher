use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use freya::engine::prelude::{
    AlphaType, ColorType, Data, FilterMode, ISize, Image as SkImage, ImageInfo, RuntimeEffect,
    SamplingOptions, Shader, TileMode, raster_from_data,
};
use freya::prelude::*;
use skia_safe::runtime_effect::ChildPtr;

use crate::{AppAssets, theme::colors};

const TEX: usize = 512;
const BLUR_TEX: usize = 128;
const BOX: f32 = 0.75;
const TAIL_SECS: f32 = 1.1;
const OUTRO_SECS: f32 = 0.5;
const DEFAULT_DURATION_END: f32 = 2.4 + TAIL_SECS;

static LOGO_TEXTURES: OnceLock<Option<Arc<LogoTextures>>> = OnceLock::new();
thread_local! {
    static LIQUID_GLASS_EFFECT: RefCell<Option<Result<RuntimeEffect, String>>> =
        const { RefCell::new(None) };
}

struct LogoTextures {
    sdf: SkImage,
    color: SkImage,
    blur: SkImage,
}

impl LogoTextures {
    fn child_shaders(&self) -> Option<[ChildPtr; 3]> {
        let linear = SamplingOptions::from(FilterMode::Linear);
        let sdf = self
            .sdf
            .to_shader((TileMode::Clamp, TileMode::Clamp), linear, None)?;
        let col = self
            .color
            .to_shader((TileMode::Clamp, TileMode::Clamp), linear, None)?;
        let blur = self
            .blur
            .to_shader((TileMode::Clamp, TileMode::Clamp), linear, None)?;
        Some([
            ChildPtr::Shader(sdf),
            ChildPtr::Shader(col),
            ChildPtr::Shader(blur),
        ])
    }
}

fn load_modula_textures() -> Option<&'static Arc<LogoTextures>> {
    LOGO_TEXTURES
        .get_or_init(|| build_logo_textures("modula-logo.png").map(Arc::new))
        .as_ref()
}

fn get_effect() -> Option<RuntimeEffect> {
    LIQUID_GLASS_EFFECT.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let result = borrow
            .get_or_insert_with(|| RuntimeEffect::make_for_shader(LIQUID_GLASS_SHADER, None));
        match result {
            Ok(effect) => Some(effect.clone()),
            Err(err) => {
                tracing::error!("LiquidGlassLogoReveal SkSL compile error: {err}");
                None
            }
        }
    })
}

fn build_logo_textures(asset_path: &str) -> Option<LogoTextures> {
    let bytes = AppAssets::get_bytes(asset_path)?;
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (sw, sh) = decoded.dimensions();
    if sw == 0 || sh == 0 {
        return None;
    }

    let rgba_buf = fit_to_texture(&decoded, TEX);
    let sdf_f32 = build_sdf(&rgba_buf, TEX);

    let mut sdf_bytes = Vec::with_capacity(TEX * TEX * 8);
    let one_f16 = f32_to_f16(1.0);
    let zero_f16 = f32_to_f16(0.0);
    for &d in &sdf_f32 {
        sdf_bytes.extend_from_slice(&f32_to_f16(d).to_le_bytes());
        sdf_bytes.extend_from_slice(&zero_f16.to_le_bytes());
        sdf_bytes.extend_from_slice(&zero_f16.to_le_bytes());
        sdf_bytes.extend_from_slice(&one_f16.to_le_bytes());
    }

    let sdf_info = ImageInfo::new(
        ISize::new(TEX as i32, TEX as i32),
        ColorType::RGBAF16,
        AlphaType::Unpremul,
        None,
    );
    let sdf = raster_from_data(&sdf_info, Data::new_copy(&sdf_bytes), TEX * 8)?;

    let premul_pixels = premultiply_rgba(rgba_buf.as_raw());
    let col_info = ImageInfo::new(
        ISize::new(TEX as i32, TEX as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    let color = raster_from_data(&col_info, Data::new_copy(&premul_pixels), TEX * 4)?;

    let down = image::imageops::resize(
        &rgba_buf,
        BLUR_TEX as u32,
        BLUR_TEX as u32,
        image::imageops::FilterType::Triangle,
    );
    let blurred = image::imageops::blur(&down, 6.0);
    let blur_premul = premultiply_rgba(blurred.as_raw());
    let blur_info = ImageInfo::new(
        ISize::new(BLUR_TEX as i32, BLUR_TEX as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    let blur = raster_from_data(&blur_info, Data::new_copy(&blur_premul), BLUR_TEX * 4)?;

    Some(LogoTextures { sdf, color, blur })
}

fn premultiply_rgba(raw: &[u8]) -> Vec<u8> {
    let mut out = raw.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = f32::from(px[3]) / 255.0;
        px[0] = (f32::from(px[0]) * a).round().clamp(0.0, 255.0) as u8;
        px[1] = (f32::from(px[1]) * a).round().clamp(0.0, 255.0) as u8;
        px[2] = (f32::from(px[2]) * a).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn fit_to_texture(src: &image::RgbaImage, size: usize) -> image::RgbaImage {
    let (sw, sh) = src.dimensions();
    let s0 = (size as f32 / sw as f32).min(size as f32 / sh as f32);
    let dw = ((sw as f32 * s0).round() as u32).max(1);
    let dh = ((sh as f32 * s0).round() as u32).max(1);
    let resized = image::imageops::resize(src, dw, dh, image::imageops::FilterType::CatmullRom);

    let mut tmp = image::RgbaImage::new(size as u32, size as u32);
    let dx0 = (size as i64 - dw as i64) / 2;
    let dy0 = (size as i64 - dh as i64) / 2;
    image::imageops::overlay(&mut tmp, &resized, dx0, dy0);

    let raw = tmp.as_raw();
    let mut opaque = true;
    for i in (3..raw.len()).step_by(4 * 97) {
        if raw[i] < 250 {
            opaque = false;
            break;
        }
    }
    let key = [raw[0], raw[1], raw[2]];
    let key_alpha = |r: u8, g: u8, b: u8| -> f32 {
        let dist = ((f32::from(r) - f32::from(key[0])).powi(2)
            + (f32::from(g) - f32::from(key[1])).powi(2)
            + (f32::from(b) - f32::from(key[2])).powi(2))
        .sqrt();
        ((dist / 441.0 - 0.08) / 0.2).clamp(0.0, 1.0)
    };

    let (mut x0, mut y0, mut x1, mut y1) = (size as i32, size as i32, -1i32, -1i32);
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            let a = if opaque {
                key_alpha(raw[i], raw[i + 1], raw[i + 2]) * 255.0
            } else {
                f32::from(raw[i + 3])
            };
            if a > 8.0 {
                x0 = x0.min(x as i32);
                x1 = x1.max(x as i32);
                y0 = y0.min(y as i32);
                y1 = y1.max(y as i32);
            }
        }
    }
    if x1 < 0 {
        return tmp;
    }

    let bw = (x1 - x0 + 1) as f32;
    let bh = (y1 - y0 + 1) as f32;
    let crop = image::imageops::crop_imm(&tmp, x0 as u32, y0 as u32, bw as u32, bh as u32).to_image();
    let target_span = size as f32 * BOX;
    let s = target_span / bw.max(bh);
    let fw = ((bw * s).round() as u32).max(1);
    let fh = ((bh * s).round() as u32).max(1);
    let scaled = image::imageops::resize(&crop, fw, fh, image::imageops::FilterType::CatmullRom);

    let mut out = image::RgbaImage::new(size as u32, size as u32);
    let ox = (size as i64 - fw as i64) / 2;
    let oy = (size as i64 - fh as i64) / 2;
    image::imageops::overlay(&mut out, &scaled, ox, oy);

    if opaque {
        for px in out.pixels_mut() {
            px[3] = (f32::from(px[3]) * key_alpha(px[0], px[1], px[2]))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn build_sdf(img: &image::RgbaImage, size: usize) -> Vec<f32> {
    const INF: f64 = 1e20;
    let n = size * size;
    let raw = img.as_raw();
    let mut outer = vec![0.0_f64; n];
    let mut inner = vec![0.0_f64; n];

    for i in 0..n {
        let a = f64::from(raw[i * 4 + 3]) / 255.0;
        if a >= 1.0 {
            outer[i] = 0.0;
            inner[i] = INF;
        } else if a <= 0.0 {
            outer[i] = INF;
            inner[i] = 0.0;
        } else {
            let dd = 0.5 - a;
            outer[i] = if dd > 0.0 { dd * dd } else { 0.0 };
            inner[i] = if dd < 0.0 { dd * dd } else { 0.0 };
        }
    }

    edt(&mut outer, size, INF);
    edt(&mut inner, size, INF);

    let denom = size as f64;
    (0..n)
        .map(|i| ((outer[i].sqrt() - inner[i].sqrt()) / denom) as f32)
        .collect()
}

fn edt(grid: &mut [f64], size: usize, inf: f64) {
    let mut f = vec![0.0_f64; size];
    let mut z = vec![0.0_f64; size + 1];
    let mut v = vec![0usize; size];
    for x in 0..size {
        edt1d(grid, x, size, size, &mut f, &mut v, &mut z, inf);
    }
    for y in 0..size {
        edt1d(grid, y * size, 1, size, &mut f, &mut v, &mut z, inf);
    }
}

#[allow(clippy::too_many_arguments)]
fn edt1d(
    grid: &mut [f64],
    offset: usize,
    stride: usize,
    size: usize,
    f: &mut [f64],
    v: &mut [usize],
    z: &mut [f64],
    inf: f64,
) {
    v[0] = 0;
    z[0] = -inf;
    z[1] = inf;
    f[0] = grid[offset];
    let mut k = 0usize;
    for q in 1..size {
        f[q] = grid[offset + q * stride];
        let q2 = (q * q) as f64;
        let mut s;
        loop {
            let r = v[k];
            let r2 = (r * r) as f64;
            s = (f[q] - f[r] + q2 - r2) / ((q - r) as f64) / 2.0;
            if s > z[k] {
                break;
            }
            if k == 0 {
                k = usize::MAX;
                break;
            }
            k -= 1;
        }
        k = k.wrapping_add(1);
        v[k] = q;
        z[k] = s;
        z[k + 1] = inf;
    }
    k = 0;
    for q in 0..size {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let r = v[k];
        let qr = (q as f64) - (r as f64);
        grid[offset + q * stride] = f[r] + qr * qr;
    }
}

/// Converts finite `f32` into IEEE-754 binary16 bit pattern (`ColorType::RGBAF16`).
fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 255 {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7c00;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let shifted = (mant | 0x0080_0000) >> (14 - new_exp);
        return sign | (shifted as u16);
    }
    sign | ((new_exp as u16) << 10) | ((mant >> 13) as u16)
}

#[derive(Clone, Copy)]
struct RevealSettings {
    tile_size: f32,
    logo_scale: f32,
    final_scale: f32,
    logo_offset: [f32; 2],
    icon_plate: bool,
    keep_plate: bool,
    original_colors: bool,
    optical_depth: f32,
    dispersion: f32,
    color_bleed: f32,
    double_bevel: f32,
    bevel_width: f32,
    corner: f32,
    corner_pull: f32,
    corner_width: f32,
    corner_focus: f32,
    edge_smear: f32,
    stretch: f32,
    tilt: f32,
    bulge: f32,
    specular: f32,
    halo: f32,
    shadow: f32,
    ripple: f32,
    bounce: f32,
    response: f32,
    start_size: f32,
    start_zoom: f32,
    glide: f32,
    present: f32,
    drift: f32,
    swell: f32,
    focus: f32,
    sheen: f32,
    light_turn: f32,
    bg: [f32; 3],
    plate_col: [f32; 3],
    logo_col: [f32; 3],
}

fn rgb_arr(c: Color) -> [f32; 3] {
    [
        f32::from(c.r()) / 255.0,
        f32::from(c.g()) / 255.0,
        f32::from(c.b()) / 255.0,
    ]
}

fn preset_for_theme(dark: bool, bg: Color, tile_size: f32) -> RevealSettings {
    let base = RevealSettings {
        tile_size,
        logo_scale: if dark { 0.72 } else { 0.70 },
        final_scale: if dark { 1.0 } else { 0.78 },
        logo_offset: [0.0, 0.0],
        icon_plate: dark,
        keep_plate: false,
        original_colors: true,
        optical_depth: if dark { 0.75 } else { 1.1 },
        dispersion: if dark { 0.9 } else { 1.7 },
        color_bleed: if dark { 0.45 } else { 1.25 },
        double_bevel: 1.0,
        bevel_width: if dark { 0.22 } else { 0.14 },
        corner: if dark { 5.0 } else { 4.8 },
        corner_pull: if dark { 1.4 } else { 2.1 },
        corner_width: if dark { 1.2 } else { 2.2 },
        corner_focus: if dark { 0.4 } else { 0.58 },
        edge_smear: if dark { 1.2 } else { 2.85 },
        stretch: 0.0,
        tilt: if dark { 0.0 } else { 0.35 },
        bulge: 1.0,
        specular: 1.0,
        halo: if dark { 1.0 } else { 0.0 },
        shadow: if dark { 0.0 } else { 1.0 },
        ripple: if dark { 0.5 } else { 1.0 },
        bounce: 0.0,
        response: 0.42,
        start_size: 0.2,
        start_zoom: if dark { 1.6 } else { 2.6 },
        glide: 2.3,
        present: 2.4,
        drift: if dark { 0.05 } else { 0.12 },
        swell: 0.5,
        focus: 1.0,
        sheen: 1.0,
        light_turn: 0.9,
        bg: rgb_arr(bg),
        plate_col: if dark {
            [5.0 / 255.0, 7.0 / 255.0, 11.0 / 255.0]
        } else {
            [1.0, 1.0, 1.0]
        },
        logo_col: if dark {
            [1.0, 1.0, 1.0]
        } else {
            [14.0 / 255.0, 20.0 / 255.0, 40.0 / 255.0]
        },
    };
    base
}

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn mix_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp01((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn smoother(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp01((x - a) / (b - a));
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn spring(t: f32, response: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = std::f32::consts::TAU / response;
    if damping >= 1.0 {
        return 1.0 - (-w * t).exp() * (1.0 + w * t);
    }
    let wd = w * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * w * t).exp() * ((wd * t).cos() + ((damping * w) / wd) * (wd * t).sin())
}

fn time_to_reach(level: f32, response: f32, damping: f32) -> f32 {
    let mut lo = 0.0_f32;
    let mut hi = 3.0_f32;
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if spring(mid, response, damping) < level {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

fn pack_uniforms(bounds: Area, scale_factor: f32, t: f32, p: &RevealSettings, outro: f32) -> [f32; 72] {
    let tx = p.present;
    let keep = if p.keep_plate { 1.0 } else { 0.0 };
    let damping = 1.0 - p.bounce;
    let grow = spring(t + 0.01, p.response, damping);
    let tl = time_to_reach(0.85, p.response, damping) - 0.01;
    let tm = time_to_reach(0.92, p.response, damping) - 0.01;
    let morph = spring(t - tm, 0.4, 1.0);
    let drop = 1.0 - smooth(0.05, 1.0, morph);
    let appear = smooth(0.0, 0.08, t);
    let drift = p.drift * spring(t - 0.3, 2.2, 1.0);
    let zoom_in = 0.25 * spring(t, 0.7, 1.0) + 0.75 * smoother(0.0, p.glide, t);
    let settle = spring(t - 0.5, 2.4, 1.0);
    let exit = spring(t - tx, 0.95, 1.0);
    let release = spring(t - tx - 0.05, 0.65, 1.0);
    let dome = 0.15 * p.bulge * (1.0 - smooth(0.4, 0.95, grow));
    let view = (1.0 + (p.start_zoom - 1.0) * (1.0 - zoom_in))
        * (1.0 - 0.045 * settle)
        * mix_f(1.0, p.final_scale, exit)
        * (1.0 - 0.06 * outro);
    let band_w = mix_f(p.bevel_width, p.bevel_width.max(0.4), drop);
    let plate_scale = mix_f(p.start_size, 1.0, grow)
        * (1.0 + drift)
        * (1.0 + 0.14 * release * (1.0 - keep))
        * (1.0 - keep * (0.03 * release + 0.06 * outro));

    let bw = bounds.width().max(1.0);
    let bh = bounds.height().max(1.0);
    let tile_px = (p.tile_size * scale_factor.max(1.0)).min(bw.min(bh) / 1.75).max(32.0);

    let light_scene = if luminance(p.bg) > 0.5 { 1.0 } else { 0.0 };
    let light_glass = if luminance(if p.icon_plate { p.plate_col } else { p.bg }) > 0.5 {
        1.0
    } else {
        0.0
    };

    let plate_alpha = if p.keep_plate {
        appear * (1.0 - outro)
    } else {
        appear * (1.0 - smooth(0.45, 1.0, release))
    };
    let shadow_val = (p.shadow * smooth(0.45, 0.8, grow) * (1.0 - smooth(0.0, 0.6, morph)))
        .max(0.8 * p.shadow * keep * release);
    let ghost_val = smooth(0.0, 0.03, t) * (1.0 - smooth(0.04, 0.08, t));
    let rip_r = 1.0 + 0.9 * (t - tl).max(0.0);
    let rip_a = p.ripple * smooth(tl, tl + 0.06, t) * (-(t - tl).max(0.0) / 0.6).exp();

    #[rustfmt::skip]
    let uniforms: [f32; 72] = [
        // uBounds: min_x, min_y, width, height
        bounds.min_x(), bounds.min_y(), bw, bh,
        // uGeom: tile_px, tex_size, blur_tex_size, box_frac
        tile_px, TEX as f32, BLUR_TEX as f32, BOX,
        // uPlate: scale, shape_n, corner_n, optics
        plate_scale, mix_f(2.0, p.corner, morph), p.corner, 1.0 - smooth(0.55, 1.0, release),
        // uLogoA: plate_alpha, logo_half, logo_off_x, logo_off_y
        plate_alpha, p.logo_scale * view, p.logo_offset[0] * view, p.logo_offset[1] * view,
        // uLogoB: bold, blur, frost, dome
        p.swell * 0.03 * (1.0 - zoom_in), p.focus * 0.05 * (1.0 - smooth(0.3, 0.95, grow)) + 0.03 * outro, p.focus * (1.0 - smooth(0.5, 0.95, grow)), dome,
        // uDropA: drop, pinch, tilt, rim
        drop, 0.38 * p.stretch * smooth(0.1, 0.9, morph) * smooth(0.75, 0.97, zoom_in), p.tilt, 1.0 + 0.8 * drop,
        // uAtmo: halo, shadow, ghost, bare
        p.halo * (0.5 + 0.5 * drop) * (1.0 - keep * release), shadow_val, ghost_val, (1.0 - keep) * smooth(tx - 0.25, tx, t) * (1.0 - outro),
        // uRipple: rip_r, rip_a, reach, corner_pull
        rip_r, rip_a, band_w * plate_scale, p.corner_pull,
        // uBendA: streak, widen, slab, eta_spread
        p.edge_smear, p.corner_width, 0.3 * p.optical_depth, 0.06,
        // uBendB: focus, focus_k, focus_split, rim_line
        p.corner_focus, 1.0, 0.056 * p.color_bleed, 0.09,
        // uBendC: corner_on, dissolve, glow, face_disp
        smooth(0.35, 1.0, morph), release, 0.012 * p.color_bleed, 0.012 * p.dispersion,
        // uBendD: vivid, disp, dbl, bevel_w
        0.85, p.dispersion, p.double_bevel, band_w * (1.0 - release),
        // uFlags: spec, icon_plate, use_color, keep
        p.specular, if p.icon_plate { 1.0 } else { 0.0 }, if p.original_colors { 1.0 } else { 0.0 }, keep,
        // uLights: sheen, sweep, light_ang, light_scene
        p.sheen, mix_f(-1.6, 1.6, smoother(0.9, tx - 0.1, t)), p.light_turn * smoother(0.4, tx + 0.4, t), light_scene,
        // uLightGlass: light_glass, pad, pad, pad
        light_glass, 0.0, 0.0, 0.0,
        // uBg
        p.bg[0], p.bg[1], p.bg[2], 1.0,
        // uPlateCol
        p.plate_col[0], p.plate_col[1], p.plate_col[2], 1.0,
        // uLogoCol
        p.logo_col[0], p.logo_col[1], p.logo_col[2], 1.0,
    ];
    uniforms
}

fn make_liquid_glass_shader(
    effect: &RuntimeEffect,
    textures: &LogoTextures,
    bounds: Area,
    scale_factor: f32,
    t: f32,
    settings: &RevealSettings,
    outro: f32,
) -> Option<Shader> {
    let children = textures.child_shaders()?;
    let uniforms = pack_uniforms(bounds, scale_factor, t, settings, outro);
    let bytes = unsafe {
        std::slice::from_raw_parts(
            uniforms.as_ptr() as *const u8,
            std::mem::size_of_val(&uniforms),
        )
    };
    effect.make_shader(Data::new_copy(bytes), &children, None)
}

#[derive(Clone, PartialEq)]
pub struct LiquidGlassLogoReveal {
    width: Size,
    height: Size,
    tile_size: f32,
    speed: f32,
    loop_reveal: bool,
    hold_secs: f32,
    background: Option<Color>,
    replay_on_click: bool,
}

impl Default for LiquidGlassLogoReveal {
    fn default() -> Self {
        Self::new()
    }
}

impl LiquidGlassLogoReveal {
    pub fn new() -> Self {
        Self {
            width: Size::fill(),
            height: Size::fill(),
            tile_size: 256.0,
            speed: 1.38,
            loop_reveal: false,
            hold_secs: 1.0,
            background: None,
            replay_on_click: false,
        }
    }

    pub fn width(mut self, width: impl Into<Size>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Size>) -> Self {
        self.height = height.into();
        self
    }

    pub fn tile_size(mut self, tile_size: f32) -> Self {
        self.tile_size = tile_size;
        self
    }

    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = speed.max(0.2);
        self
    }

    pub fn loop_reveal(mut self, loop_reveal: bool) -> Self {
        self.loop_reveal = loop_reveal;
        self
    }

    #[allow(dead_code)]
    pub fn background(mut self, background: Color) -> Self {
        self.background = Some(background);
        self
    }

    pub fn replay_on_click(mut self, replay: bool) -> Self {
        self.replay_on_click = replay;
        self
    }
}

#[derive(Clone, Copy)]
struct RevealClock {
    start: Instant,
    finished: bool,
}

impl Component for LiquidGlassLogoReveal {
    fn render(&self) -> impl IntoElement {
        let dark = !colors::is_light();
        let bg = self.background.unwrap_or_else(colors::page);
        let scale_factor = *Platform::get().current_window().scale_factor.read() as f32;
        let speed = self.speed;
        let loop_reveal = self.loop_reveal;
        let hold_secs = self.hold_secs.max(0.05);
        let tile_size = self.tile_size;
        let settings = preset_for_theme(dark, bg, tile_size);

        let clock = use_hook(|| Rc::new(Cell::new(RevealClock {
            start: Instant::now(),
            finished: false,
        })));

        let effect_and_tex = use_hook(|| {
            get_effect().and_then(|effect| load_modula_textures().map(|tex| (effect, tex.clone())))
        });

        // Drive ~60fps window redraws directly via Winit without triggering UI diff rebuilds.
        let ticker_clock = clock.clone();
        let ticker = use_hook(move || {
            let window = Platform::get().current_window();
            let handle = spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(16)).await;
                    let state = ticker_clock.get();
                    if state.finished && !loop_reveal {
                        continue;
                    }
                    window.request_redraw();
                }
            });
            Rc::new(Cell::new(Some(handle)))
        });
        use_drop(move || {
            if let Some(handle) = ticker.take() {
                handle.cancel();
            }
        });

        let shader_fill = effect_and_tex.map(|(effect, tex)| {
            let draw_clock = clock.clone();
            ShaderFill::new(
                LIQUID_GLASS_SHADER,
                effect.clone(),
                move |eff, bounds| {
                    let mut st = draw_clock.get();
                    let raw_elapsed = st.start.elapsed().as_secs_f32() * speed;
                    let end = DEFAULT_DURATION_END;
                    let (t, outro) = if loop_reveal {
                        let cycle = end + hold_secs + OUTRO_SECS;
                        let cyc = raw_elapsed % cycle;
                        let outro = if cyc > end + hold_secs {
                            clamp01((cyc - end - hold_secs) / OUTRO_SECS)
                        } else {
                            0.0
                        };
                        (cyc.min(end), outro)
                    } else if raw_elapsed >= end {
                        st.finished = true;
                        draw_clock.set(st);
                        (end, 0.0)
                    } else {
                        (raw_elapsed, 0.0)
                    };
                    make_liquid_glass_shader(eff, &tex, bounds, scale_factor, t, &settings, outro)
                },
            )
        });

        let replay_clock = clock;
        let replay = self.replay_on_click;

        let mut container = rect()
            .width(self.width.clone())
            .height(self.height.clone())
            .overflow(Overflow::Clip);

        if let Some(fill) = shader_fill {
            container = container.background(fill);
        } else {
            container = container.background(bg).center().child(
                crate::components::AssetImage::new("modula-logo.png", (tile_size * 0.65).max(48.)),
            );
        }

        if replay {
            container = container.cursor(CursorIcon::Pointer).on_press(move |_| {
                replay_clock.set(RevealClock {
                    start: Instant::now(),
                    finished: false,
                });
                Platform::get().current_window().request_redraw();
            });
        }

        container.into_element()
    }
}

const LIQUID_GLASS_SHADER: &str = r#"
uniform shader uSdf;
uniform shader uCol;
uniform shader uColBlur;

uniform float4 uBounds;
uniform float4 uGeom;
uniform float4 uPlate;
uniform float4 uLogoA;
uniform float4 uLogoB;
uniform float4 uDropA;
uniform float4 uAtmo;
uniform float4 uRipple;
uniform float4 uBendA;
uniform float4 uBendB;
uniform float4 uBendC;
uniform float4 uBendD;
uniform float4 uFlags;
uniform float4 uLights;
uniform float4 uLightGlassVec;
uniform float4 uBg;
uniform float4 uPlateCol;
uniform float4 uLogoCol;

float2 rotVec(float2 v, float a) {
    float c = cos(a);
    float s = sin(a);
    return float2(c * v.x - s * v.y, s * v.x + c * v.y);
}

float4 logoAt(float2 q, float blur, float aa) {
    float uLogoHalf = uLogoA.y;
    float2 uLogoOff = uLogoA.zw;
    float uBold = uLogoB.x;
    float uBoxFrac = uGeom.w;
    float uTexSize = uGeom.y;
    float uBlurSize = uGeom.z;
    float uUseColor = uFlags.z;

    float L = max(uLogoHalf, 1e-4);
    float k = 0.5 * uBoxFrac / L;
    float2 uv = float2(0.5 + (q.x - uLogoOff.x) * k, 0.5 - (q.y - uLogoOff.y) * k);
    float2 uvClamped = clamp(uv, float2(0.0), float2(1.0));
    float d = uSdf.eval(uvClamped * uTexSize).r / k;
    float w = 0.75 * aa + blur;
    float a = 1.0 - smoothstep(-w, w, d - uBold * L);
    float3 c = uLogoCol.rgb;
    if (uUseColor > 0.5) {
        float4 c0 = uCol.eval(uvClamped * uTexSize);
        float4 c1 = uColBlur.eval(uvClamped * uBlurSize);
        float3 bleed = c1.rgb / max(c1.a, 1e-4);
        float3 sharp = c0.rgb / max(c0.a, 1e-4);
        c = mix(bleed, sharp, smoothstep(0.02, 0.3, c0.a));
    }
    return float4(c, a);
}

void shapeEval(float2 p, float sc, float n, out float sd, out float2 nOut, out float g, out float2 dg) {
    float2 pp = p / max(sc, 1e-4);
    float2 a = max(abs(pp), float2(1e-6));
    g = pow(pow(a.x, n) + pow(a.y, n), 1.0 / n);
    float gx = pp.x >= 0.0 ? 1.0 : -1.0;
    float gy = pp.y >= 0.0 ? 1.0 : -1.0;
    dg = float2(gx, gy) * pow(a, float2(n - 1.0)) * pow(max(g, 1e-6), 1.0 - n);
    float dgl = max(length(dg), 1e-6);
    nOut = dg / dgl;
    sd = (g - 1.0) / dgl * sc;
}

float contourRadius(float2 p, float sc, float n) {
    float2 a = max(abs(p / max(sc, 1e-4)), float2(1e-4));
    float2 a1 = pow(a, float2(n - 1.0));
    float2 a2 = pow(a, float2(n - 2.0));
    float k = (n - 1.0) * (a2.x * a1.y * a1.y + a2.y * a1.x * a1.x) / pow(max(dot(a1, a1), 1e-18), 1.5);
    return max(sc, 1e-4) / max(k, 1e-3);
}

float2 refractSample(float x, float bwF, float eta, float R, float2 dirOut, float2 p, float dome, float offMul) {
    float uSlab = uBendA.z;
    float uOptics = uPlate.w;
    float u = clamp(1.0 - x, 0.0, 0.995);
    float th = asin(u);
    float thr = asin(u / eta);
    float z = uSlab + bwF * sqrt(max(0.0, 1.0 - u * u));
    float off = offMul * z * tan(th - thr);
    off = off / (1.0 + off / (6.0 * R));
    return p - (dirOut * off + p * dome) * uOptics;
}

float gaussFn(float x, float c, float w) {
    float d = (x - c) / w;
    return exp(-0.5 * d * d);
}

float bandFn(float x, float a, float b, float w) {
    return smoothstep(a - w, a, x) * (1.0 - smoothstep(b, b + w, x));
}

float bumpFn(float x, float c, float w) {
    float d = (x - c) / w;
    return exp(-0.5 * d * d);
}

float3 spectrum(float x) {
    return float3(
        bumpFn(x, 0.34, 0.2) + 0.08 * bumpFn(x, 0.93, 0.05),
        bumpFn(x, 0.58, 0.1),
        bumpFn(x, 0.8, 0.11)
    );
}

float hash21(float2 p) {
    return fract(sin(dot(p, float2(12.9898, 78.233))) * 43758.5453);
}

half4 main(float2 fragCoord) {
    float2 res = max(uBounds.zw, float2(1.0));
    float2 glFrag = float2(fragCoord.x - uBounds.x, res.y - (fragCoord.y - uBounds.y));
    float uTile = max(uGeom.x, 1.0);
    float px = 2.0 / uTile;
    float2 center = 0.5 * res;
    float2 p = (glFrag - center) * px;

    float uBlur = uLogoB.y;
    float uBare = uAtmo.w;
    float uPlateAlpha = uLogoA.x;
    float uPlateScale = uPlate.x;
    float uShapeN = uPlate.y;
    float uCornerN = uPlate.z;
    float uOptics = uPlate.w;
    float uDome = uLogoB.w;
    float uFrost = uLogoB.z;
    float uDrop = uDropA.x;
    float uPinch = uDropA.y;
    float uTilt = uDropA.z;
    float uRim = uDropA.w;
    float uHalo = uAtmo.x;
    float uShadow = uAtmo.y;
    float uGhost = uAtmo.z;
    float uRipR = uRipple.x;
    float uRipA = uRipple.y;
    float uReach = uRipple.z;
    float uCornerPull = uRipple.w;
    float uStreak = uBendA.x;
    float uWiden = uBendA.y;
    float uEtaSpread = uBendA.w;
    float uFocus = uBendB.x;
    float uFocusK = uBendB.y;
    float uFocusSplit = uBendB.z;
    float uRimLine = uBendB.w;
    float uCornerOn = uBendC.x;
    float uDissolve = uBendC.y;
    float uGlow = uBendC.z;
    float uFaceDisp = uBendC.w;
    float uVivid = uBendD.x;
    float uDisp = uBendD.y;
    float uDouble = uBendD.z;
    float uBevelW = uBendD.w;
    float uSpec = uFlags.x;
    float uIconPlate = uFlags.y;
    float uKeep = uFlags.w;
    float uSheen = uLights.x;
    float uSweep = uLights.y;
    float uLightAng = uLights.z;
    float uLightScene = uLights.w;
    float uLightGlass = uLightGlassVec.x;

    float4 lg = logoAt(p, uBlur, px);
    float3 plain = mix(uBg.rgb, lg.rgb, lg.a * uBare);

    float sd;
    float2 nOut;
    float g;
    float2 dg;
    shapeEval(p, uPlateScale, uShapeN, sd, nOut, g, dg);
    float s = -sd;
    float bw = max(uBevelW, 0.004) * uPlateScale;
    float x = clamp(s / bw, 0.0, 1.0);
    float R = contourRadius(p, uPlateScale, uShapeN);
    float2 pq = p * p;
    float diag = 4.0 * pq.x * pq.y / max((pq.x + pq.y) * (pq.x + pq.y), 1e-6);
    float tilt = mix(1.0 - uTilt, 1.0, smoothstep(-0.02, 0.02, p.x * p.y));
    float pinchPart = uPinch * min(g * g, 1.0) * diag * diag * tilt;
    float dome = uDome * (1.0 - min(g * g, 1.0)) + pinchPart;
    float2 dirOut = normalize(mix(nOut, p / max(length(p), 1e-4), 0.2));
    float cornerness = max(smoothstep(0.1, 0.9, 4.0 * nOut.x * nOut.x * nOut.y * nOut.y), smoothstep(0.15, 0.75, diag));
    float offMul = 1.0 + 0.4 * max(uCornerPull - 1.0, 0.0) * tilt * cornerness * uCornerOn;
    float2 focusSign = float2(p.x >= 0.0 ? 1.0 : -1.0, p.y >= 0.0 ? 1.0 : -1.0);
    float2 focus = focusSign * (pow(0.5, 1.0 / uShapeN) - uFocus * 0.70710678) * uPlateScale;
    float focusW = tilt * cornerness * uOptics * uCornerOn;
    float bwF = max(uReach, 0.004) * (1.0 + uWiden * tilt * cornerness * uCornerOn);
    float xf = clamp(s / bwF, 0.0, 1.0);

    float2 qc = refractSample(xf, bwF, 1.5, R, dirOut, p, dome, offMul);
    float xfDx = clamp((s - px * nOut.x) / bwF, 0.0, 1.0);
    float xfDy = clamp((s - px * nOut.y) / bwF, 0.0, 1.0);
    float2 qDx = refractSample(xfDx, bwF, 1.5, R, dirOut, p + float2(px, 0.0), dome, offMul) - qc;
    float2 qDy = refractSample(xfDy, bwF, 1.5, R, dirOut, p + float2(0.0, px), dome, offMul) - qc;
    float foot = max(max(length(qDx), length(qDy)), 0.25 * px);

    float3 bg = uBg.rgb;
    float3 lift = mix(uBg.rgb + float3(0.06), mix(uBg.rgb, float3(1.0), 0.55), uLightScene);
    if (uGhost > 0.001) {
        float gsd;
        float2 gn;
        float gg;
        float2 gdg;
        shapeEval(p, 1.0, uCornerN, gsd, gn, gg, gdg);
        bg = mix(bg, lift, uGhost * 0.12 * (1.0 - smoothstep(-0.16, 0.14, gsd)));
        bg *= 1.0 - uGhost * 0.03 * uLightScene * exp(-max(gsd, 0.0) / 0.12) * step(0.0, gsd);
    }
    float outside = max(sd, 0.0);
    if (uRipA > 0.001) {
        float d0 = (uRipR - 1.0) * uPlateScale;
        float rx = (sd - d0) / 0.022;
        float ring = exp(-rx * rx);
        bg += uRipA * ring * (0.04 * (0.55 + 0.45 * dot(nOut, normalize(float2(-0.5, 0.8))))) * mix(0.5, 1.0, uLightScene);
        bg -= uRipA * 0.016 * uLightScene * exp(-(rx - 1.6) * (rx - 1.6));
    }
    float shadowFall = max(sd, 0.0) / max(0.9 * uPlateScale, 1e-4);
    bg *= 1.0 - uShadow * 0.03 * exp(-shadowFall * shadowFall) * step(0.0, sd);
    float3 haloCol = mix(float3(0.62, 0.69, 0.80), float3(1.0), uLightScene);
    bg = mix(bg, haloCol, clamp(uHalo * (0.30 * exp(-outside / max(0.025 * uPlateScale, 1e-4)) + 0.07 * exp(-outside / max(0.12 * uPlateScale, 1e-4))), 0.0, 1.0) * step(0.0, sd));

    float3 col = bg;
    float soft = px + uBlur * 0.8 + 0.06 * uDissolve * (1.0 - uKeep) * uPlateScale;
    if (sd < soft) {
        float y1 = 1.0 - x;
        const float K = 2.6;
        float base1 = max(1.0 - pow(y1, K), 1e-4);
        float db = min(pow(y1, K - 1.0) * pow(base1, 1.0 / K - 1.0), 25.0);
        float s1 = bw * 0.62;
        float w2 = bw * 0.22;
        float t2 = clamp((s - s1) / max(w2, 1e-4), -1.0, 1.0);
        float dh2 = uDouble * bw * 0.16;
        float dd = dh2 * 0.5 * cos(t2 * 1.5707963) * 1.5707963 / max(w2, 1e-4) * step(abs(t2), 0.999);
        float2 gDome = -uDome * 2.0 * g * dg * step(g, 1.0);
        float2 grad = -(db + dd) * nOut + gDome;

        float3 back = mix(uBg.rgb, uPlateCol.rgb, uIconPlate);
        float3 liftG = mix(back + float3(0.06), mix(back, float3(1.0), 0.55), uLightGlass);
        float rblur = uBlur + 0.05 * length(qc - p) + min(uGlow * uOptics * (1.0 - xf) * foot / px, 0.04);

        float cornerW = smoothstep(0.1, 0.9, 4.0 * nOut.x * nOut.x * nOut.y * nOut.y);
        float streak = 0.35 * uStreak * bw * mix(0.15, 1.0, cornerW) * pow(1.0 - xf, 1.5) * uOptics;
        float2 tangent = float2(-nOut.y, nOut.x);
        float3 acc = float3(0.0);
        float3 wsum = float3(0.0);
        for (int i = 0; i < 20; i++) {
            float lam = (float(i) + 0.5) / 20.0;
            float c = uDisp * (1.0 - 2.0 * lam);
            float2 along = tangent * (streak * 2.0 * (fract(float(i) * 0.618034 + 0.31) - 0.5));
            float cf = uDisp * (1.0 - 2.0 * lam) * (lam > 0.5 ? 1.0 : 0.5);
            float2 sp = refractSample(xf, bwF, 1.5 + uEtaSpread * c, R, dirOut, p + along, dome + pinchPart * 0.3 * c, offMul);
            float2 focusL = focus - focusSign * (0.70710678 * uFocusSplit * c * uPlateScale);
            float wFocus = pow(1.0 - xf, uFocusK) * smoothstep(0.0, uRimLine * (1.0 + 0.6 * c), xf);
            sp = mix(sp, mix(p + along, focusL, wFocus), focusW);
            float faceOnly = smoothstep(0.7, 1.0, xf) * uOptics;
            sp *= 1.0 + uFaceDisp * cf * faceOnly;
            float4 l = logoAt(sp, rblur + 0.12 * streak + uFaceDisp * 0.5 * max(c, 0.0) * faceOnly, foot);
            float3 sw = spectrum(lam);
            acc += mix(back, l.rgb, l.a) * sw;
            wsum += sw;
        }
        float3 trans = acc / max(wsum, float3(1e-4));
        float tl = dot(trans, float3(0.2126, 0.7152, 0.0722));
        trans = clamp(tl + (trans - tl) * (1.0 + uVivid * uOptics), 0.0, 1.0);
        float hazeLum = dot(trans, float3(0.2126, 0.7152, 0.0722));
        float hazeGate = mix(1.0 - smoothstep(0.25, 0.75, hazeLum), smoothstep(0.25, 0.75, hazeLum), uLightGlass);
        trans = mix(trans, liftG, uFrost * 0.45 * hazeGate);

        float glassAmt = pow(max(0.0, 1.0 - uDissolve), 1.5);
        float lit = uSpec * glassAmt;
        float3 rimCol = mix(float3(0.80, 0.87, 0.97), float3(1.0), uLightGlass);

        float sc = uPlateScale;
        float tLum = dot(trans, float3(0.2126, 0.7152, 0.0722));
        float lightOnly = smoothstep(0.35, 0.85, tLum);
        float hw = smoothstep(-0.85, 0.5, dot(nOut, rotVec(float2(0.5, 0.866), uLightAng)));
        float tileBand = bandFn(s, 0.016 * sc, 0.075 * sc, 0.022 * sc);
        float dropBand = (1.0 - smoothstep(0.06 * sc, 0.13 * sc, s)) * smoothstep(0.0, 0.004 * sc, s);
        float glow = mix(0.32 * tileBand, 0.75 * dropBand, uDrop) * lightOnly;
        float edgeLine = gaussFn(s, 0.005 * sc, 0.0045 * sc);
        float lip = gaussFn(s, 0.15 * sc, 0.007 * sc) * uDouble * (1.0 - uDrop);
        float3 lightGlass = mix(trans, float3(1.0), glow * glassAmt);
        lightGlass += (0.075 * hw * edgeLine + 0.06 * (0.4 + 0.6 * hw) * lip) * lit;
        lightGlass *= 1.0 - 0.05 * (1.0 - hw) * edgeLine * glassAmt * (1.0 - uDrop);
        lightGlass = mix(lightGlass, float3(1.0), 0.55 * uDrop * glassAmt * edgeLine);

        float3 Nl = normalize(float3(-grad, 1.0));
        float edge = 1.0 - Nl.z;
        float2 ldir = rotVec(normalize(float2(-0.62, 0.78)), uLightAng);
        float side = dot(nOut, ldir);
        float fres = pow(max(0.0, edge), 1.5);
        float3 rim = rimCol * fres * (0.35 + 0.65 * max(side, -side * 0.8)) * uRim * 0.65;
        float3 Hv = normalize(normalize(float3(-0.45, 0.6, 0.66)) + float3(0.0, 0.0, 1.0));
        float spc = pow(max(dot(Nl, Hv), 0.0), 140.0) * 0.8 * smoothstep(0.0, 0.25, y1);
        float3 darkGlass = trans * (1.0 - 0.25 * fres) + (rim + float3(spc)) * lit;
        darkGlass = mix(darkGlass, rimCol, uDrop * 0.4 * uSpec * (1.0 - smoothstep(0.0, max(0.1 * uPlateScale, 1e-4), s)));
        float3 glass = mix(darkGlass, lightGlass, uLightGlass);

        float sweepD = dot(p / max(uPlateScale, 1e-4), normalize(float2(0.8, 0.6))) - uSweep;
        float sheen = uSheen * glassAmt * exp(-sweepD * sweepD / 0.03) * (0.55 + 0.45 * (1.0 - x));
        glass = mix(glass, float3(1.0), sheen * mix(0.22, 0.42, uLightGlass));

        float cov = clamp(0.5 - sd / soft, 0.0, 1.0);
        col = mix(bg, glass, cov);
    }

    float3 outc = mix(plain, col, uPlateAlpha);
    outc += (hash21(glFrag) - 0.5) / 255.0;
    outc = clamp(outc, 0.0, 1.0);
    return half4(outc.r, outc.g, outc.b, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use freya::engine::prelude::{Paint, Rect as SkRect, raster_n32_premul};

    use super::*;

    #[test]
    fn liquid_glass_logo_sksl_compiles_and_renders_modula_logo() {
        let effect = RuntimeEffect::make_for_shader(LIQUID_GLASS_SHADER, None)
            .expect("LIQUID_GLASS_SHADER must compile cleanly in SkSL");
        assert_eq!(effect.uniform_size(), std::mem::size_of::<[f32; 72]>());

        let textures = load_modula_textures().expect("modula-logo.png should decode & generate SDF");
        let settings = preset_for_theme(true, Color::from_rgb(9, 11, 14), 220.0);
        let bounds = Area::new((40.0, 40.0).into(), (256.0, 256.0).into());

        // Check multiple key timeline phases: droplet, morph, sheen hold, final reveal.
        let dst_info = ImageInfo::new(
            ISize::new(320, 320),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let mut prev_pixels: Option<Vec<u8>> = None;
        let mut prev_t = 0.0_f32;
        for t in [0.15_f32, 0.85, 1.75, 2.9, 3.5] {
            let shader = make_liquid_glass_shader(&effect, textures, bounds, 1.0, t, &settings, 0.0)
                .expect("make_shader must succeed");
            let mut surface = raster_n32_premul((320, 320)).expect("raster surface");
            let mut paint = Paint::default();
            paint.set_shader(shader);
            surface.canvas().draw_rect(SkRect::from_xywh(40.0, 40.0, 256.0, 256.0), &paint);
            let mut pixels = vec![0u8; 320 * 320 * 4];
            assert!(
                surface.read_pixels(&dst_info, &mut pixels, 320 * 4, (0, 0)),
                "read_pixels should succeed for t={t}"
            );
            // Center region (168, 168) must contain non-background rendered color at every phase.
            let non_bg = pixels
                .chunks_exact(4)
                .filter(|px| px[3] > 0 && (px[0] > 20 || px[1] > 20 || px[2] > 25))
                .count();
            assert!(non_bg > 20, "expected visible rendered logo pixels at t={t}, got {non_bg}");
            if let Some(prev) = &prev_pixels {
                assert_ne!(prev, &pixels, "frame t={t} must differ from frame t={prev_t}");
            }
            prev_pixels = Some(pixels);
            prev_t = t;
        }
    }
}
