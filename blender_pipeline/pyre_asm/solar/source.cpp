#include "../pyre.hpp"
#include <algorithm>

// Fuel travels in paired lobes. The roots spread horizontally, while convection
// and the projected velocity field pull the hot filaments back off the roots.
void Pyre::furnace(Vec p, Vec motion) {
    float f = energy;
    if (f <= 0)
        return;
    float time = frameNumber * .047f;
    float span = 48 + 405 * f;
    for (int i = 0; i < 38; i++) {
        float u = (i + .5f) / 19 - 1;
        float a = i * 2.39996f + time;
        float k = (1 - u * u);
        float v = std::sin(time * 1.7f + u * 9.f) + .48f * std::sin(2 * a + time);
        float jet = .5f + .5f * std::sin(a * 3.17f + time * 1.4f);
        Vec q = p + Vec{span * u + f * 16 * std::cos(a), f * (33 + v * 36 + 77 * u * u - 54 * jet)};
        float w = f * (.33f + .67f * k);
        Vec drift{(4.5f * u + 3 * std::sin(a)) * f, -(3 + jet * 7) * f};
        stamp(q, 16 + f * (31 + 24 * jet), motion * .13f + drift, w * (.84f + jet * .96f), w * .16f,
              f * std::cos(a) * 8);
        if ((i & 1) == 0) {
            Vec plume = q + Vec{v * 21, -f * (42 + 95 * jet)};
            stamp(plume, 19 + 32 * f, drift * .55f, .65f * w * jet, .13f * w, -6 * f * std::sin(a));
        }
    }
}

void Pyre::pressureWave(Vec p, int age) {
    const float radius = (1 - std::exp(-age * .052f)) * (708 + 213 * energy) * scale;
    const float cx = p.x * scale, cy = p.y * scale;
    auto shock = solar->wide() ? solar_front16 : solar_front8;
    const float outer = radius + 59 * scale;
#pragma omp parallel for schedule(static)
    for (int y = 1; y < h - 1; y++) {
        float dy = y - cy;
        if (std::abs(dy) > outer)
            continue;
        float half = std::sqrt(std::max(0.f, outer * outer - dy * dy));
        int first = std::max(0, int(cx - half) & ~3);
        int end = std::min(w, (int(cx + half) + 4) & ~3);
        if (end > first)
            shock(&a[y * w + first], end - first, first - cx, dy, radius, scale);
        a[y * w] = a[y * w + w - 1] = {};
    }
}
void Pyre::transport(Vec p, Vec motion, bool held) {
    bool orbital = mode == Spell::Confluence;
    auto center = orbital ? orbit.center : blast < 0 ? p : origin;
    auto normal = blast < 0 ? heading : axis;
    Cue cue{p.x,
            p.y,
            motion.x,
            motion.y,
            center.x,
            center.y,
            normal.x,
            normal.y,
            float(frameNumber),
            float(orbital ? orbit.collapse : blast),
            energy,
            held || orbital ? 1.f : -float(idle),
            float(w),
            float(mode),
            orbit.angle,
            float(takeSeed & 0xffffff),
            {}};
    for (int i = 0; i < 4; i++) {
        const auto& q = orbit.body[i];
        cue.body[i] = {q.p.x, q.p.y, q.radius, orbit.angle + i * 2.0943951f};
    }
    if (mode == Spell::Fire) {
        // Body slots in non-orbital spells carry stage-specific data.
        cue.body[1].x = float(sustained);
        cue.body[1].y = std::clamp((sustained - 76.f) / 124.f, 0.f, 1.f);
        // Track with inertia. Move to the side if the pointer is too high to
        // leave room for the apparition above the solar disc.
        const float room = std::clamp((center.y - 166.f) / 177.f, 0.f, 1.f);
        const float side = std::clamp((382.f - center.x) * .008f, -1.f, 1.f);
        Vec target = center + Vec{(1 - room) * side * 241.f + 68 * std::sin(.037f * frameNumber),
                                  -std::min(225.f, center.y * .61f) - 22.f * energy};
        target.x = std::clamp(target.x, 131.f, 1149.f);
        target.y = std::clamp(target.y, 137.f, 580.f);
        apparition = frameNumber == 1 || sustained < 2 ? target : apparition + (target - apparition) * .148f;
        cue.body[2].x = apparition.x;
        cue.body[2].y = apparition.y;
    }
    solar->simulate(a.data(), cue);
}
