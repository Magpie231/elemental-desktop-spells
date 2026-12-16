// 03_water_refraction: the liquid's two passes over the same sprites.
//
//   default    the body: a clear, faintly tinted 6-way-lit volume plus the
//              baked Fresnel specular glints (BC6H), into the scene target.
//   WET_PASS   the optics: screen-space normal and thickness, summed into
//              the half-resolution "wet" target that composite.frag turns
//              into refraction.
//
// Both sample the atlases with the optical-flow blend of
// flipbook_6way_body.glsl, including the animated normal flipbook.
#include "flipbook_push.glsl"
// In these passes two fields of the shared push block are used differently:
//   rect    x: y of a clip line in hero px, y: depth of the fade below it
//           (px; 0: no clip). The splash is faded out below the window
//           border it stands on, so it does not paint over the window.
//   albedo  a: opacity of the liquid body (the glints are not scaled by it)

layout(binding = 0) uniform sampler2D texRltA;     // R right, G left, B top, A alpha
layout(binding = 1) uniform sampler2D texBbfE;     // R bottom, G back, B front, A normalised emissive
layout(binding = 2) uniform sampler2D texEmissive; // BC6H linear radiance: specular glints
layout(binding = 3) uniform sampler2D texMv;       // RG motion vectors
layout(binding = 5) uniform sampler2D texNormal;   // RG tangent-space normal, OpenGL Y-up

layout(location = 0) in vec2 vUv;
layout(location = 1) in vec2 vWorld;
layout(location = 2) flat in float vFrame;
layout(location = 3) flat in float vOpacity;
layout(location = 5) flat in vec2 vRot;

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

void main() {
    if (vOpacity <= 0.0) discard;
    float clip = pc.rect.y > 0.0 ? 1.0 - smoothstep(pc.rect.x, pc.rect.x + pc.rect.y, vWorld.y) : 1.0;
    if (clip <= 0.0) discard;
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
    // The faint mist around the liquid reaches the tile's border in some
    // frames: feathered there, so that the quad never shows as a square.
    vec2 edge = smoothstep(vec2(0.0), vec2(0.10), min(vUv, 1.0 - vUv));
    float alpha = rlt.a * edge.x * edge.y;
    // The normal is stored straight (not premultiplied): flat where there is no liquid.
    vec2 n = mix(textureGrad(texNormal, uv0, gx, gy).rg, textureGrad(texNormal, uv1, gx, gy).rg, blend) * 2.0 - 1.0;
    float gate = smoothstep(0.02, 0.2, alpha);
    n *= gate;

#ifdef WET_PASS
    // OpenGL Y-up to the screen's Y-down, then by the sprite's rotation.
    vec2 ns = vec2(n.x, -n.y);
    ns = vec2(ns.x * vRot.x - ns.y * vRot.y, ns.x * vRot.y + ns.y * vRot.x);
    float th = alpha * vOpacity * clip;
    // Alpha 0 under premultiplied blending: the target accumulates sums.
    outColor = vec4(ns * th, th, 0.0);
#else
    vec4 bbf = mix(textureGrad(texBbfE, uv0, gx, gy), textureGrad(texBbfE, uv1, gx, gy), blend);
    vec3 emissive = mix(textureGrad(texEmissive, uv0, gx, gy).rgb, textureGrad(texEmissive, uv1, gx, gy).rgb, blend);

    vec3 toLight = vec3(pc.lightPos.xy - vWorld, pc.lightPos.z);
    float dist = length(toLight);
    vec3 L = toLight / max(dist, 1e-3);
    float lx = L.x, lz = -L.y, ly = L.z;
    vec3 w = vec3(lx * lx, ly * ly, lz * lz);
    float lit = (lx > 0.0 ? rlt.r : rlt.g) * w.x
              + (ly > 0.0 ? bbf.b : bbf.g) * w.y
              + (lz > 0.0 ? rlt.b : bbf.r) * w.z;
    float atten = 1.0 / (1.0 + (dist * dist) / (pc.lightPos.w * pc.lightPos.w));

    // SPEC 03 palette: crystal-clear in thin spray, glacial aqua in thick crests.
    vec3 thin = vec3(0.75, 0.92, 0.98), deep = vec3(0.04, 0.22, 0.30);
    vec3 tint = mix(thin, deep, smoothstep(0.55, 1.0, alpha) * 0.6);
    // Grazing surfaces reflect more (Schlick-like, from the baked normal).
    float nz = sqrt(max(1.0 - dot(n, n), 0.0));
    float fresnel = pow(1.0 - nz, 3.0) * gate;
    float body = pc.albedo.a;
    float a = alpha * body + 0.25 * fresnel * alpha;
    vec3 rgb = tint * (pc.lightColor.a * alpha + pc.lightColor.rgb * atten * lit * edge.x * edge.y) * body
             + pc.lightColor.rgb * atten * fresnel * alpha * 0.35
             + emissive * (pc.params.w * edge.x * edge.y);
    outColor = vec4(rgb, a) * (vOpacity * clip);
#endif
}
