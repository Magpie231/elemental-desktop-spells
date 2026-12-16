#include "pyre.hpp"
#include <algorithm>
namespace {
constexpr float tau = 6.28318530718f;
float sat(float t) {
    return std::clamp(t, 0.f, 1.f);
}
float ease(float t) {
    t = sat(t);
    return t * t * (3 - 2 * t);
}
Vec unit(float a) {
    return {cosf(a), sinf(a)};
}
Vec side(Vec d) {
    return {-d.y, d.x};
}
Vec crown(float angle, float t) {
    float speed = 1 - expf(-t * .067f);
    float radius = 45 + (250 + 23 * cosf(angle * 5)) * speed;
    float peaks = powf(.5f + .5f * sinf(11 * angle + 1.28f * sinf(4 * angle)), 2);
    float lift = std::max(0.f, t * (14 - .32f * t)) *
                 (.43f + (.56f + .44f * cosf(angle * 3)) * peaks + .21f * cosf(angle * 7));
    return {radius * cosf(angle), .29f * radius * sinf(angle) - lift};
}
} // namespace
void Pyre::demo(int frame) {
    if (mode == Spell::Confluence) {
        float t = frame / 60.f;
        step({640 + 68 * sinf(t * 2), 360 + 43 * sinf(t * 3)}, true, frame == 158);
        return;
    }
    float t = std::min(frame / 96.f, 1.f);
    Vec p{120 + 520 * t + 520 * sinf(t * 3.14159f),
          370 - 146 * sinf(t * 11.9f - .52f) * (1 - .95f * powf(t, 12))};
    if (mode == Spell::Rift) {
        p = {640 + 144 * sinf(t * 2 * tau), 360 - 242 * sinf(t * tau)};
    } else if (mode == Spell::Water) {
        p = {140 + 500 * t + 492 * sinf(3.14159f * t), 388 - 124 * sinf(10 * t) + 68 * t * t};
    } else if (mode == Spell::Wind) {
        p = {154 + 512 * t + 474 * sinf(3.14159f * t),
             365 + 159 * sinf(11.6f * t - .65f) + (154 * ease((t - .64f) / .31f))};
    }
    step(p, frame <= 96, frame == 96);
}

void Pyre::channel(Vec p, Vec motion) {
    int n = std::clamp(1 + int(motion.length() / 5), 1, 60);
    Vec normal = side(heading);
    for (int j = 0; j < n; j++) {
        float f = (j + 1.f) / n;
        Vec q = p - motion * (1 - f);
        for (int k = -1; k <= 1; k++) {
            float a = (tick + f) * .19f + k * 2.0944f;
            if (mode == Spell::Wind) {
                Vec d = normal * (sin(a) * 33 + 14 * k);
                stamp(q + d, 19 + 9 * cosf(a), motion * .37f + normal * cosf(a) * 6, .18f, .33f,
                      3.4f * sinf(a));
            } else if (mode == Spell::Water) {
                stamp(q + normal * (sinf(a) * 18), 22 + random() * 8,
                      motion * .21f + normal * cosf(a) * 2, 1.45f + .6f * cosf(a), .12f, 1.3f * sinf(a));
            } else {
                stamp(q + normal * (sinf(a) * 8), k == 0 ? 14 : 9, motion * .025f, k == 0 ? 1.93f : 1.2f,
                      .17f, 1.2f * k);
            }
        }
    }
    const int particles = hostSparks(mode == Spell::Wind ? 6 : 20, 7);
    for (int j = 0; j < particles; j++) {
        Vec ray = unit(random() * tau);
        float f = random();
        spark(p - motion * random() + ray * random() * 24,
              motion * (.06f + .21f * random()) + ray * (1 + random() * 4),
              .35f + f * f * (mode == Spell::Water ? 3.4f : 1.35f), 18 + random() * 54);
        if (mode == Spell::Water) {
            sparks.back().weight = 3.7f;
            sparks.back().coupling = .025f;
        }
    }
}
void Pyre::strike(Ignition s) {
    float t = s.age;
    Vec p = s.pos;
    if (mode == Spell::Water) {
        // A spreading sheet with individual fingers and ballistic spray.
        if (t > 45)
            return;
        float f = ease((45 - t) / 19);
        for (int j = 0; j < 154; j++) {
            float a = j * tau / 154;
            Vec q = crown(a, t);
            Vec v = crown(a, t + 1) - q;
            stamp(p + q, 8 + random() * 14, v, 1.13f * f, .08f * f, 2.53f * sinf(13 * a));
            if (t < 24 && random() < .18f) {
                float r = random();
                spark(p + q, v * (.51f + random() * .75f) + Vec{(random() - .5f) * 6, -random() * 6},
                      .46f + 3.6f * r * r, 21 + random() * 44);
                auto& drop = sparks.back();
                drop.coupling = .008f;
                drop.weight = 5.4f;
            }
        }
        return;
    }
    if (mode == Spell::Wind) {
        if (t > 32)
            return;
        Vec axis = s.axis, n = side(axis);
        float f = ease(1 - t / 33);
        for (int i = -45; i <= 45; i++) {
            float u = i / 45.f;
            Vec q = p + axis * (u * 389 + 2 * t) + n * ((1 - u * u) * (112 - 5 * t) - 54);
            stamp(q, 11 + 11 * random(), axis * 6 + n * (u * 7 - 4), .16f * f, .165f * f,
                  5 * sinf(11 * u + t * .1f));
            if (t < 12 && random() < .47f)
                spark(q, axis * (3 + 14 * random()) + n * (random() - .64f) * 15, .65f + random() * 3.8f,
                      26 + random() * 59);
        }
        return;
    }
    // The two edges of the tear peel apart, shedding charged particles.
    float open = ease(t / 16) * ease((75 - t) / 28);
    if (t >= 75)
        return;
    for (int j = -38; j <= 38; j++) {
        float u = j / 38.f, edge = 1 - u * u;
        float z = 218 * u;
        float twist = 12 * sinf(u * 8 - t * .18f) + 4 * sinf(32 * u + t * .24f);
        for (float k : {-1.f, 1.f}) {
            Vec q = p + Vec{edge * (k * (open * 123 + 5) + twist), z};
            float f = sqrtf(edge) * ease((75 - t) / 24);
            stamp(q, 14 + 16 * random(), {k * 4, k * 6}, 1.06f * f, .11f * f, 3 * k);
            stamp(q, 8 + random() * 7, {k * 2, k * 4}, 2.21f * f, .04f * f, k);
            if (random() < .075f * f) {
                spark(q, {k * (2 + random() * 11), u * 5 + random() * 7 - 4}, .32f + random() * 1.67f,
                      17 + random() * 45);
            }
        }
    }
}
void Pyre::mote(const Spark& s) {
    float f = s.age / s.life, fade = ease(1 - f);
    Vec p = s.body.pos;
    float r = s.radius * (1 - .52f * f), a = s.phase + .17f * s.age;
    if (mode == Spell::Confluence) {
        constexpr RGB hue[] = {{7, 1.23f, .032f}, {.12f, 2.68f, 7}, {.7f, 6, 3.4f},
                               {5, .22f, 4},      {2.1f, 1.8f, 7},  {7, 4.8f, 1.2f}};
        RGB c = hue[s.tint] * (fade * (.71f + .27f * cosf(a)));
        streak(p, p, 1.35f * r, c * 2.4f);
        streak(p, s.tail[0], r, c * .7f);
        streak(s.tail[0], s.tail[2], .69f * r, c * .24f);
        if (r > 1.7f) {
            Vec q = unit(s.phase) * 4 * r;
            streak(p - q, p + q, .83f, c * .57f);
            streak(p - side(q), p + side(q), .82f, c * .3f);
        }
    } else if (mode == Spell::Water) {
        // Refracted foot and a paired upper glint on the individual beads.
        Vec d = s.body.v * .18f;
        streak(p - d, p, r * 1.35f, RGB{.018f, .29f, .6f} * fade);
        streak(p + Vec{0, .45f * r}, p + Vec{.4f * r, .45f * r}, .68f * r, RGB{.37f, 2, 3} * fade);
        Vec light = p - Vec{.36f * r, .38f * r};
        streak(light, light, .52f * r, RGB{7, 9, 10} * fade);
    } else if (mode == Spell::Wind) {
        if (r > 1.6f && s.phase > 3.1f) {
            Vec u = unit(a) * r * 2.3f, v = side(u) * (.39f * cosf(a * 2));
            for (int i = -3; i <= 3; i++) {
                float k = i / 3.f;
                Vec q = p + u * k;
                streak(q - v * (1 - k * k), q + v * (1 - k * k), r * .62f,
                       RGB{.6f, .92f, .14f} * (fade * (.53f + .4f * k)));
            }
            streak(p - u, p + u, .65f, RGB{1.7f, 1.4f, .28f} * fade);
        } else
            streak(p, s.tail[2], r * .78f, RGB{.62f, 1.85f, 1.65f} * (fade * .46f));
    } else {
        RGB c = (s.phase > 4.7f ? RGB{5, 2.7f, .67f} : RGB{.37f, 2.4f, 7}) * fade;
        streak(p, p, r * 1.48f, c * 2);
        streak(p, s.tail[1], r * .74f, c * .53f);
        if (r > 1.45f) {
            Vec q = {4.f * r, 0};
            streak(p - q, p + q, .64f, c * .65f);
            streak(p - side(q), p + side(q), .58f, c * .34f);
        }
    }
}
void Pyre::ornament(Ignition s) {
    float t = s.age;
    Vec p = s.pos;
    if (mode == Spell::Water) {
        // Perspective-compressed wave fronts moving out from the landing.
        for (int j = 0; j < 5; j++) {
            float u = t - 5 * j;
            if (u < 0)
                continue;
            float r = 58 + 422 * (1 - expf(-u * .045f));
            auto point = [&](float a) {
                float d = r + 2.5f * sinf(a * 7 + t * .19f) + 1.5f * sinf(31 * a + t * .09f);
                return p + Vec{d * cosf(a), d * .235f * sinf(a)};
            };
            for (int i = 0; i < 512; i++) {
                float a = i * tau / 512;
                float k = ease(1 - u / 64) * ease(u / 7) * (.5f + .5f * sinf(a * 7 + u * .09f)) *
                          (.71f + .29f * sinf(a * 43));
                streak(point(a), point(a + tau / 512), 1.7f, RGB{.41f, 1.8f, 2.9f} * k);
            }
        }
        return;
    }
    if (mode == Spell::Wind) {
        Vec axis = s.axis, n = side(axis);
        float fade = ease(t / 6) * ease((43 - t) / 29);
        for (int k = 0; k < 13; k++) {
            auto point = [&](float u) {
                float bend = (1 - u * u) * (148 - 4 * t + k * 6) - 68;
                return p + axis * (u * 442 + 3 * t - 42 + 8 * k) +
                       n * (bend + 16 * sinf(5 * u + .42f * k + t * .098f) - k * 5);
            };
            for (int i = -160; i < 160; i++) {
                float u = i / 160.f;
                float f = fade * (1 - u * u) * (.45f + .55f * cosf(k + u * 6 + t * .09f));
                if (f > 0)
                    streak(point(u), point(u + 1 / 160.f), k == 0 ? 2.8f : 1.15f,
                           RGB{.88f, 2.9f, 2.23f} * (f * (k == 0 ? 3 : .95f)));
            }
        }
        return;
    }
    float f = ease(t / 14) * ease((96 - t) / 40);
    float r = 258 * (.64f + .36f * ease(t / 32));
    auto orb = [&](float a, float k) { return p + unit(a) * (k * r); };
    RGB gold = RGB{4.1f, 2.1f, .64f} * f, ice = RGB{.46f, 2.36f, 7} * f;
    for (int j = 0; j < 3; j++) {
        float spin = (j == 1 ? -1 : 1) * t * .009f;
        for (int i = 0; i < 800; i++) {
            float a = i * tau / 800 + spin;
            float k = .89f + j * .063f;
            if (i % 100 < 83) {
                streak(orb(a, k), orb(a + tau / 800, k), j == 1 ? 1.45f : .84f,
                       (j == 1 ? ice : gold) * .74f);
            }
            if (j == 1) {
                auto rose = [&](float b) { return orb(b, .84f + .12f * cosf(b * 8 + t * .03f)); };
                streak(rose(a), rose(a + tau / 800), .88f, ice * .48f);
            }
        }
    }
    for (int i = 0; i < 64; i++) {
        float a = i * tau / 64 + .009f * t;
        if (i % 8 == 0) {
            for (float k : {-1.f, 1.f}) {
                streak(orb(a, 1.22f), orb(a + k * .049f, 1.03f), 1.56f, gold);
                streak(orb(a + k * .049f, 1.03f), orb(a, .91f), 1.2f, ice);
                streak(orb(a + k * .07f, 1.09f), orb(a + k * .124f, 1.02f), .94f, ice);
            }
            streak(orb(a, 1.08f), orb(a, 1.12f), 2.5f, ice);
        } else {
            streak(orb(a, .965f), orb(a, 1.f), 1.2f, gold);
            if (i % 2)
                streak(orb(a - .024f, .976f), orb(a + .014f, .997f), 1, gold);
        }
    }
    // Re-inscribe the vertical eight in two counter-running strands.
    for (int j = 0; j < 2; j++) {
        auto loop = [&](float a) {
            return p + Vec{(107 + j * 6.f) * sinf(2 * a), -(197 + j * 6.f) * sinf(a)};
        };
        for (int i = 0; i < 600; i++) {
            float a = i * tau / 600;
            float k = .58f + .42f * cosf(3 * a - t * .12f + j * 3);
            streak(loop(a), loop(a + tau / 600), 1.55f, (j ? gold : ice) * k);
        }
    }
}
