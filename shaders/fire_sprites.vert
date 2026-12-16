#version 460
// Instanced flame sprites: the trail ribbon and the head flame (fire_plume)
// and the Ignition Burst (fire_burst). One instance per entry of the
// CPU-written sprite list.
#include "flipbook_push.glsl"

struct Sprite {
    vec2 pos;       // centre, hero px
    vec2 halfSize;  // px
    float rotation; // radians; 0 keeps the plume upright
    float frame;    // continuous frame index
    float opacity;
    float temp;     // scale of the atlas temperature (1 = as baked)
};
layout(binding = 4, std430) readonly buffer Sprites {
    Sprite s[];
};

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec2 vWorld;
layout(location = 2) flat out float vFrame;
layout(location = 3) flat out float vOpacity;
layout(location = 4) flat out float vTemp;

void main() {
    Sprite q = s[gl_InstanceIndex];
    if (q.opacity <= 0.0) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        vUv = vec2(0.0);
        vWorld = vec2(0.0);
        vFrame = 0.0;
        vOpacity = 0.0;
        vTemp = 0.0;
        return;
    }
    vec2 corner = vec2((gl_VertexIndex == 1 || gl_VertexIndex == 2 || gl_VertexIndex == 4) ? 1.0 : 0.0,
                       (gl_VertexIndex == 2 || gl_VertexIndex == 4 || gl_VertexIndex == 5) ? 1.0 : 0.0);
    vec2 local = (corner * 2.0 - 1.0) * q.halfSize;
    float sn = sin(q.rotation), cs = cos(q.rotation);
    vec2 world = q.pos + vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    vUv = corner;
    vWorld = world;
    vFrame = q.frame;
    vOpacity = q.opacity;
    vTemp = q.temp;
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
