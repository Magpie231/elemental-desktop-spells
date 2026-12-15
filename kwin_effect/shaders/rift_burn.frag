#version 140
// Elemental Desktop Spells: arcane_rift_v1 window materialisation.
//
// The window burns into existence outward from its vertical centre seam.
// Everything added here is a function of `progress` that is exactly zero at
// progress = 1, where the output equals KWin's ordinary window shader.

#include "colormanagement.glsl"
#include "saturation.glsl"

uniform sampler2D sampler;      // the redirected window, premultiplied
uniform vec4 modulation;

uniform sampler2D burnMask;     // R cracks, G noise, B crack edges, A |2u - 1|
uniform int hasBurnMask;
uniform float progress;         // 0..1 over the summon
uniform vec4 frameRect;         // window frame inside the redirected texture: x, y, w, h in texcoords
uniform vec2 frameSizePx;
uniform vec2 coreUv;            // rift core in frame coordinates
uniform float whiteNits;        // reference white of the render target
uniform float seed;

in vec2 texcoord0;
out vec4 fragColor;

float hash(vec2 p)
{
    p = fract(p * vec2(123.34, 456.21) + seed);
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float valueNoise(vec2 p)
{
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}

void main()
{
    vec4 tex = texture(sampler, texcoord0);
    tex = encodingToNits(tex, sourceNamedTransferFunction, sourceTransferFunctionParams.x, sourceTransferFunctionParams.y);
    tex.rgb = (colorimetryTransform * vec4(tex.rgb, 1.0)).rgb;
    tex = adjustSaturation(tex);

    // Frame coordinates: 0..1 across the window frame (the shadow lies outside).
    vec2 uv = (texcoord0 - frameRect.xy) / frameRect.zw;
    vec2 muv = clamp(uv, 0.0, 1.0);

    vec4 m;
    if (hasBurnMask != 0) {
        // Keep the mask's texels square on a non-square window.
        vec2 aspect = vec2(1.0, frameSizePx.y / max(frameSizePx.x, 1.0));
        m = texture(burnMask, vec2(muv.x, 0.5 + (muv.y - 0.5) * aspect.y) + vec2(0.0, seed * 0.37));
        m.a = abs(2.0 * muv.x - 1.0);
    } else {
        float n = valueNoise(muv * frameSizePx / 90.0) * 0.6 + valueNoise(muv * frameSizePx / 28.0) * 0.4;
        m = vec4(0.0, n, 0.0, abs(2.0 * muv.x - 1.0));
    }

    // The shadow outside the frame has no mask of its own: it follows the
    // nearest frame edge without the crack detail.
    float outside = 1.0 - step(0.0, min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)));
    m.rgb = mix(m.rgb, vec3(0.0, 0.5, 0.0), outside);

    // Burn field: 0 at the seam, 1 at the left and right edges; cracks burn early.
    float field = m.a * 0.78 + m.g * 0.18 - m.r * 0.10;
    // Ease-out: the seam is already alight in the first frames and the front
    // slows as it reaches the edges.
    float burn = 1.0 - pow(max(1.0 - progress / 0.92, 0.0), 1.5);
    float front = mix(-0.10, 1.20, burn);
    float behind = front - field;           // > 0 where the front has passed

    float reveal = smoothstep(0.0, 0.012, behind);
    float live = 1.0 - smoothstep(0.90, 1.0, progress);

    // Leading edge: 8x reference white at the front, 4x a little behind it.
    float edge = smoothstep(0.0, 0.006, behind) * (1.0 - smoothstep(0.006, 0.07, behind));
    float edgeGain = mix(4.0, 8.0, 1.0 - smoothstep(0.0, 0.03, behind));
    vec3 edgeColor = vec3(0.55, 0.92, 1.0) * edgeGain;
    // Crack edges keep glowing a little longer.
    edge += m.b * 0.6 * smoothstep(0.0, 0.02, behind) * (1.0 - smoothstep(0.05, 0.22, behind));

    // Scorch: deep violet stain that cools back to the window's own colour.
    float scorch = smoothstep(0.0, 0.03, behind) * (1.0 - smoothstep(0.05, 0.34, behind)) * live;
    vec3 violet = vec3(0.20, 0.06, 0.42);

    // Specular rim: a highlight running along the frame border away from the
    // rift core. Its envelope is zero at progress 1.
    vec2 px = uv * frameSizePx;
    float border = min(min(px.x, frameSizePx.x - px.x), min(px.y, frameSizePx.y - px.y));
    float inside = step(0.0, border);
    float rimMask = inside * (1.0 - smoothstep(1.0, 5.0, border));
    float reach = length((uv - coreUv) * frameSizePx) / max(length(frameSizePx), 1.0);
    float sweep = 1.0 - smoothstep(0.0, 0.16, abs(reach - progress * 1.25));
    float rim = rimMask * sweep * (1.0 - progress) * (1.0 - progress) * reveal;

    vec3 rgb = tex.rgb * mix(vec3(1.0), violet * 1.6, scorch * 0.75);
    float alpha = tex.a;
    // Outside the frame (the shadow) only the reveal applies.
    float lit = inside * live;
    rgb += (edgeColor * edge * lit + vec3(0.75, 0.95, 1.0) * 3.0 * rim) * whiteNits * alpha;

    vec4 result = vec4(rgb, alpha) * reveal;
    result *= modulation;
    result.rgb = doTonemapping(result.rgb);
    fragColor = nitsToDestinationEncoding(result);
}
