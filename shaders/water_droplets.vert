#version 460
// 03_water_refraction: instanced quads for the droplet pool. The atlas is
// one drop turning through 16 frames, so the tumbling is the flipbook's:
// the quad itself stays upright and the frame loops at a rate and from a
// phase that come from the particle's seed.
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
layout(location = 5) flat out vec2 vRot;

void main() {
    Particle q = p[gl_InstanceIndex];
    if (q.age >= q.life || q.life <= 0.0) {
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
    float t = q.age / q.life;
    // A drop shrinks as it evaporates over the last third of its life.
    float size = q.size * (1.0 - 0.55 * smoothstep(0.65, 1.0, t));
    vec2 world = q.pos + (corner * 2.0 - 1.0) * size * 0.5;
    vUv = corner;
    vWorld = world;
    float turns = (q.seed - 0.5) * 5.0;
    // The frame blend cannot wrap from the last frame to the first, so the
    // loop runs over count - 1 frames.
    vFrame = fract(q.seed * 7.0 + turns * q.age) * (pc.params.x - 1.0);
    vOpacity = smoothstep(0.0, 0.04, t) * (1.0 - smoothstep(0.7, 1.0, t)) * pc.params.z;
    vRot = vec2(1.0, 0.0);
    gl_Position = vec4(world / pc.heroPx * 2.0 - 1.0, 0.0, 1.0);
}
