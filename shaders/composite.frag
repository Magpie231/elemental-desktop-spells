#version 460
// Final pass to the swapchain: scene + bloom, highlight roll-off for the
// display (HDR scRGB or SDR sRGB), blue-noise dither. Output is premultiplied;
// bloom is added with no coverage, so it lands additively on the desktop.
layout(binding = 0) uniform sampler2D scene;
layout(binding = 1) uniform sampler2D bloom;
layout(binding = 2) uniform sampler2D blueNoise;

layout(push_constant) uniform Push {
    float bloomStrength;
    float peak;       // display peak in units of reference white (HDR), ignored for SDR
    float ditherLsb;  // 1 / (2^bits - 1)
    int sdr;          // 1: tone-map to 0..1 and apply the sRGB OETF
} pc;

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
    vec4 s = texture(scene, vUv);
    vec3 c = s.rgb + texture(bloom, vUv).rgb * pc.bloomStrength;
    if (s.a <= 0.0 && max(c.r, max(c.g, c.b)) <= 0.0) discard;

    float n = texelFetch(blueNoise, ivec2(gl_FragCoord.xy) & 255, 0).r - 0.5;
    if (pc.sdr != 0) {
        // Filmic shoulder into 0..1, encoded on straight colour so that the
        // compositor's blend of an sRGB surface sees correct values.
        vec3 mapped = 1.0 - exp(-c * 1.15);
        float a = clamp(s.a, 0.0, 1.0);
        vec3 enc = a > 1e-3 ? srgbOetf(clamp(mapped / a, 0.0, 1.0)) * a : srgbOetf(mapped);
        outColor = vec4(max(enc + n * pc.ditherLsb, 0.0), a);
    } else {
        vec3 mapped = shoulder(c, pc.peak);
        // Dither in a perceptual domain: the output is quantised in PQ.
        vec3 g = pow(mapped, vec3(1.0 / 2.4)) + n * pc.ditherLsb;
        outColor = vec4(pow(max(g, 0.0), vec3(2.4)), clamp(s.a, 0.0, 1.0));
    }
}
