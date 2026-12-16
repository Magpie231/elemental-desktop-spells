// Signed concentration in the fourth volume channel. Positive wisps scatter
// light, negative ones absorb it. Both travel with the same gas on the next tick.
float oval(vec3 p, vec3 radii) {
    vec3 q = p / radii;
    return length(q) - 1.;
}
float mergeSoft(float a, float b, float k) {
    float h = sat(.5 + .5 * (b - a) / k);
    return mix(b, a, h) - k * h * (1. - h);
}
float capsule(vec3 p, vec3 a, vec3 b, float radius) {
    vec3 d = b - a;
    return length(p - a - sat(dot(p - a, d) / dot(d, d)) * d) - radius;
}

float revenant(vec3 world, vec4 curls, vec4 grain) {
    vec4 anchor = cue.body[2];
    float t = tick * .037;
    float wake = age < 0. ? 1. : fall(2., 13., age);
    float reveal = .5 + .5 * cos(.053 * (cue.body[1].x - 87.));
    float amount = ramp(.31, .82, energy) * wake * fall(0., 10., -cue.phase.w);
    amount *= ramp(.15, .81, reveal);
    amount = amount * amount;
    if (amount <= 0.) return 0.;
    vec3 p = world - vec3(anchor.xy, 97.);
    if (abs(p.x) > 169. || abs(p.y) > 173.) return 0.;
    p /= vec3(112., 115., 64.) * (.84 + .16 * energy + .065 * cue.body[1].y);
    p.xy = turn(p.xy, .1 * sin(t * .74) - .054);
    p.xz = turn(p.xz, .38 * sin(t * 1.26 + .39));
    p.yz = turn(p.yz, -.19 + .14 * cos(t * .87));
    // Rising eddies disturb the outline first. The hollows linger just long
    // enough to read as the jaw opens and the shock reaches the temples.
    float tearing = .061 * max(age, 0.) + .191 * (1. - amount);
    vec3 n = lattice(1.81 * p + vec3(0., 1.3 * t, .52 * t)).xyz;
    vec3 f = lattice(5.1 * p + .66 * n + vec3(.17 * t, 1.7 * t, -.33 * t)).xyz;
    p += (.063 + tearing) * n + (.029 + .4 * tearing) * f + .023 * grain.xyz;
    p.x = abs(p.x);
    // Cranium, temple, zygomatic arch, bridge, muzzle and articulated jaw.
    float head = oval(p - vec3(0, -.37, .05), vec3(.743, .699, .8)) * .74;
    head = mergeSoft(head, oval(p - vec3(.33, -.047, -.33), vec3(.36, .38, .39)) * .34, .115);
    head = mergeSoft(head, oval(p - vec3(.525, .213, -.31), vec3(.188, .139, .307)) * .17, .078);
    head = mergeSoft(head, oval(p - vec3(0, .358, -.467), vec3(.382, .231, .34)) * .25, .135);
    float brow = capsule(p, vec3(.077, -.126, -.703), vec3(.568, -.242, -.517), .092);
    head = mergeSoft(head, brow, .059);
    head = mergeSoft(head, capsule(p, vec3(0, -.147, -.67), vec3(0, .247, -.715), .1), .047);
    float openJaw = .057 + .136 * (.5 + .5 * cos(1.54 * t)) + .041 * max(age, 0.);
    float jaw = capsule(p, vec3(.572, .276, .09), vec3(.341, .682 + openJaw, -.426), .099);
    jaw = mergeSoft(jaw, oval(p - vec3(0, .694 + openJaw, -.489), vec3(.393, .117, .219)) * .131, .105);
    head = min(head, jaw);
    float toothX = mod(p.x + .045, .09) - .045;
    vec3 tooth = vec3(toothX, p.y - .525 - .127 * p.x, p.z + .724 - .97 * sq(p.x));
    float teeth = max(oval(tooth, vec3(.045, .097, .078)) * .068, p.x - .356);
    tooth.y -= .139 + openJaw - .35 * p.x;
    tooth.z -= .054;
    teeth = min(teeth, max(oval(tooth, vec3(.041, .093, .072)) * .061, p.x - .347));
    head = mergeSoft(head, teeth, .013);
    // A wedge-shaped nasal cavity and tilted, rounded sockets continue into
    // the skull instead of being drawn as marks on the front surface.
    vec3 eye = p - vec3(.343, .039, -.661);
    eye.xy = turn(eye.xy, .173);
    float socket = oval(eye, vec3(.207, .181, .43)) * .21;
    float nose =
        max(max(p.x - (.064 + .297 * (p.y - .074)), .064 - p.y), p.y - .365 + .025 * cos(30. * p.x));
    nose = max(nose, abs(p.z + .69) - .28);
    float hollow = min(socket, nose);
    head = max(head, -hollow);
    float bone = fall(-.007, .047, head);
    float dark = fall(.0, .031, hollow) * fall(-.21, .11, eye.z);
    float silence = oval(p - vec3(0, .59 + .55 * openJaw, -.41), vec3(.367, .096 + openJaw * .51, .37));
    dark = max(dark, fall(-.24, .02, silence));
    float plume = fall(.03, .231, head) * sat(.38 + .36 * f.x + .67 * n.y);
    float erode = sat(.84 + .55 * n.z + .4 * f.x + .32 * grain.w + .21 * curls.y);
    float form = bone * (.71 + .36 * erode + .46 * grain.y + .57 * curls.w) + .23 * plume;
    form *= mix(1., erode, ramp(.32, .93, abs(p.y)));
    return (form - 2.03 * dark) * amount;
}

// A windblown cowl, an empty face and strips of billowing cloth. The figures
// rise in sequence and turn to follow the gust, with independent joint angles.
float wanderer(vec3 p, float time, float side, vec3 noise0, float index) {
    p.xy = turn(p.xy, side * (.29 + .23 * sin(time)));
    p.xy += noise0.xy * (.027 + .08 * max(0., p.y));
    p.x += .047 * sin(4.8 * p.y + time) + (.18 + .075 * sin(time)) * p.y * p.y * side;
    p.xz = turn(p.xz, side * (.44 + .27 * sin(.64 * time)));
    vec3 head = p - vec3(0, -.41, -.14);
    head.xy = turn(head.xy, -side * (.31 + .12 * sin(time)));
    head.yz = turn(head.yz, -.37 + .15 * cos(time));
    float hood = oval(head - vec3(-side * .04, -.031, .036), vec3(.226, .327, .286)) * .28;
    float face = oval(head - vec3(.022 * side, -.016, -.217), vec3(.169, .268, .257)) * .17;
    float shroud = max(hood, -face);
    float chest = oval(p - vec3(0, .174, .07), vec3(.188, .534, .21)) * .281;
    float mantle = capsule(p, vec3(-.303, -.07, .095), vec3(.34, -.071, .114), .106);
    shroud = mergeSoft(shroud, mergeSoft(chest, mantle, .14), .074);
    for (int i = 0; i < 2; i++) {
        float signX = i == 0 ? -1. : 1.;
        float k = .49 + .37 * sin(time * .83 + signX * 1.2);
        vec3 shoulder = vec3(signX * .259, -.052, .077);
        vec3 elbow = vec3(signX * (.49 + .17 * k), .18 - k * .44, -.041);
        vec3 palm = vec3(signX * .93, .37 - .57 * k, -.31);
        if (signX == side && index != 2.) {
            elbow.y -= .17;
            palm = vec3(signX * (.97 + .14 * k), -.54 - .38 * k, -.46);
        }
        shroud = mergeSoft(shroud, capsule(p, shoulder, elbow, .063), .12);
        shroud = mergeSoft(shroud, capsule(p, elbow, palm, .043), .079);
        vec3 wrist = palm - .063 * normalize(palm - elbow);
        float reach = oval(p - wrist, vec3(.097, .066, .064)) * .073;
        shroud = mergeSoft(shroud, reach, .045);
        // The undersides of the sleeves shred into filaments.
        float fold = abs(p.x) - (.37 + .18 * sin(time + .74 * p.y) * sin(p.y * 3.));
        float ribbon = length(vec2(fold, p.z + .046 + .13 * cos(p.y * 4.))) - .026;
        ribbon = max(ribbon, max(-p.y, p.y - (1.08 + .48 * sin(time + signX))));
        shroud = mergeSoft(shroud, ribbon, .075);
    }
    float folds1 = sin(26. * p.x + 4. * p.y + 1.61 * time);
    float shawl = oval(p - vec3(0, .511, .082), vec3(.183 + .076 * noise0.x, .918, .17)) * .23;
    shroud = mergeSoft(shroud, shawl + .043 * folds1, .089);
    float wisps = sat(.31 + .53 * noise0.z + .23 * folds1 + .38 * noise0.y);
    float material = fall(-.011, .043, shroud);
    float veil = fall(.03, .16, shroud) * wisps;
    float hollow = fall(-.023, .014, face);
    float hoodLight = fall(-.26, -.042, p.y);
    return (material * (.72 + .25 * noise0.y) * mix(.69 + .52 * wisps, .32 + wisps, hoodLight) +
            .26 * veil - 2.08 * hollow) *
           fall(.23, 1.67, p.y);
}
float souls(vec3 world, vec4 curls, vec4 grain) {
    if (age < 0. || age > 97.) return 0.;
    float v = 0.;
    for (int j = 0; j < 3; j++) {
        float k = float(j), t = age - 13. * k;
        float born = ramp(6., 24., t) * fall(31., 63., t);
        if (born <= 0.) continue;
        float side = j == 1 ? -1. : 1.;
        vec2 home = center + axis * ((k - 1.) * 227. + 2.21 * t);
        home += vec2(side * 29. * sin(t * .095 + 2. * k), -3.33 * t - 15. - (k == 1. ? 52. : 0.));
        vec3 p = world - vec3(home, 83. + 26. * k);
        if (abs(p.x) > 184. || p.y < -184. || p.y > 217.) continue;
        p /= vec3(78., 98., 71.) * (k == 1. ? 1.29 : k == 2. ? .87 : 1.04);
        float phase = 1.34 * k + .066 * t;
        p.xy += .41 * grain.xy * (1. - born) + .052 * curls.zw;
        vec3 f = lattice(p * 3.1 + vec3(.11 * t, .053 * t, phase)).xyz;
        v += wanderer(p, phase, side, f, k) * born;
    }
    return v;
}
