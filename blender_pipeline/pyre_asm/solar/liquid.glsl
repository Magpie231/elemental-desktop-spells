const vec3 abyss = vec3(.002, .022, .068);
const vec3 aqua = vec3(.019, .66, .82);
const vec3 sky = vec3(.27, .68, 1.19);
const vec3 pearl = vec3(1.44, 1.84, 2.1);

// A cool sky, a narrow overhead strip and a low warm key reflected in the water.
// Shape the highlights with roughness, rather than changing the surface colour.
vec3 studioLight(vec3 dir, float smoothness) {
    float horizon = fall(.01, .39, abs(dir.y + .13));
    float strip = bell((dir.y + .56) * mix(7., 42., smoothness));
    float key = pow(max(0., dot(dir, vec3(-.661, -.68, .316))), mix(13., 97., smoothness));
    float rim = pow(max(0., dot(dir, vec3(.86, .45, .24))), mix(17., 106., smoothness));
    return sky * (.002 + .084 * horizon + .035 * max(-dir.y, 0.)) +
           pearl * (strip * (.054 + .69 * sat(-dir.x)) + 7.7 * key) + vec3(3.6, 2.7, 1.6) * rim;
}
vec3 liquid(vec3 n, float depth, float roughness, float caustic) {
    vec3 view = vec3(0., 0., -1.);
    vec3 ref = reflect(view, n);
    vec3 refr = refract(view, n, .751);
    vec3 trans = exp2(-depth * vec3(7.6, 2.17, .84));
    float fresnel = .021 + .979 * pow(1. - sat(n.z), 5.);
    vec3 under = mix(abyss, aqua, .21 * sat(.33 - refr.y));
    vec3 c = under * trans + vec3(.0003, .006, .038) * (1. - trans);
    c += sky * (.008 + .064 * caustic) * depth * sat(.62 + refr.y);
    return c * (1. - fresnel) + studioLight(ref, 1. - roughness) * (.33 + fresnel * 1.86);
}
