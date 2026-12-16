#version 450
#include "common.glsl"
#include "liquid.glsl"
layout(location = 0) in vec2 uv;
layout(location = 1) flat in vec4 optic;
layout(location = 2) flat in vec4 kind;
layout(binding = 9) uniform sampler2D backdrop[6];
layout(location = 0) out vec4 color;

// Analytic bead on a stretched footprint. Bend and tint the light arriving
// from the water sheet itself. There is no read of a desktop or window.
void main() {
    float d = dot(uv, uv);
    float blur = kind.w;
    float px = 1280. / cue.body[3].w;
    float aa = clamp(.91 * px / optic.z + .67 * blur, .08, .93);
    float area = fall(1. - aa, 1., d);
    if (area == 0.) discard;
    vec2 xy = optic.xy * uv.x + normal(optic.xy) * uv.y;
    vec3 n = vec3(xy, sqrt(max(0., 1. - d)));
    vec3 view = vec3(0., 0., -1.);
    vec3 ray = refract(view, n, .751);
    vec3 mirror = reflect(view, n);
    float fresnel = .021 + .979 * fourth(1. - n.z) * (1. - n.z);
    vec2 st = gl_FragCoord.xy * px / canvas;
    vec2 distortion = ray.xy * (6. + optic.z * 4.7) / canvas;
    vec3 light = textureLod(backdrop[0], st + distortion, 0.).rgb;
    vec3 fill = textureLod(backdrop[0], st + mirror.xy * .058, 0.).rgb;
    float rim = bell((d - .68) / (.116 + .43 * aa));
    float hot = bell(length(xy - vec2(-.34, -.39)) / (.15 + .22 * aa));
    float caustic = bell(length(xy - vec2(.28, .51)) / (.21 + .23 * aa));
    vec3 response = studioLight(mirror, .82 - blur * .41) + fill * (.47 + fresnel);
    vec3 source = light * exp2(-vec3(1.8, .66, .16) * n.z);
    float power = optic.w;
    float coverage = area * sat(4.6 * power);
    vec3 highlight = vec3(8.) * hot + aqua * (2.7 * caustic + .68 * rim) + sky * .26;
    vec3 c = (1. - fresnel) * source * coverage;
    c += power * area * (response * (.87 + 3.6 * fresnel) + highlight);
    color = vec4(c, coverage);
}
