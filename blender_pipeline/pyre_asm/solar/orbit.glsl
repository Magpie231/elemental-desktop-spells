const vec3 pigments[3] = vec3[](vec3(2.86, .29, .01), vec3(.026, .57, 1.81), vec3(.064, 1.33, .62));
const vec3 hot[3] = vec3[](vec3(4.7, 2.06, .24), vec3(.48, 2.73, 4.88), vec3(1.37, 3.57, 2.19));
const vec3 pearlLight = vec3(1.34, 1.73, 2.68);
// The projected orbit is 0.67 times as tall as it is wide. The near side
// grows and drops downwards. The three masses approach z=0 as they merge.
float orbDepth(int i) {
    return -137. * sin(cue.body[i].w) * fall(0., 20., age);
}
