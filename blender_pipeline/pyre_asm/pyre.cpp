#include "pyre.hpp"
#include "solar/bins.hpp"
#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <string_view>
#include <stdexcept>

namespace {
constexpr float tau = 6.28318530718f;
constexpr int N = 1024;
int checkedWidth(int width, int maxWidth) {
    if (width < 320 || width > maxWidth || width % 16)
        throw std::invalid_argument("invalid 16:9 dimensions");
    return width;
}
float sat(float x) {
    return std::clamp(x, 0.f, 1.f);
}
float ease(float v) {
    v = sat(v);
    return v * v * (3 - 2 * v);
}
float mix(float a, float b, float t) {
    return a + (b - a) * t;
}
Vec dir(float a) {
    return {cosf(a), sinf(a)};
}
uint32_t hash(uint32_t h) {
    h ^= h >> 16;
    h *= 0x7feb352d;
    h ^= h >> 15;
    h *= 0x846ca68b;
    return h ^ (h >> 16);
}
float val(int x, int y, int mask, int seed) {
    return (hash((x & mask) + N * (y & mask) + uint32_t(seed) * 1048576u) >> 8) * (1.f / 8388608) - 1;
}
float field(float x, float y, int cell, int seed) {
    x /= cell;
    y /= cell;
    int i = floorf(x), j = floorf(y), m = N / cell - 1;
    float u = ease(x - i), v = ease(y - j);
    return mix(mix(val(i, j, m, seed), val(i + 1, j, m, seed), u),
               mix(val(i, j + 1, m, seed), val(i + 1, j + 1, m, seed), u), v);
}
int wrap(int x, int y) {
    return (x & (N - 1)) + N * (y & (N - 1));
}
struct Curl {
    std::vector<Cell> data;
    Curl() : data(N * N) {
        std::vector<float> psi(N * N);
#pragma omp parallel for
        for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++) {
                // Periodic warp breaks up axis-aligned features of the potential.
                float u = x + 22 * field(x, y, 64, 17) + 4 * field(x, y, 16, 12);
                float v = y + 22 * field(x, y, 64, 23) + 4 * field(x, y, 16, 20);
                float f = 0, detail = 0;
                for (int k = 128; k >= 2; k /= 2) {
                    float s = field(u, v, k, k + 1);
                    f += s * k * powf(k / 32.f, .24f);
                    if (k <= 32)
                        detail += s * powf(k / 32.f, .32f);
                }
                data[wrap(x, y)].heat = detail;
                data[wrap(x, y)].soot = field(u, v, 128, 2) + .5f * field(u, v, 32, 14);
                psi[wrap(x, y)] = f;
            }
        for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++)
                data[wrap(x, y)].v = {(psi[wrap(x, y + 1)] - psi[wrap(x, y - 1)]) * .27f,
                                      (psi[wrap(x - 1, y)] - psi[wrap(x + 1, y)]) * .27f};
    }
};
const Cell& curl(int x, int y) {
    static const Curl map;
    return map.data[wrap(x, y)];
}
// Interpolate the turbulent texture at the output resolution, independent of the flow grid.
Cell sampleCurl(float x, float y) {
    int ix = floorf(x), iy = floorf(y);
    auto lerp = [](const Cell& a, const Cell& b, float f) {
        return Cell{a.v + (b.v - a.v) * f, mix(a.heat, b.heat, f), mix(a.soot, b.soot, f)};
    };
    return lerp(lerp(curl(ix, iy), curl(ix + 1, iy), x - ix),
                lerp(curl(ix, iy + 1), curl(ix + 1, iy + 1), x - ix), y - iy);
}
} // namespace

Pyre::Pyre(int gridWidth, int width, uint32_t s, SolarDevice shared)
    : w(checkedWidth(gridWidth, 1920)), h(w * 9 / 16), W(checkedWidth(width, 3840)), H(W * 9 / 16),
      scale(w / 1280.f), zoom(W / 1280.f), seed(s) {
    const char* setting = std::getenv("SPELL_RENDERER");
    std::string_view renderer = setting ? setting : "auto";
    if (renderer != "cpu" && renderer != "solar" && renderer != "auto")
        throw std::invalid_argument("SPELL_RENDERER must be auto, cpu or solar");
    if (renderer != "cpu") {
        try {
            solar = std::make_unique<Solar>(w, W, shared, &curl(0, 0));
            hostFlow = !solar->deviceGrid();
        } catch (const std::invalid_argument&) {
            throw;
        } catch (const std::exception& error) {
            if (renderer == "solar")
                throw;
            std::fprintf(stderr, "Solar: %s. Using assembly CPU renderer.\n", error.what());
        }
    }
    if (!solar && shared.logical) {
        // The CPU output borrowed by the compositor is always a 720p upload.
        // Never retry without the caller's VkDevice and return a foreign image.
        W = 1280;
        H = 720;
        zoom = 1;
    }
    if (hostFlow) {
        a.resize(w * h);
        b.resize(w * h);
        pressure.resize(w * h);
        scratch.resize(w * h);
        divergence.resize(w * h);
    }
    if (!solar) {
        heat.resize(W * H);
        soot.resize(W * H);
        red.resize(W * H);
        green.resize(W * H);
        blue.resize(W * H);
        pixels.resize(W * H * 4);
        for (int x = W, y = H; x >= 8 && y >= 4; x /= 2, y /= 2)
            pyramid.emplace_back(x, y);
    }
    curl(0, 0);
    takeSeed = s;
}
void Pyre::reset(uint32_t s) {
    if (solar)
        solar->reset();
    frameNumber = 0;
    takeSeed = s;
    sustained = 0;
    idle = 1000;
    blast = -1;
    energy = 0;
    origin = {};
    axis = {1, 0};
    apparition = {};
    tick = 0;
    orbit = {};
    seed = s;
    drawing = false;
    heading = {1, 0};
    sparks.clear();
    bursts.clear();
    std::fill(a.begin(), a.end(), Cell{});
    std::fill(pressure.begin(), pressure.end(), 0.f);
}
float Pyre::random() {
    return (hash(seed++) >> 8) / 16777216.f;
}

void Pyre::advance() {
    const Cell* atlas = &curl(0, 0);
#pragma omp parallel
    {
        // The forcing plane has exactly one consumer per row. Reuse a private
        // cache line aligned strip (30 KiB maximum) across the worker's rows.
        alignas(64) Cell wind[1920];
#pragma omp for
        for (int y = 1; y < h - 1; y++) {
            int v = y / scale;
            const Cell* slow = atlas + wrap(0, v + 3 * tick);
            const Cell* fast = atlas + wrap(0, 2 * v + 8 * tick);
            for (int x = 1; x < w - 1; x++) {
                int u = x / scale;
                Vec eddy = slow[(u + tick) & (N - 1)].v;
                Vec fine = fast[(2 * u - tick) & (N - 1)].v;
                Vec air = {std::fma(eddy.x, .62f, fine.x * .32f), std::fma(eddy.y, .62f, fine.y * .32f)};
                wind[x] = {air, 0, 0};
            }
            if (mode == Spell::Wind) {
                // Pin the reference FMA order through the vector tail.
                // A one-ulp difference is amplified by advection.
                Vec shift = heading * .25f;
                for (int x = 1; x < w - 1; ++x) {
                    Vec& air = wind[x].v;
                    air = {std::fma(air.x, .45f, shift.x), std::fma(air.y, .45f, shift.y)};
                }
            } else if (mode != Spell::Fire) {
                for (int x = 1; x < w - 1; x++) {
                    auto& air = wind[x].v;
                    air = air * .68f;
                    if (mode == Spell::Water)
                        air.y += .66f;
                }
            }
            pyre_advect(a.data(), b.data() + w * y, wind, w, h, y, scale);
        }
// Pressure projection reduces artificial compression at the flame front.
#pragma omp for
        for (int i = w; i < w * (h - 1); i++) {
            divergence[i] = .5f * (b[i + 1].v.x - b[i - 1].v.x + b[i + w].v.y - b[i - w].v.y);
            pressure[i] *= .72f;
        }
        for (int k = 0; k < 8; k++) {
            float* src = (k % 2 ? scratch : pressure).data();
            float* dst = (k % 2 ? pressure : scratch).data();
#pragma omp for
            for (int y = 1; y < h - 1; y++) {
                int offset = y * w + 1;
                pyre_pressure(src + offset, divergence.data() + offset, dst + offset, w);
            }
        }
#pragma omp for
        for (int y = 1; y < h - 1; y++)
            for (int x = 1; x < w - 1; x++) {
                int i = y * w + x;
                b[i].v.x -= .5f * (pressure[i + 1] - pressure[i - 1]);
                b[i].v.y -= .5f * (pressure[i + w] - pressure[i - w]);
            }
    }
    a.swap(b);
}

void Pyre::stamp(Vec center, float size, Vec drift, float fuel, float ash, float spin) {
    center = center * scale;
    size *= scale;
    drift = drift * scale;
    if (!hostFlow) {
        solar->push({center.x, center.y, size, spin * scale, drift.x, drift.y, fuel, ash});
        return;
    }
    int top = std::max(1, int(center.y - size)), bottom = std::min(h - 2, int(center.y + size));
    int left = std::max(1, int(center.x - size)), right = std::min(w - 2, int(center.x + size));
    if (left > right)
        return;
    Cell source{drift, fuel, ash};
    for (int y = top; y <= bottom; y++) {
        pyre_inject(&a[y * w + left], right - left + 1, &source, (left - center.x) / size,
                    (y - center.y) / size, 1 / size, spin * scale);
    }
}
void Pyre::spark(Vec p, Vec v, float size, float life) {
    Spark s{{p, v}, life, size, .28f + random() * 1.2f, .018f + .081f * random(), tau * random(), 0, {}};
    s.tail.fill(p);
    sparks.push_back(s);
}
int Pyre::hostSparks(int count, unsigned randomsPerSpawn) {
    // Skip whole emitter-only batches on Solar. random() hashes a counter,
    // so reserve the same sequence for the following fluid source stamps.
    // Each spawn consumes its arguments plus three samples in spark().
    if (!solar)
        return count;
    seed += count * (randomsPerSpawn + 3u);
    return 0;
}
void Pyre::emit(Vec p, Vec motion) {
    float speed = motion.length();
    float power = sat(speed / 24);
    int count = std::clamp(1 + int(speed / 5), 1, 40);
    Vec perp = {-motion.y / std::max(1.f, speed), motion.x / std::max(1.f, speed)};
    for (int i = 0; i < count; i++) {
        float t = (i + 1.f) / count;
        Vec q = p - motion * (1 - t);
        float phase = (tick + t) * .31f;
        Vec trail = q + perp * (sinf(phase) * 9.f);
        Vec v = motion * (.02f + .07f * random());
        stamp(trail, 21 + 14 * power + random() * 7, v, 1.63f + .58f * random(), .2f, 2.4f * sinf(phase));
        for (float sign : {-1.f, 1.f}) {
            Vec leaf = q + perp * (sign * (16 + 9 * cosf(phase) + random() * 14));
            stamp(leaf, 9 + 16 * random(), v + perp * (sign * 6), .7f + random(), .15f, sign * 5.2f);
        }
    }
    // A pair of hot filaments braids around the main channel.
    for (int j = 0; j < 2; j++) {
        float phase = tick * .22f + j * tau * .5f;
        Vec q = p + perp * (53 * sinf(phase));
        stamp(q, 9 + random() * 8, motion * .12f + perp * (cosf(phase) * 4), 1.11f, .27f, 2.6f);
    }
    const int embers = hostSparks(int(std::ceil(18 + power * 28)), 7);
    for (int j = 0; j < embers; j++) {
        float s = random(), f = random();
        Vec v = dir(tau * random()) * (1 + random() * 5) + motion * (.04f + random() * .25f) + Vec{0, -2.4f};
        spark(p - motion * f + perp * ((random() - .5f) * 39), v, .41f + 1.56f * s * s * s,
              25 + 70 * random());
    }
}
void Pyre::erupt(Ignition s) {
    float t = s.age;
    if (t == 0) {
        const int ejecta = hostSparks(1350, 6);
        for (int j = 0; j < ejecta; j++) {
            float f = random(), angle = tau * random(), r = random();
            float jet = powf(.5f + .5f * cosf(11 * angle + .82f * sinf(6 * angle)), 3);
            Vec ray = dir(angle);
            float speed = (4 + 22 * f * f) * (1 + .49f * jet);
            spark(s.pos + ray * (random() * 45),
                  ray * speed + dir(angle + tau * .25f) * (3 + 4 * random()) + Vec{0, -1},
                  .31f + 1.72f * r * r * r, 25 + random() * 64);
        }
    }
    if (t > 39)
        return;
    float envelope = ease(1 - t / 40);
    float radius = 1 - expf(-t * .17f);
    // Uneven jets launch the hot front. The secondaries orbit in its
    // wake, exposing cooler pockets between the incandescent fingers.
    for (int j = 0; j < 16; j++) {
        float angle = j * tau / 16 + s.spin + .018f * t + .09f * sinf(j * 24.7f);
        float length = radius * (120 + 58 * sinf(j * 29.08f) + 28 * cosf(j * 12.24f));
        Vec radial = dir(angle), side = dir(angle + tau / 4);
        Vec q = s.pos + radial * length + Vec{0, -t * t * .047f};
        Vec v = radial * (22 * expf(-t * .16f)) + side * (7.5f + 4 * cosf(j * 22.4f));
        float strength = (.6f + .5f * cosf(41.56f * j + .18f * t)) * envelope;
        stamp(q, (19 + random() * 32) * (1 - .015f * t), v, .55f * envelope + strength, .17f * envelope,
              3 * sinf(j * 4.f));
        stamp(q + side * 18, 10 + 18 * random(), v * .6f, strength * 1.23f, .14f * envelope, -2);
        if (t < 24) {
            float l = random();
            spark(q, v * .55f + radial * random() * 6, .4f + 1.5f * l * l, 17 + random() * 64);
        }
    }
    float core = ease(1 - t / 20);
    stamp(s.pos + Vec{0, -t * 1.2f}, 55 + 1.5f * t, {0, -5}, 2.46f * core, .17f * core, 5.f);
    // The fast outer front catches the gold seal, then fragments into sparks.
    for (int j = 0; j < 92; j++) {
        float phase = tau * j / 92 + s.spin;
        float a = phase + t * .024f;
        Vec radial = dir(a);
        float r = (205 + 10 * sinf(phase * 6) + 8 * sinf(phase * 13)) * (1 - expf(-t * .135f));
        float f = ease((t - 5) / 9) * ease((32 - t) / 14) * (.67f + .33f * sinf(phase * 9 + sin(phase * 4)));
        stamp(s.pos + radial * r, (8 + random() * 15) * f + 2, dir(a + tau / 4) * 12 + radial * 3,
              f * (.69f + .62f * random()), .11f * f, 1.4f * f);
    }
}
void Pyre::step(Vec p, bool held, bool ignite) {
    tick = (tick + 1) % N;
    p.x = std::clamp(p.x, 0.f, 1280.f);
    p.y = std::clamp(p.y, 0.f, 720.f);
    const Vec motion = held && drawing ? p - previous : Vec{};
    if (solar) {
        frameNumber = (frameNumber + 1u) & 0xfffff;
        if (blast >= 0)
            blast = std::min(blast + 1, 1000);
        // A freehand burst or recognised slash can happen without a
        // button-up. Return to a live stroke once the front has passed.
        if (held && !ignite && (!drawing || blast >= (mode == Spell::Wind ? 82 : 48))) {
            sustained = 0;
            blast = -1;
        }
        if (held) {
            sustained = std::min(1 << 20, sustained + 1);
            energy = ease((sustained - 6) / 88.f);
            idle = 0;
        } else {
            idle = std::min(1000, idle + 1);
        }
    }
    if (hostFlow)
        advance();
    if (mode == Spell::Confluence)
        orbitStep(p, ignite);
    else if (held) {
        Vec v = drawing ? p - previous : Vec{};
        if (v.length() > 1)
            heading = v * (1 / v.length());
        if (mode == Spell::Fire) {
            emit(p, v);
            if (solar)
                furnace(p, v);
        } else
            channel(p, v);
    }
    drawing = held;
    previous = p;
    if (ignite && mode != Spell::Confluence) {
        bursts.push_back({p, 0, tau * random(), heading});
        origin = p;
        axis = heading;
        blast = 0;
    }
    for (auto& b : bursts)
        if (mode == Spell::Fire)
            erupt(b);
        else
            strike(b);
    if (solar) {
        // Emission recipes above still consume the deterministic host random
        // stream. GPU motes have their own history and never require readback.
        sparks.clear();
        if (hostFlow && mode == Spell::Fire && blast >= 0 && blast < 42)
            pressureWave(origin, blast);
        transport(p, motion, held);
    }
    for (Spark& s : sparks) {
        std::move_backward(s.tail.begin(), s.tail.end() - 1, s.tail.end());
        s.tail[0] = s.body.pos;
        int x = std::clamp(int(s.body.pos.x * scale), 0, w - 1);
        int y = std::clamp(int(s.body.pos.y * scale), 0, h - 1);
        Vec air = a[y * w + x].v * (1 / scale);
        pyre_cinder(&s.body, &air, s.coupling, s.weight);
        ++s.age;
    }
    for (auto& b : bursts)
        ++b.age;
    std::erase_if(sparks, [](const Spark& s) { return s.age >= s.life; });
    std::erase_if(bursts, [this](const Ignition& b) { return b.age >= (mode == Spell::Rift ? 98 : 72); });
}

RGB Layer::at(float x, float y) const {
    x = std::clamp(x, 0.f, w - 1.001f);
    y = std::clamp(y, 0.f, h - 1.001f);
    int i = int(y) * w + int(x);
    float u = x - int(x), v = y - int(y);
    return (pixels[i] * (1 - u) + pixels[i + 1] * u) * (1 - v) +
           (pixels[i + w] * (1 - u) + pixels[i + w + 1] * u) * v;
}
void Pyre::streak(Vec from, Vec to, float width, RGB color) {
    Vec d = to - from;
    float distance = d.length();
    if (distance < .001f)
        distance = .001f;
    width *= zoom;
    float opacity = std::min(1.f, width);
    width = std::max(1.f, width);
    int n = std::max(1, int(distance * zoom * 1.35f));
    color = color * (opacity / std::max(1.f, 1.36f * width));
    for (int j = 0; j < n; j++) {
        Vec p = (from + d * ((j + .5f) / n)) * zoom;
        int l = std::max(0, int(p.x - width)), r = std::min(W - 1, int(p.x + width));
        int t = std::max(0, int(p.y - width)), b = std::min(H - 1, int(p.y + width));
        for (int y = t; y <= b; y++)
            for (int x = l; x <= r; x++) {
                float dx = x - p.x, dy = y - p.y;
                float weight = sat(1 - (dx * dx + dy * dy) / (width * width));
                RGB& v = pyramid[0].pixels[y * W + x];
                v = v + color * (weight * weight);
            }
    }
}

void Pyre::sigil(Ignition s) {
    float t = s.age / 60.f;
    float radius = 92 + 146 * (1 - expf(-t * 6));
    float fade = ease(t * 12) * ease(1 - t);
    if (fade <= 0)
        return;
    auto point = [&](float r, float a) { return s.pos + dir(a) * (radius * r); };
    auto line = [&](float ra, float aa, float rb, float ab, float opacity, float width) {
        streak(point(ra, aa), point(rb, ab), width, RGB{6.4f, 2.1f, .28f} * (opacity * fade));
    };
    for (int i = 0; i < 720; i++) {
        float a = tau * i / 720;
        float f = .55f + .45f * cosf(7 * a + t * 5);
        if (i % 120 < 94)
            line(1, a + .49f * t, 1, a + .49f * t + tau / 720, .82f * f, 1);
        if (i % 60 > 10)
            line(.90f, a - .43f * t, .90f, a - .43f * t + tau / 720, .5f * f, .78f);
        if (i % 120 < 29)
            line(1.04f, a - t, 1.04f, a - t + tau / 720, .44f, .7f);
    }
    for (int j = 0; j < 96; j++) {
        float a = tau * j / 96 + .49f * t;
        if (j % 16 >= 13)
            continue;
        if (j % 4 == 2) {
            for (float sign : {1.f, -1.f}) {
                line(.979f, a, .949f, a + sign * .018f, .78f, .85f);
                line(.949f, a + sign * .018f, .922f, a, .61f, .85f);
            }
        } else if (j % 4 == 0) {
            line(.977f, a, .914f, a, .62f, .95f);
            for (float sign : {1.f, -1.f})
                line(.953f, a, .93f, a + sign * .017f, .78f, .9f);
        } else
            line(.966f, a, .95f, a, .44f, .85f);
        if (j % 16 == 0) {
            for (float sign : {1.f, -1.f}) {
                line(1.14f, a, 1, a + sign * .034f, 1.f, 1.2f);
                line(1, a + sign * .034f, .96f, a, .83f, 1.f);
            }
            line(1.18f, a, 1.27f, a, .85f, 1.f);
            for (float sign : {1.f, -1.f}) {
                line(1.06f, a + sign * .036f, 1.01f, a + sign * .093f, .66f, 1.f);
                line(1.06f, a + sign * .036f, 1.04f, a + sign * .118f, .42f, .8f);
            }
        }
    }
}

void Pyre::bloom() {
    // A separable tent filter produces smooth, energy-preserving downsampling.
    for (size_t j = 1; j < pyramid.size(); j++) {
        auto &lo = pyramid[j], &hi = pyramid[j - 1];
#pragma omp parallel for
        for (int y = 0; y < lo.h; y++)
            for (int x = 0; x < lo.w; x++) {
                RGB v{};
                for (int k = -1; k <= 2; k++) {
                    int i = std::clamp(y * 2 + k, 0, hi.h - 1) * hi.w + 2 * x;
                    RGB a = hi.pixels[i - (x > 0)] + hi.pixels[i + (x + 1 < lo.w ? 2 : 1)];
                    RGB b = hi.pixels[i] + hi.pixels[i + 1];
                    v = v + (a + b * 3) * ((k == 0 || k == 1) ? 3 : 1);
                }
                lo.pixels[y * lo.w + x] = v * (1 / 64.f);
            }
    }
    for (int j = int(pyramid.size()) - 2; j >= 1; j--) {
        auto &lo = pyramid[j + 1], &hi = pyramid[j];
#pragma omp parallel for
        for (int y = 0; y < hi.h; y++)
            for (int x = 0; x < hi.w; x++) {
                auto& v = hi.pixels[y * hi.w + x];
                v = v + lo.at(x * .5f - .25f, y * .5f - .25f) * .91f;
            }
    }
}
const uint8_t* Pyre::render(bool transparent, uint16_t* hdr, float peak, float white, float subframe) {
    if (solar)
        return solar->read(transparent, hdr, peak, white, subframe);
// Bring sub-grid detail along with the rolling front. Distort sampling
// coordinates first so hot emission and soot share the same silhouette.
#pragma omp parallel for
    for (int y = 0; y < H; y++) {
        for (int x = 0; x < W; x++) {
            int i = y * W + x;
            float u = x / zoom, v = y / zoom;
            Cell n = sampleCurl(u + tick, v + tick * 4);
            Cell m = sampleCurl(2 * u - tick, 2 * v + tick * 9);
            float dx = n.v.x * 1.8f + m.v.x * .6f, dy = n.v.y * 1.8f + m.v.y * .6f;
            float xx = std::clamp((u + dx) * scale, 0.f, w - 1.01f);
            float yy = std::clamp((v + dy) * scale, 0.f, h - 1.01f);
            int k = int(yy) * w + int(xx);
            float fx = xx - int(xx), fy = yy - int(yy);
            auto interp = [&](float Cell::* channel) {
                return mix(mix(a[k].*channel, a[k + 1].*channel, fx),
                           mix(a[k + w].*channel, a[k + w + 1].*channel, fx), fy);
            };
            float grain = n.heat * .24f + m.heat * .064f + .19f * n.soot;
            float coarse = sampleCurl(u * .75f + tick, v * .68f + tick * 3).heat;
            grain += .14f * coarse;
            float e = interp(&Cell::heat), s = interp(&Cell::soot);
            if (mode == Spell::Wind)
                grain *= .27f;
            if (mode == Spell::Water) {
                grain *= .31f;
                if (!bursts.empty()) {
                    Vec d = Vec{u, v} - bursts.back().pos;
                    float k = ease((113 - d.y - .00038f * d.x * d.x) / 56);
                    e *= k;
                    s *= k;
                }
            }
            if (mode == Spell::Rift && !bursts.empty()) {
                auto& tear = bursts.back();
                float t = tear.age;
                Vec d = Vec{u, v} - tear.pos;
                float aperture = 117 * ease(t / 16) * ease((86 - t) / 33) * sat(1 - d.y * d.y / 47000);
                float k = ease((fabsf(d.x) - aperture + 20) / 28);
                e *= k;
                s *= k;
            }
            heat[i] = std::clamp(e * (.83f + grain) + .195f * grain * sat(e * 4), 0.f, 2.8f);
            soot[i] = std::max(0.f, s * (1 + grain));
        }
    }
    // All rows must be available before the optical kernels read neighbouring rows.
#pragma omp parallel for
    for (int y = 0; y < H; y++) {
        if (mode == Spell::Confluence) {
            for (int x = 0; x < W; x++) {
                int i = y * W + x;
                float e = heat[i] * heat[i], t = soot[i];
                if (e < 1e-8f) {
                    red[i] = green[i] = blue[i] = 0;
                    continue;
                }
                RGB c{.16f, .34f, 1.2f};
                if (orbit.collapse < 19) {
                    c = {};
                    float total = 1e-20f;
                    for (int k = 0; k < 3; k++) {
                        auto& q = orbit.body[k];
                        if (q.radius <= 0)
                            continue;
                        Vec d = Vec{x / zoom, y / zoom} - q.p;
                        float r = 1 / (d.x * d.x + d.y * d.y + 4900);
                        float weight = r * r * r;
                        total += weight;
                        RGB tone = k == 0   ? RGB{2.8f, .34f, .016f}
                                   : k == 1 ? RGB{.024f, .42f, 1.7f}
                                            : RGB{.16f, .95f, .68f};
                        c = c + tone * weight;
                    }
                    c = c * (1 / total);
                } else {
                    Vec d = Vec{x / zoom, y / zoom} - orbit.center;
                    float angle = atan2f(d.y, d.x) * 3 + orbit.angle * .7f + .008f * d.length() + .65f * t;
                    c = {.34f + .33f * cosf(angle), .17f + .16f * cosf(angle + 2.09f),
                         .57f + .54f * cosf(angle + 4.18f)};
                    e *= .76f;
                }
                red[i] = c.r * e;
                green[i] = c.g * e;
                blue[i] = c.b * e;
            }
        } else if (mode == Spell::Fire)
            pyre_radiance(heat.data() + y * W, red.data() + y * W, green.data() + y * W, blue.data() + y * W,
                          W);
        else {
            auto optics = mode == Spell::Wind    ? gale_scatter
                          : mode == Spell::Water ? tide_surface
                                                 : rift_emission;
            float* src = mode == Spell::Wind ? soot.data() : heat.data();
            int k = y * W, d = std::max(1, int(zoom * 1.7f));
            optics(src + k, src + std::max(0, y - d) * W, src + std::min(H - 1, y + d) * W, red.data() + k,
                   green.data() + k, blue.data() + k, W);
        }
        for (int i = y * W; i < (y + 1) * W; i++) {
            pyramid[0].pixels[i] = {red[i], green[i], blue[i]};
        }
    }
    if (mode == Spell::Confluence)
        drawOrbit();
    for (const auto& s : bursts)
        if (mode == Spell::Fire)
            sigil(s);
        else
            ornament(s);
    for (const Spark& s : sparks) {
        if (mode != Spell::Fire) {
            mote(s);
            continue;
        }
        float f = s.age / s.life;
        float glow = (.75f + .25f * sinf(s.phase + .41f * s.age)) * ease(1 - f);
        float intensity = .35f + .85f * s.radius;
        RGB color = RGB{6.2f, 2.35f * (1 - f) * (1 - f), .37f * ease(1 - f * 2)} * intensity;
        streak(s.body.pos, s.body.pos, 1.35f * s.radius, color * (glow * 3.f));
        Vec p = s.body.pos;
        for (int i = 0; i < 6; i++) {
            float k = powf(1 - i / 6.f, 2.9f);
            float shutter = (i == 0 ? (.38f + .59f * s.coupling * 8) : 1.f);
            streak(p, p + (s.tail[i] - p) * shutter, s.radius * k, color * (glow * k * k * .47f));
            p = p + (s.tail[i] - p) * shutter;
        }
        if (s.radius > 1.51f) {
            streak(s.body.pos, s.body.pos, 2.8f * s.radius, color * (.46f * glow));
        }
    }
    bloom();
#pragma omp parallel
    {
        std::vector<Composite> row(W);
#pragma omp for
        for (int y = 0; y < H; y++) {
            for (int x = 0; x < W; x++) {
                int i = y * W + x;
                RGB fire = pyramid[0].pixels[i];
                RGB bloom = pyramid[1].at(x * .5f - .25f, y * .5f - .25f);
                RGB scatter = pyramid[4].at(x / 16.f - .46875f, y / 16.f - .46875f);
                float alpha = 1.f - 1.f / (1.f + soot[i] * 1.5f);
                float shade =
                    std::clamp(.62f + soot[i] - soot[std::max(0, y - int(8 * zoom)) * W + x], .09f, 1.2f);
                RGB smoke = RGB{.115f, .116f, .162f} * shade +
                            RGB{.17f * scatter.r, .056f * scatter.g, .014f * scatter.b};
                float u = (x - W * .5f) / W, v = (y - H * .5f) / H;
                RGB night = RGB{.007f, .010f, .022f} * sat(1.09f - 2.3f * (u * u + v * v));
                if (mode == Spell::Confluence) {
                    smoke = RGB{.053f, .056f, .124f} * shade + scatter * .09f;
                    bloom = {bloom.r * 1.08f, bloom.g * 1.52f, bloom.b * 1.6f};
                } else if (mode == Spell::Rift) {
                    smoke = RGB{.067f, .014f, .17f} * shade + scatter * .13f;
                    bloom = {bloom.r * .8f, bloom.g * 1.65f, bloom.b * 2.f};
                } else if (mode == Spell::Wind) {
                    smoke = RGB{.18f, .26f, .29f} * shade;
                    bloom = bloom * .42f;
                } else if (mode == Spell::Water) {
                    alpha *= .36f;
                    smoke = RGB{.01f, .09f, .15f} * shade;
                    bloom = bloom * .46f;
                }
                RGB c = fire + RGB{bloom.r * .049f, bloom.g * .028f, bloom.b * .025f} + smoke * alpha;
                if (!transparent)
                    c = c + night * (1 - alpha);
                row[x] = {c, transparent ? alpha : 1.f};
            }
            if (hdr)
                scene_half(row.data(), hdr + 4 * y * W, W, peak, white);
            else
                pyre_resolve(row.data(), pixels.data() + 4 * y * W, W);
        }
    }
    return pixels.data();
}
