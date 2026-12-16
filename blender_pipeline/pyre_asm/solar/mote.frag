#version 450
layout(location = 0) in vec2 uv;
layout(location = 1) flat in vec4 pigment;
layout(location = 2) flat in vec4 kind;
layout(location = 0) out vec4 color;
void main() {
    float d = dot(uv, uv);
    float q = max(0., 1. - d);
    vec3 c = pigment.rgb;
    float m = q * q * (.67 + .46 * uv.x);
    if (kind.x == 6.) {
        float y = uv.y + .24 * sin(uv.x * 3. + kind.z);
        m = smoothstep(.0, .24, 1. - uv.x * uv.x - abs(y)) *
            (.37 + .62 * abs(y) + .8 * exp2(-140. * y * y));
    } else if (kind.y > 1.) {
        float t = uv.x * .5 + .5;
        m = max(m, exp2(-5. * uv.y * uv.y) * min(1., (1. - t) * (kind.y + 2.)) * t * t);
    }
    if (kind.w > 0.) {
        vec2 p = abs(uv);
        float iris = max(p.y, dot(p, vec2(.8660254, .5)));
        float border = 1. - smoothstep(.72, .97, iris);
        float rim = max(0., 1. - abs(iris - .733) * 9.);
        m = mix(m, border * (.27 + .18 * rim), kind.w);
    }
    color = vec4(c * pigment.a * m, 0.);
}
