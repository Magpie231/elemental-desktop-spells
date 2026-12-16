// Water and the participating media are mutually exclusive. Reuse the front
// of the impact scratchpad for a depth mask per 8x8 column of voxels.
#include "cloud.glsl"
#ifdef STORE_MASK
shared uint activeBrick;
void beginBrick() {
    if (gl_LocalInvocationIndex == 0) activeBrick = 0;
    barrier();
}
// Up to 64 depth slices. Low 16 bits mark any material, high 16 mark
// signed concentrations that need stable samples at voxel centres.
void markBrick(bool hit, bool thin) {
    if (hit) atomicOr(activeBrick, thin ? 0x10001u : 1u);
    barrier();
    if (gl_LocalInvocationIndex == 0 && activeBrick != 0u) {
        uint index = gl_WorkGroupID.y * gl_NumWorkGroups.x + gl_WorkGroupID.x;
        atomicOr(impacts[index], activeBrick << gl_WorkGroupID.z);
    }
}
#else
// The column must include every voxel touched by a trilinear sample, even
// on the partial tiles at the bottom. Return zero for an empty ray.
vec2 occupied(vec2 uv, ivec3 grid, out bool thin) {
    ivec2 at = ivec2(floor(uv * grid.xy - .5));
    ivec2 lo = max(at, ivec2(0)) / 8;
    ivec2 hi = min(at + 1, grid.xy - 1) / 8;
    int stride = (grid.x + 7) / 8;
    uint mask = impacts[lo.y * stride + lo.x] | impacts[lo.y * stride + hi.x] |
                impacts[hi.y * stride + lo.x] | impacts[hi.y * stride + hi.x];
    thin = (mask >> 16u) != 0u;
    mask &= 0xffffu;
    if (mask == 0u) return vec2(0.);
    return clamp((vec2(findLSB(mask), findMSB(mask)) * 4. + vec2(-1., 5.)) / float(grid.z), 0., 1.);
}
#endif
