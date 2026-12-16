#include "pyre.hpp"
#include <algorithm>
namespace {
constexpr float tau = 6.28318530718f;
constexpr RGB hues[] = {
    {3.9f, .45f, .027f}, {.025f, .74f, 2.7f}, {.27f, 1.8f, 1.06f}, {.96f, .32f, 2.83f}};
constexpr RGB flashes[] = {{5.5f, 3.1f, .35f}, {.69f, 3.98f, 6}, {2.6f, 5, 4.2f}, {3.4f, 4.2f, 7}};
float ease(float t) {
    t = std::clamp(t, 0.f, 1.f);
    return t * t * (3 - 2 * t);
}
Vec unit(float a) {
    return {cosf(a), sinf(a)};
}
Vec project(float a, float radius, float tilt) {
    Vec u = unit(a), axis = unit(tilt);
    return (axis * u.x + Vec{-axis.y, axis.x} * (u.y * .67f)) * (radius * (1 + .125f * u.y));
}
} // namespace
void Pyre::orbitStep(Vec pointer, bool collapse) {
    auto& o = orbit;
    if (!o.age)
        o.center = pointer;
    o.velocity = (o.velocity + (pointer - o.center) * .22f) * .64f;
    o.center = o.center + o.velocity;
    if (o.age < 1000)
        o.age++;
    if (o.collapse >= 0)
        o.collapse++;
    else if (collapse || o.pending) {
        o.pending = true;
        if (o.age >= 74)
            o.collapse = 0;
    }
    float t = o.collapse;
    float inward = ease(t / 20);
    o.angle = fmodf(o.angle + .046f + inward * .12f, tau);
    for (int k = 0; k < 4; k++) {
        auto& q = o.body[k];
        bool core = k == 3;
        float born = core ? ease((t - 17) / 5) * ease((129 - t) / 39)
                          : ease((o.age - k * 27) / 19.f) * (1 - ease((t - 16) / 5));
        if (born <= 0) {
            q.radius = 0;
            continue;
        }
        float a = o.angle + k * tau / 3;
        Vec radial = unit(a);
        float reach = (1 - inward) * (236 + 15 * sinf(2 * a + o.angle));
        Vec pos = core ? o.center : o.center + project(a, reach * born, -.34f + .23f * sinf(o.angle));
        q.radius = born * (core ? 88 + 42 * expf(-fabsf(t - 24) * .14f) + 5 * sinf(t * .26f)
                                : 50 + 9 * radial.y);
        std::move_backward(q.wake.begin(), q.wake.end() - 1, q.wake.end());
        q.wake.front() = pos;
        q.history = std::min(int(q.wake.size()), q.history + 1);
        Vec motion = q.history > 1 ? pos - q.p : Vec{};
        q.p = pos;
        // Each orbit forces a local rotating flow. During collapse gravity
        // also bends the wake and all existing particles into the centre.
        for (int j = 0; j < (core ? 22 : 9); j++) {
            Vec ray = unit(tau * random()), side{-ray.y, ray.x};
            Vec at = pos + ray * (q.radius * (.71f + .38f * random()));
            stamp(at, q.radius * (.18f + .34f * random()), motion * .21f + side * (core ? 10 : 5),
                  (core ? .95f : 1.26f) * born, .11f * born, (k == 1 ? -1.f : 1.f) * 5);
            float r = random();
            spark(at, motion * .35f + ray * (.5f + random() * 3) + side * 3, .36f + 1.36f * r * r,
                  21 + random() * 38);
            sparks.back().tint = core ? int(6 * random()) : k;
        }
    }
    if (t >= 0 && t < 20) {
        for (auto& s : sparks) {
            Vec d = o.center - s.body.pos;
            s.body.v = s.body.v * .89f + d * (.018f + .033f * inward);
        }
    }
    if (t == 20) {
        const int ejecta = hostSparks(2048, 5);
        for (int i = 0; i < ejecta; i++) {
            float a = random() * tau, r = random(), speed = random();
            Vec ray = unit(a);
            float jet = powf(.5f + .5f * cosf(15 * a + sinf(a * 7)), 4);
            spark(o.center + ray * (random() * 43),
                  ray * (6 + speed * speed * (22 + 18 * jet)) + Vec{-ray.y, ray.x} * 4,
                  .39f + 1.89f * r * r * r, 29 + random() * 73);
            sparks.back().tint = i % 6;
            sparks.back().coupling *= .54f;
        }
    }
    if (t >= 20 && t < 44) {
        float u = t - 20;
        for (int j = 0; j < 60; j++) {
            float a = tau * j / 60 + u * .014f;
            Vec ray = unit(a);
            stamp(o.center +
                      ray * ((1 - expf(-u * .19f)) * (188 + 34 * sinf(a * 9) + 17 * sinf(a * 19))),
                  29 + random() * 24, ray * 16, ease(1 - u / 24) * 1.36f, .14f, 4 * sinf(a * 6));
        }
    }
}

// Sample the rotating potential on a projected sphere. Four octaves and
// two phases keep the internal current distinct from the advected corona.
void Pyre::globe(const Orb& q, int tint) {
    Vec center = q.p * zoom;
    float radius = q.radius * zoom;
    if (radius < 1)
        return;
    int left = std::max(0, int(center.x - 1.45f * radius)) & ~7;
    int right = std::min(W, (int(center.x + 1.45f * radius) + 8) & ~7);
    int top = std::max(0, int(center.y - 1.45f * radius)),
        bottom = std::min(H, int(center.y + 1.45f * radius) + 1);
    if (right <= left)
        return;
    float phase = orbit.angle * (tint == 1 ? -2 : 2) + tint * 1.6f;
    float fade = ease(q.radius / 24);
#pragma omp parallel for
    for (int y = top; y < bottom; y++) {
        int start = y * W + left;
        for (int x = left; x < right; x++) {
            int i = y * W + x;
            float u = (x - center.x) / radius, v = (y - center.y) / radius;
            float d = u * u + v * v;
            float z = sqrtf(std::max(0.f, 1 - d));
            float field = 0;
            float sx = u * 4 + z * 2.8f, sy = v * 4 - z * 2.1f;
            if (tint == 2) {
                sx *= .66f;
                sy = sy * 2.1f + 2 * sinf(sx + phase);
            }
            if (tint == 0) {
                sx *= 1.5f;
                sy = .55f * sy - phase;
            }
            for (int j = 0; j < 4; j++) {
                float wave = sinf(sx + 1.3f * cosf(sy + phase) + phase) +
                             cosf(sy + 1.4f * sinf(sx - phase) - phase);
                field += wave * (.64f / (j + 1));
                float a = 1.63f * sx + 1.25f * sy + wave;
                sy = 1.63f * sy - 1.25f * sx + .4f * wave;
                sx = a;
            }
            heat[i] = d;
            // The kernel reads a complete vector before reusing red for the limb.
            red[i] = field;
        }
        orb_layers(&heat[start], &red[start], &green[start], &blue[start], &red[start], right - left);
        for (int x = left; x < right; x++) {
            int i = y * W + x;
            float u = (x - center.x) / radius, v = (y - center.y) / radius;
            float fadeEdge = 1 - ease((heat[i] - 1.21f) * 1.25f);
            RGB c = hues[tint];
            if (tint == 3) {
                float a = atan2f(v, u) * 3 + phase + heat[i] * 5 + green[i] * 3;
                c = {1.42f + 1.32f * cosf(a), .87f + .76f * cosf(a + 2.09f),
                     1.6f + 1.26f * cosf(a + 4.18f)};
            }
            float front = std::max(0.f, 1 - heat[i]);
            float key = std::max(0.f, 1 - 19 * ((u + .34f) * (u + .34f) + (v + .48f) * (v + .48f)));
            float core = tint == 3 ? 3 * powf(front, 16.f) : .04f * front;
            auto& pixel = pyramid.front().pixels[i];
            pixel =
                pixel * (1 - .83f * ease(front * 9) * fade) +
                (c * (.92f * green[i] + 3 * red[i]) +
                 flashes[tint] * (blue[i] * blue[i] * 1.46f + .35f * red[i] + key * key * .78f + core)) *
                    (fade * fadeEdge);
        }
    }
}
void Pyre::drawOrbit() {
    const auto& o = orbit;
    float t = o.collapse;
    float fading = 1 - ease((t - 10) / 10);
    if (fading > 0) {
        // Nested paths describe the moving plane of the orbit.
        for (int k = 0; k < 3; k++) {
            auto& q = o.body[k];
            if (q.radius < 1)
                continue;
            float a = o.angle + k * tau / 3;
            for (int m = 0; m < 3; m++) {
                auto point = [&](float f) {
                    return o.center + project(a - f, 236 + 19 * sinf(3 * f + a + m * 1.1f),
                                              -.34f + .23f * sinf(o.angle) + m * .027f);
                };
                for (int i = 0; i < 142; i++) {
                    float f = i * .012f;
                    streak(point(f), point(f + .012f), 1.33f - m * .24f,
                           hues[k] * (fading * ease(q.radius / 32) * ease(1 - i / 142.f)));
                }
            }
            for (int i = 1; i < q.history; i++) {
                float f = ease(1 - i / float(q.history));
                streak(q.wake[i - 1], q.wake[i], 2.2f * f, hues[k] * (f * fading));
            }
        }
    }
    if (t >= 20 && t < 74) {
        for (int j = 0; j < 3; j++) {
            float f = t - 20 - j * 1.65f;
            if (f < 0)
                continue;
            float radius = 52 + 512 * (1 - expf(-f * .059f));
            auto edge = [&](float a) {
                float r = radius + 5 * sinf(11 * a + .17f * t) + 2 * cosf(19 * a);
                return o.center + unit(a) * r;
            };
            for (int i = 0; i < 880; i++) {
                float a = i * tau / 880;
                float k = ease(1 - f / 43) * (.55f + .45f * cosf(6 * a + t * .22f));
                streak(edge(a), edge(a + tau / 880), 2.35f, flashes[j] * (k * .62f));
            }
        }
        float flash = ease(1 - (t - 20) / 14);
        for (float sign : {1.f, -1.f})
            for (int j = 1; j < 220; j++) {
                Vec d{sign * 2.6f, .06f * sign};
                streak(o.center + d * (j - 1), o.center + d * j, 1.8f,
                       RGB{4, 5, 9} * (flash * ease(1 - j / 220.f)));
            }
    }
    for (int k = 0; k < 4; k++)
        globe(o.body[k], k);
    if (o.body[3].radius > 0) {
        // Hot magnetic arcs cross in front of the united sphere.
        float r = o.body[3].radius;
        for (int j = 0; j < 5; j++) {
            auto path = [&](float a) {
                return o.center + project(a, r * (1.34f + .09f * j), j * tau / 5 + t * .023f);
            };
            for (int i = 0; i < 230; i++) {
                float a = i * .014f + o.angle * 2 + j;
                streak(path(a), path(a + .014f), 1.55f,
                       flashes[j % 3] * (ease(r / 50) * ease(1 - i / 230.f)));
            }
        }
    }
}
