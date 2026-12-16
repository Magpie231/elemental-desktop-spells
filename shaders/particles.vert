#version 460
// Instanced quads for the spark shard pool; one instance per pool slot.
#include "flipbook_push.glsl"

struct Particle {
    vec2 pos;
    vec2 vel;
    float age;
    float life;
    float seed;
    float size;
};
layout(binding = 4, std430) readonly buffer Pool {
    Particle p[];
};

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec2 vWorld;
layout(location = 2) flat out float vFrame;
layout(location = 3) flat out float vOpacity;
layout(location = 4) flat out float vTemp;

void main() {
    Particle q = p[gl_InstanceIndex];
    if (q.age >= q.life || q.life <= 0.0) {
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
    float t = q.age / q.life;
    // Shards tumble: spin rate and direction come from the seed.
    float ang = q.seed * 6.2831853 + (q.seed - 0.5) * 9.0 * q.age;
    float s = sin(ang), c = cos(ang);
    vec2 local = (corner * 2.0 - 1.0) * q.size * 0.5;
    vec2 world = q.pos + vec2(local.x * c - local.y * s, local.x * s + local.y * c);
    vUv = corner;
    vWorld = world;
    vFrame = t * (pc.params.x - 1.0);
    // Cinders cool along the blackbody ramp as they age (fire_flipbook.frag).
    vTemp = mix(1.0, 0.45, t);
    vOpacity = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(0.65, 1.0, t)) * pc.params.z;
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
