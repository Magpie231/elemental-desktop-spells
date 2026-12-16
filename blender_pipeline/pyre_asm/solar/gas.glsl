#include "common.glsl"
layout(local_size_x = 8, local_size_y = 4, local_size_z = 4) in;
const ivec3 X = ivec3(1, 0, 0), Y = ivec3(0, 1, 0), Z = ivec3(0, 0, 1);
const vec3 extent = vec3(1280., 720., 240.);
