#version 460
// 6-way lightmap flipbook for 01_fire (plume, burst, cinders) with
// optical-flow frame blending. The thermal colour comes from the Planckian
// blackbody LUT: the atlas stores a normalised temperature in bbf_e.A, the
// sprite scales it (cooling) and the live fluid heat field raises it. The
// HDR emission atlas supplies the emission at the baked temperature.
#include "flipbook_push.glsl"
// In this shader `pc.rect` is reused (the vertex stage takes placement from
// the instance buffer):
// y = soft edge width in quad UV (0: none), z = soot coverage scale.
// x = how much one unit of fluid heat offsets the sprite's cooling.

layout(binding = 0) uniform sampler2D texRltA;     // R right, G left, B top, A alpha
layout(binding = 1) uniform sampler2D texBbfE;     // R bottom, G back, B front, A normalised temperature
layout(binding = 2) uniform sampler2D texEmissive; // BC6H premultiplied linear radiance
layout(binding = 3) uniform sampler2D texMv;       // RG motion vectors
layout(binding = 5) uniform sampler2D blackbody;   // 256x4, 800 K .. 6500 K
layout(binding = 6) uniform sampler2D dye;         // fluid: R density, G heat
layout(binding = 7) uniform sampler2D mask;        // window colliders: 1 inside a window

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec2 vWorld;
layout(location = 2) flat in float vFrame;
layout(location = 3) flat in float vOpacity;
layout(location = 4) flat in float vTemp;

layout(location = 0) out vec4 outColor;

vec2 atlasUv(float frameIndex, vec2 tileUv, out vec2 scale) {
    float cols = pc.atlas.x, rows = pc.atlas.y, tile = pc.atlas.z, gutter = pc.atlas.w;
    vec2 atlasPx = vec2(cols, rows) * tile;
    float inner = tile - 2.0 * gutter;
    vec2 cell = vec2(mod(frameIndex, cols), floor(frameIndex / cols));
    vec2 safe = clamp(tileUv, vec2(0.5 / inner), vec2(1.0 - 0.5 / inner));
    scale = vec2(inner) / atlasPx;
    return (cell * tile + gutter + safe * inner) / atlasPx;
}

vec3 planck(float t) {
    return textureLod(blackbody, vec2((0.5 + 255.0 * clamp(t, 0.0, 1.0)) / 256.0, 0.5), 0.0).rgb;
}

void main() {
    if (vOpacity <= 0.0) discard;
    float count = pc.params.x;
    float f = clamp(vFrame, 0.0, count - 1.0);
    float f0 = floor(f);
    float f1 = min(f0 + 1.0, count - 1.0);
    float blend = f - f0;
    float inner = pc.atlas.z - 2.0 * pc.atlas.w;

    vec2 sc;
    vec2 base0 = atlasUv(f0, vUv, sc);
    vec2 base1 = atlasUv(f1, vUv, sc);
    vec2 gx = dFdx(vUv) * sc, gy = dFdy(vUv) * sc;

    vec2 d0 = (textureGrad(texMv, base0, gx, gy).rg * 2.0 - 1.0) * (pc.params.y / inner);
    vec2 d1 = (textureGrad(texMv, base1, gx, gy).rg * 2.0 - 1.0) * (pc.params.y / inner);
    vec2 uv0 = atlasUv(f0, vUv - d0 * blend, sc);
    vec2 uv1 = atlasUv(f1, vUv + d1 * (1.0 - blend), sc);

    vec4 rlt = mix(textureGrad(texRltA, uv0, gx, gy), textureGrad(texRltA, uv1, gx, gy), blend);
    vec4 bbf = mix(textureGrad(texBbfE, uv0, gx, gy), textureGrad(texBbfE, uv1, gx, gy), blend);
    vec3 emissive = mix(textureGrad(texEmissive, uv0, gx, gy).rgb, textureGrad(texEmissive, uv1, gx, gy).rgb, blend);

    // Soot shell lit by the fire's core (6-way lightmap).
    vec3 toLight = vec3(pc.lightPos.xy - vWorld, pc.lightPos.z);
    float dist = length(toLight);
    vec3 L = toLight / max(dist, 1e-3);
    float lx = L.x, lz = -L.y, ly = L.z;
    vec3 w = vec3(lx * lx, ly * ly, lz * lz);
    float lit = (lx > 0.0 ? rlt.r : rlt.g) * w.x
              + (ly > 0.0 ? bbf.b : bbf.g) * w.y
              + (lz > 0.0 ? rlt.b : bbf.r) * w.z;
    float atten = 1.0 / (1.0 + (dist * dist) / (pc.lightPos.w * pc.lightPos.w));

    // Soft edge: the quad's corners never show.
    float edge = pc.rect.y > 0.0 ? 1.0 - smoothstep(1.0 - pc.rect.y, 1.0, length(vUv * 2.0 - 1.0)) : 1.0;
    // Soot is matter and stops at a window like the fluid's smoke does: its
    // coverage is cut at the colliders, so a cooled sprite never darkens the
    // window it overlaps. Light is not cut (the glow below still crosses).
    float open = 1.0 - smoothstep(0.05, 0.6, texture(mask, vWorld / pc.heroPx).r);
    float alpha = rlt.a * pc.rect.z * edge * open;

    // Thermal colour: LUT at the baked temperature, cooled by the sprite and
    // heated by the fluid; emission strength from the HDR atlas.
    float heat = texture(dye, vWorld / pc.heroPx).g;
    // At the baked temperature this is exactly the atlas emission; a cooler
    // or hotter sprite moves every texel along the Planckian ramp.
    float tBaked = bbf.a;
    // The sprite cools its texels; heat in the fluid around them holds the
    // temperature up. Never hotter than baked, so the shift only ever runs
    // down the ramp (white -> amber -> crimson -> soot).
    float tNow = tBaked * clamp(vTemp + heat * pc.rect.x, 0.0, 1.0);
    vec3 shift = min(planck(tNow) / max(planck(tBaked), vec3(1e-3)), vec3(1.0));
    vec3 glow = emissive * shift * edge * pc.params.w;

    vec3 rgb = pc.albedo.rgb * alpha * (pc.lightColor.a + pc.lightColor.rgb * atten * lit) + glow;
    outColor = vec4(rgb, alpha) * vOpacity;
}
