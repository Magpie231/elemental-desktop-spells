#version 460
// Final pass to the swapchain: scene + bloom, highlight roll-off for the
// display (HDR scRGB or SDR sRGB), blue-noise dither. Output is premultiplied;
// bloom is added with no coverage, so it lands additively on the desktop.
layout(binding = 0) uniform sampler2D scene;
layout(binding = 1) uniform sampler2D bloom;
layout(binding = 2) uniform sampler2D blueNoise;
layout(binding = 3) uniform sampler2D hazeNormal; // 01_fire heat-haze or 02_wind_smoke wind-shear normal (RG, OpenGL Y-up, tileable)
layout(binding = 4) uniform sampler2D fluidDye;   // R density, G heat

layout(push_constant) uniform Push {
    float bloomStrength;
    float peak;       // display peak in units of reference white (HDR), ignored for SDR
    float ditherLsb;  // 1 / (2^bits - 1)
    int sdr;          // bit 0: tone-map to 0..1 and apply the sRGB OETF; bit 1: thermal roll-off
    vec2 heroPx;
    float hazePx;     // largest heat-haze displacement, px (0: off)
    float hazeScroll; // normal map offset in tiles; grows with time so the field moves
    vec2 hazeDir;     // unit direction the field scrolls along: (0, 1) rises (heat haze),
                      // the slash direction for 02_wind_smoke's slipstream lensing
} pc;

// Screen-space heat haze. The layer has no picture of the desktop behind
// it, so the refraction is applied to the spell's own layers: smoke, flame
// and cinders shimmer wherever the fluid carries heat.
vec2 hazeOffset(vec2 uv) {
    float heat = texture(fluidDye, uv).g + 0.6 * texture(fluidDye, uv + vec2(0.0, 48.0) / pc.heroPx).g;
    float w = smoothstep(0.004, 0.25, heat);
    if (w <= 0.0) return vec2(0.0);
    vec2 world = uv * pc.heroPx;
    vec2 across = vec2(pc.hazeDir.y, pc.hazeDir.x);
    vec2 n = texture(hazeNormal, world / 760.0 + pc.hazeDir * pc.hazeScroll).rg * 2.0 - 1.0;
    n += 0.5 * (texture(hazeNormal, world / 310.0 + across * 0.37 + pc.hazeDir * (pc.hazeScroll * 1.7)).rg * 2.0 - 1.0);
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
    vec4 s = texture(scene, uv);
    vec3 c = s.rgb + texture(bloom, vUv).rgb * pc.bloomStrength;
    if (s.a <= 0.0 && max(c.r, max(c.g, c.b)) <= 0.0) discard;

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
        vec3 enc = a > 1e-3 ? srgbOetf(clamp(mapped / a, 0.0, 1.0)) * a : srgbOetf(mapped);
        if (thermal && a > 1e-3) {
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
        vec3 g = pow(mapped, vec3(1.0 / 2.4)) + n * pc.ditherLsb;
        outColor = vec4(pow(max(g, 0.0), vec3(2.4)), clamp(s.a, 0.0, 1.0));
    }
}
