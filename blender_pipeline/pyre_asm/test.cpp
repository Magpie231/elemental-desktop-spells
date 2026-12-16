#include "pyre.hpp"
#include <algorithm>
#include <cassert>
#include <cstdio>
#include <cstdlib>
#include <stdexcept>

namespace {
void near(float got, float expected) {
    if (!(std::abs(got - expected) < .0001f)) {
        std::fprintf(stderr, "Expected %g, received %g\n", expected, got);
        std::abort();
    }
}
void wheel() {
    float radius[704], diagonal[704];
    for (float y : {-175.75f, 0.f, 39.25f, 175.75f}) {
        wheel_geometry(radius, diagonal, 704, -175.75f, y);
        for (int i = 0; i < 704; i++) {
            float x = -175.75f + .5f * i;
            near(radius[i], std::sqrt(x * x + y * y));
            near(diagonal[i], .70710678f * (std::abs(x) - std::abs(y)));
        }
    }
    constexpr int size = 1280 * 720 * 4, center = 4 * (360 * 1280 + 640);
    std::vector<uint8_t> idle(size), hover(size);
    assert(elemental_wheel(idle.data(), false, 12, 2, 640, 360, 4, 0, 1));
    assert(elemental_wheel(hover.data(), false, 12, 2, 640, 360, 4, 3, 1));
    assert(idle[center + 3] > 160 && !idle[3] && !idle.back());
    assert(hover[center + 4 * 68] > idle[center + 4 * 68]);
    std::vector<uint16_t> hdr(size);
    for (int x : {0, 1280}) {
        for (int y : {0, 720}) {
            assert(elemental_wheel(hdr.data(), true, 12, 2, x, y, 1, 2, 1));
            int hub = (y ? 544 : 176) * 1280 + (x ? 1104 : 176);
            assert(hdr[4 * hub + 3] && !hdr[3] && !hdr.back() && !hdr[center + 3]);
        }
    }
}
void injection() {
    Cell src{{2, -4}, 1.8f, .3f};
    Cell row[11];
    for (auto& c : row)
        c = {{-1, 3}, .2f, .1f};
    pyre_inject(row + 1, 9, &src, -1, .25f, .25f, 4);
    for (int i = 0; i < 11; i++) {
        float u = (i - 5) * .25f, v = .25f;
        float w = std::max(0.f, 1 - u * u - v * v);
        w *= w;
        near(row[i].v.x, -1 + (.24f * 3 - 4 * v) * w);
        near(row[i].v.y, 3 + (.24f * (-7) + 4 * u) * w);
        near(row[i].heat, std::max(.2f, 1.8f * w) + .041f * 1.8f * w);
        near(row[i].soot, .1f + .3f * w);
    }
}
void pressure() {
    for (int width : {16, 32, 320, 1280}) {
        std::vector<float> p(width * 3), div(width), out(width, -1);
        for (int i = 0; i < 3 * width; i++)
            p[i] = (i * 11 % 47) * .2f;
        for (int i = 0; i < width; i++)
            div[i] = (i * 27 % 17) * .02f;
        pyre_pressure(p.data() + width + 1, div.data() + 1, out.data() + 1, width);
        near(out.front(), -1);
        near(out.back(), -1);
        for (int i = 1; i < width - 1; i++)
            near(out[i],
                 .25f * (p[i] + p[2 * width + i] + p[width + i - 1] + p[width + i + 1] - div[i]));
    }
}
void advection() {
    constexpr int w = 16, h = 5;
    Cell src[w * h]{}, wind[w]{}, out[w]{};
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++)
            src[y * w + x] = {{.25f, -.5f}, .1f * x + .2f * y, .4f};
    for (auto& c : wind)
        c.v = {1, -2};
    pyre_advect(src, out, wind, w, h, 2, .75f);
    near(out[0].heat, 0);
    near(out[w - 1].heat, 0);
    for (int x = 1; x < w - 1; x++) {
        float t = .1f * (x - .25f) + .2f * 2.5f;
        near(out[x].v.x, .965f * .25f + .66f * .75f);
        near(out[x].v.y, -.965f * .5f - .75f * (.66f * 2 + .36f * t + .105f * .4f));
        near(out[x].heat, .972f * t - .014f);
        near(out[x].soot, .974f * .4f - .0025f + .011f * t);
    }
}
void embers() {
    Coal c{{10, 20}, {-1, 2}};
    Vec air{3, 0};
    pyre_cinder(&c, &air, .25f, .5f);
    near(c.pos.x, 10);
    near(c.pos.y, 21.541f);
    near(c.v.x, 0);
    near(c.v.y, 1.541f);
    float t[16], r[17]{}, g[17]{}, b[17]{};
    for (int i = 0; i < 16; i++)
        t[i] = i * .18f;
    pyre_radiance(t, r, g, b, 16);
    for (int i = 0; i < 16; i++) {
        float q = t[i] * t[i];
        near(r[i], 4.1f * q);
        near(g[i], .286f * q * q);
        near(b[i], .0035f * q * q * q);
    }
    near(r[16] + g[16] + b[16], 0);
}
void resolve() {
    const Composite sample[] = {{{0, 0, 0}, 0},
                                {{0, 0, 0}, 1},
                                {{3, .25f, .001f}, 0},
                                {{.2f, .3f, .1f}, .8f},
                                {{1e-7f, 0, 0}, 0}};
    uint8_t out[21]{};
    out[20] = 42;
    pyre_resolve(sample, out, 5);
    for (int i = 0; i < 5; i++) {
        auto c = sample[i].color;
        auto view = [](float x) { return std::sqrt(x / (x + 1)); };
        float a = std::max({view(c.r), view(c.g), view(c.b), sample[i].opacity});
        int at = 4 * i;
        for (float x : {c.r, c.g, c.b})
            assert(out[at++] == (a < .5f / 255 ? 0 : int(.5f + 255 * view(x) / a)));
        assert(out[at] == int(.5f + 255 * a));
    }
    assert(out[20] == 42);
}
void playback() {
    try {
        Pyre p(320, 321, 1);
        assert(false);
    } catch (const std::invalid_argument&) {
    }
    Pyre p(320, 320, 4301);
    constexpr int size = 320 * 180 * 4;
    auto blank = [&]() {
        const auto* bytes = p.render(true);
        assert(std::all_of(bytes, bytes + size, [](auto v) { return v == 0; }));
    };
    blank();
    auto draw = [&]() {
        for (int i = 0; i < 45; i++)
            p.step({260 + i * 13.f, 360}, i < 24, i == 24);
        return p.render(true);
    };
    const auto* bytes = draw();
    std::vector<uint8_t> result(bytes, bytes + size);
    int yellow = 0, orange = 0, red = 0;
    for (int i = 0; i < size; i += 4) {
        int r = bytes[i], g = bytes[i + 1], b = bytes[i + 2], a = bytes[i + 3];
        if (!a)
            assert(r + g + b == 0);
        if (a < 125 || r < 230 || b > 130)
            continue;
        if (g > 200)
            yellow++;
        else if (g > 95)
            orange++;
        else
            red++;
    }
    assert(yellow > 50 && orange > 50 && red > 50);
    p.reset(4301);
    blank();
    assert(std::equal(result.begin(), result.end(), draw()));
    p.step({-400, 2000}, true, true);
    p.step({4000, -10}, true, true);
    for (int i = 0; i < 270; i++)
        p.step({}, false, false);
    blank();
}
void optics() {
    float t[16]{}, hi[16]{}, lo[16]{}, r[17]{}, g[17]{}, b[17]{};
    for (int i = 0; i < 16; i++) {
        t[i] = .08f * i;
        hi[i] = t[i] * 1.2f;
        lo[i] = t[i] * .76f;
    }
    for (Optics* layer : {gale_scatter, tide_surface, rift_emission}) {
        layer(t, hi, lo, r, g, b, 16);
        near(r[16] + g[16] + b[16], 0);
        near(r[0] + g[0] + b[0], 0);
        for (int i = 1; i < 16; i++) {
            float x = t[i], a = hi[i] - lo[i];
            if (layer == gale_scatter) {
                float k = std::clamp(.38f - a * 3.4f, 0.f, 1.f), c = hi[i] + lo[i] - 2 * x;
                near(r[i], .065f * x * x + .61f * x * k + .52f * x * c * c);
            } else if (layer == tide_surface) {
                float d = std::min(x, 1.f);
                float slope = 24 * a * a / (1 + 24 * a * a);
                float spec = powf(std::max(0.f, 1 - 15 * (a + .16f) * (a + .16f)), 8);
                near(b[i], .56f * d * d + 1.4f * d * slope + 7.5f * d * slope * (powf(slope, 4) + spec));
            } else
                near(g[i], .009f * (x * x + a * a) + .13f * powf(x, 4) + .009f * powf(x, 8));
        }
    }
    orb_layers(t, hi, r, g, b, 16);
    for (int i = 0; i < 16; i++) {
        float h = 1 - t[i] + .068f * hi[i], z = sqrtf(std::max(0.f, h));
        near(r[i], z * (.32f + .38f * hi[i] * hi[i]));
        near(g[i], z / (1 + 55 * powf(hi[i] + .38f * z, 2)));
        near(b[i], 1 / (1 + 74 * 74 * h * h) + .32f / (1 + 22 * h * h));
    }
    Composite light[] = {{{0, 0, 0}, 0}, {{1, 2, 32}, .7f}};
    uint16_t half[9]{};
    scene_half(light, half, 2, 12.f, 2.f);
    assert(half[0] == 0 && half[3] == 0 && half[4] == 0x4000 && half[5] > 0x4000 && half[6] > half[5] &&
           half[6] < 0x4a00 && half[7] == 0x3c00 && half[8] == 0);
}
void elements() {
    Pyre p(320, 320, 4301);
    for (auto mode : {Spell::Rift, Spell::Water, Spell::Wind, Spell::Confluence}) {
        p.select(mode, 4301);
        int length = mode == Spell::Confluence ? 480 : 270;
        for (int i = 0; i < length; i++) {
            p.demo(i);
            if (i == 115 || (mode == Spell::Confluence && i == 191)) {
                const auto* pixels = p.render(true);
                int bright = 0;
                for (int k = 3; k < 320 * 180 * 4; k += 4)
                    bright += pixels[k] > 110;
                assert(bright > 200);
                std::vector<uint16_t> hdr(320 * 180 * 4);
                p.render(true, hdr.data());
                assert(*std::max_element(hdr.begin(), hdr.end()) > 0x3c00);
            }
        }
        auto pixels = p.render(true);
        assert(std::all_of(pixels, pixels + 320 * 180 * 4, [](auto x) { return x == 0; }));
    }
    p.select(Spell::Confluence, 4312);
    for (int i = 0; i < 1050; i++)
        p.step({640, 360}, false, false);
    assert(p.collapseAge() == -1);
    p.step({640, 360}, false, true);
    assert(p.collapseAge() == 0);
    p.step({640, 360}, false, true);
    assert(p.collapseAge() == 1);
}
} // namespace
int main() {
    wheel();
    injection();
    pressure();
    advection();
    embers();
    resolve();
    playback();
    optics();
    elements();
    std::puts("All twelve assembly kernels, palette, replay and alpha checks passed.");
}
