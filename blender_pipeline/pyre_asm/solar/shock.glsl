// Two surfaces travel together. The faster pressure jump is nearly spherical.
// The incandescent contact behind it is broken up by jets and shear.
float contactRadius(float radius, float radial, float a) {
    float petal = .046 * sin(6. * a + .51 * radial) + .02 * sin(19. * a + .33 * radial);
    return radius * (.745 + .091 * radial + petal);
}
float contactNoise(vec2 direction, float distance0) {
    return folds(direction * 12. + vec2(.004 * distance0, -.021 * distance0), tick * .024);
}
