// Optional review set. Lighting and reflections respond to this frame of
// the actual spell. This pipeline has no surface or desktop capture input.
#include "field.glsl"
#include "sky.glsl"
#include "terrain.glsl"
#include "lake.glsl"
layout(binding = 19) uniform sampler2D lake;
float levelAt(vec2 uv) {
    vec4 state = textureLod(lake, uv, 0.);
    return state.x + fract(tick) * state.y;
}

// Fragments lifted out of the contact foam. Stratify the sources in
// horizontal cells. Each source has a fixed period and changes its launch
// direction and height on each cycle.
float sprayAt(vec2 p, float lineY) {
    float total = 0.;
    for (int i = 0; i < 3; ++i) {
        float u = p.x * .123 + float(i) * .37;
        uint h = hash(uint(floor(u)) + 48231u * uint(i) + seed);
        float time = (tick * (.042 + .029 * rand(h)) + rand(h + 1));
        float phase = fract(time);
        h = hash(h + uint(floor(time)));
        float rise = 24. * (.14 + sq(rand(h + 2)));
        float flight = 4. * rise * phase * (1. - phase);
        float width = .27 + .52 * sq(rand(h + 3));
        float lateral = (.47 - .94 * rand(h + 4)) * (2. * phase - 1.);
        vec2 q = vec2((fract(u) - .5 - lateral) / .123, p.y - lineY + flight);
        q.y /= 1. + .039 * rise * abs(2. * phase - 1.);
        float radius = max(width, .84 * 1280. / cue.body[0].w);
        float r2 = dot(q, q) / sq(radius);
        total += sq(width / radius) * (exp2(-2. * r2) + .063 * exp2(-r2 * .17)) * (1.2 - 1.05 * phase);
    }
    return total;
}
vec3 ridgesAt(float x) {
    float t = clamp((x + terrainBorder) * terrainScale(), 0., float(heights.length() - 1));
    int i = min(int(t), heights.length() - 2);
    return mix(heights[i].xyz, heights[i + 1].xyz, t - float(i));
}
vec3 skyAbove(vec2 uv, vec3 irradiance) {
    float m = skyline - uv.y;
    float dist = abs(uv.x - .5);
    float s = tick * .0009;
    vec2 p = uv * vec2(6.7, 7.8);
    float disturbance = folds(p + vec2(s, 0.), 17.7 + .24 * s);
    float f = folds(2.48 * p + .64 * disturbance - vec2(s, 0.), 5.7 + .12 * s);
    vec3 storm = mix(vec3(.003, .0048, .012), vec3(.027, .043, .074), sat(.28 + 1.14 * uv.y));
    storm *= .49 + .5 * sat(.4 + .63 * disturbance + .31 * f);
    float mist = exp2(-abs(m) * 9.);
    vec3 horizon = vec3(.034, .052, .064) * mist;
    vec3 c = storm + horizon + irradiance * (.047 + .047 * f + .059 * mist);
    c += stars((uv - .5) * vec2(66., 37.), s, .19) * .17 * sat(.68 - .87 * uv.y - .53 * disturbance);
    c += stars((uv - .5) * vec2(144., 81.) + 4., s + .65, .09) * .037 * sat(.59 - .62 * uv.y - .38 * f);
    if (m < .48) {
        // Index the static relief with the current refracted ray. Fog, rock
        // normals and light still respond to this frame's spell.
        vec3 ridges = ridgesAt(uv.x);
        // Progressively closer, darker ridges with atmospheric separation.
        for (int i = 0; i < 3; i++) {
            float k = float(i);
            float above = uv.y - ridges[i];
            float silhouette = ramp(-.0012, .00096, above);
            float haze = exp2(-abs(m) * 8.);
            if (silhouette <= 0.) continue;
            // Faceted basalt catches a thin strip of coloured light. Use a
            // lower frequency normal for the far range and thicker haze.
            vec2 slopePos = vec2(uv.x * 86. + above * 18., uv.y * 42.);
            float vein = folds(slopePos, 6. + k);
            vec4 strata = noise3(slopePos * vec2(2.7, .79) + .69 * vein, 14. + k);
            vec4 stone = noise3(slopePos * vec2(7.4, 2.91) + strata.zw + vein, 17. + k);
            float toward = sign(center.x / 1280. - uv.x);
            float plane = dot(strata.xy, vec2(toward, .64)) + .56 * stone.x - .37 * stone.w;
            float slope = sat(.42 + .74 * vein + .36 * plane + .23 * disturbance);
            float ridgeLight = bell(above * 91.) * sat(.44 + 1.12 * plane);
            float frost = fall(.26, .57, uv.y) * sat(-.43 + .73 * stone.z + .67 * plane);
            vec3 cliff = vec3(.0094, .0142, .0261) * (1. - k * .398) * (.41 + .57 * slope);
            cliff += haze * vec3(.012, .018, .026) * (.61 - .23 * k);
            cliff += vec3(.029, .044, .081) * (frost + .13 * ridgeLight);
            float key = .001 + .028 * sq(slope) + .037 * ridgeLight + .066 * frost;
            cliff += irradiance * key * (1. - .28 * k) * (.72 + .98 * sat(plane));
            c = mix(c, cliff, silhouette);
        }
    }
    return max(c, vec3(0.)) * (1. - .47 * sq(dist * 2.));
}

// Project the foreground onto a low, rippled plane. The three reflection
// lobes use the same six-level light pyramid as the spell's optical scatter.
vec3 shoreline(vec2 uv, vec3 key, float shock) {
    float y = max(.0001, uv.y - skyline);
    float distance0 = .15 / (y + .008);
    vec2 p = vec2((uv.x - .5) * 3., .87) * distance0;
    float t = tick * .0064;
    vec4 stone = noise3(p * 4., 75.);
    float rock = folds(p * 7.4 + stone.xy, 22.);
    float flats = fall(-.25, .19, rock - .31 + .53 * stone.x);
    float wet = mix(.071, 1., flats);
    vec4 swell = noise3(p * vec2(6., 16.) - vec2(.26, -.53) * t, 1. + t * .23);
    vec4 chop = noise3(p * vec2(43., 107.) + 1.32 * swell.yx + vec2(.24, .83) * t, t * .49);
    vec4 fine = noise3(p * vec2(214., 426.) + chop.wz, t * 1.44);
    float hot = bell((uv.x - center.x / 1280.) / .21);
    float slope = dot(vec3(swell.y, chop.w, fine.z), vec3(.51, .56, .33));
    float bias = .67 * swell.w + .51 * chop.y + .36 * fine.y;
    float ripples = sin(131. * p.y + 1.45 * swell.x + 2.6 * chop.x - t * 7.);
    // The blast loads the water, then a slower train of gravity waves
    // disturbs the glints after the atmosphere has cleared.
    float elapsed = spell == 4 ? age - 20. : age;
    float excited =
        (spell == 1 || spell == 4 || spell == 3) ? ramp(.0, 8., elapsed) * fall(23., 92., elapsed) : 0.;
    vec2 footprint = vec2((uv.x - center.x / 1280.) * 1280., (y - .032) * 1970.);
    float distance1 = length(footprint);
    float crest = distance1 - 753. * (1. - exp2(-max(0., elapsed) * .069));
    float train = excited * bell((crest + 114.) / 148.);
    float phase = crest * .092 + 3.91 * swell.z + 1.42 * chop.x;
    float waveSlope = train * (sin(phase) + .38 * cos(1.79 * phase));
    vec2 d = safeUnit(footprint);
    slope += .31 * waveSlope * d.y;
    bias += .25 * waveSlope;
    float crestLight = 0., whitewater = 0., scatter = 0.;
    if (spell == 3 || spell == 2) {
        // Follow the short-wave normals as well as the simulated swell.
        vec2 point =
            (uv * canvas - lakeCorner + chop.xy * vec2(2.44, 1.13) + fine.zw * vec2(.77, .33)) / lakeSpan;
        vec2 stepX = vec2(1.27 / float(textureSize(lake, 0).x), 0.);
        vec2 stepY = vec2(0., 1.27 / float(textureSize(lake, 0).y));
        vec4 response = textureLod(lake, point, 0.);
        vec2 slope0 = vec2(levelAt(point + stepX) - levelAt(point - stepX),
                           levelAt(point + stepY) - levelAt(point - stepY));
        float force = life() * ramp(.0, .047, y) * (spell == 2 ? .31 : 1.);
        float speed = length(slope0);
        float spray = sat(response.w * .53 + 1.31 * speed + .56 * abs(response.y));
        float facet = sat(.48 - 1.31 * slope0.y + 1.43 * slope0.x + .32 * chop.x);
        float salt = sq(sat(.51 + .47 * fine.w + .63 * fine.x + .41 * chop.z));
        crestLight = force * spray * (.016 + .99 * fourth(facet)) * (.61 + .41 * salt);
        whitewater =
            force * sq(sat(response.w)) * (.04 + 1.47 * salt) * ramp(-.16, .53, fine.w + .87 * chop.y);
        scatter = force * sat(2.27 * speed + .27 * response.w);
        slope += 1.73 * slope0.y * force;
        bias += 1.61 * slope0.x * force;
        waveSlope += .83 * slope0.x * force;
    }
    float strength = ramp(.003, .066, y) * (.74 + .36 * bias + .63 * shock);
    float swellX = .013 * swell.x + .021 * chop.y + .006 * fine.x + .028 * d.x * waveSlope;
    vec2 base = vec2(uv.x, 2. * (skyline + .026) - uv.y);
    vec2 mirror = base + strength * vec2(swellX, .14 * slope + .019 * ripples - .047);
    vec3 sharp = textureLod(glow[1], mirror, 0.).rgb;
    vec3 middle = textureLod(glow[3], mirror * .88 + base * .12, 0.).rgb;
    vec3 wide = textureLod(glow[5], mirror * .43 + base * .57 - vec2(0., .074), 0.).rgb;
    float spec = sq(sat(.59 + .45 * bias + .23 * ripples + .13 * chop.x));
    float fres = .079 + .921 * pow(sat(.93 - 1.06 * y + .13 * bias), 5.);
    vec3 water = vec3(.009, .016, .029) * (.24 + .68 * fres + .56 * spec);
    vec3 reflected = sharp * .59 + middle * .34 + wide * .29;
    reflected *= wet * (.15 + .85 * spec) * (.32 + fres) * life();
    float sparkling = sq(sq(sat(.36 + .75 * fine.w + .43 * chop.z)));
    vec3 c = water * (.37 + .63 * wet) + reflected;
    c += key * (.012 + .054 * hot) * (.36 + 1.57 * spec) * (.33 + .67 * wet);
    c += wide * (.29 + fres) * sparkling * life() * wet;
    float lace = sat(.39 + .71 * fine.y + .61 * chop.x);
    vec3 foam = vec3(.031, .057, .107) + .39 * key + .19 * wide * life();
    c += foam * wet * train * lace * sq(sat(.61 + waveSlope));
    vec3 pearl = spell == 3 ? vec3(.52, 1.17, 1.66) : vec3(.37, .82, .75);
    c = c * (1. - .36 * scatter) + wet * pearl * ((spell == 2 ? .29 : .34) * crestLight + .43 * whitewater);
    c += (vec3(.004, .049, .086) + .14 * key) * scatter;
    return c;
}
vec3 shore(vec2 uv, vec3 haze, inout vec3 foreground, inout float coverage) {
    float strength = life();
    vec2 p = uv * canvas;
    vec2 q = p - center;
    float dist = length(q);
    float shock = 0.;
    vec2 warp = vec2(0.);
    if (strength > 0.) {
        vec4 gas = field(p);
        vec4 drift = noise3(p * .022 + vec2(.013, .039) * tick, tick * .027);
        vec4 detail = noise3(p * .084 + drift.zy + tick * .094, tick * .033);
        float depth = sat(.86 * gas.w + .56 * gas.z);
        warp = (drift.xz * 3.2 + detail.zw * 1.64) * depth;
        if (spell == 1 || spell == 4) {
            float t = age - (spell == 4 ? 20. : 0.);
            float decay = age < 0. ? energy : fall(5., 99., t);
            float delta = dist - wave(t);
            float pass0 = ramp(0., 6., t) * fall(18., 51., t);
            shock = bell(delta / 56.) * pass0;
            float lens = 22. * bell(delta / 27.) - 13. * bell((delta + 44.) / 46.);
            warp -= safeUnit(q) * pass0 * lens;
            warp += (6.3 * drift.yz + 2.37 * detail.xy) * decay * fall(119., 618., dist);
        }
        if (spell == 0 && age >= 0.)
            warp += q * bell(dist / 196.) * ramp(2., 16., age) * fall(58., 87., age) * .34;
        uv += strength * warp / canvas;
    }
    if (spell == 3 && age < 16. && uv.y > skyline) {
        float level = waterfall(p.x);
        float depth = p.y - level;
        float fade = fall(0., 16., age) * strength;
        // Keep freehand strokes readable even when the brush is below the horizon.
        float dip = fade * fall(517., 620., center.y);
        vec2 at = (vec2(p.x, level) - lakeCorner) / lakeSpan;
        vec4 wet = textureLod(lake, at, 0.);
        float surf = wet.x + fract(tick) * wet.y;
        vec4 grain = noise3(p * vec2(.17, .091) - tick * vec2(.071, .21), tick * .061);
        float cut = depth + 3.98 * grain.x + 4.6 * surf;
        float underwater = ramp(-2., 13., cut) * dip;
        foreground *= mix(vec3(1.), vec3(.008, .056, .118) * fall(14., 68., cut), underwater);
        coverage *= 1. - .91 * underwater;
        if (abs(depth) < 38. && wet.w > .003) {
            float foam = bell(cut / 5.8) * sq(sat(.44 + .67 * grain.z + .46 * grain.y));
            float contact = fade * sat(wet.w * 1.42 + wet.z);
            float fly = sprayAt(p, level + 1.11 * wet.x) * contact;
            foreground += vec3(.64, 1.39, 1.77) * (.32 * foam * contact + .83 * fly);
        }
    }
    // Integrate a widening cone of the low-frequency light field. This
    // avoids projecting a bright, perfectly vertical column into the clouds.
    vec2 origin = clamp(center / canvas, vec2(.02), vec2(.98));
    float width = .022 + .21 * abs(uv.y - .59);
    vec2 aim = mix(vec2(uv.x, .59), origin, sat(.16 + .48 * abs(uv.y - .59)));
    vec2 delta = vec2(width, .054);
    vec3 indirect = .38 * textureLod(glow[5], aim, 0.).rgb;
    indirect += .23 * textureLod(glow[5], aim - delta, 0.).rgb;
    indirect += .23 * textureLod(glow[5], aim + delta, 0.).rgb;
    indirect += .14 * textureLod(glow[5], mix(aim, origin, .76), 0.).rgb;
    indirect *= strength * edge(dist / 521.);
    vec3 c = uv.y < skyline ? skyAbove(uv, indirect) : shoreline(uv, indirect, shock);
    c += vec3(.004, .007, .009) * bell((uv.y - skyline) / .019);
    c += .037 * haze;
    vec2 off = (uv - .5) * vec2(1.07, .93);
    return c * exp2(-1.52 * dot(off, off));
}
