// 6-way directional lightmap flipbook with optical-flow frame blending
// (PRODUCTION_BIBLE section 4.1). All atlas colour is premultiplied.
#include "flipbook_push.glsl"

layout(binding = 0) uniform sampler2D texRltA;   // R right, G left, B top, A alpha
layout(binding = 1) uniform sampler2D texBbfE;   // R bottom, G back, B front, A normalised emissive
layout(binding = 2) uniform sampler2D texEmissive; // BC6H linear radiance
layout(binding = 3) uniform sampler2D texMv;     // RG motion vectors

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec2 vWorld;
layout(location = 2) flat in float vFrame;
layout(location = 3) flat in float vOpacity;

layout(location = 0) out vec4 outColor;

#ifdef CLIP_TO_MASK
// Window colliders (R8, half resolution, 1 inside a window): the sprite is
// cut where a window is, so smoke is seen to go around it, not over it.
layout(binding = 5) uniform sampler2D mask;
#endif

// Atlas UV of a tile-local UV in 0..1, kept inside the gutter-free inner rect.
vec2 atlasUv(float frameIndex, vec2 tileUv, out vec2 scale) {
    float cols = pc.atlas.x, rows = pc.atlas.y, tile = pc.atlas.z, gutter = pc.atlas.w;
    vec2 atlasPx = vec2(cols, rows) * tile;
    float inner = tile - 2.0 * gutter;
    vec2 cell = vec2(mod(frameIndex, cols), floor(frameIndex / cols));
    // Half a texel inside the inner rect so bilinear taps never reach the gutter's far side.
    vec2 safe = clamp(tileUv, vec2(0.5 / inner), vec2(1.0 - 0.5 / inner));
    scale = vec2(inner) / atlasPx;
    return (cell * tile + gutter + safe * inner) / atlasPx;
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
    // Gradients of the continuous quad UV: mip selection must not see the
    // jump between tiles.
    vec2 gx = dFdx(vUv) * sc, gy = dFdy(vUv) * sc;

    // Decode motion to tile-UV displacement and advect both frames towards
    // the in-between time.
    vec2 d0 = (textureGrad(texMv, base0, gx, gy).rg * 2.0 - 1.0) * (pc.params.y / inner);
    vec2 d1 = (textureGrad(texMv, base1, gx, gy).rg * 2.0 - 1.0) * (pc.params.y / inner);
    vec2 uv0 = atlasUv(f0, vUv - d0 * blend, sc);
    vec2 uv1 = atlasUv(f1, vUv + d1 * (1.0 - blend), sc);

    vec4 rlt = mix(textureGrad(texRltA, uv0, gx, gy), textureGrad(texRltA, uv1, gx, gy), blend);
    vec4 bbf = mix(textureGrad(texBbfE, uv0, gx, gy), textureGrad(texBbfE, uv1, gx, gy), blend);
    vec3 emissive = mix(textureGrad(texEmissive, uv0, gx, gy).rgb, textureGrad(texEmissive, uv1, gx, gy).rgb, blend);

    // Light direction in the lightmap frame: +X right, +Z up, +Y towards the viewer.
    vec3 toLight = vec3(pc.lightPos.xy - vWorld, pc.lightPos.z);
    float dist = length(toLight);
    vec3 L = toLight / max(dist, 1e-3);
    float lx = L.x, lz = -L.y, ly = L.z;
    vec3 w = vec3(lx * lx, ly * ly, lz * lz);
    float lit = (lx > 0.0 ? rlt.r : rlt.g) * w.x
              + (ly > 0.0 ? bbf.b : bbf.g) * w.y
              + (lz > 0.0 ? rlt.b : bbf.r) * w.z;
    float atten = 1.0 / (1.0 + (dist * dist) / (pc.lightPos.w * pc.lightPos.w));
    float alpha = rlt.a;

    vec3 rgb = pc.albedo.rgb * (pc.lightColor.a * alpha + pc.lightColor.rgb * atten * lit)
             + emissive * pc.params.w;
    outColor = vec4(rgb, alpha) * vOpacity;
#ifdef CLIP_TO_MASK
    outColor *= 1.0 - smoothstep(0.05, 0.6, texture(mask, vWorld / pc.heroPx).r);
#endif
}
