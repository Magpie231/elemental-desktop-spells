// Reference-space distances and velocities. All radiance is linear Rec.709.
layout(push_constant) uniform Cue {
    vec4 pen;
    vec4 hit;
    vec4 phase;
    vec4 setup;
    vec4 body[4];
}
cue;
#define pointer (cue.pen.xy)
#define motion (cue.pen.zw)
#define center (cue.hit.xy)
#define axis (cue.hit.zw)
#define tick (cue.phase.x)
#define age (cue.phase.y)
#define energy (cue.phase.z)
#define held (cue.phase.w > 0.)
#define spell (int(cue.setup.y))
#define angle (cue.setup.z)
#define seed (uint(cue.setup.w))
const vec2 canvas = vec2(1280, 720);
const float PI = 3.14159265359, TAU = 6.28318530718;
float sat(float x) {
    return clamp(x, 0., 1.);
}
float sq(float x) {
    return x * x;
}
float fourth(float x) {
    return sq(x * x);
}
float ramp(float lo, float hi, float t) {
    return smoothstep(lo, hi, t);
}
float fall(float lo, float hi, float t) {
    return 1. - smoothstep(lo, hi, t);
}
float bell(float x) {
    return exp2(-x * x);
}
float edge(float x) {
    return 1. / (1. + x * x);
}
vec2 normal(vec2 p) {
    return vec2(-p.y, p.x);
}
vec2 unit(float a) {
    return vec2(cos(a), sin(a));
}
vec2 safeUnit(vec2 p) {
    return p * inversesqrt(max(.00001, dot(p, p)));
}
vec2 turn(vec2 p, float a) {
    vec2 cs = unit(a);
    return p * cs.x + normal(p) * cs.y;
}
float polar(vec2 p) {
    return atan(p.y, p.x + 1e-6);
}
float life() {
    if (spell == 4) return fall(116., 165., age);
    return age < 0. ? fall(40., 117., -cue.phase.w) : fall(105., 157., age);
}
float wave(float t) {
    return (1. - exp(-max(t, 0.) * .052)) * (708. + 213. * energy);
}
uint hash(uint a) {
    a ^= a >> 16;
    a *= 0x7feb352du;
    a ^= a >> 15;
    a *= 0x846ca68bu;
    return a ^ (a >> 16);
}
float rand(uint a) {
    return float(hash(a) >> 8) * (1. / 16777216.);
}
