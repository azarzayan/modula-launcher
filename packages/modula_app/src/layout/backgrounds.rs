use std::cell::RefCell;
use std::rc::Rc;

use freya::engine::prelude::{
    Color, Data, Image, Paint, Rect, RuntimeEffect, Shader, raster_n32_premul,
};
use freya::prelude::{FillRenderContext, RenderCallback, RenderTarget};

/// "Starship" shader adapted to SkSL (pure visual streaks on black, no text overlay).
pub(crate) const STARSHIP_SHADER: &str = r#"
uniform float2 u_res;
uniform float u_time;

float hash21(float2 p) {
    float3 p3 = fract(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float noise256(float2 uv) {
    float2 p = fract(uv) * 256.0;
    float2 i = floor(p);
    float2 f = p - i;
    float2 i1 = mod(i + float2(1.0, 1.0), 256.0);
    float n00 = hash21(i);
    float n10 = hash21(float2(i1.x, i.y));
    float n01 = hash21(float2(i.x, i1.y));
    float n11 = hash21(i1);
    return mix(mix(n00, n10, f.x), mix(n01, n11, f.x), f.y);
}

float3 tanh3(float3 x) {
    float3 e2x = exp(2.0 * clamp(x, -10.0, 10.0));
    return (e2x - 1.0) / (e2x + 1.0);
}

half4 main(float2 fragCoord) {
    float2 r = max(u_res, float2(1.0, 1.0));
    float2 I = float2(fragCoord.x, r.y - fragCoord.y);
    float2 p = ((I + I - r) / r.y) * float2x2(3.0, 4.0, 4.0, -3.0) / 100.0;

    float4 S = float4(0.0);
    float4 C = float4(1.0, 2.0, 3.0, 0.0);
    float t = u_time;
    float T = 0.1 * t + p.y;

    for (int ii = 0; ii < 50; ii += 1) {
        float i = float(ii);
        float4 W = sin(i) * C;
        float texSample = noise256(p / exp(W.x) + float2(i, t) / 8.0);
        float2 denom = max(p, p / float2(2.0, max(texSample * 40.0, 0.001)));
        float l = max(length(denom), 0.0001);
        S += (cos(W) + 1.0) * exp(sin(i + i * T)) / l / 10000.0;
        p += 0.02 * cos(i * (C.xz + 8.0 + i) + T + T);
    }

    float3 col = clamp(tanh3((S * S).rgb), 0.0, 1.0);
    return half4(col.r, col.g, col.b, 1.0);
}
"#;

/// "Earth Blaze" shader adapted to SkSL (horizon rim, nebula, procedural topography & starfield, no text).
pub(crate) const EARTH_BLAZE_SHADER: &str = r#"
uniform float2 u_res;
uniform float u_time;

float hash(float2 p) {
    return fract(sin(dot(p, float2(127.1, 311.7))) * 43758.5453);
}

float2 hash22(float2 p) {
    float3 p3 = fract(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

float noise(float2 p) {
    float2 i = floor(p);
    float2 f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + float2(1.0, 0.0)), f.x),
        mix(hash(i + float2(0.0, 1.0)), hash(i + float2(1.0, 1.0)), f.x),
        f.y
    );
}

float fbm(float2 p) {
    float f = 0.0;
    float a = 0.5;
    float2x2 rot = float2x2(0.8, -0.6, 0.6, 0.8);
    for (int i = 0; i < 5; i += 1) {
        f += a * noise(p);
        p = rot * p * 2.07 + 17.3;
        a *= 0.5;
    }
    return f;
}

float gauss(float x, float width) {
    return exp(-x * x / (width * width));
}

float grain(float2 p) {
    return fract(52.9829189 * fract(dot(p, float2(0.06711056, 0.00583715))));
}

float2x2 rotate2(float a) {
    float c = cos(a);
    float s = sin(a);
    return float2x2(c, -s, s, c);
}

float3 nebula(float2 uv) {
    float2 p = uv * float2(2.1, 1.0);
    float2 warp = float2(fbm(p * 3.1), fbm(p * 3.1 + 9.7));
    float gas = fbm(p * 7.0 + warp * 4.0);
    float lace = fbm(p * 23.0 + warp * 7.0);
    float rift = abs(uv.y - (0.58 - uv.x * 0.65 + 0.065 * sin(uv.x * 7.0)) + (gas - 0.5) * 0.19);
    float band = exp(-pow(rift / 0.15, 2.0));
    float dust = smoothstep(0.28, 0.68, fbm(p * 11.0 + warp * 5.0 + 30.0));
    float clouds = pow(gas, 2.3) * (0.28 + lace * 1.1) * band;
    float3 cold = mix(float3(0.018, 0.13, 0.26), float3(0.28, 0.045, 0.16), smoothstep(0.14, 0.80, warp.x));
    cold = mix(cold, float3(0.022, 0.22, 0.18), smoothstep(0.47, 0.66, warp.y) * 0.65);
    float3 col = cold * clouds * (1.0 - dust * 0.82) * 2.4;
    col += float3(0.08, 0.10, 0.15) * pow(lace, 4.0) * band * 0.50;
    col += float3(0.005, 0.007, 0.014) * pow(fbm(p * 4.0 + 80.0), 2.0);
    return col;
}

float3 starfieldLayer(float2 p, float scale, float clock, float sky) {
    float2 gv = p * scale;
    float2 id = floor(gv);
    float2 f = gv - id;
    float3 acc = float3(0.0);

    for (int dy = -1; dy <= 1; dy += 1) {
        for (int dx = -1; dx <= 1; dx += 1) {
            float2 cell = id + float2(float(dx), float(dy));
            float2 rnd = hash22(cell);
            float identity = hash(cell * 1.37 + 4.1);
            if (identity < 0.28) {
                float2 starPos = float2(float(dx), float(dy)) + 0.18 + rnd * 0.64 - f;
                float dist = length(starPos);
                float sharp = step(0.262, identity);
                float size = mix(0.055, 0.18, sharp);
                float twinkle = 0.82 + 0.18 * sin(clock * (0.45 + identity * 2.0) + identity * 123.0);
                float alpha = (0.30 + identity * 1.4 + sharp * 0.55) * twinkle * sky;
                float3 tint = mix(
                    float3(0.49, 0.70, 1.0),
                    float3(1.0, 0.69, 0.49),
                    smoothstep(0.32, 0.90, fract(identity * 13.7))
                );
                tint = mix(tint, float3(0.93, 0.77, 1.0), step(0.87, fract(identity * 7.0)));
                float glow = exp(-dist * dist / max(size * size * 0.18, 0.0001));
                float spikes = exp(-abs(starPos.x) * 42.0 - abs(starPos.y) * 5.0)
                    + exp(-abs(starPos.y) * 42.0 - abs(starPos.x) * 5.0);
                acc += tint * mix(glow, glow * 1.4 + spikes * 0.55, sharp) * alpha;
            }
        }
    }
    return acc;
}

half4 main(float2 fragCoord) {
    float2 res = max(u_res, float2(1.0, 1.0));
    float aspect = res.x / res.y;
    float2 p = fragCoord / res.y;
    float pixel = 1.0 / res.y;

    float2 p0 = float2(0.15 * aspect, 0.91);
    float2 q0 = float2(0.88 * aspect, 0.015);
    float2 seg = q0 - p0;
    float len = max(length(seg), 0.0001);
    float radius = max(1.4, aspect);
    float offset = sqrt(max(0.0, radius * radius - len * len * 0.25));
    float2 center = float2(
        (p0.x + q0.x) * 0.5 - seg.y / len * offset,
        (p0.y + q0.y) * 0.5 + seg.x / len * offset
    );
    float restingY = 0.4 - center.y;
    float rest = atan(restingY, -sqrt(max(0.0001, radius * radius - restingY * restingY)));
    float angle = rest + sin(u_time * 0.16) * 0.025;

    float2 q = p - center;
    float distanceToCenter = max(length(q), 0.0001);
    float d = distanceToCenter - radius;
    float2 radial = float2(cos(angle), sin(angle));
    float2 tangent = float2(-radial.y, radial.x);
    float2 sun = center + radial * (radius - 0.007);
    float2 delta = p - sun;
    float along = dot(delta, tangent);
    float across = dot(delta, radial);
    float angleDistance = acos(clamp(dot(q / distanceToCenter, radial), -1.0, 1.0)) * radius;

    float space = smoothstep(-pixel, pixel, d);
    float inside = 1.0 - space;
    float verticalFade = smoothstep(0.005, 0.13, p.y) * (1.0 - smoothstep(0.86, 1.02, p.y));
    float rimLocal = gauss(angleDistance, 0.34);

    float2 skyUV = float2(p.x / aspect, 1.0 - p.y);
    float3 color = nebula(skyUV) * space;

    // Procedural starfield masked outside the planet's horizon.
    float skyMask = smoothstep(0.001, 0.005, d);
    color += starfieldLayer(p, 26.0, u_time, skyMask) * 0.65;
    color += starfieldLayer(p + float2(7.3, 2.9), 44.0, u_time * 1.15, skyMask) * 0.45;

    // Atmospheric solar scattering around the hidden sun.
    float3 halo = float3(0.105, 0.026, 0.065) * gauss(along, 0.23) * gauss(across, 0.11);
    halo += float3(0.21, 0.066, 0.072) * gauss(along, 0.12) * gauss(across, 0.061);
    halo += float3(0.29, 0.16, 0.125) * gauss(along, 0.057) * gauss(across, 0.033);
    halo += float3(0.57, 0.48, 0.40) * gauss(along, 0.025) * gauss(across, 0.020);
    color += halo * space;

    // Cool-to-warm horizon line and subtle auroral shimmer.
    float line = gauss(d, max(0.00042, pixel * 0.66));
    float3 rim = mix(float3(0.105, 0.135, 0.18), float3(0.85, 0.64, 0.48), rimLocal);
    color += rim * line * verticalFade;
    color += float3(0.20, 0.078, 0.06) * gauss(d, 0.003) * rimLocal * verticalFade;
    color += float3(0.034, 0.057, 0.092) * exp(-max(d, 0.0) / 0.007) * space * verticalFade * (0.2 + 0.8 * rimLocal);

    float curtainPhase = atan(q.y, q.x);
    float pleats = 0.5 + 0.5 * sin(curtainPhase * 185.0 + 3.0 * sin(curtainPhase * 37.0) + u_time * 0.23);
    float ceiling = 0.021 + 0.020 * sin(curtainPhase * 23.0 + u_time * 0.11);
    float curtain = exp(-abs(d - ceiling) / 0.025) * (0.25 + 0.75 * pleats);
    float3 aurora = mix(float3(0.065, 0.54, 0.40), float3(0.36, 0.13, 0.59), 0.5 + 0.5 * sin(curtainPhase * 12.0));
    float auroraPulse = 0.24 + 0.14 * sin(u_time * 0.35);
    color += aurora * curtain * auroraPulse * (0.25 + 0.65 * rimLocal) * verticalFade;

    // Earth nightside limb with subtle procedural landmass relief illuminated near the sun.
    if (d < 0.0) {
        float2 sphereXY = rotate2(-0.45) * (q / radius);
        float land = smoothstep(0.46, 0.58, fbm(sphereXY * 5.4 + float2(2.1, -1.3)));
        float3 tex = mix(float3(0.04, 0.09, 0.18), float3(0.16, 0.22, 0.19), land);
        float depth = -d;
        float grazing = smoothstep(0.002, 0.033, depth) * exp(-depth / 0.19);
        float pool = gauss(angleDistance, 0.42) * grazing;
        float3 surface = mix(tex, float3(dot(tex, float3(0.2126, 0.7152, 0.0722))), 0.32);
        surface *= float3(0.61, 0.74, 1.0);
        color += surface * pool * 0.26 * inside;
        color += float3(0.010, 0.018, 0.032) * pool * inside;
    }

    float light = max(color.r, max(color.g, color.b));
    color += (grain(fragCoord) - 0.5) / 255.0 * smoothstep(0.001, 0.015, light);
    color = clamp(color, 0.0, 1.0);
    return half4(color.r, color.g, color.b, 1.0);
}
"#;

pub(crate) fn make_time_res_shader(
    effect: &RuntimeEffect,
    w: f32,
    h: f32,
    time: f32,
) -> Option<Shader> {
    let uniforms: [f32; 3] = [w.max(1.0), h.max(1.0), time];
    let bytes = unsafe {
        std::slice::from_raw_parts(
            uniforms.as_ptr() as *const u8,
            std::mem::size_of_val(&uniforms),
        )
    };
    effect.make_shader(Data::new_copy(bytes), &[], None)
}

/// Renders a static shader once per size into an offscreen Skia image and blits it on
/// subsequent repaints, avoiding continuous GPU shader work during idle/hover/scroll.
pub(crate) fn cached_shader_fill(
    make_shader: impl Fn(f32, f32) -> Option<Shader> + 'static,
) -> RenderCallback {
    let cache: Rc<RefCell<Option<((i32, i32), Image)>>> = Rc::new(RefCell::new(None));
    RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        let target_w = ctx.size.width.round().max(1.0);
        let target_h = ctx.size.height.round().max(1.0);
        // Cap offscreen bake dimensions at 1280px max edge so low-end GPUs stay fast.
        let scale = (1280.0_f32 / target_w.max(target_h)).min(1.0_f32);
        let bake_w = (target_w * scale).round().max(1.0) as i32;
        let bake_h = (target_h * scale).round().max(1.0) as i32;

        let mut slot = cache.borrow_mut();
        let needs_bake = slot
            .as_ref()
            .is_none_or(|((cw, ch), _)| *cw != bake_w || *ch != bake_h);
        if needs_bake {
            if let Some(shader) = make_shader(bake_w as f32, bake_h as f32)
                && let Some(mut surface) = raster_n32_premul((bake_w, bake_h))
            {
                let mut paint = Paint::default();
                paint.set_shader(shader);
                surface.canvas().clear(Color::BLACK);
                surface
                    .canvas()
                    .draw_rect(Rect::from_wh(bake_w as f32, bake_h as f32), &paint);
                *slot = Some(((bake_w, bake_h), surface.image_snapshot()));
            }
        }

        if let Some((_, image)) = slot.as_ref() {
            let dst = Rect::from_wh(ctx.size.width.max(1.0), ctx.size.height.max(1.0));
            canvas.draw_image_rect(image, None, dst, &Paint::default());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya::engine::prelude::{
        AlphaType, Color, ColorType, ISize, ImageInfo, Paint, Rect, raster_n32_premul,
    };

    fn assert_renders_non_black(source: &str, name: &str, time: f32) {
        let effect = RuntimeEffect::make_for_shader(source, None)
            .unwrap_or_else(|err| panic!("{name} SkSL must compile: {err}"));
        assert_eq!(effect.uniform_size(), std::mem::size_of::<[f32; 3]>());

        let shader = make_time_res_shader(&effect, 160.0, 100.0, time)
            .unwrap_or_else(|| panic!("{name} shader creation failed"));

        let mut surface = raster_n32_premul((160, 100)).expect("raster surface");
        let canvas = surface.canvas();
        canvas.clear(Color::BLACK);
        let mut paint = Paint::default();
        paint.set_shader(shader);
        canvas.draw_rect(Rect::from_wh(160.0, 100.0), &paint);

        let info = ImageInfo::new(
            ISize::new(160, 100),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let mut pixels = vec![0u8; 160 * 100 * 4];
        assert!(surface.read_pixels(&info, &mut pixels, 160 * 4, (0, 0)));

        let lit_pixels = pixels
            .chunks_exact(4)
            .filter(|px| px[0] > 8 || px[1] > 8 || px[2] > 8)
            .count();
        assert!(
            lit_pixels > 40,
            "{name} should render visible non-black pixels, got {lit_pixels}"
        );
    }

    #[test]
    fn starship_sksl_compiles_and_renders_non_black() {
        assert_renders_non_black(STARSHIP_SHADER, "STARSHIP_SHADER", 1.8);
    }

    #[test]
    fn earth_blaze_sksl_compiles_and_renders_horizon() {
        assert_renders_non_black(EARTH_BLAZE_SHADER, "EARTH_BLAZE_SHADER", 1.2);
    }
}
