use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use freya::engine::prelude::{Paint, SkColor};
use freya::prelude::*;
use skia_safe::canvas::PointMode;
use skia_safe::paint::Cap as PaintCap;
use skia_safe::{Canvas, Point as SkPoint};

use crate::theme::{self, colors, text_size};

const DEFAULT_STAR_COUNT: usize = 10_000;
const DEFAULT_WAVE_FREQUENCY: f32 = 15.0;
const DEFAULT_ESCAPE_WIDTH: f32 = 400.0;
const DEFAULT_VOID_WIDTH: f32 = 80.0;
const DEFAULT_STAR_COLOR: (u8, u8, u8) = (234, 179, 8);
const DEFAULT_MAX_OPACITY: f32 = 200.0;
const DEFAULT_ROTATION_SPEED: f32 = 0.0002;
const DEFAULT_WAVE_SPEED: f32 = 0.005;
const ALPHA_BUCKETS: usize = 8;
const PARALLAX_DRIFT_PX: f32 = 14.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct StarParticle {
    pub orbital_norm: f32,
    pub base_angle: f32,
    pub r_speed: f32,
    pub wave_speed1: f32,
    pub wave_speed2: f32,
    pub base_alpha: f32,
    pub twinkle_phase: f32,
    pub twinkle_speed: f32,
    pub hero: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StarfieldParams {
    pub wave_frequency: f32,
    pub star_escape_width: f32,
    pub star_color: (u8, u8, u8),
    pub light_mode: bool,
}

struct Rng64(u64);

impl Rng64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

pub(crate) fn build_stars(
    count: usize,
    star_escape_width: f32,
    void_width: f32,
    max_opacity: f32,
    rotation_speed: f32,
    wave_speed: f32,
) -> Vec<StarParticle> {
    let mut rng = Rng64(0x4D4F_4455_4C41_3230); // "MODULA20"
    let escape = star_escape_width.max(1.0);
    let min_void = void_width.max(1.0);
    let mut stars = Vec::with_capacity(count);

    for i in 0..count {
        let r1 = rng.f32() * (escape * 0.5) + 1.0;
        let r2 = rng.f32() * (escape * 0.5) + escape;
        let raw_orbital = (r1 + r2) * 0.5;
        // Keep ~10% ambient outer halo stars so wider desktop panes feel seamless,
        // while keeping the dense primary vortex faithfully matching demo.tsx.
        let orbital = if i % 10 == 0 {
            (escape * (0.95 + rng.f32() * 0.55)).max(min_void)
        } else {
            raw_orbital.max(min_void)
        };
        let orbital_norm = orbital / escape;
        let falloff = (1.0 - (orbital / escape).min(0.92)).max(0.05);
        let base_alpha = (falloff * max_opacity).clamp(12.0, 225.0);
        let base_angle = rng.f32() * std::f32::consts::TAU;
        let r_speed = rng.f32() * rotation_speed + base_alpha / 20_000.0;
        let wave_speed1 = rng.f32() * wave_speed;
        let wave_speed2 = rng.f32() * wave_speed;
        let twinkle_phase = rng.f32() * std::f32::consts::TAU;
        let twinkle_speed = 0.025 + rng.f32() * 0.055;
        let hero = i % 18 == 0;

        stars.push(StarParticle {
            orbital_norm,
            base_angle,
            r_speed,
            wave_speed1,
            wave_speed2,
            base_alpha,
            twinkle_phase,
            twinkle_speed,
            hero,
        });
    }

    stars
}

pub(crate) fn draw_starfield_frame(
    canvas: &Canvas,
    w: f32,
    h: f32,
    stars: &[StarParticle],
    buckets: &mut [Vec<SkPoint>; ALPHA_BUCKETS],
    hero_pts: &mut Vec<SkPoint>,
    params: StarfieldParams,
    backdrop: Color,
    time_ticks: f32,
    focal_offset: (f32, f32),
    parallax_offset: (f32, f32),
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let mut bg_paint = Paint::default();
    bg_paint.set_color(SkColor::from(backdrop));
    canvas.draw_rect(skia_safe::Rect::from_wh(w, h), &bg_paint);

    for bucket in buckets.iter_mut() {
        bucket.clear();
    }
    hero_pts.clear();

    let min_dim = w.min(h);
    let scale = (min_dim / 800.0).clamp(0.16, 1.5);
    let cx = w * focal_offset.0 + parallax_offset.0;
    let cy = h * focal_offset.1 + parallax_offset.1;
    let effective_escape = params.star_escape_width * scale;
    let wave_freq = params.wave_frequency * scale;

    // Gentle progressive bloom in the first ~0.9s (matching starfield.tsx spawn curve).
    let spawn_frac = (time_ticks / 90.0).clamp(0.28, 1.0);
    let active_count = ((stars.len() as f32) * spawn_frac).round() as usize;

    for star in stars.iter().take(active_count.min(stars.len())) {
        let theta = star.base_angle + star.r_speed * time_ticks;
        let (sin_t, cos_t) = theta.sin_cos();
        let w1 = (time_ticks * star.wave_speed1).sin() * wave_freq;
        let w2 = (time_ticks * star.wave_speed2).sin() * wave_freq;
        let radius = star.orbital_norm * effective_escape;

        let x = cx + radius * sin_t + w2;
        let y = cy + radius * cos_t + w1;
        if x < -4.0 || x > w + 4.0 || y < -4.0 || y > h + 4.0 {
            continue;
        }

        let twinkle = ((star.twinkle_phase + time_ticks * star.twinkle_speed).sin() * 0.5) + 0.5;
        let alpha = (star.base_alpha + twinkle * 72.0).clamp(16.0, 245.0);
        let bucket_idx = ((alpha / 255.0) * (ALPHA_BUCKETS as f32 - 0.01)) as usize;
        let bucket_idx = bucket_idx.min(ALPHA_BUCKETS - 1);

        let pt = SkPoint::new(x, y);
        if star.hero && bucket_idx >= ALPHA_BUCKETS - 3 {
            hero_pts.push(pt);
        } else {
            buckets[bucket_idx].push(pt);
        }
    }

    let (r, g, b) = if params.light_mode && params.star_color == DEFAULT_STAR_COLOR {
        (178, 118, 6)
    } else {
        params.star_color
    };

    let mut point_paint = Paint::default();
    point_paint.set_anti_alias(true);
    point_paint.set_stroke_cap(PaintCap::Round);
    let base_stroke = (1.35 * scale.sqrt()).clamp(0.85, 1.85);
    point_paint.set_stroke_width(base_stroke);

    for (idx, pts) in buckets.iter().enumerate() {
        if pts.is_empty() {
            continue;
        }
        let bucket_alpha = (((idx as f32 + 0.7) / ALPHA_BUCKETS as f32) * 235.0).round() as u8;
        point_paint.set_color(SkColor::from_argb(bucket_alpha, r, g, b));
        canvas.draw_points(PointMode::Points, pts, &point_paint);
    }

    if !hero_pts.is_empty() {
        point_paint.set_stroke_width((base_stroke * 1.48).clamp(1.1, 2.5));
        point_paint.set_color(SkColor::from_argb(242, r, g, b));
        canvas.draw_points(PointMode::Points, hero_pts, &point_paint);
    }
}

#[derive(PartialEq)]
pub struct StarfieldBackground {
    width: Size,
    height: Size,
    star_count: usize,
    wave_frequency: f32,
    star_escape_width: f32,
    void_width: f32,
    star_color: (u8, u8, u8),
    max_opacity: f32,
    rotation_speed: f32,
    wave_speed: f32,
    center_text: Option<String>,
    center_font_size: f32,
    center_alpha: u8,
    focal_offset: (f32, f32),
    animated: bool,
    parallax: bool,
    backdrop: Option<Color>,
    frozen_ticks: Option<f32>,
}

impl Default for StarfieldBackground {
    fn default() -> Self {
        Self::new()
    }
}

impl StarfieldBackground {
    pub fn new() -> Self {
        Self {
            width: Size::fill(),
            height: Size::fill(),
            star_count: DEFAULT_STAR_COUNT,
            wave_frequency: DEFAULT_WAVE_FREQUENCY,
            star_escape_width: DEFAULT_ESCAPE_WIDTH,
            void_width: DEFAULT_VOID_WIDTH,
            star_color: DEFAULT_STAR_COLOR,
            max_opacity: DEFAULT_MAX_OPACITY,
            rotation_speed: DEFAULT_ROTATION_SPEED,
            wave_speed: DEFAULT_WAVE_SPEED,
            center_text: Some("Modula".to_string()),
            center_font_size: 56.0,
            center_alpha: 228,
            focal_offset: (0.5, 0.5),
            animated: true,
            parallax: false,
            backdrop: None,
            frozen_ticks: None,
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

    pub fn star_count(mut self, count: usize) -> Self {
        self.star_count = count;
        self
    }

    pub fn center_text(mut self, text: impl Into<Option<String>>) -> Self {
        self.center_text = text.into();
        self
    }

    pub fn center_font_size(mut self, size: f32) -> Self {
        self.center_font_size = size;
        self
    }

    pub fn center_alpha(mut self, alpha: u8) -> Self {
        self.center_alpha = alpha;
        self
    }

    pub fn focal_offset(mut self, focal: (f32, f32)) -> Self {
        self.focal_offset = (focal.0.clamp(0.1, 0.9), focal.1.clamp(0.1, 0.9));
        self
    }

    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    pub fn parallax(mut self, parallax: bool) -> Self {
        self.parallax = parallax;
        self
    }

    #[allow(dead_code)]
    pub fn backdrop(mut self, color: Color) -> Self {
        self.backdrop = Some(color);
        self
    }

    pub fn frozen_ticks(mut self, ticks: f32) -> Self {
        self.frozen_ticks = Some(ticks);
        self.animated = false;
        self
    }
}

impl Component for StarfieldBackground {
    fn render(&self) -> impl IntoElement {
        let star_count = self.star_count;
        let escape = self.star_escape_width;
        let void_w = self.void_width;
        let max_opacity = self.max_opacity;
        let rot_speed = self.rotation_speed;
        let wave_speed = self.wave_speed;

        let stars = use_hook(move || {
            Rc::new(build_stars(
                star_count,
                escape,
                void_w,
                max_opacity,
                rot_speed,
                wave_speed,
            ))
        });

        let draw_scratch = use_hook(|| {
            let buckets: [Vec<SkPoint>; ALPHA_BUCKETS] = std::array::from_fn(|_| Vec::new());
            Rc::new(RefCell::new((buckets, Vec::<SkPoint>::new())))
        });

        let start = use_hook(Instant::now);
        let animate_flag = use_hook(|| Rc::new(Cell::new(self.animated)));
        let frozen_ticks = use_hook(|| Rc::new(Cell::new(self.frozen_ticks.unwrap_or(140.0))));

        animate_flag.set(self.animated);
        if let Some(fixed) = self.frozen_ticks {
            frozen_ticks.set(fixed);
        }

        let mut anim_task = use_state(|| None::<OwnedTaskHandle>);
        use_side_effect_with_deps(&self.animated, move |&run| {
            if run {
                let handle = spawn(async move {
                    let window = Platform::get().current_window();
                    loop {
                        window.request_redraw();
                        tokio::time::sleep(Duration::from_millis(24)).await;
                    }
                });
                anim_task.set(Some(handle.owned()));
            } else {
                anim_task.set(None);
            }
        });

        let parallax_target = use_hook(|| Rc::new(Cell::new((0.0_f32, 0.0_f32))));
        let parallax_current = use_hook(|| Rc::new(Cell::new((0.0_f32, 0.0_f32))));
        let use_parallax = self.animated && self.parallax;

        let backdrop = self.backdrop.unwrap_or_else(colors::page);
        let light_mode = colors::is_light();
        let params = StarfieldParams {
            wave_frequency: self.wave_frequency,
            star_escape_width: self.star_escape_width,
            star_color: self.star_color,
            light_mode,
        };
        let focal_offset = self.focal_offset;
        let fixed_ticks = self.frozen_ticks;

        let render_cb = {
            let stars = stars.clone();
            let draw_scratch = draw_scratch.clone();
            let animate_flag = animate_flag.clone();
            let frozen_ticks = frozen_ticks.clone();
            let parallax_target = parallax_target.clone();
            let parallax_current = parallax_current.clone();

            RenderCallback::new(move |ctx: &mut FillRenderContext| {
                let RenderTarget::Background { canvas, .. } = &ctx.target else {
                    return;
                };
                let ticks = if let Some(fixed) = fixed_ticks {
                    fixed
                } else if animate_flag.get() {
                    let t = start.elapsed().as_secs_f32() * 100.0 + 12.0;
                    frozen_ticks.set(t);
                    t
                } else {
                    frozen_ticks.get()
                };

                let px_off = if use_parallax {
                    let (tx, ty) = parallax_target.get();
                    let (cx, cy) = parallax_current.get();
                    let nx = cx + (tx - cx) * 0.12;
                    let ny = cy + (ty - cy) * 0.12;
                    parallax_current.set((nx, ny));
                    (nx * PARALLAX_DRIFT_PX, ny * PARALLAX_DRIFT_PX)
                } else {
                    (0.0, 0.0)
                };

                let mut scratch = draw_scratch.borrow_mut();
                let (ref mut buckets, ref mut hero_pts) = *scratch;
                draw_starfield_frame(
                    canvas,
                    ctx.size.width,
                    ctx.size.height,
                    &stars,
                    buckets,
                    hero_pts,
                    params,
                    backdrop,
                    ticks,
                    focal_offset,
                    px_off,
                );
            })
        };

        let center_overlay = self
            .center_text
            .clone()
            .filter(|txt| !txt.is_empty())
            .map(|txt| {
                let fg = if light_mode {
                    Color::from_argb(self.center_alpha, 14, 21, 18)
                } else {
                    Color::from_argb(self.center_alpha, 245, 246, 250)
                };
                let wordmark = label()
                    .text(txt)
                    .font_family(theme::font())
                    .font_size(text_size(self.center_font_size))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .letter_spacing(-1.4)
                    .color(fg);

                anchored_focal_box(focal_offset, wordmark)
            });

        let pointer_target = parallax_target;

        rect()
            .width(self.width.clone())
            .height(self.height.clone())
            .overflow(Overflow::Clip)
            .interactive(false)
            .maybe(use_parallax, move |el| {
                let ptr = pointer_target.clone();
                el.on_capture_global_pointer_move(move |e: Event<PointerEventData>| {
                    let size = *Platform::get().current_window().root_size.peek();
                    if size.width > 0.0 && size.height > 0.0 {
                        let loc = e.global_location();
                        ptr.set((
                            ((loc.x as f32 / size.width) * 2.0 - 1.0).clamp(-1.0, 1.0),
                            ((loc.y as f32 / size.height) * 2.0 - 1.0).clamp(-1.0, 1.0),
                        ));
                    }
                })
            })
            .background(render_cb)
            .maybe_child(center_overlay)
    }
}

/// Centers an element cleanly around `(fx, fy)` inside a full-size non-interactive overlay.
fn anchored_focal_box(focal_offset: (f32, f32), child: impl IntoElement) -> Element {
    let (fx, fy) = focal_offset;

    let vertically_centered = if (fy - 0.5).abs() < 0.01 {
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(child)
            .into_element()
    } else if fy < 0.5 {
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::percent(fy * 200.0))
                    .center()
                    .child(child),
            )
            .into_element()
    } else {
        let top_gap = (2.0 * fy - 1.0) * 100.0;
        let box_h = (2.0 * (1.0 - fy)) * 100.0;
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .child(rect().width(Size::fill()).height(Size::percent(top_gap)))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::percent(box_h))
                    .center()
                    .child(child),
            )
            .into_element()
    };

    if (fx - 0.5).abs() < 0.01 {
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .width(Size::fill())
            .height(Size::fill())
            .interactive(false)
            .child(vertically_centered)
            .into_element()
    } else if fx < 0.5 {
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .interactive(false)
            .child(
                rect()
                    .width(Size::percent(fx * 200.0))
                    .height(Size::fill())
                    .child(vertically_centered),
            )
            .into_element()
    } else {
        let left_gap = (2.0 * fx - 1.0) * 100.0;
        let box_w = (2.0 * (1.0 - fx)) * 100.0;
        rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .interactive(false)
            .child(rect().width(Size::percent(left_gap)).height(Size::fill()))
            .child(
                rect()
                    .width(Size::percent(box_w))
                    .height(Size::fill())
                    .child(vertically_centered),
            )
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya::engine::prelude::raster_n32_premul;

    #[test]
    fn starfield_leaves_central_void_and_renders_distinct_golden_stars() {
        let stars = build_stars(
            DEFAULT_STAR_COUNT,
            DEFAULT_ESCAPE_WIDTH,
            DEFAULT_VOID_WIDTH,
            DEFAULT_MAX_OPACITY,
            DEFAULT_ROTATION_SPEED,
            DEFAULT_WAVE_SPEED,
        );
        assert_eq!(stars.len(), DEFAULT_STAR_COUNT);
        let min_norm = DEFAULT_VOID_WIDTH / DEFAULT_ESCAPE_WIDTH;
        assert!(stars.iter().all(|s| s.orbital_norm >= min_norm));

        let mut surface = raster_n32_premul((400, 400)).expect("skia surface");
        let mut buckets: [Vec<SkPoint>; ALPHA_BUCKETS] = std::array::from_fn(|_| Vec::new());
        let mut hero = Vec::new();
        let params = StarfieldParams {
            wave_frequency: DEFAULT_WAVE_FREQUENCY,
            star_escape_width: DEFAULT_ESCAPE_WIDTH,
            star_color: DEFAULT_STAR_COLOR,
            light_mode: false,
        };
        draw_starfield_frame(
            surface.canvas(),
            400.0,
            400.0,
            &stars,
            &mut buckets,
            &mut hero,
            params,
            Color::from_rgb(8, 9, 12),
            160.0,
            (0.5, 0.5),
            (0.0, 0.0),
        );

        let image = surface.image_snapshot();
        let info = image.image_info();
        let mut pixels = vec![0u8; 400 * 400 * 4];
        assert!(image.read_pixels(
            &info,
            &mut pixels,
            400 * 4,
            skia_safe::IPoint::new(0, 0),
            skia_safe::image::CachingHint::Disallow,
        ));

        let non_bg = pixels
            .chunks_exact(4)
            .filter(|px| px[0] != 8 || px[1] != 9 || px[2] != 12)
            .count();
        assert!(non_bg > 250, "expected rendered starfield pixels, got {non_bg}");
    }
}
