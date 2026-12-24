//! Modula Noel ambience: an evergreen bough with two Kerala paper-star lanterns hung on red
//! ribbons, loose snow and a warm glow, painted over the page backdrop so the Christmas theme
//! reads like a printed card instead of a plain recolor.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use freya::engine::prelude::{Paint, PaintStyle, PathBuilder, SkColor};
use freya::prelude::*;
use skia_safe::gradient::{Colors as GradientColors, Gradient, Interpolation, shaders};
use skia_safe::paint::{Cap as PaintCap, Join as PaintJoin};
use skia_safe::{Canvas, Color4f, ColorSpace, Matrix, Point as SkPoint, Shader, TileMode};

use crate::theme::colors;

type Rgb = (u8, u8, u8);

const STAR_POINTS: usize = 8;
/// Notch radius of the paper stars relative to the tip radius
const STAR_INNER: f32 = 0.48;
const STAR_STOP_POS: [f32; 5] = [0.0, 0.30, 0.62, 0.86, 1.0];
const HERO_FLAKES: usize = 58;
const PREVIEW_FLAKES: usize = 16;
const FROZEN_TIME: f32 = 7.5;
const REDRAW_MILLIS: u64 = 33;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoelSceneMode {
    /// Home and instance overview, where the backdrop is the star of the show
    Hero,
    /// Every other route: mostly covered by panels, so the scene steps back a little
    Page,
    /// The style-card miniature, drawn with its own baked-in page color
    Preview,
}

#[derive(PartialEq)]
pub(crate) struct NoelAmbience {
    pub animated: bool,
    pub hero: bool,
}

impl Component for NoelAmbience {
    fn render(&self) -> impl IntoElement {
        let light = colors::is_light();
        let page = colors::active_theme().colors.page.0;
        let page = (page.r(), page.g(), page.b());
        let mode = if self.hero {
            NoelSceneMode::Hero
        } else {
            NoelSceneMode::Page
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
            draw_noel_scene(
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
/// preview, so the Christmas scene is already in place before the first card draws.
pub(crate) fn noel_preview_fill(light: bool, page: Rgb) -> RenderCallback {
    RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        draw_noel_scene(
            canvas,
            ctx.size.width,
            ctx.size.height,
            light,
            page,
            FROZEN_TIME,
            NoelSceneMode::Preview,
        );
    })
}

// ---------------------------------------------------------------------------------------------
// Scene
// ---------------------------------------------------------------------------------------------

pub(crate) fn draw_noel_scene(
    canvas: &Canvas,
    w: f32,
    h: f32,
    is_light: bool,
    page: Rgb,
    time: f32,
    mode: NoelSceneMode,
) {
    if w <= 2.0 || h <= 2.0 {
        return;
    }
    let scale = (w.min(h) / 800.0).clamp(0.55, 1.35);

    if mode == NoelSceneMode::Preview {
        let mut base = Paint::default();
        base.set_color(argb(page, 1.0));
        canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &base);
    }

    draw_wash(canvas, w, h, is_light, mode);

    match mode {
        NoelSceneMode::Preview => draw_preview(canvas, w, h, is_light, time),
        NoelSceneMode::Hero => draw_full(canvas, w, h, scale, is_light, time, 1.0),
        NoelSceneMode::Page => draw_full(canvas, w, h, scale, is_light, time, 0.62),
    }

    draw_vignette(canvas, w, h, is_light, mode);
}

fn draw_full(canvas: &Canvas, w: f32, h: f32, scale: f32, is_light: bool, time: f32, alpha: f32) {
    let min_dim = w.min(h);
    let branch = Branch::hero(w, h, scale);
    let main_anchor = branch.point(0.72);
    let small_anchor = branch.point(0.50);
    let main_radius = (0.078 * min_dim).clamp(26.0 * scale, 64.0 * scale);
    let small_radius = (0.048 * min_dim).clamp(15.0 * scale, 40.0 * scale);
    let main_string = (0.085 * h).clamp(40.0 * scale, 110.0 * scale);
    let small_string = (0.062 * h).clamp(28.0 * scale, 78.0 * scale);

    // Warm light pooling behind and below the lanterns
    let glow_center = (
        main_anchor.x,
        main_anchor.y + main_string + main_radius * 0.7,
    );
    let glow_radius = w.max(h) * 0.44;
    let glow_stops = if is_light {
        [
            (0.0, c4((238, 176, 86), 0.22 * alpha)),
            (0.38, c4((236, 172, 84), 0.08 * alpha)),
            (1.0, c4((236, 172, 84), 0.0)),
        ]
    } else {
        [
            (0.0, c4((255, 182, 92), 0.26 * alpha)),
            (0.36, c4((246, 152, 72), 0.10 * alpha)),
            (1.0, c4((246, 152, 72), 0.0)),
        ]
    };
    if let Some(shader) = radial(&glow_stops, glow_center, glow_radius) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_circle(glow_center, glow_radius, &paint);
    }

    draw_flecks(
        canvas,
        w,
        h,
        scale,
        is_light,
        alpha,
        time,
        HERO_FLAKES,
        false,
    );
    draw_bough(canvas, &branch, scale, is_light, alpha);
    draw_berry_sprig(canvas, branch.point(0.925), scale, is_light, alpha);

    draw_lantern(
        canvas,
        small_anchor,
        small_string,
        small_radius,
        2.6,
        time,
        is_light,
        alpha,
        false,
        scale,
    );
    draw_lantern(
        canvas,
        main_anchor,
        main_string,
        main_radius,
        0.35,
        time,
        is_light,
        alpha,
        true,
        scale,
    );
}

fn draw_preview(canvas: &Canvas, w: f32, h: f32, is_light: bool, time: f32) {
    let branch = Branch::preview(w, h);
    let scale = (h / 104.0).clamp(0.55, 1.1);
    let main_radius = (h * 0.132).clamp(8.5, 16.0);
    let main_string = (h * 0.035).max(2.0);
    let main_anchor = branch.point(0.64);

    let glow_center = (main_anchor.x, main_anchor.y + main_string + main_radius);
    let glow_radius = h * 1.15;
    let glow_stops = if is_light {
        [
            (0.0, c4((238, 176, 86), 0.26)),
            (0.45, c4((236, 172, 84), 0.09)),
            (1.0, c4((236, 172, 84), 0.0)),
        ]
    } else {
        [
            (0.0, c4((255, 182, 92), 0.34)),
            (0.45, c4((246, 152, 72), 0.12)),
            (1.0, c4((246, 152, 72), 0.0)),
        ]
    };
    if let Some(shader) = radial(&glow_stops, glow_center, glow_radius) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_circle(glow_center, glow_radius, &paint);
    }

    draw_flecks(
        canvas,
        w,
        h,
        scale,
        is_light,
        1.0,
        time,
        PREVIEW_FLAKES,
        true,
    );
    draw_bough(canvas, &branch, scale, is_light, 1.0);
    draw_berry_sprig(canvas, branch.point(0.94), scale * 0.72, is_light, 1.0);

    if h >= 88.0 {
        let small_radius = (h * 0.082).clamp(5.5, 10.0);
        let small_anchor = branch.point(0.34);
        draw_lantern(
            canvas,
            small_anchor,
            (h * 0.02).max(1.5),
            small_radius,
            2.6,
            time,
            is_light,
            1.0,
            false,
            scale,
        );
    }
    draw_lantern(
        canvas,
        main_anchor,
        main_string,
        main_radius,
        0.35,
        time,
        is_light,
        1.0,
        false,
        scale,
    );
}

fn draw_wash(canvas: &Canvas, w: f32, h: f32, is_light: bool, mode: NoelSceneMode) {
    // A wash over whatever the selected background is showing: green-black dusk for dark,
    // parchment for light. Hero lets a touch more of the chosen background through.
    let (top_alpha, mid_alpha, bottom_alpha) = match (is_light, mode) {
        (false, NoelSceneMode::Hero) => (0.84, 0.78, 0.80),
        (false, NoelSceneMode::Page) => (0.90, 0.88, 0.88),
        (false, NoelSceneMode::Preview) => (0.80, 0.82, 0.86),
        (true, NoelSceneMode::Hero) => (0.88, 0.87, 0.92),
        (true, NoelSceneMode::Page) => (0.93, 0.93, 0.95),
        (true, NoelSceneMode::Preview) => (0.82, 0.86, 0.90),
    };
    let (top, mid, bottom) = if is_light {
        (
            c4((249, 243, 232), top_alpha),
            c4((245, 237, 223), mid_alpha),
            c4((236, 225, 206), bottom_alpha),
        )
    } else {
        (
            c4((9, 21, 16), top_alpha),
            c4((8, 18, 13), mid_alpha),
            c4((5, 13, 9), bottom_alpha),
        )
    };
    if let Some(shader) = linear(
        (0.0, 0.0),
        (0.0, h),
        &[(0.0, top), (0.48, mid), (1.0, bottom)],
    ) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &paint);
    }

    // Bloom behind the bough: cool evergreen dusk in dark mode, a warm sepia stain on paper
    // in light mode
    let bloom_center = (w * 0.86, h * 0.04);
    let bloom_radius = (w.max(h) * 0.60).min(h * 1.45);
    let bloom_stops = if is_light {
        [
            (0.0, c4((230, 210, 178), 0.62)),
            (0.52, c4((236, 220, 194), 0.30)),
            (1.0, c4((240, 227, 204), 0.0)),
        ]
    } else {
        [
            (0.0, c4((22, 56, 41), 0.66)),
            (0.52, c4((16, 42, 31), 0.32)),
            (1.0, c4((12, 34, 25), 0.0)),
        ]
    };
    if let Some(shader) = radial(&bloom_stops, bloom_center, bloom_radius) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_circle(bloom_center, bloom_radius, &paint);
    }
}

fn draw_vignette(canvas: &Canvas, w: f32, h: f32, is_light: bool, mode: NoelSceneMode) {
    let strength = match mode {
        NoelSceneMode::Hero => 1.0,
        NoelSceneMode::Page => 0.85,
        NoelSceneMode::Preview => 0.55,
    };
    if is_light {
        // Aged paper edge: slightly toastier toward the bottom, no heavy darkening
        if let Some(shader) = linear(
            (0.0, h * 0.52),
            (0.0, h),
            &[
                (0.0, c4((196, 170, 134), 0.0)),
                (1.0, c4((190, 162, 124), 0.26 * strength)),
            ],
        ) {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_shader(shader);
            canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &paint);
        }
        if mode != NoelSceneMode::Preview {
            if let Some(shader) = linear(
                (0.0, 0.0),
                (0.0, h * 0.12),
                &[
                    (0.0, c4((204, 184, 150), 0.12)),
                    (1.0, c4((204, 184, 150), 0.0)),
                ],
            ) {
                let mut paint = Paint::default();
                paint.set_anti_alias(true);
                paint.set_shader(shader);
                canvas.draw_rect(skia_safe::Rect::from_wh(w, h * 0.12), &paint);
            }
        }
    } else {
        if let Some(shader) = linear(
            (0.0, h * 0.56),
            (0.0, h),
            &[
                (0.0, c4((3, 9, 6), 0.0)),
                (1.0, c4((2, 7, 5), 0.58 * strength)),
            ],
        ) {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_shader(shader);
            canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &paint);
        }
        if mode != NoelSceneMode::Preview {
            // Content lives on the left; keep that side a touch deeper for legs
            if let Some(shader) = linear(
                (0.0, 0.0),
                (w * 0.52, 0.0),
                &[(0.0, c4((4, 11, 7), 0.34)), (1.0, c4((4, 11, 7), 0.0))],
            ) {
                let mut paint = Paint::default();
                paint.set_anti_alias(true);
                paint.set_shader(shader);
                canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &paint);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Bough
// ---------------------------------------------------------------------------------------------

struct Branch {
    p0: SkPoint,
    p1: SkPoint,
    p2: SkPoint,
    p3: SkPoint,
    base_width: f32,
    tip_width: f32,
    needle_len: f32,
}

impl Branch {
    fn hero(w: f32, h: f32, scale: f32) -> Self {
        Self {
            p0: SkPoint::new(w * 1.02, h * 0.012),
            p1: SkPoint::new(w * 0.928, h * 0.185),
            p2: SkPoint::new(w * 0.815, h * 0.030),
            p3: SkPoint::new(w * 0.660, h * 0.132),
            base_width: 13.0 * scale,
            tip_width: 1.6 * scale,
            needle_len: 27.0 * scale,
        }
    }

    fn preview(w: f32, h: f32) -> Self {
        Self {
            p0: SkPoint::new(w + 0.10 * h, -0.14 * h),
            p1: SkPoint::new(w - 0.24 * h, 0.30 * h),
            p2: SkPoint::new(w - 0.60 * h, -0.06 * h),
            p3: SkPoint::new(w - 1.05 * h, 0.22 * h),
            base_width: (0.115 * h).max(4.0),
            tip_width: (0.018 * h).max(0.8),
            needle_len: (0.22 * h).max(6.0),
        }
    }

    fn point(&self, t: f32) -> SkPoint {
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        SkPoint::new(
            self.p0.x * a + self.p1.x * b + self.p2.x * c + self.p3.x * d,
            self.p0.y * a + self.p1.y * b + self.p2.y * c + self.p3.y * d,
        )
    }

    fn tangent(&self, t: f32) -> (f32, f32) {
        let u = 1.0 - t;
        let dx = 3.0 * u * u * (self.p1.x - self.p0.x)
            + 6.0 * u * t * (self.p2.x - self.p1.x)
            + 3.0 * t * t * (self.p3.x - self.p2.x);
        let dy = 3.0 * u * u * (self.p1.y - self.p0.y)
            + 6.0 * u * t * (self.p2.y - self.p1.y)
            + 3.0 * t * t * (self.p3.y - self.p2.y);
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        (dx / len, dy / len)
    }

    fn half_width(&self, t: f32) -> f32 {
        let eased = (1.0 - t).powf(0.85);
        (self.tip_width + (self.base_width - self.tip_width) * eased) * 0.5
    }
}

fn foliage(is_light: bool) -> [Rgb; 4] {
    if is_light {
        [(28, 60, 44), (40, 86, 63), (60, 112, 84), (106, 152, 122)]
    } else {
        [(7, 26, 18), (22, 60, 42), (40, 94, 66), (86, 140, 104)]
    }
}

/// The bough is drawn as an inked silhouette with a lighter ridge along its back and fans of
/// tapered needles on both sides, like the pine sprigs on a screen-printed card.
fn draw_bough(canvas: &Canvas, branch: &Branch, scale: f32, is_light: bool, alpha: f32) {
    let palette = foliage(is_light);
    let shadow: Rgb = if is_light { (24, 46, 34) } else { (2, 10, 6) };
    let steps = 44;

    let silhouette = |dx: f32, dy: f32| -> skia_safe::Path {
        let mut upper = Vec::with_capacity(steps);
        let mut lower = Vec::with_capacity(steps);
        for i in 0..steps {
            let t = i as f32 / (steps - 1) as f32;
            let p = branch.point(t);
            let (tx, ty) = branch.tangent(t);
            let hw = branch.half_width(t);
            upper.push(SkPoint::new(p.x - ty * hw + dx, p.y + tx * hw + dy));
            lower.push(SkPoint::new(p.x + ty * hw + dx, p.y - tx * hw + dy));
        }
        let mut builder = PathBuilder::new();
        for (i, pt) in upper.iter().chain(lower.iter().rev()).enumerate() {
            if i == 0 {
                builder.move_to(*pt);
            } else {
                builder.line_to(*pt);
            }
        }
        builder.close();
        builder.detach()
    };

    // Printed edge: a darker copy nudged down and to the right
    let offset = (1.5 * scale, 2.2 * scale);
    canvas.draw_path(
        &silhouette(offset.0, offset.1),
        &solid(argb(shadow, 0.55 * alpha)),
    );
    canvas.draw_path(
        &silhouette(0.0, 0.0),
        &solid(argb(palette[1], 0.95 * alpha)),
    );

    // Lighter ridge along the upper side of the branch
    let mut ridge = PathBuilder::new();
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let p = branch.point(t);
        let (tx, ty) = branch.tangent(t);
        let off = branch.half_width(t) * 0.42;
        let pt = SkPoint::new(p.x - ty * off, p.y + tx * off);
        if i == 0 {
            ridge.move_to(pt);
        } else {
            ridge.line_to(pt);
        }
    }
    canvas.draw_path(
        &ridge.detach(),
        &stroke(argb(palette[2], 0.75 * alpha), (1.4 * scale).max(0.8)),
    );

    // Needles: four per side at every node, so the fans overlap into a proper pine sprig
    let nodes: usize = if scale < 0.8 { 26 } else { 46 };
    for i in 0..nodes {
        let f = i as f32 / (nodes - 1) as f32;
        let t = 0.035 + 0.93 * f;
        let p = branch.point(t);
        let (tx, ty) = branch.tangent(t);
        let (nx, ny) = (-ty, tx);
        let hw = branch.half_width(t);
        let profile = (0.62 + 0.38 * (t * std::f32::consts::PI).sin()) * (1.0 - 0.35 * t);
        for side in [1.0_f32, -1.0_f32] {
            let side_dir = (nx * side, ny * side);
            let base = SkPoint::new(p.x + side_dir.0 * hw * 0.45, p.y + side_dir.1 * hw * 0.45);
            for k in 0..4 {
                let seed = (i as u32) * 37 + if side > 0.0 { 0 } else { 19 } + (k as u32) * 7 + 11;
                let jitter = hash01(seed) - 0.5;
                let spread = k as f32 * 0.36;
                let angle = -0.40 + 1.24 * spread + jitter * 0.22;
                let (sin_a, cos_a) = angle.sin_cos();
                let mut dir = (
                    side_dir.0 * cos_a + tx * sin_a,
                    side_dir.1 * cos_a + ty * sin_a,
                );
                let dir_len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt().max(1e-4);
                dir.0 /= dir_len;
                dir.1 /= dir_len;
                let len =
                    branch.needle_len * profile * (0.60 + 0.40 * hash01(seed.wrapping_add(5)));
                let droop = if side < 0.0 { 0.22 } else { 0.07 } * len;
                let tip = SkPoint::new(base.x + dir.0 * len, base.y + dir.1 * len + droop);
                let perp = (-dir.1, dir.0);
                let bw = (len * 0.075).clamp(0.75, 1.9);

                let mut needle = PathBuilder::new();
                needle.move_to(SkPoint::new(base.x + perp.0 * bw, base.y + perp.1 * bw));
                needle.line_to(SkPoint::new(base.x - perp.0 * bw, base.y - perp.1 * bw));
                needle.line_to(tip);
                needle.close();

                let (tone, tone_alpha) = if side > 0.0 && k == 3 && i % 2 == 0 {
                    (palette[3], 0.66)
                } else if (i + k) % 5 == 0 {
                    (palette[0], 0.82)
                } else if (i + k * 3) % 4 == 0 {
                    (palette[2], 0.86)
                } else {
                    (palette[1], 0.90)
                };
                canvas.draw_path(&needle.detach(), &solid(argb(tone, tone_alpha * alpha)));
            }
        }
    }
}

fn berry_colors(is_light: bool) -> (Rgb, Rgb, Rgb) {
    if is_light {
        ((172, 52, 44), (226, 112, 92), (72, 22, 18))
    } else {
        ((196, 60, 50), (255, 142, 112), (88, 24, 20))
    }
}

/// Three holly berries and two little leaves tucked in by the tip of the bough
fn draw_berry_sprig(canvas: &Canvas, at: SkPoint, scale: f32, is_light: bool, alpha: f32) {
    let (body, highlight, ink) = berry_colors(is_light);
    let leaf = foliage(is_light);

    let leaves: [(f32, f32, f32, f32); 2] = [(-9.0, -2.0, -2.62, 15.0), (6.0, -4.0, -2.08, 13.0)];
    for (dx, dy, angle, len) in leaves {
        let bx = at.x + dx * scale;
        let by = at.y + dy * scale;
        let dir = (angle.cos(), angle.sin());
        let perp = (-dir.1, dir.0);
        let length = len * scale;
        let tip = SkPoint::new(bx + dir.0 * length, by + dir.1 * length);
        let mid = (bx + dir.0 * length * 0.5, by + dir.1 * length * 0.5);
        let half_w = length * 0.26;
        let mut path = PathBuilder::new();
        path.move_to(SkPoint::new(bx, by));
        path.quad_to(
            SkPoint::new(mid.0 + perp.0 * half_w, mid.1 + perp.1 * half_w),
            tip,
        );
        path.quad_to(
            SkPoint::new(mid.0 - perp.0 * half_w, mid.1 - perp.1 * half_w),
            SkPoint::new(bx, by),
        );
        path.close();
        canvas.draw_path(&path.detach(), &solid(argb(leaf[2], 0.92 * alpha)));
        let mut vein = Paint::default();
        vein.set_anti_alias(true);
        vein.set_style(PaintStyle::Stroke);
        vein.set_stroke_width((0.8 * scale).max(0.6));
        vein.set_stroke_cap(PaintCap::Round);
        vein.set_color(argb(leaf[0], 0.55 * alpha));
        canvas.draw_line(SkPoint::new(bx, by), tip, &vein);
    }

    let berries: [(f32, f32, f32); 3] = [(0.0, 0.0, 5.8), (10.2, 3.6, 4.8), (3.4, 9.2, 4.0)];
    // Tiny stems from the twig
    let stem = stroke(argb(ink, 0.7 * alpha), (1.0 * scale).max(0.6));
    for &(bx, by, r) in &berries {
        canvas.draw_line(
            (at.x, at.y - 2.0 * scale),
            (at.x + bx * scale, at.y + by * scale),
            &stem,
        );
        let r = r * scale;
        let cx = at.x + bx * scale;
        let cy = at.y + by * scale;
        canvas.draw_circle((cx, cy), r, &solid(argb(body, 0.97 * alpha)));
        canvas.draw_circle(
            (cx - r * 0.30, cy - r * 0.32),
            r * 0.32,
            &solid(argb(highlight, 0.72 * alpha)),
        );
        canvas.draw_circle(
            (cx, cy),
            r,
            &stroke(argb(ink, 0.55 * alpha), (0.9 * scale).max(0.6)),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Paper-star lantern
// ---------------------------------------------------------------------------------------------

fn sway_angle(time: f32, phase: f32) -> f32 {
    (time * 0.55 + phase).sin() * 0.06 + (time * 0.21 + phase * 1.7).sin() * 0.02
}

fn thread_ink(is_light: bool) -> Rgb {
    if is_light {
        (110, 76, 50)
    } else {
        (226, 204, 164)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_lantern(
    canvas: &Canvas,
    anchor: SkPoint,
    string: f32,
    radius: f32,
    phase: f32,
    time: f32,
    is_light: bool,
    alpha: f32,
    tassel: bool,
    scale: f32,
) {
    let angle = sway_angle(time, phase);
    let cy = string + radius;

    canvas.save();
    canvas.translate((anchor.x, anchor.y));
    canvas.rotate(angle.to_degrees(), None);

    // Golden halo behind the paper
    let halo_stops = if is_light {
        [
            (0.0, c4((236, 178, 90), 0.34 * alpha)),
            (0.42, c4((236, 178, 90), 0.14 * alpha)),
            (1.0, c4((236, 178, 90), 0.0)),
        ]
    } else {
        [
            (0.0, c4((255, 190, 104), 0.42 * alpha)),
            (0.40, c4((255, 168, 82), 0.17 * alpha)),
            (1.0, c4((255, 168, 82), 0.0)),
        ]
    };
    if let Some(shader) = radial(&halo_stops, (0.0, cy), radius * 2.7) {
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_shader(shader);
        canvas.draw_circle((0.0, cy), radius * 2.7, &paint);
    }

    // Thread from the branch down to the top point of the star
    let ink = thread_ink(is_light);
    let thread_paint = stroke(argb(ink, 0.62 * alpha), (1.25 * scale).max(0.8));
    canvas.draw_line((0.0, 0.0), (0.0, string + radius * 0.06), &thread_paint);

    draw_bow(canvas, radius, is_light, alpha, scale);
    draw_paper_star(canvas, 0.0, cy, radius, is_light, alpha, scale);

    if tassel {
        draw_tassel(
            canvas,
            0.0,
            cy + radius * 0.97,
            radius,
            is_light,
            alpha,
            scale,
        );
    }
    canvas.restore();
}

/// A small hand-tied berry ribbon at the point where the thread meets the bough
fn draw_bow(canvas: &Canvas, radius: f32, is_light: bool, alpha: f32, scale: f32) {
    let (body, highlight, ink) = berry_colors(is_light);
    let k = (radius * 0.15).clamp(2.0, 4.8);

    for side in [-1.0_f32, 1.0] {
        let mut tail = PathBuilder::new();
        tail.move_to(SkPoint::new(side * k * 0.15, k * 0.10));
        tail.line_to(SkPoint::new(side * k * 1.05, k * 1.62));
        tail.line_to(SkPoint::new(side * k * 0.52, k * 1.40));
        tail.line_to(SkPoint::new(side * k * 0.20, k * 1.98));
        tail.close();
        canvas.draw_path(&tail.detach(), &solid(argb(body, 0.90 * alpha)));
    }
    for side in [-1.0_f32, 1.0] {
        let mut loop_path = PathBuilder::new();
        loop_path.move_to(SkPoint::new(0.0, 0.0));
        loop_path.cubic_to(
            SkPoint::new(side * k * 1.55, -k * 1.30),
            SkPoint::new(side * k * 2.62, -k * 0.12),
            SkPoint::new(side * k * 1.92, k * 0.40),
        );
        loop_path.cubic_to(
            SkPoint::new(side * k * 1.22, k * 0.66),
            SkPoint::new(side * k * 0.52, k * 0.30),
            SkPoint::new(0.0, 0.0),
        );
        loop_path.close();
        canvas.draw_path(&loop_path.detach(), &solid(argb(body, 0.95 * alpha)));
    }
    canvas.draw_circle((0.0, 0.0), k * 0.66, &solid(argb(highlight, 0.95 * alpha)));
    canvas.draw_circle(
        (0.0, 0.0),
        k * 0.66,
        &stroke(argb(ink, 0.55 * alpha), (0.8 * scale).max(0.6)),
    );
}

fn star_points(cx: f32, cy: f32, radius: f32) -> [(f32, f32); STAR_POINTS * 2] {
    let step = std::f32::consts::TAU / STAR_POINTS as f32;
    let start = -std::f32::consts::FRAC_PI_2;
    let mut out = [(0.0, 0.0); STAR_POINTS * 2];
    for (i, slot) in out.iter_mut().enumerate() {
        let r = if i % 2 == 0 {
            radius
        } else {
            radius * STAR_INNER
        };
        let angle = start + i as f32 * step * 0.5;
        *slot = (cx + angle.cos() * r, cy + angle.sin() * r);
    }
    out
}

fn star_path(verts: &[SkPoint]) -> skia_safe::Path {
    let mut builder = PathBuilder::new();
    for (i, pt) in verts.iter().enumerate() {
        if i == 0 {
            builder.move_to(*pt);
        } else {
            builder.line_to(*pt);
        }
    }
    builder.close();
    builder.detach()
}

fn star_fill(is_light: bool) -> [Color4f; 5] {
    if is_light {
        [
            c4((255, 249, 231), 1.0),
            c4((253, 231, 174), 1.0),
            c4((240, 178, 88), 1.0),
            c4((205, 88, 58), 1.0),
            c4((156, 46, 38), 1.0),
        ]
    } else {
        [
            c4((255, 248, 224), 1.0),
            c4((255, 224, 158), 1.0),
            c4((248, 178, 78), 1.0),
            c4((219, 96, 58), 1.0),
            c4((164, 44, 36), 1.0),
        ]
    }
}

/// An eight-pointed folded paper star: bright hub fading to berry tips, a pinwheel of light and
/// shaded facets, cream ridges and an ink outline, with the smaller folded rings nested inside.
fn draw_paper_star(
    canvas: &Canvas,
    cx: f32,
    cy: f32,
    radius: f32,
    is_light: bool,
    alpha: f32,
    scale: f32,
) {
    let pts = star_points(cx, cy, radius);
    let verts: [SkPoint; STAR_POINTS * 2] =
        std::array::from_fn(|i| SkPoint::new(pts[i].0, pts[i].1));
    let outline_ink: Rgb = (104, 28, 26);

    // Printed edge under the paper
    let shadow: [SkPoint; STAR_POINTS * 2] =
        std::array::from_fn(|i| SkPoint::new(verts[i].x + 1.7 * scale, verts[i].y + 2.3 * scale));
    let shadow_alpha = if is_light { 0.30 } else { 0.24 };
    canvas.draw_path(
        &star_path(&shadow),
        &solid(argb((56, 14, 12), shadow_alpha * alpha)),
    );

    let body = star_path(&verts);
    let mut stops = star_fill(is_light);
    for stop in &mut stops {
        stop.a *= alpha;
    }
    let spec = GradientColors::new(
        &stops,
        Some(&STAR_STOP_POS),
        TileMode::Clamp,
        None::<ColorSpace>,
    );
    let mut body_paint = Paint::default();
    body_paint.set_anti_alias(true);
    if let Some(shader) = shaders::radial_gradient(
        (SkPoint::new(cx, cy), radius * 1.04),
        &Gradient::new(spec, Interpolation::default()),
        None::<&Matrix>,
    ) {
        body_paint.set_shader(shader);
    }
    canvas.draw_path(&body, &body_paint);

    // Folded facets: one side of every point catches the light, the other sits in shade
    let count = STAR_POINTS * 2;
    for i in 0..count {
        let (overlay, overlay_alpha) = if i % 2 == 0 {
            ((255, 250, 238), 0.20)
        } else {
            ((92, 22, 18), 0.18)
        };
        let mut tri = PathBuilder::new();
        tri.move_to(SkPoint::new(cx, cy));
        tri.line_to(verts[i]);
        tri.line_to(verts[(i + 1) % count]);
        tri.close();
        canvas.draw_path(&tri.detach(), &solid(argb(overlay, overlay_alpha * alpha)));
    }

    // Ridges to the tips, valleys to the notches
    let ridge = stroke(argb((255, 246, 220), 0.55 * alpha), (1.0 * scale).max(0.7));
    let valley = stroke(argb(outline_ink, 0.28 * alpha), (0.9 * scale).max(0.6));
    for i in 0..STAR_POINTS {
        canvas.draw_line(SkPoint::new(cx, cy), verts[i * 2], &ridge);
        canvas.draw_line(SkPoint::new(cx, cy), verts[i * 2 + 1], &valley);
    }

    // Inner folded ring and bright core
    let ring_pts = star_points(cx, cy, radius * 0.56);
    let ring: [SkPoint; STAR_POINTS * 2] =
        std::array::from_fn(|i| SkPoint::new(ring_pts[i].0, ring_pts[i].1));
    let ring_path = star_path(&ring);
    canvas.draw_path(&ring_path, &solid(argb((255, 246, 222), 0.10 * alpha)));
    canvas.draw_path(
        &ring_path,
        &stroke(argb((255, 244, 214), 0.62 * alpha), (1.15 * scale).max(0.8)),
    );

    let core_pts = star_points(cx, cy, radius * 0.27);
    let core: [SkPoint; STAR_POINTS * 2] =
        std::array::from_fn(|i| SkPoint::new(core_pts[i].0, core_pts[i].1));
    let core_path = star_path(&core);
    canvas.draw_path(&core_path, &solid(argb((255, 247, 226), 0.90 * alpha)));
    canvas.draw_path(
        &core_path,
        &stroke(argb(outline_ink, 0.50 * alpha), (0.9 * scale).max(0.6)),
    );

    // Ink outline over everything
    let outline = stroke(argb(outline_ink, 0.82 * alpha), (1.55 * scale).max(1.0));
    canvas.draw_path(&body, &outline);
}

fn draw_tassel(
    canvas: &Canvas,
    x: f32,
    y: f32,
    radius: f32,
    is_light: bool,
    alpha: f32,
    scale: f32,
) {
    let (body, highlight, ink) = berry_colors(is_light);
    let gold: Rgb = if is_light {
        (184, 140, 62)
    } else {
        (232, 186, 102)
    };
    let len = radius * 0.74;
    let strands: [(f32, f32, f32, Rgb); 3] = [
        (-0.24, 0.82, 0.085, gold),
        (0.0, 1.0, 0.10, body),
        (0.24, 0.82, 0.085, gold),
    ];
    let string = stroke(argb(ink, 0.62 * alpha), (1.05 * scale).max(0.7));
    for &(dx, dy, bead, tone) in &strands {
        let end = SkPoint::new(x + dx * len, y + dy * len);
        canvas.draw_line((x, y), end, &string);
        let bead_r = (radius * bead).max(1.4);
        let bx = end.x;
        let by = end.y + bead_r * 0.55;
        canvas.draw_circle((bx, by), bead_r, &solid(argb(tone, 0.96 * alpha)));
        canvas.draw_circle(
            (bx - bead_r * 0.28, by - bead_r * 0.30),
            bead_r * 0.32,
            &solid(argb(highlight, 0.65 * alpha)),
        );
        canvas.draw_circle(
            (bx, by),
            bead_r,
            &stroke(argb(ink, 0.55 * alpha), (0.8 * scale).max(0.6)),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Flecks
// ---------------------------------------------------------------------------------------------

fn hash01(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x51ED_270B;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

/// Loose snow and goldfoil flecks. Dark mode gets warm ivory with gold sparkles; the light card
/// gets bronze foil, a few pine-green specks and four-point glints.
#[allow(clippy::too_many_arguments)]
fn draw_flecks(
    canvas: &Canvas,
    w: f32,
    h: f32,
    scale: f32,
    is_light: bool,
    alpha: f32,
    time: f32,
    count: usize,
    preview: bool,
) {
    let drift_span = h + 24.0 * scale;
    let size_scale = if preview { 0.62 } else { 1.0 };
    for i in 0..count {
        let seed = (i as u32)
            .wrapping_mul(0x9E37_79B9)
            .wrapping_add(0x2545_F491);
        let r1 = hash01(seed);
        let r2 = hash01(seed.wrapping_add(101));
        let r3 = hash01(seed.wrapping_add(211));
        let r4 = hash01(seed.wrapping_add(307));
        let r5 = hash01(seed.wrapping_add(401));

        let base_y = if preview {
            r2 * h
        } else {
            let speed = 4.0 + 9.0 * r4;
            ((r2 * drift_span + time * speed).rem_euclid(drift_span)) - 12.0 * scale
        };
        let wobble = if preview {
            0.0
        } else {
            (time * 0.55 + r5 * std::f32::consts::TAU).sin() * 4.0 * scale
        };
        let x = r1 * w + wobble;
        let size = (0.85 + 2.0 * r3 * r3) * scale * size_scale;
        let twinkle = if preview {
            1.0
        } else {
            0.72 + 0.28 * (time * 1.15 + r5 * std::f32::consts::TAU).sin()
        };

        let (tone, base_alpha) = if is_light {
            if i % 4 == 0 {
                ((62, 104, 80), 0.55)
            } else if i % 3 == 0 {
                ((176, 122, 52), 0.62)
            } else {
                ((166, 116, 54), 0.50)
            }
        } else if i % 5 == 0 {
            ((244, 200, 122), 0.80)
        } else {
            ((255, 244, 220), 0.70)
        };
        let tone_alpha = base_alpha * alpha * twinkle * (0.45 + 0.55 * r5);
        let color = argb(tone, tone_alpha);
        if i % 9 == 3 {
            let arm = size * 2.6;
            let arm_paint = stroke(color, (0.9 * scale * size_scale).max(0.5));
            canvas.draw_line((x - arm, base_y), (x + arm, base_y), &arm_paint);
            canvas.draw_line((x, base_y - arm), (x, base_y + arm), &arm_paint);
            canvas.draw_circle((x, base_y), size * 0.7, &solid(color));
        } else {
            canvas.draw_circle((x, base_y), size, &solid(color));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Paint helpers
// ---------------------------------------------------------------------------------------------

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

#[cfg(test)]
mod tests {
    use super::*;
    use freya::engine::prelude::raster_n32_premul;

    const NOEL_DARK_PAGE: Rgb = (10, 20, 16);
    const NOEL_LIGHT_PAGE: Rgb = (245, 238, 225);

    /// Reads a surface back as packed RGBA. N32 surfaces are BGRA on Windows, so the readback
    /// asks Skia to convert into RGBA order explicitly.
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
        mode: NoelSceneMode,
    ) -> Vec<u8> {
        let mut surface =
            raster_n32_premul((w as i32, h as i32)).expect("skia surface for noel tests");
        let canvas = surface.canvas();
        canvas.clear(argb(page, 1.0));
        draw_noel_scene(canvas, w as f32, h as f32, is_light, page, time, mode);
        readback(&mut surface, w, h)
    }

    fn count_warm(pixels: &[u8], w: u32, h: u32, x0: u32, x1: u32) -> usize {
        let mut warm = 0;
        for y in 0..h {
            for x in x0..x1 {
                let i = ((y * w + x) * 4) as usize;
                let (r, g, b) = (pixels[i], pixels[i + 1], pixels[i + 2]);
                if r > 150 && r > g.saturating_add(20) && g > b {
                    warm += 1;
                }
            }
        }
        warm
    }

    #[test]
    fn hero_scene_paints_warm_lanterns_in_the_top_right_and_stays_quiet_on_the_left() {
        let (w, h) = (1200u32, 800u32);
        let dark = render(
            w,
            h,
            false,
            NOEL_DARK_PAGE,
            FROZEN_TIME,
            NoelSceneMode::Hero,
        );
        let right = count_warm(&dark, w, h, 840, w);
        assert!(
            right > 1500,
            "expected the gold and berry lanterns in the top-right, got {right} warm pixels"
        );
        // Decor sits away from the centre-left where the home card and labels live
        let left = count_warm(&dark, w, h, 0, 420);
        assert!(left < 120, "left side has too much warm decor: {left}");

        // The wash keeps the body of the page dark
        let mid = ((400 * w + 200) * 4) as usize;
        assert!(
            dark[mid] < 70 && dark[mid + 1] < 80,
            "dark page stayed too bright"
        );
    }

    #[test]
    fn light_card_keeps_a_parchment_page_with_inked_decor() {
        let (w, h) = (1200u32, 800u32);
        let light = render(
            w,
            h,
            true,
            NOEL_LIGHT_PAGE,
            FROZEN_TIME,
            NoelSceneMode::Hero,
        );
        let mid = ((500 * w + 150) * 4) as usize;
        assert!(
            light[mid] > 190 && light[mid + 1] > 180 && light[mid + 2] > 150,
            "light page should stay warm parchment: {:?}",
            &light[mid..mid + 4]
        );
        // Somewhere in the bough/lantern area there must be strongly saturated berry or pine ink
        let right = count_warm(&light, w, h, 780, w);
        assert!(
            right > 600,
            "light card is missing the lantern art: {right}"
        );
    }

    #[test]
    fn page_mode_steps_back_compared_to_hero() {
        let (w, h) = (1200u32, 800u32);
        let hero = render(
            w,
            h,
            false,
            NOEL_DARK_PAGE,
            FROZEN_TIME,
            NoelSceneMode::Hero,
        );
        let page = render(
            w,
            h,
            false,
            NOEL_DARK_PAGE,
            FROZEN_TIME,
            NoelSceneMode::Page,
        );
        let hero_warm = count_warm(&hero, w, h, 840, w);
        let page_warm = count_warm(&page, w, h, 840, w);
        assert!(
            page_warm < hero_warm,
            "page mode should be quieter than hero: hero={hero_warm} page={page_warm}"
        );
        assert!(page_warm > 400, "page mode should still show the lanterns");
    }

    #[test]
    fn preview_fills_its_own_base_page_and_draws_a_miniature() {
        let (w, h) = (280u32, 104u32);
        for (is_light, page) in [(false, NOEL_DARK_PAGE), (true, NOEL_LIGHT_PAGE)] {
            let mut surface = raster_n32_premul((w as i32, h as i32)).expect("skia surface");
            // Start from a transparent surface so only the scene's own base fill makes it opaque
            surface.canvas().clear(SkColor::TRANSPARENT);
            draw_noel_scene(
                surface.canvas(),
                w as f32,
                h as f32,
                is_light,
                page,
                FROZEN_TIME,
                NoelSceneMode::Preview,
            );
            let pixels = readback(&mut surface, w, h);
            assert!(
                pixels.chunks_exact(4).all(|px| px[3] == 255),
                "preview must paint its own opaque page"
            );
            let warm = count_warm(&pixels, w, h, 150, w);
            assert!(
                warm > 25,
                "preview should include the tiny lanterns: {warm}"
            );
        }
    }

    #[test]
    fn scene_is_deterministic_and_animates_over_time() {
        let (w, h) = (640u32, 420u32);
        let a = render(w, h, false, NOEL_DARK_PAGE, 2.0, NoelSceneMode::Hero);
        let b = render(w, h, false, NOEL_DARK_PAGE, 2.0, NoelSceneMode::Hero);
        assert_eq!(a, b, "same time must paint the same frame");
        let later = render(w, h, false, NOEL_DARK_PAGE, 9.0, NoelSceneMode::Hero);
        let changed = a
            .chunks_exact(4)
            .zip(later.chunks_exact(4))
            .filter(|(x, y)| x != y)
            .count();
        assert!(
            changed > 150,
            "sway and snow should move between frames: {changed}"
        );
    }

    /// Writes full-size preview sheets when `NOEL_PREVIEW_OUT` points at a folder
    #[test]
    fn noel_preview_sheets_export_when_requested() {
        let Ok(dir) = std::env::var("NOEL_PREVIEW_OUT") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("create preview folder");
        let sheets: [(&str, u32, u32, bool, Rgb, NoelSceneMode); 6] = [
            (
                "hero-dark",
                1200,
                800,
                false,
                NOEL_DARK_PAGE,
                NoelSceneMode::Hero,
            ),
            (
                "hero-light",
                1200,
                800,
                true,
                NOEL_LIGHT_PAGE,
                NoelSceneMode::Hero,
            ),
            (
                "page-dark",
                1200,
                800,
                false,
                NOEL_DARK_PAGE,
                NoelSceneMode::Page,
            ),
            (
                "page-light",
                1200,
                800,
                true,
                NOEL_LIGHT_PAGE,
                NoelSceneMode::Page,
            ),
            (
                "preview-dark",
                280,
                104,
                false,
                NOEL_DARK_PAGE,
                NoelSceneMode::Preview,
            ),
            (
                "preview-light",
                280,
                104,
                true,
                NOEL_LIGHT_PAGE,
                NoelSceneMode::Preview,
            ),
        ];
        for (name, w, h, is_light, page, mode) in sheets {
            let pixels = render(w, h, is_light, page, FROZEN_TIME, mode);
            let image = image::RgbaImage::from_raw(w, h, pixels).expect("rgba buffer");
            image
                .save(dir.join(format!("noel-{name}.png")))
                .expect("save noel preview");
        }
    }
}
