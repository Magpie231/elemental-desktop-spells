vec3 stars(vec2 p, float time, float density0) {
    vec2 cell = floor(p);
    uint h = hash(uint(int(cell.x)) + 65537u * uint(int(cell.y)));
    vec2 local = fract(p) - .5 - .72 * vec2(rand(h) - .5, rand(h + 2) - .5);
    float brightness = rand(h + 6);
    float area = dot(local, local);
    float dot0 = exp2(-area * (1200. - 1070. * pow(brightness, 9.)));
    float glint = exp2(-min(sq(local.x), sq(local.y)) * 2900. - area * 27.);
    float flare = pow(brightness, 18.);
    float energy0 =
        (dot0 * (.37 + 2. * flare) + glint * .84 * flare) * (.72 + .26 * cos(time * 3. + brightness * 63.));
    return mix(vec3(.31, .55, 1.35), vec3(1.45, .94, .61), rand(h + 1)) * energy0 *
           ramp(1. - density0, 1., brightness);
}
