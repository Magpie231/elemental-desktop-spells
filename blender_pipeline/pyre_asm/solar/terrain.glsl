// One height per mountain range. Both passes derive the same spacing from
// the bound storage buffer, including the margin on each side of the view.
const float skyline = .714, terrainBorder = .125;
#ifdef BUILD_TERRAIN
layout(binding = 6, std430) writeonly buffer Relief {
#else
layout(binding = 6, std430) readonly buffer Relief {
#endif
    vec4 heights[];
};
float terrainScale() {
    return float(heights.length() - 1) / (1. + 2. * terrainBorder);
}
