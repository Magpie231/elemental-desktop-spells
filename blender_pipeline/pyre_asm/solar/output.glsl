#include "common.glsl"
layout(local_size_x = 8, local_size_y = 8) in;
layout(binding = 8) uniform sampler2D radiance;
layout(binding = 9) uniform sampler2D glow[6];
layout(binding = 11, rgba16f) writeonly uniform image2D target;
layout(binding = 12, std430) writeonly buffer Pixels {
    uint pixels[];
};

#ifdef SHORE
#include "shore.glsl"
#endif

// A linear toe and a smooth shoulder preserve hot hue separation. Values above
// paper white stay in scRGB on HDR, without tinting transparent pixels.
vec3 encode(vec3 x) {
    x = max(x, vec3(0.));
    vec3 film = clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.);
    return mix(12.92 * film, 1.055 * pow(film, vec3(1. / 2.4)) - .055, greaterThan(film, vec3(.0031308)));
}
void main() {
    ivec2 id = ivec2(gl_GlobalInvocationID.xy), sz = textureSize(radiance, 0);
    int kind = int(cue.body[0].z);
    if (kind == 4) sz = ivec2(1280, 720);
    if (any(greaterThanEqual(id, sz))) return;
    vec2 uv = (vec2(id) + .5) / sz;
    vec4 s = kind == 4 ? textureLod(radiance, uv, 0.) : texelFetch(radiance, id, 0);
    vec3 haze = .096 * textureLod(glow[0], uv, 0.).rgb + .083 * textureLod(glow[1], uv, 0.).rgb +
                .069 * textureLod(glow[2], uv, 0.).rgb + .071 * textureLod(glow[3], uv, 0.).rgb +
                .088 * textureLod(glow[4], uv, 0.).rgb + .11 * textureLod(glow[5], uv, 0.).rgb;
    float f = life();
    vec3 strength = spell == 1   ? vec3(.65, .49, .32)
                    : spell == 2 ? vec3(.46, .59, .67)
                                 : vec3(.62, .74, .83);
    vec3 c = max(vec3(0.), (s.rgb + haze * strength) * f);
    float opacity = sat(s.a * f);
    if (cue.body[1].x > 0.) {
        // Combine the spell and review environment before applying either
        // the SDR film curve or the HDR highlight shoulder.
#ifdef SHORE
        vec3 studio = shore(uv, haze * f, c, opacity);
#else
        vec2 q = uv - .5;
        vec3 studio = vec3(.006, .011, .021) * (.13 + .87 * exp2(-5.6 * dot(q, q)));
#endif
        c += studio * (1. - opacity);
        opacity = 1.;
    } else if (f > 0.) {
        // Local extinction holds the silhouettes against light documents.
        // Shadow directions follow the moving light.
        vec2 ray = spell == 2 ? vec2(.41, .91) : safeUnit(uv * canvas - center + vec2(0., 30.));
        float close = textureLod(glow[3], uv - ray * (9. / canvas), 0.).a;
        float far0 = textureLod(glow[5], uv - ray * (21. / canvas), 0.).a;
        float absorb = 1. - exp2(-1.67 * close - 1.52 * far0);
        float lit = max(haze.r, max(haze.g, haze.b));
        float surround = 1. - exp2(-8. * lit);
        float shade = max(absorb, .71 * surround);
        opacity += f * (1. - opacity) * shade * (spell == 2 ? .89 : .74);
    }
    float peak = cue.body[0].x, paper = cue.body[0].y;
    uint at = uint(id.y * sz.x + id.x);
    if (kind == 2 || kind == 3) {
        vec3 dif = min(c, vec3(1.)) * paper;
        vec3 shoulder = max(c - 1., vec3(0.)) * paper;
        vec3 light = dif + (peak - paper) * shoulder / (peak - paper + shoulder);
        if (spell == 1) {
            // Reserve the warm-white point for the hottest cells, where even
            // blue reaches paper white. Keep the amber limb and crimson smoke.
            float hot = ramp(.64, 2.38, min(c.b, min(c.r, c.g)));
            light.gb += max(vec2(0.), light.rr - light.gb) * vec2(.48, .69) * hot;
        }
        float alpha = sat(max(opacity, max(light.r, max(light.g, light.b)) / paper));
        vec4 value = vec4(light, alpha);
        if (kind == 3)
            imageStore(target, id, value);
        else {
            pixels[2 * at] = packHalf2x16(value.rg);
            pixels[2 * at + 1] = packHalf2x16(value.ba);
        }
        return;
    }
    vec3 rgb = encode(c * .78);
    float alpha = max(opacity, max(rgb.r, max(rgb.g, rgb.b)));
    // A stable triangular one-code-value dither, zero outside coverage.
    float d = (rand(at) + rand(at + 895203u) - 1.) / 255.;
    if (kind == 5 || kind == 6)
        imageStore(target, id, vec4(clamp(rgb + d * alpha, vec3(0.), vec3(alpha)), alpha));
    else if (alpha < .5 / 255.)
        pixels[at] = 0;
    else if (kind == 4)
        pixels[at] = packUnorm4x8(vec4(clamp(rgb.bgr + d * alpha, vec3(0.), vec3(alpha)), alpha));
    else
        pixels[at] = packUnorm4x8(vec4(rgb / alpha + d, alpha));
}
