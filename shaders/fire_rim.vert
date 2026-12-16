#version 460
// 01_fire: one quad per KWin window rect, slightly larger than the window,
// for the warm rim light on its border. Windows out of reach of both lights
// are dropped here.
layout(binding = 0, std140) uniform Rects {
    ivec4 rect[128]; // x, y, w, h in hero px, bottom of the stack first
};

layout(push_constant) uniform Push {
    vec2 heroPx;
    int count;
    float band;     // px the glow reaches outside the border
    vec4 light[2];  // xy hero px, z intensity, w range px
    vec4 color;     // rgb radiance at intensity 1, a coverage per unit radiance
} pc;

layout(location = 0) out vec2 vWorld;
layout(location = 1) flat out int vIndex;

float reach(vec4 l, vec2 lo, vec2 hi) {
    vec2 d = max(max(lo - l.xy, l.xy - hi), vec2(0.0));
    return l.z / (1.0 + dot(d, d) / (l.w * l.w));
}

void main() {
    vec2 lo = vec2(rect[gl_InstanceIndex].xy);
    vec2 hi = lo + vec2(rect[gl_InstanceIndex].zw);
    vIndex = gl_InstanceIndex;
    if (gl_InstanceIndex >= pc.count || max(reach(pc.light[0], lo, hi), reach(pc.light[1], lo, hi)) < 0.01) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        vWorld = vec2(0.0);
        return;
    }
    vec2 corner = vec2((gl_VertexIndex == 1 || gl_VertexIndex == 2 || gl_VertexIndex == 4) ? 1.0 : 0.0,
                       (gl_VertexIndex == 2 || gl_VertexIndex == 4 || gl_VertexIndex == 5) ? 1.0 : 0.0);
    vec2 world = mix(lo - pc.band, hi + pc.band, corner);
    vWorld = world;
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
