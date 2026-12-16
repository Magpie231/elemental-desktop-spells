#include "../pyre.hpp"
#include "solar.hpp"
#include "bins.hpp"
#include <algorithm>
#include <cassert>
#include <chrono>
#include <cstring>
#include <cstdio>
#include <omp.h>

static void near(float a, float b) {
    assert(std::abs(a - b) <= .00008f);
}
using Scan = decltype(&solar_ends8);
static uint32_t reference(uint32_t* values, unsigned length, uint32_t first) {
    for (unsigned j = 0; j < length; j++)
        values[j] = first += values[j];
    return first;
}
static void checkScan(Scan scan, unsigned n, bool bench) {
    std::vector<uint32_t> raw(n + 2, 0xcab005e);
    for (unsigned i = 0; i < n; i++)
        raw[i + 1] = (i * 7877u + 0x2071) % (i + 13) % 13;
    auto expected = raw, test = raw;
    auto end = reference(expected.data() + 1, n, n);
    assert(scan(test.data() + 1, n, n) == end && expected == test);
    if (!bench)
        return;
    using Clock = std::chrono::steady_clock;
    std::vector<double> samples;
    samples.reserve(16000);
    for (int j = 0; j < 16000; j++) {
        test = raw;
        auto a = Clock::now();
        auto got = scan(test.data() + 1, n, n);
        auto b = Clock::now();
        assert(got == end && expected == test);
        samples.push_back(std::chrono::duration<double, std::nano>(b - a).count());
    }
    std::sort(samples.begin(), samples.end());
    printf("%4u counts %9s ns p50 %5.0f p99 %5.0f\n", n,
           scan == reference     ? "scalar"
           : scan == solar_ends8 ? "AVX2"
                                 : "AVX-512",
           samples[7999], samples[15839]);
}

static void checkBins(bool wide) {
    // Exercise viewport clipping, a partial bottom tile, overlaps and holes.
    for (int width : {320, 336, 768, 1280, 1920}) {
        int height = width * 9 / 16;
        unsigned across = width / 16, rows = (height + 15) / 16;
        Bins bins;
        bins.init(width, height, wide);
        std::vector<Source> input = {{-2, 7, 19, -.5f, 1, 2, 3, 4},
                                     {16, 16, 9, 9, 0, 1, 2, 1},
                                     {30, 33, 21, 1, -1, 2, 1, 0},
                                     {-80, -37, 33, 0, 0, 0, 0, 0},
                                     {width - 1.f, height - 1.f, 34, 5, 2, 3, 4, 1},
                                     {16, 16, 49, 2, 1, 2, 4, 5}};
        for (auto s : input)
            bins.push(s);
        std::vector<uint32_t> words(32768, 0xdeadbeef);
        auto bytes = bins.pack(words.data(), words.size() * 4);
        assert(bytes % 16 == 0 && words.at(bytes / 4) == 0xdeadbeef);
        assert(words[0] == across * rows + 1);
        for (unsigned y = 0; y < rows; y++)
            for (unsigned x = 0; x < across; x++) {
                unsigned tile = y * across + x;
                unsigned at = words.at(tile);
                for (const auto& s : input) {
                    if (s.x + s.radius < x * 16 || s.y + s.radius < y * 16 ||
                        s.x - s.radius >= (x + 1) * 16 || s.y - s.radius >= (y + 1) * 16)
                        continue;
                    unsigned address = words.at(at++);
                    assert(address % 4 == 0 && address + 8 <= bytes / 4);
                    assert(!std::memcmp(words.data() + address, &s, sizeof(s)));
                }
                assert(at == words.at(tile + 1));
            }
        // A second pack starts empty. Insufficient capacity fails before
        // writing anything and leaves the pending list available for retry.
        bytes = bins.pack(words.data(), words.size() * 4);
        assert(words[0] == words[across * rows]);
        assert(bytes / 4 == (across * rows + 4u) / 4u * 4u);
        const auto before = words;
        bins.push(input.front());
        try {
            bins.pack(words.data(), bytes);
            assert(false);
        } catch (const std::runtime_error&) {
        }
        assert(before == words);
        assert(bins.pack(words.data(), words.size() * 4) > bytes);
    }
}

static void unpack(const uint16_t* rgba, float* g, float* b, float* r, unsigned n) {
    for (unsigned i = 0; i < n; ++i) {
        _Float16 pixel[4];
        std::memcpy(pixel, rgba + 4 * i, sizeof(pixel));
        r[i] = pixel[0];
        g[i] = pixel[1];
        b[i] = pixel[2];
    }
}
static void checkPlanar(bool bench) {
    using Clock = std::chrono::steady_clock;
    constexpr int width = 3840;
    constexpr float sentinel = -9.135f;
    for (auto split : {unpack, solar_gbr8, solar_gbr16}) {
        if (split == solar_gbr16 && !__builtin_cpu_supports("avx512bw"))
            continue;
        for (int n : {0, 16, 336, width, 65536}) {
            std::vector<uint16_t> rgba(4 * n + 2);
            for (int i = 0; i < n; i++) {
                for (int j = 0; j < 4; ++j)
                    rgba[1 + 4 * i + j] = ((i * 31 + j * 823) % 0x7c00) | ((i & 1) << 15);
            }
            std::vector<float> ref(3 * (n + 2), sentinel), got(ref);
            auto test = [&](auto op, auto& result) {
                auto* g = result.data() + 1;
                op(rgba.data() + 1, g, g + n + 2, g + 2 * (n + 2), n);
            };
            test(unpack, ref);
            test(split, got);
            assert(!std::memcmp(ref.data(), got.data(), ref.size() * sizeof(float)));
        }
        if (!bench)
            continue;
        constexpr int height = 2160, n = height * width;
        std::vector<uint16_t> rgba(4 * n, 0x4100);
        std::vector<float> planes(3 * n);
        for (int threads : {1, 8}) {
            std::vector<double> samples;
            for (int i = 0; i < 36; ++i) {
                auto start = Clock::now();
#pragma omp parallel for schedule(static) num_threads(threads)
                for (int y = 0; y < height; ++y) {
                    auto* g = planes.data() + width * y;
                    split(rgba.data() + width * 4 * y, g, g + n, g + 2 * n, width);
                }
                samples.push_back(std::chrono::duration<double, std::milli>(Clock::now() - start).count());
            }
            std::sort(samples.begin(), samples.end());
            printf("4K linear to planar %9s %d threads median ms %.3f\n",
                   split == unpack       ? "C++"
                   : split == solar_gbr8 ? "AVX2"
                                         : "AVX-512BW",
                   threads, samples[17]);
        }
    }
}

int main(int argc, char**) {
    bool zmm = __builtin_cpu_supports("avx512f");
    for (auto scan : {reference, solar_ends8, solar_ends16}) {
        if (scan == solar_ends16 && !zmm)
            continue;
        for (unsigned n = 0; n <= 129; n++)
            checkScan(scan, n, false);
        for (unsigned n : {241, 1297, 3601, 8161})
            checkScan(scan, n, argc > 1);
    }
    checkBins(false);
    if (zmm)
        checkBins(true);
    checkPlanar(argc > 1);
    for (int width : {16, 320, 768, 1280, 1920}) {
        for (bool wide : {false, true}) {
            if (wide && !zmm)
                continue;
            auto half = wide ? solar_pack16 : solar_pack8;
            auto front = wide ? solar_front16 : solar_front8;
            std::vector<Cell> cells(width + 2, {{1.7f, -2.3f}, 1.75f, .85f});
            std::vector<uint16_t> packed(4 * width + 2, 0xface);
            for (int i = 0; i < width; i++)
                cells[i + 1].v.x = (i - width / 2) * .02137f;
            half(&cells[1], &packed[1], width);
            for (int i = 0; i < width; i++) {
                auto c = cells[i + 1];
                int k = 1 + i * 4;
                for (float f : {c.v.x, c.v.y, c.heat, c.soot}) {
                    _Float16 value = static_cast<_Float16>(f);
                    assert(!std::memcmp(&value, &packed[k++], 2));
                }
            }
            assert(packed.front() == 0xface && packed.back() == 0xface);
            auto before = cells;
            float s = width / 1280.f, R = s * 312.3f;
            float x0 = -.543f * width, y = 27.3f * s;
            front(&cells[1], width, x0, y, R, s);
            for (int i = 0; i < width; i++) {
                float x = x0 + i, d = sqrtf(x * x + y * y + 1);
                float u = (d - R) / (58 * s), w = std::max(0.f, 1 - u * u);
                float v = 11 * s * w * w / d;
                float k = std::clamp(1 + (d - R) / (78 * s), 0.f, 1.f);
                near(cells[i + 1].v.x, before[i + 1].v.x + x * v);
                near(cells[i + 1].v.y, before[i + 1].v.y + y * v);
                near(cells[i + 1].heat, before[i + 1].heat * k);
                near(cells[i + 1].soot, before[i + 1].soot * k);
            }
            assert(!std::memcmp(&cells.front(), &before.front(), sizeof(Cell)));
            assert(!std::memcmp(&cells.back(), &before.back(), sizeof(Cell)));
        }
    }
    printf("Tile lists, prefix scan, transport, planar HDR and radial impulse passed (AVX2%s).\n",
           zmm ? ", AVX-512" : "");
    if (argc == 1)
        return 0;
    for (int width : {768, 1280}) {
        int rows = width * 9 / 16;
        std::vector<Cell> cells(width * rows, {{1.7f, -2.3f}, 1.75f, .85f});
        std::vector<uint16_t> packed(4 * width * rows);
        for (bool wide : {false, true}) {
            if (wide && !zmm)
                continue;
            auto half = wide ? solar_pack16 : solar_pack8;
            auto front = wide ? solar_front16 : solar_front8;
            for (int n : {1, 4, 8, 10, 16}) {
                omp_set_num_threads(n);
                std::vector<double> pack, shock;
                using clock = std::chrono::steady_clock;
                for (int i = 0; i < 120; i++) {
                    auto a = clock::now();
#pragma omp parallel for schedule(static)
                    for (int y = 0; y < rows; y++)
                        half(&cells[width * y], &packed[4 * width * y], width);
                    auto b = clock::now();
#pragma omp parallel for schedule(static)
                    for (int y = 0; y < rows; y++)
                        front(&cells[width * y], width, -.5f * width, y - .5f * rows, width * .31f,
                              width / 1280.f);
                    auto c = clock::now();
                    pack.push_back(std::chrono::duration<double, std::micro>(b - a).count());
                    shock.push_back(std::chrono::duration<double, std::micro>(c - b).count());
                }
                std::sort(pack.begin(), pack.end());
                std::sort(shock.begin(), shock.end());
                printf("grid %d %3d bits %2d threads median us pack %7.2f front %7.2f\n", width,
                       wide ? 512 : 256, n, pack[59], shock[59]);
            }
        }
    }
}
