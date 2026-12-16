#include "common.glsl"
#include "field.glsl"
layout(local_size_x = 8, local_size_y = 8) in;
layout(binding = 7, rgba16f) writeonly uniform image2D scene;
layout(binding = 19) uniform sampler2D spirits;
vec4 spectre(vec2 p) {
    if (cue.body[3].z < .5) return vec4(0.);
    if (fract(tick) > 0.) {
        if (spell == 1 && age < 0.) p -= cue.body[2].xy;
        if (spell == 2) p -= fract(tick) * (2.21 * axis + vec2(0., -3.33));
    }
    return textureLod(spirits, p / canvas, 0.);
}
layout(binding = 13) uniform sampler3D airVelocity;
layout(binding = 17) uniform sampler2D lighting;
vec4 litSmoke(vec2 p) {
    if (cue.body[3].w < 1.) return vec4(0.);
    if (fract(tick) > 0.) {
        // Predict the integrated light at one representative depth. The
        // orbital pigments have their own transport in the gesture plane.
        vec2 v;
        if (spell == 4)
            v = textureLod(flowTex, p / canvas, 0.).xy * .43 + normal(p - center) * .009;
        else
            v = textureLod(airVelocity, vec3(p / canvas, spell == 1 ? .5 : .6), 0.).xy;
        p -= fract(tick) * v;
    }
    return textureLod(lighting, p / canvas, 0.);
}
float px;
vec4 paint(vec2 p);
void main() {
    ivec2 id = ivec2(gl_GlobalInvocationID.xy);
    ivec2 size = imageSize(scene);
    if (any(greaterThanEqual(id, size))) return;
    px = canvas.x / float(size.x);
    vec4 c = life() > 0. ? paint((vec2(id) + .5) * px) : vec4(0.);
    imageStore(scene, id, clamp(c, vec4(0.), vec4(62., 62., 62., 1.)));
}
float line(float d, float w) {
    return w / max(w, .55 * px) * bell(d / max(w, .55 * px));
}
float arc(float a, float n, float part) {
    return fall(part - .04, part, abs(fract(a * (n / TAU) + .5) - .5));
}
