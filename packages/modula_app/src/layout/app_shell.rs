use freya::prelude::*;
use freya::query::QueryStateData;
use freya::router::*;
use std::time::{Duration, Instant};

use crate::Route;
use crate::components::Button;
use crate::components::{
    ART_PREVIEW_EDGE, AppNavbar, CodeBlock, CrashDialog, DynamicArt, FileDropOverlay, Icon,
    IconType, LeftDock, NewYearAmbience, NoelAmbience, OverlayPopup, QuickActionModal,
    StarfieldBackground,
    accept_drop, copy_button, use_provide_create_instance_modal, use_provide_home_stack,
    use_provide_quick_action,
};
use crate::i18n::t;
use crate::layout::AnimatedAppOutlet;
use crate::motion::use_animations_enabled;
use crate::use_settings_snapshot;
use crate::view::app::CreateInstanceModal;
use modula_core::clusters::Cluster;
use modula_core::images::BACKGROUND_IMAGE_EDGE;
use modula_core::settings::LauncherBackground;
use modula_db::models::ClusterId;

use crate::components::upload_mclogs::use_mclogs_feedback;
use crate::hooks::{
    ActiveClusterState, BROWSER_COMPAT_DEFAULT, BrowserCompatState, BrowserStateStore,
    BrowserTypeState, DataPackWorldState, use_clusters, use_game_snapshot, use_launcher,
    use_provide_active_cluster,
    use_provide_browser_compat, use_provide_browser_state, use_provide_browser_type,
    use_provide_datapack_world, use_splash, use_upload_log,
};
use crate::theme::{self, colors, rounded, text_size};
use crate::utils::home_cluster;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(PartialEq)]
pub struct AppShell;

impl Component for AppShell {
    fn render(&self) -> impl IntoElement {
        let active_cluster = use_state(|| None::<ClusterId>);
        use_provide_active_cluster(ActiveClusterState(active_cluster));
        use_provide_home_stack();

        let browser_compat = use_state(|| BROWSER_COMPAT_DEFAULT);
        use_provide_browser_compat(BrowserCompatState(browser_compat));

        let browser_state = use_state(HashMap::new);
        use_provide_browser_state(BrowserStateStore(browser_state));

        let browser_type = use_state(|| "mod".to_string());
        use_provide_browser_type(BrowserTypeState(browser_type));

        let datapack_world = use_state(HashMap::new);
        use_provide_datapack_world(DataPackWorldState(datapack_world));

        let quick_action_open = use_state(|| false);
        use_provide_quick_action(quick_action_open);

        let mut create_modal_open = use_state(|| false);
        use_provide_create_instance_modal(create_modal_open);

        use_mclogs_feedback(use_upload_log());

        // `FileDrop` bubbles so anything a drop zone doesn't `stop_propagation()` lands here
        let mut drop_hovering = use_state(|| false);
        let drop_pending = use_state(Vec::<PathBuf>::new);
        let dropped_modpacks = use_state(Vec::<PathBuf>::new);

        let game = use_game_snapshot();

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .color(colors::fg_primary())
            .overflow(Overflow::Clip)
            .on_global_file_hover(move |_| drop_hovering.set(true))
            .on_global_file_hover_cancelled(move |_| drop_hovering.set(false))
            .on_file_drop(move |e: Event<FileEventData>| {
                drop_hovering.set(false);
                accept_drop(&e.file_paths, drop_pending, dropped_modpacks);
            })
            .child(AppHomeBackground)
            .child(AppNavbar)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::flex(1.))
                    .content(Content::Flex)
                    .child(LeftDock)
                    .child(
                        rect()
                            .width(Size::flex(1.))
                            .height(Size::fill())
                            .overflow(Overflow::Clip)
                            .child(AnimatedRouter::<Route>::new(AnimatedAppOutlet)),
                    ),
            )
            .child(QuickActionModal)
            .maybe_child(
                (*create_modal_open.read())
                    .then(|| CreateInstanceModal::new(move |()| create_modal_open.set(false)).into_element()),
            )
            .child(FileDropOverlay {
                hovering: drop_hovering,
                pending: drop_pending,
                modpacks: dropped_modpacks,
            })
            .maybe_child(
                game.error
                    .clone()
                    .map(|message| LaunchErrorDialog { message }.into_element()),
            )
            .maybe_child(
                game.current_crash()
                    .filter(|_| game.error.is_none())
                    .map(|crash| CrashDialog { crash }.into_element()),
            )
    }
}

pub fn hides_overlay(route: &Route) -> bool {
    matches!(route, Route::Home {} | Route::ClusterOverview { .. })
}

#[derive(PartialEq)]
struct LaunchErrorDialog {
    message: String,
}

impl Component for LaunchErrorDialog {
    fn render(&self) -> impl IntoElement {
        let dispatch = crate::hooks::use_dispatch();
        let close = dispatch.clone();
        let outside_close = dispatch.clone();
        let copy_dispatch = dispatch.clone();
        OverlayPopup::new()
            .on_close(move |_| close.dismiss_game_error())
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .on_press(move |_| outside_close.dismiss_game_error())
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(560.))
                            .background(colors::page_elevated())
                            .corner_radius(rounded(16.))
                            .padding(Gaps::new_all(24.))
                            .spacing(16.)
                            .border(crate::ui::border_all_color(1., colors::component_border()))
                            .on_press(|e: Event<PressEventData>| e.stop_propagation())
                            .child(
                                rect()
                                    .horizontal()
                                    .cross_align(Alignment::Center)
                                    .spacing(10.)
                                    .child(
                                        Icon::new(IconType::AlertTriangle)
                                            .size(20.)
                                            .color(colors::danger()),
                                    )
                                    .child(
                                        label()
                                            .text(t("modula.layout.game_error.title"))
                                            .font_size(text_size(18.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .color(colors::fg_primary()),
                                    ),
                            )
                            .child(
                                label()
                                    .text(t("modula.layout.game_error.description"))
                                    .font_size(text_size(13.))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                CodeBlock::new(self.message.clone())
                                    .background(colors::page())
                                    .height(260.),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .main_align(Alignment::End)
                                    .spacing(10.)
                                    .child(copy_button(
                                        self.message.clone(),
                                        t("modula.layout.game_error.copied"),
                                        copy_dispatch,
                                    ))
                                    .child(
                                        Button::new()
                                            .primary()
                                            .on_press(move |_| dispatch.dismiss_game_error())
                                            .text(t("modula.common.close")),
                                    ),
                            ),
                    ),
            )
    }
}

pub(crate) fn appshell_overlay(alpha: f32) -> Rect {
    let alpha = alpha.clamp(0., 1.);
    let scale = |a: u8| (f32::from(a) * alpha).round() as u8;
    let tint = if colors::is_light() { 225 } else { 112 };

    rect()
        .width(Size::fill())
        .height(Size::fill())
        .position(Position::new_absolute().top(0.).left(0.))
        .interactive(false)
        .layer(Layer::Relative(2))
        .background(colors::page().with_a(scale(tint)))
}

pub const HOME_BACKGROUND_ASSET: &str = "backgrounds/CavesAndCliffs.jpg";

fn home_art(cluster: Option<&Cluster>) -> DynamicArt {
    cluster
        .map_or_else(DynamicArt::fallback, DynamicArt::for_cluster)
        .max_edge(BACKGROUND_IMAGE_EDGE)
        .preview_edge(ART_PREVIEW_EDGE)
}

/// Warms the home art at the root so its three async hops overlap startup behind the
/// splash left to Home the fallback lingers on screen after the curtain lifts
#[derive(PartialEq, Clone, Copy)]
pub struct HomeArtPrefetch;

impl Component for HomeArtPrefetch {
    fn render(&self) -> impl IntoElement {
        // Before the launcher is ready every query errors and a settled error is not
        // retried until a new subscriber mounts
        if !use_launcher().ready {
            return rect().into_element();
        }
        HomeArtWarm.into_element()
    }
}

#[derive(PartialEq, Clone, Copy)]
struct HomeArtWarm;

impl Component for HomeArtWarm {
    fn render(&self) -> impl IntoElement {
        let clusters_query = use_clusters();
        let art = {
            let reader = clusters_query.read();
            let state = reader.state();
            // No active cluster this early so this picks the same one `AppHomeBackground` will
            let clusters = state.ok().map_or(&[][..], Vec::as_slice);
            home_art(home_cluster(clusters, None))
        };
        let _ = art.use_bytes();

        rect().into_element()
    }
}

#[derive(PartialEq, Clone, Copy)]
pub struct AppHomeBackground;

impl Component for AppHomeBackground {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings_snapshot().settings;
        let dynamic_bg = settings.dynamic_background_enabled;
        let background = settings.launcher_background;
        let animations = use_animations_enabled();
        let moving = settings.launcher_background_moving && animations;
        let hero_view = hides_overlay(&use_route::<Route>());
        let clusters_query = use_clusters();
        let launcher = use_launcher();
        let splash = use_splash();

        // Release the splash curtain once initial cluster data finishes loading
        let clusters_settled = matches!(
            &*clusters_query.read().state(),
            QueryStateData::Settled { .. }
        );
        let home_ready = clusters_settled && !launcher.fetching;
        use_side_effect_with_deps(&home_ready, move |&ready| {
            if ready {
                let mut flag = splash.home_ready;
                if !*flag.peek() {
                    flag.set(true);
                }
            }
        });

        let shader_fills = use_hook(|| {
            let start = Instant::now();

            let god_rays_static = freya::engine::prelude::RuntimeEffect::make_for_shader(
                GOD_RAYS_SHADER,
                None,
            )
            .ok()
            .map(|effect| {
                super::backgrounds::cached_shader_fill(move |w, h| {
                    make_god_rays_shader(&effect, w, h, 1.8)
                })
            });

            let god_rays_live = freya::engine::prelude::RuntimeEffect::make_for_shader(
                GOD_RAYS_SHADER,
                None,
            )
            .ok()
            .map(|effect| {
                ShaderFill::new(GOD_RAYS_SHADER, effect, move |effect, bounds| {
                    let t = start.elapsed().as_secs_f32() * 0.575;
                    make_god_rays_shader(effect, bounds.width(), bounds.height(), t)
                })
            });

            let make_pair = |source: &'static str, sample_time: f32| {
                let cached = freya::engine::prelude::RuntimeEffect::make_for_shader(source, None)
                    .ok()
                    .map(|effect| {
                        super::backgrounds::cached_shader_fill(move |w, h| {
                            super::backgrounds::make_time_res_shader(&effect, w, h, sample_time)
                        })
                    });
                let live = freya::engine::prelude::RuntimeEffect::make_for_shader(source, None)
                    .ok()
                    .map(|effect| {
                        ShaderFill::new(source, effect, move |effect, bounds| {
                            let t = start.elapsed().as_secs_f32();
                            super::backgrounds::make_time_res_shader(
                                effect,
                                bounds.width(),
                                bounds.height(),
                                t,
                            )
                        })
                    });
                (cached, live)
            };

            let starship = make_pair(super::backgrounds::STARSHIP_SHADER, 2.2);
            let earth_blaze = make_pair(super::backgrounds::EARTH_BLAZE_SHADER, 1.0);
            (
                (god_rays_static, god_rays_live),
                starship,
                earth_blaze,
            )
        });

        // While a painted seasonal theme (Modula Noel, Modula New Year) is on, its scene is the
        // whole backdrop. It replaces the shader/starfield rather than sitting over them: Freya
        // paints same-depth siblings in unordered layer slots, so an opaque shader sibling
        // could otherwise cover the scene
        let active_theme = colors::active_theme();
        let noel = dynamic_bg && theme::is_noel(&active_theme.id);
        let newyear = dynamic_bg && theme::is_newyear(&active_theme.id);
        let painted = noel || newyear;
        let use_starfield = dynamic_bg && !painted && background == LauncherBackground::Starfield;
        let use_god_rays = dynamic_bg && !painted && background == LauncherBackground::GodRays;
        let active_shader_live = if !dynamic_bg || !moving || painted {
            None
        } else {
            match background {
                LauncherBackground::GodRays => shader_fills.0.1.clone(),
                LauncherBackground::Starship => shader_fills.1.1.clone(),
                LauncherBackground::EarthBlaze => shader_fills.2.1.clone(),
                LauncherBackground::Starfield => None,
            }
        };
        let active_shader_static = if !dynamic_bg || moving || painted {
            None
        } else {
            match background {
                LauncherBackground::GodRays => shader_fills.0.0.clone(),
                LauncherBackground::Starship => shader_fills.1.0.clone(),
                LauncherBackground::EarthBlaze => shader_fills.2.0.clone(),
                LauncherBackground::Starfield => None,
            }
        };

        let animate_shader_loop = active_shader_live.is_some();
        let mut anim_task = use_state(|| None::<OwnedTaskHandle>);
        use_side_effect_with_deps(&animate_shader_loop, move |&run| {
            if run {
                let handle = spawn(async move {
                    let window = Platform::get().current_window();
                    loop {
                        window.request_redraw();
                        tokio::time::sleep(Duration::from_millis(33)).await;
                    }
                });
                anim_task.set(Some(handle.owned()));
            } else {
                anim_task.set(None);
            }
        });

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .position(Position::new_absolute().top(0.).left(0.))
            .background(colors::page())
            .interactive(false)
            .maybe_child(active_shader_live.map(|fill| {
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .background(fill)
                    .into_element()
            }))
            .maybe_child(active_shader_static.map(|fill| {
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .background(fill)
                    .into_element()
            }))
            .maybe_child(use_starfield.then(|| {
                let mut field = StarfieldBackground::new()
                    .width(Size::fill())
                    .height(Size::fill())
                    .center_text("Modula".to_string())
                    .center_font_size(58.0)
                    .center_alpha(if hero_view { 215 } else { 135 })
                    .animated(moving)
                    .parallax(moving);
                if !moving {
                    field = field.frozen_ticks(160.0);
                }
                field.into_element()
            }))
            .maybe_child(use_god_rays.then(|| {
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .position(Position::new_absolute().top(0.).left(0.))
                    .background(if colors::is_light() {
                        colors::page().with_a(210)
                    } else {
                        Color::from_argb(56, 6, 8, 11)
                    })
                    .into_element()
            }))
            .maybe_child(noel.then(|| {
                NoelAmbience {
                    animated: moving,
                    hero: hero_view,
                }
                .into_element()
            }))
            .maybe_child(newyear.then(|| {
                NewYearAmbience {
                    animated: moving,
                    hero: hero_view,
                }
                .into_element()
            }))
    }
}

pub(crate) const GOD_RAYS_SHADER: &str = r#"
uniform float4 u_scene;
uniform float4 u_shape;
uniform float4 u_surface;
uniform float4 u_finish;
uniform float4 u_transform;
uniform float4 u_space;
uniform float4 u_c0;
uniform float4 u_c1;
uniform float4 u_c2;
uniform float4 u_c3;

float hash21(float2 p) {
    p = fract(p * float2(234.34, 435.345));
    p += dot(p, p + 34.23);
    return fract(p.x * p.y);
}

float grainHash(float2 p) {
    float3 p3 = fract(float3(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float noise(float2 p) {
    float2 i = floor(p);
    float2 f = fract(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + float2(1.0, 0.0)), u.x),
        mix(hash21(i + float2(0.0, 1.0)), hash21(i + float2(1.0, 1.0)), u.x),
        u.y
    );
}

float fbm(float2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 5; i++) {
        v += a * noise(p);
        p = p * 2.03 + float2(17.0, 9.2);
        a *= 0.5;
    }
    return v;
}

float3 palette(float x) {
    float n = max(u_scene.w - 1.0, 1.0);
    float f = clamp(x, 0.0, 1.0) * n;
    float3 col = u_c0.rgb;
    col = mix(col, u_c1.rgb, smoothstep(0.0, 1.0, clamp(f, 0.0, 1.0)));
    col = mix(col, u_c2.rgb, smoothstep(0.0, 1.0, clamp(f - 1.0, 0.0, 1.0)));
    col = mix(col, u_c3.rgb, smoothstep(0.0, 1.0, clamp(f - 2.0, 0.0, 1.0)));
    return col;
}

float3 hueRotate(float3 col, float a) {
    float3x3 toYIQ = float3x3(
        0.299, 0.596, 0.211,
        0.587, -0.274, -0.523,
        0.114, -0.322, 0.312
    );
    float3x3 toRGB = float3x3(
        1.0, 1.0, 1.0,
        0.956, -0.272, -1.106,
        0.621, -0.647, 1.703
    );
    float3 yiq = toYIQ * col;
    float ca = cos(a);
    float sa = sin(a);
    yiq = float3(yiq.x, yiq.y * ca - yiq.z * sa, yiq.y * sa + yiq.z * ca);
    return toRGB * yiq;
}

float3 shade(float2 p, float t) {
    float2 origin = float2(0.0, -0.58);
    float2 q = p - origin;
    float angle = atan(q.y, q.x);
    float radius = length(q);
    float intensity = u_shape.y;
    float paramA = u_shape.z;
    float seed = u_transform.x;
    float density = 5.0 + intensity * 18.0;
    float n = fbm(float2(angle * density * 0.16 + seed, radius * 1.7 - t * 0.08));
    float baseWave = max(0.0001, sin(angle * density + n * 5.0 + t * 0.16));
    float rays = pow(baseWave, 5.0);
    rays *= exp(-radius * 1.15) * (1.0 - smoothstep(0.05, 1.1, radius));
    float bloom = exp(-radius * (9.0 - paramA * 6.0));
    float v = clamp(rays * (0.8 + intensity) + bloom * (0.25 + paramA), 0.0, 1.0);
    return palette(v);
}

half4 main(float2 fragCoord) {
    float2 res = max(u_scene.xy, float2(1.0));
    float t = u_scene.z;
    float2 glFrag = float2(fragCoord.x, res.y - fragCoord.y);
    float2 screenUv = glFrag / res;
    float minRes = min(res.x, res.y);
    float2 p = (glFrag - 0.5 * res) / minRes;

    p *= u_shape.x;
    if (abs(u_transform.y) > 0.0001) {
        float cr = cos(u_transform.y);
        float sr = sin(u_transform.y);
        p = float2x2(cr, -sr, sr, cr) * p;
    }
    p += u_space.xy;
    if (u_transform.z > 0.0001) {
        p += u_transform.z * float2(sin(t * 0.31), cos(t * 0.23));
    }
    if (u_shape.w > 0.0) {
        float detail = u_surface.x;
        float seed = u_transform.x;
        p += u_shape.w * (float2(
            fbm(p * detail + seed),
            fbm(p * detail + float2(5.2, 1.3))
        ) - 0.5);
    }

    float3 col = shade(p, t);

    if (abs(u_surface.y - 1.0) > 0.0001) {
        col = (col - 0.5) * u_surface.y + 0.5;
    }
    if (abs(u_surface.w - 1.0) > 0.0001) {
        float luma = dot(col, float3(0.299, 0.587, 0.114));
        col = mix(float3(luma), col, u_surface.w);
    }
    if (abs(u_finish.x) > 0.0001) {
        col = hueRotate(col, u_finish.x);
    }
    if (abs(u_surface.z) > 0.0001) {
        col += u_surface.z;
    }
    if (u_finish.y > 0.0001) {
        float vd = length(screenUv - 0.5) * 1.41421356;
        col *= 1.0 - u_finish.y * smoothstep(0.35, 1.0, vd);
    }
    if (u_finish.w > 0.0001) {
        float seed = u_transform.x;
        col += (grainHash(glFrag + float2(seed * 17.0, seed * 31.0)) - 0.5) * u_finish.w;
    }

    col = clamp(col, 0.0, 1.0);
    return half4(col.r, col.g, col.b, 1.0);
}
"#;

pub(crate) fn make_god_rays_shader(
    effect: &freya::engine::prelude::RuntimeEffect,
    w: f32,
    h: f32,
    time: f32,
) -> Option<freya::engine::prelude::Shader> {
    #[rustfmt::skip]
    let uniforms: [f32; 40] = [
        // u_scene: resolution.xy, time, colorCount
        w.max(1.0), h.max(1.0), time, 4.0,
        // u_shape: scale, intensity, paramA, warp
        1.260, 0.350, 0.280, 0.0,
        // u_surface: detail, contrast, brightness, saturation
        1.824, 1.005, 0.0, 1.0,
        // u_finish: hue, vignette, blur, grain
        0.0, 0.0, 0.0, 0.042,
        // u_transform: seed, rotate, drift, oklab
        1.0, 0.0, 0.0, 0.0,
        // u_space: offset.xy, unused.zw
        0.0, 0.0, 0.0, 0.0,
        // u_c0..u_c3
        0.019607844, 0.011764706, 0.03137255, 1.0,
        0.29803923, 0.0627451, 0.21176471, 1.0,
        0.8901961, 0.3647059, 0.24313726, 1.0,
        1.0, 0.81960785, 0.4, 1.0,
    ];

    let bytes = unsafe {
        std::slice::from_raw_parts(
            uniforms.as_ptr() as *const u8,
            std::mem::size_of_val(&uniforms),
        )
    };
    effect.make_shader(freya::engine::prelude::Data::new_copy(bytes), &[], None)
}

pub(crate) fn navigate_back(at_home: bool) {
    let router = RouterContext::get();
    if router.can_go_back() {
        router.go_back();
    } else if !at_home {
        let _ = router.push(Route::Home {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn god_rays_sksl_shader_compiles_with_exact_uniforms() {
        let effect = freya::engine::prelude::RuntimeEffect::make_for_shader(GOD_RAYS_SHADER, None)
            .expect("GOD_RAYS_SHADER must compile in SkSL");
        assert_eq!(effect.uniform_size(), std::mem::size_of::<[f32; 40]>());
        assert!(make_god_rays_shader(&effect, 1280.0, 720.0, 1.25).is_some());
    }
}
