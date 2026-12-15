// Shared by the fluid_*.comp passes.
//
// The grid is half the hero output (1920x1080 for a 3840x2160 output).
// Velocity is stored in hero pixels per second, density and heat are
// dimensionless. `mask` is 1 inside solid colliders (window rects).

ivec2 clampCell(ivec2 c, ivec2 size) {
    return clamp(c, ivec2(0), size - 1);
}

bool solidAt(sampler2D mask, ivec2 c, ivec2 size) {
    // Outside the grid is open: smoke may leave the screen.
    if (any(lessThan(c, ivec2(0))) || any(greaterThanEqual(c, size))) return false;
    return texelFetch(mask, c, 0).r > 0.5;
}
