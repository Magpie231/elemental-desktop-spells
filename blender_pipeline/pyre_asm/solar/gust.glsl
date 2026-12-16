// Local coordinates travel with the slash. The two free vortices leave the
// moving front at slightly different speeds, then drift with its wake.
vec2 wakeCenter(float side, float t) {
    float drift = 1. - exp2(-.043 * t);
    float x = side * (336. + 102. * drift) + 3.28 * t;
    return vec2(x, 5. - 2.94 * t + side * (13. + 24. * sin(.086 * t + .4)));
}
vec2 wingSpace(vec2 delta) {
    return vec2(dot(delta, axis), dot(delta, normal(axis)));
}
float wingBend(float u, float t) {
    return (1. - u * u) * (142. - 3.1 * t) - 69.;
}
