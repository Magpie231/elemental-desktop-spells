#version 460
// Final pass to the swapchain: scene + bloom, highlight roll-off for the
// display (HDR scRGB or SDR sRGB), blue-noise dither. Output is premultiplied;
// bloom is added with no coverage, so it lands additively on the desktop.
layout(binding = 0) uniform sampler2D scene;
layout(binding = 1) uniform sampler2D bloom;
layout(binding = 2) uniform sampler2D blueNoise;
layout(binding = 3) uniform sampler2D hazeNormal; // 01_fire heat-haze or 02_wind_smoke wind-shear normal (RG, OpenGL Y-up, tileable)
layout(binding = 4) uniform sampler2D fluidDye;   // R density, G heat
// 03_water_refraction (stand-ins are bound while another spell draws):
layout(binding = 5) uniform sampler2D wet;          // RG summed screen-space normal x thickness, B thickness (half res)
layout(binding = 6) uniform sampler2D backdrop;     // a grab of the desktop behind the overlay (sRGB), if there is one
layout(binding = 7) uniform sampler2D rippleNormal; // water_ripple_normal: RG, OpenGL Y-up, tileable
layout(binding = 8) uniform sampler2D caustics;     // water_caustics: R caustic intensity

layout(push_constant) uniform Push {
    float bloomStrength;
    float peak;       // display peak in units of reference white (HDR), ignored for SDR
    float ditherLsb;  // 1 / (2^bits - 1)
    int sdr;          // bit 0: tone-map to 0..1 and apply the sRGB OETF; bit 1: thermal roll-off;
                      // bit 2: emission over little coverage is kept (water glints)
    vec2 heroPx;
    float hazePx;     // largest heat-haze displacement, px (0: off)
    float hazeScroll; // normal map offset in tiles; grows with time so the field moves
    vec2 hazeDir;     // unit direction the field's pattern travels on screen: (0, -1) rises
                      // (heat haze), the slash direction for 02_wind_smoke's slipstream lensing
    vec2 pad;
    vec4 water;       // x: largest refraction displacement, px (0: no water this frame),
                      // y: ripple scroll, z: 1 if `backdrop` holds a grab, w: caustic glint gain
} pc;

// Screen-space heat haze. The layer has no picture of the desktop behind
// it, so the refraction is applied to the spell's own layers: smoke, flame
// and cinders shimmer wherever the fluid carries heat.
vec2 hazeOffset(vec2 uv) {
    float heat = texture(fluidDye, uv).g + 0.6 * texture(fluidDye, uv + vec2(0.0, 48.0) / pc.heroPx).g;
    float w = smoothstep(0.004, 0.25, heat);
    if (w <= 0.0) return vec2(0.0);
    vec2 world = uv * pc.heroPx;
    vec2 across = -vec2(pc.hazeDir.y, pc.hazeDir.x);
    // A feature of the map is seen where the sampling coordinate is constant:
    // subtracting the growing offset is what carries it along hazeDir.
    vec2 n = texture(hazeNormal, world / 760.0 - pc.hazeDir * pc.hazeScroll).rg * 2.0 - 1.0;
    n += 0.5 * (texture(hazeNormal, world / 310.0 + across * 0.37 - pc.hazeDir * (pc.hazeScroll * 1.7)).rg * 2.0 - 1.0);
    // The map is OpenGL Y-up; the screen's Y runs down.
    n.y = -n.y;
    return n * (pc.hazePx * w) / pc.heroPx;
}

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 outColor;

// Identity up to reference white, then an exponential shoulder that
// approaches `peak`. Continuous in value and slope at 1.0.
vec3 shoulder(vec3 c, float peak) {
    vec3 over = max(c - 1.0, vec3(0.0));
    float span = max(peak - 1.0, 1e-3);
    return min(c, vec3(1.0)) + span * (1.0 - exp(-over / span));
}

vec3 srgbOetf(vec3 c) {
    return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
}

void main() {
    vec2 uv = pc.hazePx > 0.0 ? vUv + hazeOffset(vUv) : vUv;
    // Water: what is behind the liquid is seen displaced along the liquid's
    // normal (the sprites' baked normal flipbooks, summed in `wet`), with
    // the fine scrolling ripples of the surface map on top.
    float thickness = 0.0, cover = 0.0;
    vec2 bend = vec2(0.0);
    float glint = 0.0;
    if (pc.water.x > 0.0) {
        vec4 w = texture(wet, vUv);
        thickness = w.b;
        if (thickness > 0.003) {
            float k = pc.heroPx.y / 2160.0;
            vec2 world = vUv * pc.heroPx / k;
            float body = smoothstep(0.03, 0.45, thickness);
            vec2 n = w.rg / max(thickness, 0.35);
            vec2 rip = texture(rippleNormal, world / 820.0 + vec2(0.13, 0.31) * pc.water.y).rg * 2.0 - 1.0;
            rip += 0.6 * (texture(rippleNormal, world / 370.0 - vec2(0.27, 0.11) * pc.water.y).rg * 2.0 - 1.0);
            // The maps are OpenGL Y-up; the screen's Y runs down. (`wet` already is screen space.)
            rip.y = -rip.y;
            n += rip * 0.2 * body;
            bend = n * (pc.water.x * body) / pc.heroPx;
            uv += bend;
            cover = smoothstep(0.02, 0.22, thickness);
            // Caustic filaments shimmer inside the liquid, bent with it.
            float ca = texture(caustics, world / 640.0 + n * 0.05 + vec2(-0.07, 0.19) * pc.water.y).r;
            glint = pc.water.w * body * pow(ca, 2.5);
        }
    }
    vec4 s = texture(scene, uv);
    vec3 c = s.rgb + texture(bloom, vUv).rgb * pc.bloomStrength;
    // SPEC 03 palette: ice-aqua specular.
    c += vec3(3.5, 6.8, 9.0) * glint;
    // With a grab of the desktop, the liquid shows it bent and faintly
    // tinted, as coverage of its own; without one the layer stays
    // transparent there and only the spell's own layers are refracted.
    bool grab = cover > 0.0 && pc.water.z > 0.5;
    vec3 behind = vec3(0.0);
    if (grab) {
        behind = texture(backdrop, vUv + bend).rgb * mix(vec3(1.0), vec3(0.84, 0.95, 0.98), clamp(thickness, 0.0, 1.0));
    }
    if (s.a <= 0.0 && max(c.r, max(c.g, c.b)) <= 0.0 && !grab) discard;

    float n = texelFetch(blueNoise, ivec2(gl_FragCoord.xy) & 255, 0).r - 0.5;
    bool thermal = (pc.sdr & 2) != 0;
    // Blackbody radiance reaches 16x reference white with a strong red
    // excess. Rolling each channel off on its own would clip amber to flat
    // yellow, so the roll-off is applied to the largest channel (hue kept)
    // and the colour runs to white only as the radiance nears white-hot.
    float m = max(c.r, max(c.g, c.b));
    float toWhite = 0.8 * smoothstep(3.0, 16.0, m);
    if ((pc.sdr & 1) != 0) {
        // Filmic shoulder into 0..1, encoded on straight colour so that the
        // compositor's blend of an sRGB surface sees correct values.
        vec3 mapped = 1.0 - exp(-c * 1.15);
        if (thermal && m > 1e-4) {
            float mm = 1.0 - exp(-m * 1.15);
            mapped = mix(c * (mm / m), vec3(mm), toWhite);
        }
        float a = clamp(s.a, 0.0, 1.0);
        if (grab) {
            // The grab is display-referred already: it goes under the
            // spell's layers after their tone mapping, not through it.
            float under = cover * (1.0 - a);
            mapped += behind * under;
            a += under;
        }
        vec3 enc = a > 1e-3 ? srgbOetf(clamp(mapped / a, 0.0, 1.0)) * a : srgbOetf(mapped);
        if ((thermal || (pc.sdr & 4) != 0) && a > 1e-3) {
            // Flame is mostly emission over little coverage. What exceeds the
            // coverage is added like the uncovered case instead of being
            // clipped per channel (which greys and greens the flame's edges).
            vec3 excess = max(mapped - a, vec3(0.0));
            enc += srgbOetf(excess) * (1.0 - a);
        }
        outColor = vec4(max(enc + n * pc.ditherLsb, 0.0), a);
    } else {
        vec3 mapped = shoulder(c, pc.peak);
        if (thermal && m > 1.0) {
            float mm = shoulder(vec3(m), pc.peak).r;
            mapped = mix(c * (mm / m), vec3(mm), toWhite);
        }
        // Dither in a perceptual domain: the output is quantised in PQ.
        float a = clamp(s.a, 0.0, 1.0);
        if (grab) {
            float under = cover * (1.0 - a);
            mapped += behind * under;
            a += under;
        }
        vec3 g = pow(mapped, vec3(1.0 / 2.4)) + n * pc.ditherLsb;
        outColor = vec4(pow(max(g, 0.0), vec3(2.4)), a);
    }
}
