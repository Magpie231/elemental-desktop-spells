// Identical host timing boundaries for the 0.2.1 and current renderer. No I/O in timed regions.
#include "pyre.hpp"
#include <algorithm>
#include <charconv>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <omp.h>
#include <stdexcept>
#include <vector>
#include <thread>

using Clock = std::chrono::steady_clock;
static double ms(Clock::time_point a, Clock::time_point b) {
    return std::chrono::duration<double, std::milli>(b - a).count();
}
static int number(const char* text, int lower, int upper) {
    int value;
    auto end = text + std::strlen(text);
    auto r = std::from_chars(text, end, value);
    if (r.ec != std::errc{} || r.ptr != end || value < lower || value > upper)
        throw std::invalid_argument("number out of range");
    return value;
}
int main(int argc, char** argv) try {
    if (!__builtin_cpu_supports("x86-64-v3"))
        throw std::runtime_error("requires x86-64-v3");
    const int width = argc > 1 ? number(argv[1], 320, 3840) : 1280;
    const int grid = argc > 2 ? number(argv[2], 320, 1920) : 1280;
    const int runs = argc > 3 ? number(argv[3], 1, 10000) : 2;
    const bool hdr = argc > 4 && !strcmp(argv[4], "hdr");
    const bool direct = argc > 4 && !strcmp(argv[4], "direct");
    if (argc > 6 || (argc > 4 && !direct && !hdr && std::strcmp(argv[4], "sdr")))
        throw std::invalid_argument("expected [width grid runs sdr|hdr|direct ticks]");
    const int limit = argc > 5 ? number(argv[5], 1, 1000000) : 480;
    const char* pace = std::getenv("BENCH_PACED_HZ");
    const int hz = pace ? number(pace, 0, 120) : 0;
    const char* held = std::getenv("BENCH_HOLD");
    const bool hold = held && !std::strcmp(held, "1");
    const char* landscape = std::getenv("BENCH_STAGE");
    const bool stage = landscape && !std::strcmp(landscape, "1");
    if (stage && !direct)
        throw std::invalid_argument("BENCH_STAGE needs Solar direct mode");
    if (hz != 0 && (!direct || (hz != 60 && hz != 120))) {
        fprintf(stderr, "Use 60 or 120 Hz with direct mode\n");
        return 1;
    }
    if (!std::getenv("OMP_NUM_THREADS"))
        omp_set_num_threads(std::min(10, omp_get_max_threads()));
    const auto start = Clock::now();
    Pyre p(grid, width, 4301);
#if __has_include("solar/solar.hpp")
    if (stage && p.accelerated()) {
        p.enableStage();
        fprintf(stderr, "Studio lighting and reflected landscape enabled\n");
    }
#endif
    std::vector<uint16_t> out(hdr ? width * width * 9 / 4 : 0);
    fprintf(stderr, "init %.2f ms, %d threads, grid %d, width %d, %s\n", ms(start, Clock::now()),
            omp_get_max_threads(), grid, width,
            direct ? "direct"
            : hdr  ? "hdr"
                   : "sdr");
    auto render = [&](float fraction = 0) {
#if __has_include("solar/solar.hpp")
        if (direct && p.accelerated()) {
            if (stage)
                p.preview(fraction, 12.5f, 2.5375f);
            else
                p.present(12.5f, 2.5375f, true, fraction);
            p.finish();
            return;
        }
#else
        (void)fraction;
#endif
        if (direct) {
            fprintf(stderr, "direct mode needs Solar\n");
            std::exit(1);
        }
        p.render(true, hdr ? out.data() : nullptr);
    };
    const char* names[] = {"rift", "fire", "wind", "water", "confluence"};
    Spell order[] = {Spell::Fire, Spell::Water, Spell::Wind, Spell::Rift, Spell::Confluence};
    if (const char* first = std::getenv("BENCH_FIRST")) {
        auto pos = std::find_if(std::begin(order), std::end(order), [&](Spell spell) {
            return !std::strcmp(first, names[static_cast<int>(spell)]);
        });
        if (pos == std::end(order))
            throw std::invalid_argument("BENCH_FIRST must be fire, wind, water, rift or confluence");
        std::rotate(std::begin(order), pos, std::end(order));
    }
    const char* filter = std::getenv("BENCH_SPELL");
    if (filter && std::none_of(std::begin(names), std::end(names),
                               [&](auto name) { return !std::strcmp(filter, name); }))
        throw std::invalid_argument("BENCH_SPELL must be fire, wind, water, rift or confluence");
    puts("spell,run,frame,step_ms,render_ms,total_ms,start_ns");
    for (int run = 0; run < runs; run++) {
        for (Spell s : order) {
            const char* name = names[static_cast<int>(s)];
            if (filter && strcmp(filter, name))
                continue;
            p.select(s, 4301);
            for (int i = 0; i < 12; ++i) {
                p.demo(i);
                render();
            }
            p.select(s, 4301);
            const int n = hold ? limit : std::min(limit, s == Spell::Confluence ? 480 : 270);
            auto origin = Clock::now();
            int substeps = hz == 120 ? 2 : 1;
            for (int frame = 0; frame < n * substeps; ++frame) {
                if (hz)
                    std::this_thread::sleep_until(origin +
                                                  std::chrono::nanoseconds(1000000000LL * frame / hz));
                int i = frame / substeps;
                float fraction = (frame % substeps) * .5f;
                auto a = Clock::now();
                if (!fraction) {
                    if (hold)
                        p.step({640 + 57 * std::sin(.028f * i), 416 + 46 * std::sin(.047f * i)}, true, false);
                    else
                        p.demo(i);
                }
                auto b = Clock::now();
                render(fraction);
                auto c = Clock::now();
                auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(a.time_since_epoch());
                printf("%s,%d,%g,%.6f,%.6f,%.6f,%lld\n", name, run, i + fraction, ms(a, b), ms(b, c),
                       ms(a, c), static_cast<long long>(ns.count()));
            }
            fflush(stdout);
        }
    }
    return 0;
} catch (const std::exception& error) {
    std::fprintf(stderr, "benchmark: %s\n", error.what());
    return 1;
}
