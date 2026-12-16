layout(binding = 2) uniform sampler2D flowTex;
layout(binding = 4) uniform sampler3D atlas;
vec4 field(vec2 p) {
    vec4 value = textureLod(flowTex, p / canvas, 0.);
    // Mid-tick presentation uses the same velocity as the fine-grid transport.
    if (fract(tick) > 0.) value = textureLod(flowTex, (p - fract(tick) * value.xy) / canvas, 0.);
    return value;
}
vec4 lattice(vec3 p) {
    return textureLod(atlas, p * (1. / 128.), 0.);
}
vec4 noise3(vec2 p, float z) {
    return lattice(vec3(p, z));
}
vec4 smoothNoise(vec3 q) {
    vec3 u = fract(q);
    return lattice(floor(q) + u * u * (3. - 2. * u) + .5);
}
// Rotated, non-harmonic octaves decorrelate the lattice axes. No frame-index jitter.
const mat2 octave = mat2(1.63, 1.24, -1.24, 1.63);
float folds(vec2 p, float z) {
    vec4 a = noise3(p, z);
    p = octave * p + .62 * a.yz;
    vec4 b = noise3(p, z * 1.37 + 31.);
    p = octave * p + .44 * b.zw;
    vec4 c = noise3(p, z * 1.66 + 77.);
    return a.x + .54 * b.x + .275 * c.y + .14 * noise3(octave * p, z * 2.3).w;
}
