#version 460
// 01_fire: 1-bounce warm rim light along the border of a window near the
// flame. Inverse-square falloff to the flame cursor and the burst core,
// only on edges that face the light, and never on a border that a higher
// window covers.
layout(binding = 0, std140) uniform Rects {
    ivec4 rect[128];
};

layout(push_constant) uniform Push {
    vec2 heroPx;
    int count;
    float band;
    vec4 light[2];
    vec4 color;
} pc;

layout(location = 0) in vec2 vWorld;
layout(location = 1) flat in int vIndex;
layout(location = 0) out vec4 outColor;

void main() {
    vec2 lo = vec2(rect[vIndex].xy);
    vec2 hi = lo + vec2(rect[vIndex].zw);
    vec2 c = (lo + hi) * 0.5;
    vec2 q = abs(vWorld - c) - (hi - lo) * 0.5;
    // Signed distance to the border: negative inside the window.
    float sd = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
    // A tight line on the border with a short spill outside and a softer one inside.
    float line = sd > 0.0 ? exp(-sd / (pc.band * 0.2)) : exp(sd / (pc.band * 0.4));
    if (line < 0.03) discard;
    // Covered by a window higher in the stack: no light reaches this border.
    for (int j = vIndex + 1; j < pc.count; j++) {
        vec2 a = vec2(rect[j].xy);
        vec2 b = a + vec2(rect[j].zw);
        if (all(greaterThanEqual(vWorld, a)) && all(lessThan(vWorld, b))) discard;
    }
    vec2 n = q.x > q.y ? vec2(sign(vWorld.x - c.x), 0.0) : vec2(0.0, sign(vWorld.y - c.y));
    float g = 0.0;
    for (int i = 0; i < 2; i++) {
        vec2 d = pc.light[i].xy - vWorld;
        float d2 = dot(d, d);
        bool inside = all(greaterThan(pc.light[i].xy, lo)) && all(lessThan(pc.light[i].xy, hi));
        // A flame over the window itself lights its frame from within, weakly.
        float facing = inside ? 0.3 : clamp(dot(n, d * inversesqrt(max(d2, 1.0))) * 1.6, 0.0, 1.0);
        g += pc.light[i].z * facing / (1.0 + d2 / (pc.light[i].w * pc.light[i].w));
    }
    // A bounce, not an emitter: bounded so the border never blooms like a flame.
    // Only windows near the flame: what a distant fire would add is dropped
    // rather than drawn as a faint line down the whole border.
    g = min(max(g - 0.07, 0.0), 1.0) * line;
    if (g < 1.0 / 512.0) discard;
    outColor = vec4(pc.color.rgb * g, clamp(g * pc.color.a, 0.0, 0.6));
}
