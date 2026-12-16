#version 460
// 03_water_refraction: instanced water sprites (the stream's ribbon and the
// Crown Splash). fire_sprites.vert plus the sprite's rotation, which the
// fragment stage needs to turn tangent-space normals into screen space.
#include "flipbook_push.glsl"

struct Sprite {
    vec2 pos;       // centre, hero px
    vec2 halfSize;  // px
    float rotation; // radians
    float frame;    // continuous frame index
    float opacity;
    float temp;     // unused here
};
layout(binding = 4, std430) readonly buffer Sprites {
    Sprite s[];
};

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec2 vWorld;
layout(location = 2) flat out float vFrame;
layout(location = 3) flat out float vOpacity;
layout(location = 5) flat out vec2 vRot; // cos, sin of the sprite's rotation

void main() {
    Sprite q = s[gl_InstanceIndex];
    if (q.opacity <= 0.0) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        vUv = vec2(0.0);
        vWorld = vec2(0.0);
        vFrame = 0.0;
        vOpacity = 0.0;
        vRot = vec2(1.0, 0.0);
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
    vRot = vec2(cs, sn);
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
