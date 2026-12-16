#version 460
// 03_water_refraction: specular ripple reflections along the top border of
// the window the splash struck. A strip on the border and the upper rim of
// the title bar, spreading sideways from the strike as the droplets
// scatter. The shimmer is water_caustics (R) seen through the scrolling
// water_ripple_normal; nothing here is procedural.
#include "flipbook_push.glsl"
// Shared push block, used as:
//   rect       the strip's quad (sprite.vert)
//   atlas      x0, x1 of the window's top border, its y, the strike's x (hero px)
//   params     x: spread (half-width of the lit stretch, px), y: scroll,
//              z: intensity, w: band (px)
//   lightColor rgb: specular colour

layout(binding = 0) uniform sampler2D rippleNormal; // RG, OpenGL Y-up, tileable
layout(binding = 1) uniform sampler2D caustics;     // R caustic intensity, G ripple height, B foam

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec2 vWorld;
layout(location = 0) out vec4 outColor;

void main() {
    float x0 = pc.atlas.x, x1 = pc.atlas.y, top = pc.atlas.z, strike = pc.atlas.w;
    float spread = pc.params.x, scroll = pc.params.y, band = pc.params.w;
    if (vWorld.x < x0 || vWorld.x > x1 || pc.params.z <= 0.0) discard;
    float y = vWorld.y - top; // negative above the border
    // A bright line on the border, a short spill above it, a longer one down the title bar's rim.
    float line = y < 0.0 ? exp(y / (band * 0.55)) : 0.45 * exp(-y / (band * 0.8)) + 0.55 * exp(-y / (band * 0.12));
    float along = 1.0 - smoothstep(spread * 0.45, spread, abs(vWorld.x - strike));
    // Soft ends at the window's corners.
    along *= smoothstep(x0, x0 + band, vWorld.x) * (1.0 - smoothstep(x1 - band, x1, vWorld.x));
    float g = line * along;
    if (g < 0.004) discard;

    float k = pc.heroPx.y / 2160.0;
    // Ripples run outwards from the strike along the border.
    float side = vWorld.x < strike ? -1.0 : 1.0;
    vec2 p = vec2((vWorld.x - strike) * side, y) / k;
    vec2 rn = texture(rippleNormal, vec2(p.x / 520.0 - scroll * 0.55, p.y / 150.0 + scroll * 0.21)).rg * 2.0 - 1.0;
    rn.y = -rn.y;
    vec4 ca = texture(caustics, vec2(p.x / 380.0 - scroll * 0.33, p.y / 110.0 + 0.37) + rn * 0.09);
    vec4 cb = texture(caustics, vec2(p.x / 170.0 - scroll * 0.71, p.y / 64.0 + 0.11) - rn * 0.06);
    // Caustic filaments crossing each other: glints where both are bright.
    float glint = pow(ca.r, 3.0) * 1.2 + pow(ca.r * cb.r, 2.0) * 5.0;
    float sheen = 0.12 + 0.25 * ca.g;
    float v = pc.params.z * g * (sheen + glint) * 0.30;
    outColor = vec4(pc.lightColor.rgb * v, clamp(v * 0.06, 0.0, 0.35));
}
