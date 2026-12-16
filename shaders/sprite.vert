#version 460
// One screen-space quad placed in hero pixels. Used for the rift flipbook
// and the sigil.
layout(push_constant) uniform Push {
    vec4 rect;      // centre xy and half-size xy, hero px
    vec2 heroPx;
    float rotation;
    float frame;
} pc;

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec2 vWorld;
layout(location = 2) flat out float vFrame;
layout(location = 3) flat out float vOpacity;
layout(location = 4) flat out float vTemp;

void main() {
    vec2 corner = vec2((gl_VertexIndex == 1 || gl_VertexIndex == 2 || gl_VertexIndex == 4) ? 1.0 : 0.0,
                       (gl_VertexIndex == 2 || gl_VertexIndex == 4 || gl_VertexIndex == 5) ? 1.0 : 0.0);
    vec2 local = (corner * 2.0 - 1.0) * pc.rect.zw;
    float s = sin(pc.rotation), c = cos(pc.rotation);
    vec2 world = pc.rect.xy + vec2(local.x * c - local.y * s, local.x * s + local.y * c);
    vUv = corner;
    vWorld = world;
    vFrame = pc.frame;
    vOpacity = 1.0;
    vTemp = 1.0;
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
