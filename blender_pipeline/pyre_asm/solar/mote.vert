#version 450
#include "common.glsl"
struct Mote {
    vec4 state;
    vec4 dynamics;
    vec4 optics;
};
layout(binding = 6, std430) readonly buffer Cloud {
    Mote motes[];
};
layout(binding = 15) uniform sampler3D medium;
layout(location = 0) out vec2 uv;
layout(location = 1) flat out vec4 pigment;
layout(location = 2) flat out vec4 kind;
const vec3 hues[6] = vec3[](vec3(6, 1, .038), vec3(.06, 2.3, 7), vec3(.48, 5, 2.24), vec3(5, .19, 3.8),
                            vec3(1.8, 1.3, 7), vec3(7, 4.2, 1.1));
void main() {
    Mote m = motes[gl_InstanceIndex];
    if (m.state.z <= 0. || m.optics.z <= .0002) {
        gl_Position = vec4(-2, -2, 0, 1);
        return;
    }
    float f = max(0., m.state.z - fract(tick)) / m.state.w;
    float a = m.optics.x;
    vec2 v = m.dynamics.xy;
    float width = m.dynamics.z * (.5 + .5 * f);
    float power = m.optics.z * (.67 + .33 * cos(a + tick * .38)) * ramp(0., .66, f);
    float type = m.optics.w;
    float tint = m.dynamics.w;
    vec3 c = vec3(1);
    if (spell == 1)
        c = type == 5. ? vec3(5., .05 + .87 * f * f, .008)
                       : vec3(7.7, .17 + 3.7 * f * f * (.29 + .72 * tint), .028 + .74 * fourth(f) * tint);
    else if (spell == 0)
        c = tint > .74 ? vec3(8, 3.5, .71) : vec3(.61, 2.8, 8);
    else if (spell == 2)
        c = type == 6. ? mix(vec3(.55, 1.2, .09), vec3(2.4, 1.28, .085), tint) : vec3(.47, 2.07, 1.67);
    else if (spell == 3)
        c = vec3(0.);
    else
        c = hues[clamp(int(tint), 0, 5)];
    vec2 dir = safeUnit(v + vec2(.0001));
    float pixel = 1280. / cue.body[3].w;
    // Keep small refractive beads and the folding leaf geometry separate.
    bool streak = spell != 3 && type != 6.;
    float radius = streak ? width : max(.55 * pixel, width);
    if (!streak) power *= width / radius;
    float reach = length(v) * (type == 3. ? .13 : .3 + .52 * m.optics.y);
    if (type == 8.) {
        reach *= .66;
        c = mix(vec3(4.83, .27, .005), vec3(9.47, 4.12, .48), f * f);
        power *= .57 + .66 * abs(sin(a + .21 * tick));
    }
    vec2 position = m.state.xy + fract(tick) * v;
    // Near sparks travel faster in screen space. The far ones need to
    // traverse the intervening volume, including the signed silhouettes.
    float depth = m.optics.y;
    if (cue.body[0].w > 0. && (spell == 1 || spell == 2)) {
        float length0 = .96 - .91 * depth;
        float extinction = 0.;
        for (int i = 0; i < 4; i++) {
            vec3 ray = vec3(position / canvas, (float(i) + .5) * .25 * length0);
            vec4 gas = textureLod(medium, ray, 0.);
            extinction += gas.y + 2.19 * abs(gas.w);
        }
        power *= exp2(-1.19 * extinction * length0);
    }
    // Lens blur increases towards the camera. Conserve flux as the footprint
    // widens, including the cylindrical part of a moving spark.
    float blur = type == 6. ? 0. : ramp(.905, .999, depth) * ramp(.61, 1.45, radius);
    float iris = radius + 4.31 * blur;
    // Convolving the Gaussian streak with a one-pixel box adds about
    // 0.58 px² to its squared radius. Keep even the thinnest fast trails
    // just over a pixel wide at half maximum to avoid dotted diagonals.
    if (streak) iris = sqrt(max(1.45 * sq(pixel), sq(iris) + .58 * sq(pixel)));
    power *= radius * (radius + reach) / (iris * (iris + reach));
    radius = iris;
    if (type == 6.) {
        dir = unit(a + tick * .087);
        reach = radius * 3.5;
        radius *= .35 + .68 * abs(cos(tick * .14 + a * 3.));
    }
    uv = vec2(gl_VertexIndex & 1, gl_VertexIndex >> 1) * 2. - 1.;
    vec2 p = position + dir * (uv.x * (radius + reach * .5) - reach * .5) + normal(dir) * uv.y * radius;
    gl_Position = vec4(2. * p / canvas - 1., 0, 1);
    // A water fragment receives the local-to-screen tangent and radius
    // instead of a constant colour so the key stays fixed as a bead tumbles.
    pigment = vec4(spell == 3 ? vec3(dir, radius) : c, power);
    kind = vec4(type, reach / radius, a, blur);
}
