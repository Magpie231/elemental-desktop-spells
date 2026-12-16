// End-to-end probes of the snapshots actually delivered by the renderer.
// The host simulation is shared with the SDL player and Wayland client.
#include "pyre.hpp"
#include <algorithm>
#include <cassert>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace {
constexpr unsigned seed = 4301;
using Image = std::vector<uint8_t>;
Image capture(Pyre& p) {
    const auto* bytes = p.render(true);
    return {bytes, bytes + p.width() * p.width() * 9 / 4};
}
void blank(Pyre& p) {
    auto pixels = capture(p);
    assert(std::all_of(pixels.begin(), pixels.end(), [](auto c) { return c == 0; }));
}
int coverage(const Image& img, unsigned threshold = 96) {
    int count = 0;
    for (size_t i = 0; i < img.size(); i += 4) {
        if (img[i + 3] == 0)
            assert(img[i] + img[i + 1] + img[i + 2] == 0);
        count += img[i + 3] > threshold;
    }
    return count;
}
void radiance(Pyre& p, const Image& straight) {
    auto n = straight.size();
    std::vector<uint16_t> out(n + 2, 0xade0);
    constexpr float white = 2.5375f, peak = 12.5f;
    p.render(true, out.data() + 1, peak, white);
    assert(out.front() == 0xade0 && out.back() == 0xade0);
    float maximum = 0;
    for (size_t i = 1; i < n; i += 4) {
        _Float16 pixel[4];
        std::memcpy(pixel, out.data() + i, sizeof(pixel));
        float alpha = pixel[3];
        assert(out[i + 3] <= 0x3c00);
        for (unsigned j = 0; j < 3; j++) {
            assert(out[i + j] < 0x7c00);
            float value = pixel[j];
            assert(value <= peak);
            assert(alpha == 1 || value <= white * alpha + .002f);
            maximum = std::max(maximum, value);
        }
    }
    assert(maximum > white);
    assert(p.width() == 1280);
    Image argb(n + 2, 0xeb);
    p.desktop(argb.data() + 1);
    assert(argb.front() == 0xeb && argb.back() == 0xeb);
    for (size_t i = 0; i < n; i += 4) {
        unsigned a = argb[i + 4];
        assert(a == straight[i + 3]);
        for (int k = 0; k < 3; k++) {
            int actual = argb[i + 1 + k];
            int expected = (straight[i + 2 - k] * a + 127) / 255;
            assert(actual <= int(a) && std::abs(actual - expected) <= 1);
        }
    }
}
void materialPass() {
    Pyre p(1280, 1280, seed);
    assert(p.accelerated());
    for (auto spell : {Spell::Rift, Spell::Fire, Spell::Wind, Spell::Water, Spell::Confluence}) {
        int hero = spell == Spell::Rift    ? 132
                   : spell == Spell::Fire  ? 93
                   : spell == Spell::Wind  ? 129
                   : spell == Spell::Water ? 114
                                           : 197;
        int end = spell == Spell::Confluence ? 323 : 253;
        p.select(spell, seed);
        blank(p);
        for (int i = 0; i <= hero; i++)
            p.demo(i);
        auto first = capture(p);
        assert(coverage(first) > 3000);
        radiance(p, first);
        int state = p.collapseAge();
        assert(p.present(12.5f, 2.5375f, true, .5f) != 0);
        assert(p.present(12.5f, 2.5375f, false, .5f) != 0);
        assert(state == p.collapseAge() && capture(p) == first);
        for (int i = hero + 1; i < end; i++)
            p.demo(i);
        assert(!p.faded());
        p.demo(end);
        assert(p.faded());
        blank(p);
        // Repeat from the opposite history slot, including one extra step
        // for odd replay lengths, to catch a missed clear after spell swaps.
        if (end % 2)
            p.demo(end + 1);
        p.select(spell, seed);
        for (int i = 0; i <= hero; i++)
            p.demo(i);
        assert(capture(p) == first);
    }
}

void stagePass() {
    Pyre p(336, 640, seed);
    p.select(Spell::Fire, seed);
    auto studio = [&] {
        const auto* bytes = p.render(false);
        return Image(bytes, bytes + p.width() * p.width() * 9 / 4);
    };
    auto flat = studio();
    p.enableStage();
    p.enableStage(); // repeated activation must preserve the immutable relief
    auto landscape = studio();
    assert(flat != landscape);
    for (size_t i = 3; i < landscape.size(); i += 4)
        assert(landscape[i] == 255);
    blank(p);
    for (int i = 0; i < 109; i++)
        p.demo(i);
    Image first = studio();
    assert(first != landscape);
    // Growing the readback buffer must rebind both history sets. An opaque
    // HDR pass must also leave transparent exports and simulation untouched.
    Image alpha = capture(p);
    const auto* hdr = p.scRGB(false, 12.5f, 2.5375f, .5f);
    for (size_t i = 3; i < first.size(); i += 4) {
        uint16_t a;
        std::memcpy(&a, hdr + 2 * i, sizeof(a));
        assert(a == 0x3c00);
    }
    assert(capture(p) == alpha && studio() == first);
    p.reset(seed);
    assert(studio() == landscape);
    for (int i = 0; i < 109; i++)
        p.demo(i);
    assert(studio() == first);
}

void lakePass() {
    for (Spell spell : {Spell::Water, Spell::Wind}) {
        Pyre p(336, 640, seed);
        const int length = spell == Spell::Water ? 85 : 145;
        auto play = [&] {
            p.select(spell, seed);
            for (int i = 0; i < length; ++i)
                p.demo(i);
        };
        auto stage = [&] {
            const auto* bytes = p.render(false);
            return Image(bytes, bytes + p.width() * p.width() * 9 / 4);
        };
        play();
        const Image overlay = capture(p);
        // Enable the stage after a free-running take. The lake has no
        // history yet. Starting it before the replay must add a local wake.
        p.enableStage();
        const Image calm = stage();
        play();
        const Image wake = stage();
        assert(capture(p) == overlay && wake != calm);
        size_t changed = 0;
        for (size_t i = 0; i < wake.size(); ++i) {
            if (i < wake.size() * 2 / 3)
                assert(calm[i] == wake[i]);
            changed += std::abs(calm[i] - wake[i]) > 4;
        }
        assert(changed > 100);
        p.scRGB(false, 12.5f, 2.5375f, .5f);
        assert(stage() == wake);
        // An odd number of steps reverses the ping-pong order at reset.
        play();
        assert(stage() == wake && capture(p) == overlay);

        p.select(spell, seed);
        for (int i = 0; i < 138; ++i)
            p.step({632.f + .02f * i, 81.f + 18.f * std::min(i, 32)}, i <= 32, i == 32);
        auto frame = stage();
        const auto* hdr = p.scRGB(false, 12.5f, 2.5375f, .5f);
        for (size_t i = 0; i < frame.size(); i += 4) {
            uint16_t pixel[4];
            std::memcpy(pixel, hdr + 2 * i, sizeof(pixel));
            for (int c = 0; c < 3; ++c)
                assert((pixel[c] & 0x7c00) != 0x7c00);
            assert(pixel[3] == 0x3c00);
        }
        assert(frame == stage());
    }
}

Image pose(const char* spirits, Spell spell, int frame, Image& early) {
    setenv("SPELL_SPIRITS", spirits, 1);
    Pyre p(336, 640, seed);
    p.select(spell, seed);
    for (int i = 0; i <= frame; i++) {
        p.demo(i);
        if (i == 19)
            early = capture(p);
    }
    return capture(p);
}
void apparitions() {
    for (auto spell : {Spell::Fire, Spell::Wind, Spell::Water, Spell::Rift, Spell::Confluence}) {
        Image a, b;
        int t = spell == Spell::Fire ? 92 : spell == Spell::Wind ? 133 : 120;
        auto lit = pose("on", spell, t, a);
        auto unlit = pose("off", spell, t, b);
        assert(a == b);
        size_t delta = 0;
        for (size_t i = 0; i < lit.size(); i++)
            delta += std::abs(lit[i] - unlit[i]) > 12;
        if (spell == Spell::Fire || spell == Spell::Wind)
            assert(delta > 500);
        else
            assert(delta == 0 && lit == unlit);
    }
    setenv("SPELL_SPIRITS", "on", 1);
}

void freehand() {
    Pyre p(336, 640, seed);
    for (auto spell : {Spell::Wind, Spell::Water, Spell::Rift, Spell::Fire}) {
        p.select(spell, seed);
        for (int i = 0; i < 205; i++) {
            Vec point = i < 7 ? Vec{i % 2 ? -5.f : 1800.f, i % 3 ? -49.f : 2111.f} : Vec{633, 418};
            p.step(point, true, i == 9);
        }
        assert(!p.faded());
        auto full = capture(p);
        assert(coverage(full) > 180);
        if (spell == Spell::Fire) {
            float fraction = 4.f * coverage(full) / full.size();
            printf("Held Fire coverage at alpha > 96/255: %.2f%%\n", fraction * 100);
            assert(.28f < fraction && fraction < .72f);
        }
        for (int i = 0; i < 117; i++)
            p.step({}, false, false);
        assert(p.faded());
        blank(p);
    }
}

void overlappingBursts() {
    // A deliberately pathological drag overlaps dozens of live fronts. This
    // exceeds the initial 128 KiB transfer pages at the maximum grid size.
    Pyre p(1920, 336, seed);
    Image first;
    for (int pass = 0; pass < 2; ++pass) {
        p.select(Spell::Fire, seed);
        for (int i = 0; i < 44; ++i) {
            p.step({i % 2 ? 387.f : 919.f, 345}, true, true);
            if ((i % 7) == 0)
                assert(p.present(12.5f, 2.5375f) != 0);
        }
        auto result = capture(p);
        assert(coverage(result) > 200);
        if (!pass)
            first = result;
        else
            assert(result == first);
    }
}
} // namespace

int main() {
    setenv("SPELL_RENDERER", "solar", 1);
    setenv("SPELL_SPIRITS", "on", 1);
    setenv("SPELL_VOLUME", "medium", 1);
    materialPass();
    stagePass();
    lakePass();
    apparitions();
    freehand();
    overlappingBursts();
    puts("GPU replay, fades, terrain, lake wakes, HDR, SDR, half-steps, smoke figures and freehand recovery "
         "passed.");
}
