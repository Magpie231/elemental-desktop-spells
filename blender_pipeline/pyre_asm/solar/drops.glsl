// Wave field occupies a 1216 x 1216 reference-space patch on the receiving
// plane. A flood of fragments can hit one cell, so accumulate integer impulses.
const uint sideLength = 512u;
const float pitch = 2.375;
const float foreshorten = 4.32;
vec2 impactPoint(vec2 q) {
    return vec2(.5 * float(sideLength)) + q / pitch;
}
