//! Modula New Year ambience: a midnight harbour under a field of stars, where firework
//! rockets climb from the bottom edge and bloom into peonies, rings, willows and crackling
//! sparks. Drawn procedurally over the page backdrop so the New Year theme feels like a
//! celebration instead of a plain recolor.

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use freya::engine::prelude::{Paint, PaintStyle, SkColor};
use freya::prelude::*;
use skia_safe::gradient::{Colors as GradientColors, Gradient, Interpolation, shaders};
use skia_safe::paint::{Cap as PaintCap, Join as PaintJoin};
use skia_safe::{Canvas, Color4f, ColorSpace, Matrix, Point as SkPoint, Rect, Shader, TileMode};

use crate::theme::colors;

type Rgb = (u8, u8, u8);

const FROZEN_TIME: f32 = 7.5;
const REDRAW_MILLIS: u64 = 33;
const HERO_STARS: usize = 118;
const PAGE_STARS: usize = 70;
const PREVIEW_STARS: usize = 26;
const SKYLINE_MAX: usize = 440;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NewYearSceneMode {
    /// Home and instance overview, where the backdrop is the star of the show
    Hero,
    /// Every other route: mostly covered by panels, so the scene steps back a little
    Page,
    /// The style-card miniature, drawn with its own baked-in page color
    Preview,
}

impl NewYearSceneMode {
    fn interval(self) -> f32 {
        match self {
            NewYearSceneMode::Hero => 0.44,
            NewYearSceneMode::Page => 0.72,
            NewYearSceneMode::Preview => 0.50,
        }
    }

    fn intensity(self) -> f32 {
        match self {
            NewYearSceneMode::Hero => 1.0,
            NewYearSceneMode::Page => 0.62,
            NewYearSceneMode::Preview => 1.0,
        }
    }

    fn quanta(self) -> f32 {
        match self {
            NewYearSceneMode::Hero => 1.0,
            NewYearSceneMode::Page => 0.80,
            NewYearSceneMode::Preview => 0.38,
        }
    }

    fn horizon(self, h: f32) -> f32 {
        h * if self == NewYearSceneMode::Preview {
            0.85
        } else {
            0.925
        }
    }

    fn star_count(self) -> usize {
        match self {
            NewYearSceneMode::Hero => HERO_STARS,
            NewYearSceneMode::Page => PAGE_STARS,
            NewYearSceneMode::Preview => PREVIEW_STARS,
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct NewYearAmbience {
    pub animated: bool,
    pub hero: bool,
}

impl Component for NewYearAmbience {
    fn render(&self) -> impl IntoElement {
        let light = colors::is_light();
        let page = colors::active_theme().colors.page.0;
        let page = (page.r(), page.g(), page.b());
        let mode = if self.hero {
            NewYearSceneMode::Hero
        } else {
            NewYearSceneMode::Page
        };
        let animated = self.animated;

        let start = use_hook(Instant::now);
        let animate_flag = use_hook(|| Rc::new(Cell::new(animated)));
        animate_flag.set(animated);

        let mut redraw_task = use_state(|| None::<OwnedTaskHandle>);
        use_side_effect_with_deps(&animated, move |&run| {
            if run {
                let handle = spawn(async move {
                    let window = Platform::get().current_window();
                    loop {
                        window.request_redraw();
                        tokio::time::sleep(Duration::from_millis(REDRAW_MILLIS)).await;
                    }
                });
                redraw_task.set(Some(handle.owned()));
            } else {
                redraw_task.set(None);
            }
        });

        let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let time = if animate_flag.get() {
                start.elapsed().as_secs_f32() + FROZEN_TIME
            } else {
                FROZEN_TIME
            };
            draw_newyear_scene(
                canvas,
                ctx.size.width,
                ctx.size.height,
                light,
                page,
                time,
                mode,
            );
        });

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .position(Position::new_absolute().top(0.).left(0.))
            .overflow(Overflow::Clip)
            .interactive(false)
            .background(render_cb)
    }
}

/// Paints the style-card miniature behind its fake launcher chrome. The fill covers the whole
/// preview, so the New Year scene is already in place before the first card draws.
pub(crate) fn newyear_preview_fill(light: bool, page: Rgb) -> RenderCallback {
    RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        draw_newyear_scene(
            canvas,
            ctx.size.width,
            ctx.size.height,
            light,
            page,
            FROZEN_TIME,
            NewYearSceneMode::Preview,
        );
    })
}

// ---------------------------------------------------------------------------------------------
// Scene
// ---------------------------------------------------------------------------------------------

pub(crate) fn draw_newyear_scene(
    canvas: &Canvas,
    w: f32,
    h: f32,
    is_light: bool,
    page: Rgb,
    time: f32,
    mode: NewYearSceneMode,
) {
    if w <= 2.0 || h <= 2.0 {
        return;
    }
    let scale = if mode == NewYearSceneMode::Preview {
        (h / 104.0).clamp(0.45, 1.0)
    } else {
        (w.min(h) / 800.0).clamp(0.55, 1.35)
    };

    if mode == NewYearSceneMode::Preview {
        let mut base = Paint::default();
        base.set_color(argb(page, 1.0));
        canvas.draw_rect(Rect::from_wh(w, h), &base);
    }

    draw_sky(canvas, w, h, is_light, mode);
    draw_stars(canvas, w, h, scale, is_light, time, mode);

    let horizon = mode.horizon(h);
    draw_water(canvas, w, h, horizon, scale, is_light, time, mode);
    draw_skyline(canvas, w, h, horizon, scale, is_light);
    draw_fireworks(canvas, w, h, scale, is_light, time, mode, horizon);
    draw_finish(canvas, w, h, is_light, mode);
}

fn draw_sky(canvas: &Canvas, w: f32, h: f32, is_light: bool, mode: NewYearSceneMode) {
    // A wash over whatever the selected background is showing: midnight indigo fading to a
    // warm plum horizon in dark mode, pale twilight periwinkle to apricot in light mode.
    // Hero lets a touch more of the chosen background through.
    let boost = if mode == NewYearSceneMode::Page {
        0.05
    } else {
        0.0
    };
    let (top, mid, low, bottom) = if is_light {
        (
            c4((232, 230, 248), 0.90 + boost),
            c4((244, 235, 244), 0.90 + boost),
            c4((250, 234, 228), 0.88 + boost),
            c4((251, 224, 203), 0.88 + boost),
        )
    } else {
        (
            c4((5, 8, 24), 0.91 + boost),
            c4((10, 15, 46), 0.90 + boost),
            c4((26, 21, 64), 0.88 + boost),
            c4((48, 27, 66), 0.88 + boost),
        )
    };
    if let Some(shader) = linear(
        (0.0, 0.0),
        (0.0, h),
        &[(0.0, top), (0.42, mid), (0.76, low), (1.0, bottom)],
    ) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_rect(Rect::from_wh(w, h), &paint);
    }

    // Broad colour pooling: a cool nebula in the upper right, a violet bloom on the left and a
    // warm haze where the sky meets the harbour.
    if is_light {
        draw_oval_glow(canvas, (w * 0.76, h * 0.12), w * 0.68, h * 0.58, (176, 158, 236), 0.28);
        draw_oval_glow(canvas, (w * 0.14, h * 0.52), w * 0.52, h * 0.52, (240, 166, 194), 0.22);
        draw_oval_glow(canvas, (w * 0.5, h * 0.90), w * 0.72, h * 0.34, (255, 196, 138), 0.42);
    } else {
        draw_oval_glow(canvas, (w * 0.76, h * 0.14), w * 0.68, h * 0.58, (52, 92, 214), 0.24);
        draw_oval_glow(canvas, (w * 0.14, h * 0.54), w * 0.52, h * 0.52, (128, 62, 190), 0.20);
        draw_oval_glow(canvas, (w * 0.5, h * 0.92), w * 0.74, h * 0.36, (255, 124, 96), 0.20);
    }

    // Two softer pools of colour drift behind the bursts, like light haze in the sky.
    if is_light {
        draw_oval_glow(canvas, (w * 0.44, h * 0.36), w * 0.46, h * 0.22, (214, 198, 246), 0.24);
    } else {
        draw_oval_glow(canvas, (w * 0.42, h * 0.34), w * 0.48, h * 0.24, (72, 96, 220), 0.16);
    }
}

fn draw_stars(
    canvas: &Canvas,
    w: f32,
    h: f32,
    scale: f32,
    is_light: bool,
    time: f32,
    mode: NewYearSceneMode,
) {
    let count = mode.star_count();
    let preview = mode == NewYearSceneMode::Preview;
    let sky_bottom = mode.horizon(h) * 0.86;

    for i in 0..count {
        let seed = (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x51A7_77E5;
        let r1 = hash01(seed);
        let r2 = hash01(seed ^ 0x68E3_1F27);
        let r3 = hash01(seed ^ 0xA24B_AEDB);
        let r4 = hash01(seed ^ 0x9FB2_1C65);
        let r5 = hash01(seed ^ 0x3C6E_F372);

        let x = r1 * w;
        let y = r2.powf(1.32) * sky_bottom;
        let size = (0.55 + 1.55 * r3 * r3) * scale;
        let twinkle = if preview {
            0.86 + 0.14 * r5
        } else {
            let speed = 0.55 + 1.45 * r4;
            0.72 + 0.28 * (time * speed + r5 * TAU).sin()
        };

        let (tone, base_alpha) = if is_light {
            match i % 6 {
                0 => ((186, 132, 60), 0.50),
                1 => ((122, 108, 190), 0.42),
                _ => ((116, 102, 160), 0.36),
            }
        } else {
            match i % 8 {
                0 => ((255, 214, 140), 0.86),
                1 => ((176, 204, 255), 0.74),
                2 => ((255, 168, 196), 0.72),
                _ => ((255, 246, 230), 0.82),
            }
        };
        let alpha = base_alpha * twinkle * (0.5 + 0.5 * r4);
        let color = argb(tone, alpha);

        // Every so often a star gets a four-point glint instead of a plain dot.
        if i % 13 == 3 && size > 0.8 * scale {
            let arm = size * (2.7 + 1.6 * r5);
            let arm_paint = stroke(color, (0.85 * scale).max(0.5));
            canvas.draw_line((x - arm, y), (x + arm, y), &arm_paint);
            canvas.draw_line((x, y - arm), (x, y + arm), &arm_paint);
        }
        canvas.draw_circle((x, y), size, &solid(color));
    }
}

fn draw_water(
    canvas: &Canvas,
    w: f32,
    h: f32,
    horizon: f32,
    scale: f32,
    is_light: bool,
    time: f32,
    mode: NewYearSceneMode,
) {
    let (top, bottom) = if is_light {
        (c4((222, 208, 236), 0.94), c4((196, 184, 224), 0.96))
    } else {
        (c4((42, 32, 86), 0.94), c4((7, 9, 26), 0.97))
    };
    if let Some(shader) = linear((0.0, horizon), (0.0, h), &[(0.0, top), (1.0, bottom)]) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_rect(Rect::from_xywh(0.0, horizon, w, h - horizon), &paint);
    }

    // A bright hem where the harbour lights catch the water.
    if let Some(shader) = linear(
        (0.0, horizon),
        (0.0, horizon + (h - horizon) * 0.22),
        &[
            (0.0, c4(if is_light { (255, 236, 206) } else { (255, 190, 130) }, if is_light { 0.42 } else { 0.26 })),
            (1.0, c4(if is_light { (255, 220, 180) } else { (255, 150, 120) }, 0.0)),
        ],
    ) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_rect(
            Rect::from_xywh(0.0, horizon, w, (h - horizon) * 0.22),
            &paint,
        );
    }

    let preview = mode == NewYearSceneMode::Preview;
    let ripples = match mode {
        NewYearSceneMode::Hero => 34,
        NewYearSceneMode::Page => 26,
        NewYearSceneMode::Preview => 14,
    };
    let band = h - horizon;
    for i in 0..ripples {
        let seed = (i as u32).wrapping_mul(0x85EB_CA6B) ^ 0x2F91_0A4D;
        let r1 = hash01(seed);
        let r2 = hash01(seed ^ 0x1B87_3593);
        let r3 = hash01(seed ^ 0xC2B2_AE35);
        let r4 = hash01(seed ^ 0x7FEB_352D);
        let depth = (i as f32 + r1) / ripples as f32;
        let y = horizon + band * (0.10 + 0.82 * depth);
        let wobble = if preview {
            0.0
        } else {
            (time * (0.35 + 0.4 * r3) + r4 * TAU).sin() * 8.0 * scale
        };
        let len = (16.0 + 70.0 * r2) * scale * (1.0 - 0.45 * depth);
        let x = (r1 * w + wobble).rem_euclid(w);
        let (tone, alpha) = if is_light {
            match i % 3 {
                0 => ((255, 250, 240), 0.55),
                1 => ((196, 132, 60), 0.28),
                _ => ((206, 72, 110), 0.22),
            }
        } else {
            match i % 4 {
                0 => ((255, 214, 140), 0.34),
                1 => ((255, 128, 156), 0.26),
                2 => ((110, 220, 214), 0.22),
                _ => ((200, 176, 255), 0.24),
            }
        };
        let ripple_alpha = alpha * (1.0 - 0.45 * depth) * if preview { 0.8 } else { 1.0 };
        let paint = stroke(argb(tone, ripple_alpha), (1.2 * scale * (1.0 - 0.4 * depth)).max(0.6));
        canvas.draw_line((x - len * 0.5, y), (x + len * 0.5, y), &paint);
    }
}

fn draw_skyline(canvas: &Canvas, w: f32, h: f32, horizon: f32, scale: f32, is_light: bool) {
    let body = if is_light {
        (78, 72, 116)
    } else {
        (5, 7, 21)
    };
    let body_alpha = if is_light { 0.62 } else { 0.92 };
    let roof_alpha = if is_light { 0.40 } else { 0.70 };
    let mut x = -w * 0.012;
    let mut i = 0usize;
    while x < w && i < SKYLINE_MAX {
        let seed = (i as u32).wrapping_mul(0xC2B2_AE35) ^ 0x1E9B_5A77;
        let r1 = hash01(seed);
        let r2 = hash01(seed ^ 0x9E37_79B9);
        let r3 = hash01(seed ^ 0x85EB_CA6B);
        let r4 = hash01(seed ^ 0xD1B5_4A35);

        let bw = w * (0.024 + 0.036 * r1);
        let tall = if i % 5 == 2 {
            0.035 + 0.034 * r2
        } else {
            0.020 + 0.046 * r2 * r2
        };
        let bh = (h * tall).min((horizon - h * 0.78).max(6.0 * scale));
        let top = horizon - bh;

        // Main block plus a narrower crown on some towers for a layered skyline.
        canvas.draw_rect(
            Rect::from_xywh(x, top, bw + 0.8, bh + 0.6),
            &solid(argb(body, body_alpha)),
        );
        if i % 4 == 1 {
            let cw = bw * (0.28 + 0.20 * r3);
            let ch = bh * (0.16 + 0.20 * r4);
            canvas.draw_rect(
                Rect::from_xywh(x + (bw - cw) * 0.5, top - ch, cw, ch + 0.6),
                &solid(argb(body, body_alpha)),
            );
            if i % 8 == 1 {
                // A slim antenna with a single lamp, like a distant tower.
                let ax = x + bw * 0.5;
                let ah = (h * 0.032).max(4.0 * scale);
                canvas.draw_line(
                    (ax, top - ch),
                    (ax, top - ch - ah),
                    &stroke(argb(body, roof_alpha + 0.18), (1.0 * scale).max(0.6)),
                );
                let lamp = if is_light { (196, 132, 30) } else { (255, 126, 146) };
                canvas.draw_circle(
                    (ax, top - ch - ah),
                    (1.5 * scale).max(0.8),
                    &solid(argb(lamp, 0.9)),
                );
            }
        }

        // Lit windows, warm gold with the occasional rose or teal pane.
        let win_w = (2.2 * scale).max(1.0);
        let win_h = (2.8 * scale).max(1.2);
        let gap_x = win_w * 2.1;
        let gap_y = win_h * 2.0;
        let cols = ((bw - gap_x * 0.6) / gap_x).floor().max(1.0) as usize;
        let rows = ((bh - gap_y * 0.8) / gap_y).floor().max(0.0) as usize;
        let pad_x = (bw - (cols as f32 * gap_x - (gap_x - win_w))) * 0.5;
        let lit_chance = if is_light { 0.42 } else { 0.34 };
        for row in 0..rows.min(7) {
            for col in 0..cols.min(7) {
                let wseed = seed
                    ^ (row as u32).wrapping_mul(0x27D4_EB2D)
                    ^ (col as u32).wrapping_mul(0x1656_67B1);
                if hash01(wseed) > lit_chance {
                    continue;
                }
                let wx = x + pad_x + col as f32 * gap_x;
                let wy = top + gap_y * 0.65 + row as f32 * gap_y;
                if wy + win_h > horizon - 1.0 {
                    continue;
                }
                let (tone, alpha) = if is_light {
                    match (row + col) % 5 {
                        0 => ((206, 72, 110), 0.72),
                        1 => ((32, 140, 146), 0.62),
                        _ => ((196, 132, 30), 0.76),
                    }
                } else {
                    match (row + col) % 6 {
                        0 => ((255, 126, 156), 0.78),
                        1 => ((104, 224, 214), 0.62),
                        _ => ((255, 212, 134), 0.86),
                    }
                };
                canvas.draw_rect(
                    Rect::from_xywh(wx, wy, win_w, win_h),
                    &solid(argb(tone, alpha)),
                );
            }
        }

        x += bw + w * 0.0035;
        i += 1;
    }

    // A thin lit edge along the waterline ties the skyline to its reflection.
    let hem = if is_light { (255, 236, 206) } else { (255, 190, 130) };
    canvas.draw_line(
        (0.0, horizon),
        (w, horizon),
        &stroke(argb(hem, if is_light { 0.42 } else { 0.22 }), (1.1 * scale).max(0.6)),
    );
}

fn draw_finish(canvas: &Canvas, w: f32, h: f32, is_light: bool, mode: NewYearSceneMode) {
    let strength = match mode {
        NewYearSceneMode::Hero => 1.0,
        NewYearSceneMode::Page => 0.9,
        NewYearSceneMode::Preview => 0.45,
    };
    if is_light {
        // A light apricot toast toward the bottom keeps the paper feeling warm without
        // darkening the page text.
        if let Some(shader) = linear(
            (0.0, h * 0.62),
            (0.0, h),
            &[
                (0.0, c4((232, 182, 140), 0.0)),
                (1.0, c4((232, 182, 140), 0.16 * strength)),
            ],
        ) {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_shader(shader);
            canvas.draw_rect(Rect::from_wh(w, h), &paint);
        }
        return;
    }
    if let Some(shader) = linear(
        (0.0, h * 0.58),
        (0.0, h),
        &[
            (0.0, c4((3, 5, 16), 0.0)),
            (1.0, c4((3, 5, 16), 0.42 * strength)),
        ],
    ) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_rect(Rect::from_wh(w, h), &paint);
    }
    if mode != NewYearSceneMode::Preview {
        // Content lives on the left; keep that side a touch deeper for legs.
        if let Some(shader) = linear(
            (0.0, 0.0),
            (w * 0.52, 0.0),
            &[(0.0, c4((4, 6, 20), 0.32)), (1.0, c4((4, 6, 20), 0.0))],
        ) {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_shader(shader);
            canvas.draw_rect(Rect::from_wh(w, h), &paint);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Fireworks
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellKind {
    Peony,
    Ring,
    Willow,
    Crackle,
}

impl ShellKind {
    fn life(self) -> f32 {
        match self {
            ShellKind::Peony => 2.65,
            ShellKind::Ring => 2.55,
            ShellKind::Willow => 3.25,
            ShellKind::Crackle => 2.95,
        }
    }
}

#[derive(Clone, Copy)]
struct Event {
    seed: u32,
    launch_time: f32,
    rise_secs: f32,
    x0: f32,
    x1: f32,
    burst_y: f32,
    sway: f32,
    radius: f32,
    shell: ShellKind,
    colors: [Rgb; 3],
}

impl Event {
    fn new(
        index: i32,
        w: f32,
        h: f32,
        scale: f32,
        is_light: bool,
        mode: NewYearSceneMode,
    ) -> Self {
        let seed = (index as u32).wrapping_mul(0x9E37_79B9) ^ 0x4E59_2027;
        let r = |salt: u32| hash01(seed ^ salt.wrapping_mul(0x85EB_CA6B));

        let interval = mode.interval();
        let launch_time = index as f32 * interval + (r(1) - 0.5) * interval * 0.46;
        let rise_secs = 1.02 + 0.42 * r(2);

        // Spread launches across the width with a low-discrepancy sequence so neighbouring
        // rockets never bunch on one side, then nudge each one a little.
        let spread = (index as f32 * 0.618_034 + 0.31).rem_euclid(1.0);
        let x0 = (w * (0.07 + 0.86 * spread + (r(3) - 0.5) * 0.05)).clamp(w * 0.05, w * 0.95);

        let pick = r(4);
        let shell = if pick < 0.33 {
            ShellKind::Peony
        } else if pick < 0.55 {
            ShellKind::Ring
        } else if pick < 0.77 {
            ShellKind::Willow
        } else {
            ShellKind::Crackle
        };

        let radius_base = h * (0.145 + 0.085 * r(5));
        let radius = (radius_base * if shell == ShellKind::Willow { 1.06 } else { 1.0 })
            .min(w * 0.26)
            .max(24.0 * scale);
        let top_margin = radius * 0.88 + h * 0.032;
        let mut burst_y = h * (0.17 + 0.32 * r(6));
        burst_y = burst_y.max(top_margin).min((h * 0.56).max(top_margin));

        let drift = (r(7) - 0.5) * w * 0.10;
        let x1 = (x0 + drift).clamp(
            (radius * 0.62 + w * 0.03).min(w * 0.47),
            (w - radius * 0.62 - w * 0.03).max(w * 0.53),
        );
        let sway = (r(8) - 0.5) * w * 0.018;
        let palette_idx = if shell == ShellKind::Willow {
            6
        } else {
            (r(9) * 6.0) as usize
        };

        Self {
            seed,
            launch_time,
            rise_secs,
            x0,
            x1,
            burst_y,
            sway,
            radius,
            shell,
            colors: palette(is_light, palette_idx.min(6)),
        }
    }
}

#[derive(Clone, Copy)]
struct Spark {
    vx: f32,
    vy: f32,
    drag: f32,
    gravity: f32,
    life: f32,
    delay: f32,
    color: Rgb,
    size: f32,
    tail: f32,
    twinkle_speed: f32,
    twinkle_phase: f32,
    twinkle_depth: f32,
}

fn draw_fireworks(
    canvas: &Canvas,
    w: f32,
    h: f32,
    scale: f32,
    is_light: bool,
    time: f32,
    mode: NewYearSceneMode,
    horizon: f32,
) {
    let interval = mode.interval();
    // Rise (up to ~1.45 s) + linger (0.4 s) + the longest shell life, rounded up.
    let window = 5.0;
    let first = ((time - window) / interval).floor() as i32 - 1;
    let last = (time / interval).ceil() as i32 + 1;
    let alpha = mode.intensity();

    for index in first..=last {
        let event = Event::new(index, w, h, scale, is_light, mode);
        draw_event(canvas, &event, h, scale, is_light, time, mode, alpha, horizon);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_event(
    canvas: &Canvas,
    event: &Event,
    h: f32,
    scale: f32,
    is_light: bool,
    time: f32,
    mode: NewYearSceneMode,
    alpha: f32,
    horizon: f32,
) {
    let age = time - event.launch_time;
    if age < 0.0 {
        return;
    }
    let start_y = h + 10.0 * scale;
    let trail_tone = if is_light {
        (168, 86, 38)
    } else {
        (255, 206, 128)
    };
    let head_tone = if is_light {
        (212, 132, 44)
    } else {
        (255, 238, 194)
    };

    if age <= event.rise_secs {
        let p = (age / event.rise_secs).clamp(0.0, 1.0);
        draw_rocket(
            canvas,
            event,
            p,
            start_y,
            scale,
            alpha,
            trail_tone,
            head_tone,
            true,
        );
        return;
    }

    let burst_age = age - event.rise_secs;
    let life = event.shell.life();
    if burst_age <= life + 0.4 {
        draw_burst(
            canvas,
            event,
            event.x1,
            event.burst_y,
            burst_age,
            h,
            scale,
            is_light,
            alpha * mode.quanta().max(0.72),
            mode,
            horizon,
        );
    }

    // For a moment after the burst, the smoke trail still hangs below the bloom.
    if burst_age < 0.42 {
        let fade = (1.0 - burst_age / 0.42).powf(1.6);
        draw_rocket(
            canvas,
            event,
            1.0,
            start_y,
            scale,
            alpha * fade * 0.8,
            trail_tone,
            head_tone,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rocket(
    canvas: &Canvas,
    event: &Event,
    p: f32,
    start_y: f32,
    scale: f32,
    alpha: f32,
    trail_tone: Rgb,
    head_tone: Rgb,
    with_head: bool,
) {
    let trail_span = 0.34 / event.rise_secs;
    let tail_p = (p - trail_span).max(0.0);
    let steps = 9usize;
    let mut prev = rocket_point(event, tail_p, start_y);
    for j in 1..=steps {
        let t = tail_p + (p - tail_p) * (j as f32 / steps as f32);
        let point = rocket_point(event, t, start_y);
        let k = j as f32 / steps as f32;
        let width = (0.8 + 1.5 * k) * scale;
        let color = mix(trail_tone, head_tone, k * k * 0.7);
        let seg_alpha = alpha * (0.24 + 0.56 * k * k);
        canvas.draw_line(prev, point, &stroke(argb(color, seg_alpha), width));
        prev = point;
    }

    // Loose embers shed behind the rocket.
    for k in 0..5 {
        let salt = (k as u32 + 1).wrapping_mul(0x9E37_79B9);
        let r1 = hash01(event.seed ^ salt);
        let r2 = hash01(event.seed ^ salt.rotate_left(11));
        let back = (0.035 + 0.060 * k as f32 + 0.020 * r1) / event.rise_secs;
        let tp = p - back;
        if tp <= 0.0 {
            continue;
        }
        let base = rocket_point(event, tp, start_y);
        let side = (r2 - 0.5) * (3.0 + 3.0 * k as f32) * scale;
        let drop = (1.5 + 1.7 * k as f32) * scale;
        let ember = (base.x + side, base.y + drop);
        let radius = (1.55 - 0.20 * k as f32) * scale;
        let ember_alpha = alpha * (0.86 - 0.11 * k as f32) * (0.6 + 0.4 * r1);
        canvas.draw_circle(ember, radius.max(0.5), &solid(argb(trail_tone, ember_alpha)));
    }

    let head = rocket_point(event, p, start_y);
    // The rocket is still below the frame at launch, where the canvas clips it anyway.
    if with_head {
        draw_glow(
            canvas,
            (head.x, head.y),
            (14.0 + 7.0 * p) * scale,
            head_tone,
            0.56 * alpha,
        );
        canvas.draw_circle(
            head,
            (2.15 * scale).max(0.8),
            &solid(argb(lighten(head_tone, 0.55), 0.96 * alpha)),
        );
        let lead = rocket_point(event, (p + 0.018).min(0.999), start_y);
        canvas.draw_line(
            head,
            lead,
            &stroke(argb(lighten(head_tone, 0.35), 0.85 * alpha), (1.9 * scale).max(0.7)),
        );
    }
}

fn rocket_point(event: &Event, p: f32, start_y: f32) -> SkPoint {
    let p = p.clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - p).powf(2.4);
    let x = event.x0 + (event.x1 - event.x0) * ease + event.sway * (p * PI).sin();
    let y = start_y + (event.burst_y - start_y) * ease;
    SkPoint::new(x, y)
}

#[allow(clippy::too_many_arguments)]
fn draw_burst(
    canvas: &Canvas,
    event: &Event,
    cx: f32,
    cy: f32,
    age: f32,
    h: f32,
    scale: f32,
    is_light: bool,
    alpha: f32,
    mode: NewYearSceneMode,
    horizon: f32,
) {
    let life = event.shell.life();
    if age < 0.0 || age > life {
        return;
    }
    let colors = event.colors;
    let radius = event.radius;
    let fade = (1.0 - age / life).clamp(0.0, 1.0).powf(0.8);
    let flash_t = (age / 0.46).clamp(0.0, 1.0);
    let flash = (1.0 - flash_t).powf(2.2);

    // First light: a hot bloom around the burst centre that settles into a soft halo.
    draw_glow(
        canvas,
        (cx, cy),
        radius * (0.52 + 1.0 * flash_t),
        colors[0],
        (if is_light { 0.36 } else { 0.46 }) * flash * alpha + 0.09 * fade * alpha,
    );
    if flash > 0.02 {
        draw_glow(
            canvas,
            (cx, cy),
            radius * 0.42,
            colors[2],
            (if is_light { 0.28 } else { 0.36 }) * flash * alpha,
        );
    }

    // Its reflection shivers on the water below.
    if horizon < h - 1.0 {
        draw_oval_glow(
            canvas,
            (cx, horizon + (h - horizon) * 0.42),
            radius * 0.82,
            (h - horizon) * 0.62,
            colors[0],
            (if is_light { 0.20 } else { 0.26 }) * fade * alpha,
        );
    }

    // A quick expanding ring sells the shock of the opening.
    if age < 0.26 && event.shell != ShellKind::Willow {
        let t = (age / 0.26).clamp(0.0, 1.0);
        let ring_radius = radius * 0.94 * t.powf(0.55);
        canvas.draw_circle(
            (cx, cy),
            ring_radius,
            &stroke(
                argb(lighten(colors[0], 0.28), (1.0 - t) * 0.22 * alpha),
                (1.4 * scale).max(0.7),
            ),
        );
    }

    let mut sparks: Vec<Spark> = Vec::with_capacity(200);
    let q = mode.quanta();
    match event.shell {
        ShellKind::Peony => build_peony(&mut sparks, event, q),
        ShellKind::Ring => build_ring(&mut sparks, event, q),
        ShellKind::Willow => build_willow(&mut sparks, event, q),
        ShellKind::Crackle => build_crackle(&mut sparks, event, q),
    }

    for spark in &sparks {
        draw_spark(
            canvas,
            (cx, cy),
            spark,
            age,
            scale,
            alpha,
            is_light,
        );
    }
}

fn scaled(count: usize, q: f32) -> usize {
    ((count as f32 * q).round() as usize).max(8)
}

fn build_peony(sparks: &mut Vec<Spark>, event: &Event, q: f32) {
    let colors = event.colors;
    let seed = event.seed;
    let drag = 2.05;
    let gravity = 32.0;
    let life = 2.65;
    let speed = event.radius * drag / (1.0 - (-drag * life * 0.92).exp());

    // Outer rays: speeds fan from just over half to full reach so the bloom reads as a
    // filled sphere of sparks rather than a dotted circle.
    let outer = scaled(68, q);
    for i in 0..outer {
        let s = seed ^ (i as u32).wrapping_mul(0x9E37_79B9) ^ 0xA511_E9B3;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x68E3_1F27);
        let r3 = hash01(s ^ 0xA24B_AEDB);
        let r4 = hash01(s ^ 0x9FB2_1C65);
        let angle = (i as f32 + (r1 - 0.5) * 0.58) / outer as f32 * TAU;
        let reach = 0.58 + 0.45 * r2.sqrt();
        let speed_i = speed * reach;
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: drag * (0.94 + 0.10 * r1),
            gravity: gravity * (0.9 + 0.2 * r3),
            life: life * (0.87 + 0.13 * r3),
            delay: 0.0,
            color: if i % 6 == 0 { colors[1] } else { colors[0] },
            size: 2.0 + 1.5 * r4,
            tail: 0.10 + 0.055 * r1,
            twinkle_speed: 4.5 + 2.8 * r2,
            twinkle_phase: r3 * TAU,
            twinkle_depth: 0.14,
        });
    }

    // Petals: a second colour filling the middle of the flower.
    let petals = scaled(28, q);
    for i in 0..petals {
        let s = seed ^ (i as u32).wrapping_mul(0x85EB_CA6B) ^ 0x1B87_3593;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x27D4_EB2D);
        let r3 = hash01(s ^ 0x1656_67B1);
        let r4 = hash01(s ^ 0x7FEB_352D);
        let angle = (i as f32 + (r1 - 0.5) * 1.1) / petals as f32 * TAU + 0.37;
        let speed_i = speed * (0.36 + 0.32 * r2);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: drag * (1.05 + 0.12 * r1),
            gravity: gravity * 0.95,
            life: life * (0.78 + 0.16 * r3),
            delay: 0.02,
            color: colors[1],
            size: 1.6 + 1.0 * r4,
            tail: 0.085 + 0.045 * r1,
            twinkle_speed: 5.5 + 2.8 * r3,
            twinkle_phase: r2 * TAU,
            twinkle_depth: 0.16,
        });
    }

    // Core: a tight hot knot in the accent colour.
    let inner = scaled(20, q);
    for i in 0..inner {
        let s = seed ^ (i as u32).wrapping_mul(0xC2B2_AE35) ^ 0x3C6E_F372;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x68E3_1F27);
        let r3 = hash01(s ^ 0xA24B_AEDB);
        let angle = (i as f32 + (r1 - 0.5) * 0.8) / inner as f32 * TAU + 0.9;
        let speed_i = speed * (0.17 + 0.24 * r2);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 2.8,
            gravity: 28.0,
            life: life * (0.62 + 0.14 * r3),
            delay: 0.02,
            color: colors[2],
            size: 1.5 + 0.9 * r1,
            tail: 0.06 + 0.035 * r2,
            twinkle_speed: 6.5 + 3.0 * r1,
            twinkle_phase: r2 * TAU,
            twinkle_depth: 0.14,
        });
    }
}

fn build_ring(sparks: &mut Vec<Spark>, event: &Event, q: f32) {
    let colors = event.colors;
    let seed = event.seed;
    let drag = 1.9;
    let gravity = 23.0;
    let life = 2.55;
    let speed = event.radius * drag / (1.0 - (-drag * life * 0.92).exp());
    let ry_ratio = 0.36 + 0.26 * rand(seed, 21);
    let tilt = (rand(seed, 22) - 0.5) * 0.9;
    let (sin_t, cos_t) = tilt.sin_cos();

    // Three concentric tilted hoops: a bold two-tone outer ring, then fainter echoes
    // stepping inward so the shell has depth.
    let rings: [(usize, f32, bool, f32, u32); 3] = [
        (52, 1.0, true, 2.1, 0x7FEB_352D),
        (36, 0.80, false, 1.5, 0xD1B5_4A35),
        (26, 0.62, true, 1.25, 0x4A7C_15F9),
    ];
    for (ring_idx, (base_count, reach, bold, base_size, salt)) in rings.into_iter().enumerate() {
        let count = scaled(base_count, q);
        for i in 0..count {
            let s = seed ^ (i as u32).wrapping_mul(0x9E37_79B9) ^ salt;
            let r1 = hash01(s);
            let r2 = hash01(s ^ 0x68E3_1F27);
            let r3 = hash01(s ^ 0xA24B_AEDB);
            let r4 = hash01(s ^ 0x9FB2_1C65);
            let angle = (i as f32 + (r1 - 0.5) * 0.06) / count as f32 * TAU + 0.25
                + ring_idx as f32 * 0.55;
            let ux = angle.cos() * reach;
            let uy = angle.sin() * ry_ratio * reach;
            let vx_unit = ux * cos_t - uy * sin_t;
            let vy_unit = ux * sin_t + uy * cos_t;
            let thick = 0.965 + 0.07 * r2;
            let color = if bold {
                if (i / 4) % 3 == 0 { colors[1] } else { colors[0] }
            } else if ring_idx == 1 {
                colors[1]
            } else {
                lighten(colors[0], 0.25)
            };
            sparks.push(Spark {
                vx: vx_unit * speed * thick,
                vy: vy_unit * speed * thick,
                drag,
                gravity: gravity * (0.9 + 0.2 * r2),
                life: life * (0.94 + 0.06 * r3),
                delay: ring_idx as f32 * 0.015,
                color,
                size: (base_size + if bold { 1.25 } else { 0.8 } * r4)
                    * if ring_idx == 2 { 0.9 } else { 1.0 },
                tail: (if bold { 0.095 } else { 0.070 }) + 0.045 * r1,
                twinkle_speed: 4.0 + 2.0 * r3,
                twinkle_phase: r1 * TAU,
                twinkle_depth: 0.14,
            });
        }
    }

    // A compact peony heart glows in the middle of the hoops.
    let inner = scaled(26, q);
    let speed_in = event.radius * 0.52 * 2.3 / (1.0 - (-2.3_f32 * 1.7 * 0.92).exp());
    for i in 0..inner {
        let s = seed ^ (i as u32).wrapping_mul(0x27D4_EB2D) ^ 0x3C6E_F372;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x1656_67B1);
        let r3 = hash01(s ^ 0x85EB_CA6B);
        let angle = (i as f32 + (r1 - 0.5) * 0.7) / inner as f32 * TAU;
        let speed_i = speed_in * (0.45 + 0.50 * r2.sqrt());
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 2.3,
            gravity: 26.0,
            life: 1.75 * (0.82 + 0.18 * r2),
            delay: 0.03,
            color: if i % 3 == 0 { colors[0] } else { colors[2] },
            size: 1.45 + 1.0 * r3,
            tail: 0.07 + 0.04 * r2,
            twinkle_speed: 5.5 + 2.5 * r1,
            twinkle_phase: r2 * TAU,
            twinkle_depth: 0.16,
        });
    }
}

fn build_willow(sparks: &mut Vec<Spark>, event: &Event, q: f32) {
    let colors = event.colors;
    let seed = event.seed;
    let drag = 1.0;
    let life = 3.25;
    let speed = event.radius * drag / (1.0 - (-drag * life * 0.92).exp()) * 1.34;

    let count = scaled(62, q);
    let sweep = (rand(seed, 31) - 0.5) * 0.5;
    for i in 0..count {
        let s = seed ^ (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x4A7C_15F9;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x68E3_1F27);
        let r3 = hash01(s ^ 0xA24B_AEDB);
        let r4 = hash01(s ^ 0x9FB2_1C65);
        let f = (i as f32 + 0.5 + (r1 - 0.5) * 0.7) / count as f32;
        let angle = -PI + f * PI + sweep * (f - 0.5);
        let speed_i = speed * (0.72 + 0.28 * r2);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: (0.84 + 0.22 * r1) * drag,
            gravity: 90.0 + 22.0 * r2,
            life: life * (0.80 + 0.20 * r3),
            delay: 0.0,
            color: if i % 7 == 0 { colors[1] } else { colors[0] },
            size: 2.05 + 1.45 * r3,
            tail: 0.20 + 0.12 * r4,
            twinkle_speed: 5.0 + 4.0 * r4,
            twinkle_phase: r1 * TAU,
            twinkle_depth: 0.30,
        });
    }

    // A small bright crown at the top keeps the willow from looking hollow.
    let top_count = scaled(16, q);
    for i in 0..top_count {
        let s = seed ^ (i as u32).wrapping_mul(0xC2B2_AE35) ^ 0x2F91_0A4D;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x1656_67B1);
        let angle = -PI + (i as f32 + 0.5) / top_count as f32 * PI;
        let speed_i = speed * 0.54 * (0.8 + 0.2 * r1);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 1.5,
            gravity: 84.0,
            life: 1.85 * (0.84 + 0.16 * r2),
            delay: 0.04,
            color: lighten(colors[0], 0.24),
            size: 1.55 + 1.0 * r1,
            tail: 0.12 + 0.07 * r2,
            twinkle_speed: 7.0 + 3.0 * r1,
            twinkle_phase: r2 * TAU,
            twinkle_depth: 0.26,
        });
    }

    // Falling glitter that lingers after the main strands have drooped.
    let glitter = scaled(22, q);
    for i in 0..glitter {
        let s = seed ^ (i as u32).wrapping_mul(0x1656_67B1) ^ 0x6C8E_9CF5;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x27D4_EB2D);
        let r3 = hash01(s ^ 0x85EB_CA6B);
        let r4 = hash01(s ^ 0xD1B5_4A35);
        let f = (i as f32 + 0.5 + (r1 - 0.5) * 0.9) / glitter as f32;
        let angle = -PI + f * PI;
        let speed_i = speed * (0.46 + 0.30 * r2);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 1.1,
            gravity: 86.0 + 16.0 * r3,
            life: 2.55 * (0.72 + 0.22 * r3),
            delay: 0.22 + 0.24 * r4,
            color: lighten(colors[2], 0.15),
            size: 1.0 + 0.9 * r1,
            tail: 0.10 + 0.06 * r4,
            twinkle_speed: 9.0 + 4.0 * r2,
            twinkle_phase: r3 * TAU,
            twinkle_depth: 0.60,
        });
    }
}

fn build_crackle(sparks: &mut Vec<Spark>, event: &Event, q: f32) {
    let colors = event.colors;
    let seed = event.seed;
    let drag = 1.9;
    let gravity = 30.0;
    let life = 2.95;
    let speed = event.radius * drag / (1.0 - (-drag * life * 0.92).exp());

    let outer = scaled(58, q);
    for i in 0..outer {
        let s = seed ^ (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x6C8E_9CF5;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x68E3_1F27);
        let r3 = hash01(s ^ 0xA24B_AEDB);
        let r4 = hash01(s ^ 0x9FB2_1C65);
        let angle = (i as f32 + (r1 - 0.5) * 0.6) / outer as f32 * TAU;
        let reach = 0.56 + 0.47 * r2.sqrt();
        let speed_i = speed * reach;
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: drag * (0.94 + 0.10 * r1),
            gravity: gravity * (0.9 + 0.2 * r3),
            life: life * (0.84 + 0.14 * r3),
            delay: 0.0,
            color: if i % 5 == 0 { colors[1] } else { colors[0] },
            size: 1.85 + 1.3 * r4,
            tail: 0.09 + 0.05 * r1,
            twinkle_speed: 4.5 + 2.5 * r2,
            twinkle_phase: r3 * TAU,
            twinkle_depth: 0.15,
        });
    }

    let mid = scaled(20, q);
    for i in 0..mid {
        let s = seed ^ (i as u32).wrapping_mul(0x85EB_CA6B) ^ 0x27D4_EB2D;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x1656_67B1);
        let r3 = hash01(s ^ 0x7FEB_352D);
        let angle = (i as f32 + (r1 - 0.5) * 0.9) / mid as f32 * TAU + 0.5;
        let speed_i = speed * (0.32 + 0.28 * r2);
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 2.3,
            gravity: 26.0,
            life: life * (0.74 + 0.14 * r2),
            delay: 0.02,
            color: colors[1],
            size: 1.4 + 0.9 * r3,
            tail: 0.075 + 0.04 * r1,
            twinkle_speed: 5.5 + 2.5 * r3,
            twinkle_phase: r2 * TAU,
            twinkle_depth: 0.16,
        });
    }

    // The crackle: a swarm of tiny hot sparks that appear a beat later and strobe.
    let cracklers = scaled(58, q);
    for i in 0..cracklers {
        let s = seed ^ (i as u32).wrapping_mul(0x85EB_CA6B) ^ 0xD1B5_4A35;
        let r1 = hash01(s);
        let r2 = hash01(s ^ 0x27D4_EB2D);
        let r3 = hash01(s ^ 0x1656_67B1);
        let r4 = hash01(s ^ 0x7FEB_352D);
        let r5 = hash01(s ^ 0x3C6E_F372);
        let angle = (i as f32 + (r1 - 0.5) * 0.9) / cracklers as f32 * TAU + 0.2;
        let speed_i = speed * (0.48 + 0.56 * r2);
        let base = if i % 3 == 0 { colors[1] } else { colors[2] };
        sparks.push(Spark {
            vx: angle.cos() * speed_i,
            vy: angle.sin() * speed_i,
            drag: 1.3 + 1.1 * r3,
            gravity: 22.0 + 16.0 * r4,
            life: life * (0.58 + 0.36 * r4),
            delay: 0.08 + 0.20 * r5,
            color: lighten(base, 0.16),
            size: 1.15 + 1.15 * r1,
            tail: 0.035 + 0.05 * r4,
            twinkle_speed: 20.0 + 12.0 * r5,
            twinkle_phase: r1 * TAU,
            twinkle_depth: 0.70,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_spark(
    canvas: &Canvas,
    origin: (f32, f32),
    spark: &Spark,
    age: f32,
    scale: f32,
    alpha: f32,
    is_light: bool,
) {
    let a = age - spark.delay;
    if a <= 0.0 || a >= spark.life {
        return;
    }
    let fade = (1.0 - a / spark.life).clamp(0.0, 1.0).powf(0.85) * (a / 0.035).clamp(0.0, 1.0);
    let twinkle = 1.0 - spark.twinkle_depth
        + spark.twinkle_depth * (0.5 + 0.5 * (a * spark.twinkle_speed + spark.twinkle_phase).sin());
    let alpha = (fade * twinkle * alpha * 1.12).clamp(0.0, 1.0);
    if alpha <= 0.008 {
        return;
    }

    let at = |t: f32| -> (f32, f32) {
        let e = (-spark.drag * t).exp();
        let travel = (1.0 - e) / spark.drag;
        let lift = t - travel;
        (
            origin.0 + spark.vx * travel,
            origin.1 + spark.vy * travel + spark.gravity * lift,
        )
    };

    let head = at(a);
    let tail_t = (a - spark.tail).max(0.0);
    let tail = at(tail_t);
    let mid = at((a + tail_t) * 0.5);
    let px = (spark.size * scale).max(0.7);

    if a > 0.025 && spark.tail > 0.0 {
        let trail_w = (px * 0.82).max(0.6);
        canvas.draw_line(tail, mid, &stroke(argb(spark.color, alpha * 0.30), trail_w));
        canvas.draw_line(mid, head, &stroke(argb(spark.color, alpha * 0.62), trail_w));
    }

    let core = mix(spark.color, (255, 255, 255), if is_light { 0.16 } else { 0.52 });
    canvas.draw_circle(head, px, &solid(argb(spark.color, alpha)));
    canvas.draw_circle(head, (px * 0.52).max(0.45), &solid(argb(core, alpha * 0.94)));
}

// ---------------------------------------------------------------------------------------------
// Palette and paint helpers
// ---------------------------------------------------------------------------------------------

fn palette(is_light: bool, index: usize) -> [Rgb; 3] {
    if is_light {
        const LIGHT: [[Rgb; 3]; 7] = [
            [(178, 110, 18), (190, 42, 82), (216, 148, 62)],
            [(14, 118, 124), (154, 98, 14), (38, 148, 140)],
            [(88, 56, 176), (176, 110, 16), (128, 88, 206)],
            [(184, 40, 82), (182, 108, 16), (212, 98, 122)],
            [(186, 72, 34), (172, 108, 18), (40, 118, 170)],
            [(34, 90, 186), (108, 60, 182), (72, 128, 212)],
            [(164, 100, 16), (190, 134, 38), (208, 158, 70)],
        ];
        LIGHT[index.min(6)]
    } else {
        const DARK: [[Rgb; 3]; 7] = [
            [(255, 207, 110), (255, 120, 150), (255, 238, 200)],
            [(98, 232, 214), (255, 232, 180), (255, 250, 236)],
            [(182, 140, 255), (255, 206, 112), (255, 236, 220)],
            [(255, 118, 146), (255, 190, 110), (255, 236, 220)],
            [(255, 160, 108), (255, 224, 150), (150, 230, 255)],
            [(130, 190, 255), (200, 150, 255), (255, 235, 210)],
            [(255, 198, 88), (255, 148, 88), (255, 226, 160)],
        ];
        DARK[index.min(6)]
    }
}

fn rand(seed: u32, salt: u32) -> f32 {
    hash01(seed ^ salt.wrapping_mul(0x9E37_79B9))
}

fn hash01(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x51ED_270B;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let t = amount.clamp(0.0, 1.0);
    let blend = |from: u8, to: u8| {
        (f32::from(from) + (f32::from(to) - f32::from(from)) * t).round() as u8
    };
    (blend(a.0, b.0), blend(a.1, b.1), blend(a.2, b.2))
}

fn lighten(color: Rgb, amount: f32) -> Rgb {
    mix(color, (255, 255, 255), amount)
}

fn c4(rgb: Rgb, alpha: f32) -> Color4f {
    Color4f::new(
        f32::from(rgb.0) / 255.0,
        f32::from(rgb.1) / 255.0,
        f32::from(rgb.2) / 255.0,
        alpha.clamp(0.0, 1.0),
    )
}

fn argb(rgb: Rgb, alpha: f32) -> SkColor {
    SkColor::from_argb(
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        rgb.0,
        rgb.1,
        rgb.2,
    )
}

fn solid(color: SkColor) -> Paint {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_style(PaintStyle::Fill);
    paint.set_color(color);
    paint
}

fn stroke(color: SkColor, width: f32) -> Paint {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(width);
    paint.set_stroke_cap(PaintCap::Round);
    paint.set_stroke_join(PaintJoin::Round);
    paint.set_color(color);
    paint
}

fn linear<const N: usize>(
    start: (f32, f32),
    end: (f32, f32),
    stops: &[(f32, Color4f); N],
) -> Option<Shader> {
    let colors = stops.map(|(_, color)| color);
    let pos = stops.map(|(p, _)| p);
    let spec = GradientColors::new(&colors, Some(&pos), TileMode::Clamp, None::<ColorSpace>);
    shaders::linear_gradient(
        (SkPoint::new(start.0, start.1), SkPoint::new(end.0, end.1)),
        &Gradient::new(spec, Interpolation::default()),
        None::<&Matrix>,
    )
}

fn radial<const N: usize>(
    stops: &[(f32, Color4f); N],
    center: (f32, f32),
    radius: f32,
) -> Option<Shader> {
    if radius <= 0.0 {
        return None;
    }
    let colors = stops.map(|(_, color)| color);
    let pos = stops.map(|(p, _)| p);
    let spec = GradientColors::new(&colors, Some(&pos), TileMode::Clamp, None::<ColorSpace>);
    shaders::radial_gradient(
        (SkPoint::new(center.0, center.1), radius),
        &Gradient::new(spec, Interpolation::default()),
        None::<&Matrix>,
    )
}

fn draw_glow(canvas: &Canvas, center: (f32, f32), radius: f32, rgb: Rgb, peak: f32) {
    if radius <= 0.0 || peak <= 0.002 {
        return;
    }
    let stops = [
        (0.0, c4(rgb, peak)),
        (0.36, c4(rgb, peak * 0.42)),
        (1.0, c4(rgb, 0.0)),
    ];
    if let Some(shader) = radial(&stops, center, radius) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_circle(center, radius, &paint);
    }
}

fn draw_oval_glow(
    canvas: &Canvas,
    center: (f32, f32),
    rx: f32,
    ry: f32,
    rgb: Rgb,
    peak: f32,
) {
    if rx <= 0.0 || ry <= 0.0 || peak <= 0.002 {
        return;
    }
    let stops = [
        (0.0, c4(rgb, peak)),
        (0.45, c4(rgb, peak * 0.44)),
        (1.0, c4(rgb, 0.0)),
    ];
    if let Some(shader) = radial(&stops, (0.0, 0.0), 1.0) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.save();
        canvas.translate((center.0, center.1));
        canvas.scale((rx, ry));
        canvas.draw_circle((0.0, 0.0), 1.0, &paint);
        canvas.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya::engine::prelude::raster_n32_premul;

    const NEWYEAR_DARK_PAGE: Rgb = (7, 10, 26);
    const NEWYEAR_LIGHT_PAGE: Rgb = (245, 241, 232);

    fn readback(surface: &mut skia_safe::Surface, w: u32, h: u32) -> Vec<u8> {
        let image = surface.image_snapshot();
        let info = skia_safe::ImageInfo::new(
            (w as i32, h as i32),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Premul,
            None::<ColorSpace>,
        );
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        assert!(image.read_pixels(
            &info,
            &mut pixels,
            (w * 4) as usize,
            skia_safe::IPoint::new(0, 0),
            skia_safe::image::CachingHint::Disallow,
        ));
        pixels
    }

    fn render(
        w: u32,
        h: u32,
        is_light: bool,
        page: Rgb,
        time: f32,
        mode: NewYearSceneMode,
    ) -> Vec<u8> {
        let mut surface =
            raster_n32_premul((w as i32, h as i32)).expect("skia surface for newyear tests");
        let canvas = surface.canvas();
        canvas.clear(argb(page, 1.0));
        draw_newyear_scene(canvas, w as f32, h as f32, is_light, page, time, mode);
        readback(&mut surface, w, h)
    }

    /// Saturated pixels that read as fireworks or rocket sparks against the page: bright
    /// colour on the dark night sky, deep ink on the pastel light sky.
    fn count_sparks(
        pixels: &[u8],
        w: u32,
        _h: u32,
        is_light: bool,
        x0: u32,
        x1: u32,
        y0: u32,
        y1: u32,
    ) -> usize {
        let mut count = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * w + x) * 4) as usize;
                let (r, g, b) = (pixels[i], pixels[i + 1], pixels[i + 2]);
                let max = r.max(g).max(b);
                let min = r.min(g).min(b);
                let spread = max - min;
                let luma = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
                let hit = if is_light {
                    luma < 188.0 && spread > 52
                } else {
                    (max > 168 && spread > 52)
                        || min > 214
                        // Warm rocket trails blend softly into the night sky and water
                        || (r > 115 && g > 80 && r as i32 - b as i32 > 38)
                };
                if hit {
                    count += 1;
                }
            }
        }
        count
    }

    fn avg_luma(pixels: &[u8]) -> f32 {
        let mut sum = 0.0f32;
        for px in pixels.chunks_exact(4) {
            sum += 0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]);
        }
        sum / (pixels.len() / 4) as f32
    }

    #[test]
    fn hero_scene_lights_up_the_midnight_sky_with_sparks() {
        let (w, h) = (1200u32, 800u32);
        let dark = render(
            w,
            h,
            false,
            NEWYEAR_DARK_PAGE,
            FROZEN_TIME,
            NewYearSceneMode::Hero,
        );
        let sky_sparks = count_sparks(&dark, w, h, false, 0, w, 0, (h as f32 * 0.72) as u32);
        assert!(
            sky_sparks > 1200,
            "expected fireworks across the sky, got {sky_sparks} spark pixels"
        );
        // Rockets launch from the bottom edge continuously; sample a few moments of the
        // animation and make sure fresh trails and launch glows cross the lower frame.
        let mut best_bottom = 0;
        let mut best_at = FROZEN_TIME;
        let mut t = 1.0;
        while t <= 8.0 {
            let frame = render(w, h, false, NEWYEAR_DARK_PAGE, t, NewYearSceneMode::Hero);
            let bottom = count_sparks(&frame, w, h, false, 0, w, (h as f32 * 0.78) as u32, h);
            if bottom > best_bottom {
                best_bottom = bottom;
                best_at = t;
            }
            t += 0.5;
        }
        assert!(
            best_bottom > 80,
            "expected rocket trails near the bottom edge, best was {best_bottom} at t={best_at}"
        );
        assert!(
            avg_luma(&dark) < 95.0,
            "dark page should stay night-toned, avg {:.1}",
            avg_luma(&dark)
        );
    }

    #[test]
    fn light_card_keeps_a_pastel_page_with_inked_fireworks() {
        let (w, h) = (1200u32, 800u32);
        let light = render(
            w,
            h,
            true,
            NEWYEAR_LIGHT_PAGE,
            FROZEN_TIME,
            NewYearSceneMode::Hero,
        );
        assert!(
            avg_luma(&light) > 165.0,
            "light page should stay pastel and bright, avg {:.1}",
            avg_luma(&light)
        );
        let sky_sparks = count_sparks(&light, w, h, true, 0, w, 0, (h as f32 * 0.72) as u32);
        assert!(
            sky_sparks > 500,
            "light card is missing its inked fireworks: {sky_sparks}"
        );
    }

    #[test]
    fn page_mode_steps_back_compared_to_hero() {
        let (w, h) = (1200u32, 800u32);
        let hero = render(w, h, false, NEWYEAR_DARK_PAGE, FROZEN_TIME, NewYearSceneMode::Hero);
        let page = render(w, h, false, NEWYEAR_DARK_PAGE, FROZEN_TIME, NewYearSceneMode::Page);
        let hero_sparks = count_sparks(&hero, w, h, false, 0, w, 0, (h as f32 * 0.72) as u32);
        let page_sparks = count_sparks(&page, w, h, false, 0, w, 0, (h as f32 * 0.72) as u32);
        assert!(
            page_sparks < hero_sparks,
            "page mode should be quieter than hero: hero={hero_sparks} page={page_sparks}"
        );
        assert!(page_sparks > 250, "page mode should still show fireworks");
    }

    #[test]
    fn preview_fills_its_own_base_page_and_draws_a_miniature() {
        let (w, h) = (280u32, 104u32);
        for (is_light, page) in [(false, NEWYEAR_DARK_PAGE), (true, NEWYEAR_LIGHT_PAGE)] {
            let mut surface = raster_n32_premul((w as i32, h as i32)).expect("skia surface");
            surface.canvas().clear(SkColor::TRANSPARENT);
            draw_newyear_scene(
                surface.canvas(),
                w as f32,
                h as f32,
                is_light,
                page,
                FROZEN_TIME,
                NewYearSceneMode::Preview,
            );
            let pixels = readback(&mut surface, w, h);
            assert!(
                pixels.chunks_exact(4).all(|px| px[3] == 255),
                "preview must paint its own opaque page"
            );
            let sparks = count_sparks(&pixels, w, h, is_light, 0, w, 0, h);
            assert!(
                sparks > 20,
                "preview should include tiny fireworks: {sparks}"
            );
        }
    }

    #[test]
    fn scene_is_deterministic_and_animates_over_time() {
        let (w, h) = (640u32, 420u32);
        let a = render(w, h, false, NEWYEAR_DARK_PAGE, 2.0, NewYearSceneMode::Hero);
        let b = render(w, h, false, NEWYEAR_DARK_PAGE, 2.0, NewYearSceneMode::Hero);
        assert_eq!(a, b, "same time must paint the same frame");
        let later = render(w, h, false, NEWYEAR_DARK_PAGE, 9.0, NewYearSceneMode::Hero);
        let changed = a
            .chunks_exact(4)
            .zip(later.chunks_exact(4))
            .filter(|(x, y)| x != y)
            .count();
        assert!(
            changed > 400,
            "rockets and sparks should move between frames: {changed}"
        );
    }

    /// Writes full-size preview sheets when `NEWYEAR_PREVIEW_OUT` points at a folder
    #[test]
    fn newyear_preview_sheets_export_when_requested() {
        let Ok(dir) = std::env::var("NEWYEAR_PREVIEW_OUT") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("create preview folder");
        let sheets: [(&str, u32, u32, bool, Rgb, NewYearSceneMode); 7] = [
            ("hero-dark", 1200, 800, false, NEWYEAR_DARK_PAGE, NewYearSceneMode::Hero),
            ("hero-light", 1200, 800, true, NEWYEAR_LIGHT_PAGE, NewYearSceneMode::Hero),
            ("page-dark", 1200, 800, false, NEWYEAR_DARK_PAGE, NewYearSceneMode::Page),
            ("page-light", 1200, 800, true, NEWYEAR_LIGHT_PAGE, NewYearSceneMode::Page),
            ("preview-dark", 280, 104, false, NEWYEAR_DARK_PAGE, NewYearSceneMode::Preview),
            ("preview-light", 280, 104, true, NEWYEAR_LIGHT_PAGE, NewYearSceneMode::Preview),
            ("hero-dark-t3", 1200, 800, false, NEWYEAR_DARK_PAGE, NewYearSceneMode::Hero),
        ];
        for (name, w, h, is_light, page, mode) in sheets {
            let time = if name.ends_with("-t3") { 3.4 } else { FROZEN_TIME };
            let pixels = render(w, h, is_light, page, time, mode);
            let image = image::RgbaImage::from_raw(w, h, pixels).expect("rgba buffer");
            image
                .save(dir.join(format!("newyear-{name}.png")))
                .expect("save newyear preview");
        }
    }
}
