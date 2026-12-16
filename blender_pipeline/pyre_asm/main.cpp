#include "pyre.hpp"
#include <SDL.h>
#include <algorithm>
#include <charconv>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <omp.h>
#include <stdexcept>
#include <string_view>

namespace {
constexpr int frames = 270, rate = 60;
struct Options {
    int width = 1280, grid = 1280, frame = -1;
    bool render = false, transparent = false, once = false;
    uint32_t seed = 4301;
    Spell spell = Spell::Fire;
};
Options parse(int argc, char** argv) {
    Options o;
    for (int i = 1; i < argc; i++) {
        std::string_view arg = argv[i];
        auto number = [&](auto& dest) {
            if (++i >= argc)
                throw std::invalid_argument("missing argument");
            std::string_view text = argv[i];
            auto end = text.data() + text.size();
            auto result = std::from_chars(text.data(), end, dest);
            if (result.ec != std::errc{} || result.ptr != end)
                throw std::invalid_argument("expected an integer");
        };
        if (arg == "--spell" && i + 1 < argc) {
            std::string_view spell = argv[++i];
            if (spell == "water")
                o.spell = Spell::Water;
            else if (spell == "wind")
                o.spell = Spell::Wind;
            else if (spell == "confluence")
                o.spell = Spell::Confluence;
            else if (spell == "konsole")
                o.spell = Spell::Rift;
            else if (spell == "fire")
                o.spell = Spell::Fire;
            else
                throw std::invalid_argument("expected fire, water, wind, konsole or confluence");
        } else if (arg == "--width")
            number(o.width);
        else if (arg == "--grid")
            number(o.grid);
        else if (arg == "--seed")
            number(o.seed);
        else if (arg == "--render")
            o.render = true;
        else if (arg == "--frame") {
            number(o.frame);
            if (o.frame < 0 || o.frame >= 480)
                throw std::invalid_argument("frame out of range");
            o.render = true;
        } else if (arg == "--transparent")
            o.transparent = true;
        else if (arg == "--once")
            o.once = true;
        else if (arg == "--help") {
            std::puts(
                "Elemental Desktop Spells   |   --spell fire|water|wind|konsole|confluence\n"
                "  Hold either thumb button to draw, release to ignite. Space replays. Esc exits.\n"
                "  --once         exit the player when the demo ends\n"
                "  --render       stream 270 frames (480 for Confluence) of raw RGBA8 to stdout at 60 "
                "fps\n"
                "  --frame N      stream one frame (0..269, Confluence 0..479)\n"
                "  --transparent  export straight alpha instead of the studio backdrop\n"
                "  --width N      output width 320..3840 (default 1280)\n"
                "  --grid N       simulation width 320..1920 (default 1280)\n"
                "  Both widths must be multiples of 16. Aspect ratio is 16:9.\n"
                "  --seed N       unsigned 32-bit seed (default 4301)");
            std::exit(0);
        } else
            throw std::invalid_argument("unknown argument, see --help");
    }
    if (o.spell != Spell::Confluence && o.frame >= frames)
        throw std::invalid_argument("frame out of range");
    if (o.render && o.once)
        throw std::invalid_argument("--once is for playback only");
    if (!o.render && o.transparent)
        throw std::invalid_argument("--transparent needs --render or --frame");
    return o;
}

void writeFrames(Pyre& pyro, const Options& o) {
    const size_t bytes = size_t(o.width) * (o.width * 9 / 16) * 4;
    for (int i = 0; i < (o.spell == Spell::Confluence ? 480 : frames); i++) {
        pyro.demo(i);
        if (o.frame >= 0 && i != o.frame)
            continue;
        if (std::fwrite(pyro.render(o.transparent), 1, bytes, stdout) != bytes)
            throw std::runtime_error("frame write failed");
        if (o.frame >= 0)
            break;
    }
    if (std::fflush(stdout))
        throw std::runtime_error("flush failed");
}

void check(bool ok) {
    if (!ok)
        throw std::runtime_error(SDL_GetError());
}
void play(Pyre& pyro, const Options& o) {
    check(SDL_Init(SDL_INIT_VIDEO) == 0);
    std::atexit(SDL_Quit);
    SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "linear");
    std::unique_ptr<SDL_Window, decltype(&SDL_DestroyWindow)> window(
        SDL_CreateWindow("1 Fire    2 Water    3 Wind    4 Konsole    5 Confluence   |   Right click to "
                         "fuse    •    Space replay    •    Esc exit",
                         SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, 1280, 720,
                         SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI),
        SDL_DestroyWindow);
    check(bool(window));
    std::unique_ptr<SDL_Renderer, decltype(&SDL_DestroyRenderer)> renderer(
        SDL_CreateRenderer(window.get(), -1, 0), SDL_DestroyRenderer);
    check(bool(renderer));
    auto* r = renderer.get();
    check(SDL_RenderSetLogicalSize(r, 1280, 720) == 0);
    std::unique_ptr<SDL_Texture, decltype(&SDL_DestroyTexture)> texture(
        SDL_CreateTexture(r, SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_STREAMING, o.width,
                          o.width * 9 / 16),
        SDL_DestroyTexture);
    check(bool(texture));
    auto present = [&] {
        check(SDL_RenderClear(r) == 0);
        check(SDL_RenderCopy(r, texture.get(), nullptr, nullptr) == 0);
        SDL_RenderPresent(r);
    };
    int demo = 0, remaining = 0;
    bool orbit = false;
    auto length = [&] { return pyro.spell() == Spell::Confluence ? 480 : frames; };
    int thumb = 0;
    bool release = false, painted = false;
    Vec p{640, 360};
    auto start = [&] {
        orbit = pyro.spell() == Spell::Confluence && !o.once;
        demo = orbit ? -1 : 0;
        remaining = orbit ? frames : 0;
        thumb = 0;
        release = false;
        pyro.reset(o.seed);
    };
    start();
    double delta = 1.0 / rate;
    auto now = []() { return double(SDL_GetPerformanceCounter()) / SDL_GetPerformanceFrequency(); };
    double next = now();
    while (true) {
        bool idle = demo < 0 && !remaining && !thumb && !release;
        SDL_Event e;
        if (idle) {
            check(SDL_WaitEvent(&e) == 1);
            next = now();
        }
        bool redraw = false;
        while (idle || SDL_PollEvent(&e)) {
            idle = false;
            if (e.type == SDL_QUIT || (e.type == SDL_KEYDOWN && e.key.keysym.sym == SDLK_ESCAPE))
                return;
            if (e.type == SDL_WINDOWEVENT) {
                if (e.window.event == SDL_WINDOWEVENT_FOCUS_LOST) {
                    thumb = 0;
                    release = false;
                }
                if (e.window.event == SDL_WINDOWEVENT_EXPOSED ||
                    e.window.event == SDL_WINDOWEVENT_SIZE_CHANGED)
                    redraw = true;
            }
            if (o.once)
                continue;
            if (e.type == SDL_KEYDOWN && !e.key.repeat && e.key.keysym.sym >= SDLK_1 &&
                e.key.keysym.sym <= SDLK_5) {
                constexpr Spell modes[] = {Spell::Fire, Spell::Water, Spell::Wind, Spell::Rift,
                                           Spell::Confluence};
                pyro.select(modes[e.key.keysym.sym - SDLK_1], o.seed);
                start();
            }
            if (e.type == SDL_KEYDOWN && e.key.keysym.sym == SDLK_SPACE && !e.key.repeat) {
                start();
            }
            if (pyro.spell() == Spell::Confluence) {
                if (e.type == SDL_MOUSEMOTION)
                    p = {float(e.motion.x), float(e.motion.y)};
                if (e.type == SDL_MOUSEBUTTONDOWN && e.button.button == SDL_BUTTON_RIGHT && orbit) {
                    p = {float(e.button.x), float(e.button.y)};
                    orbit = false;
                    release = true;
                }
                continue;
            }
            if (e.type == SDL_MOUSEBUTTONDOWN && !thumb &&
                (e.button.button == SDL_BUTTON_X1 || e.button.button == SDL_BUTTON_X2)) {
                if (demo >= 0)
                    pyro.reset(o.seed);
                demo = -1;
                thumb = e.button.button;
                p = {float(e.button.x), float(e.button.y)};
                release = false;
                remaining = frames;
            }
            if (e.type == SDL_MOUSEMOTION && thumb)
                p = {float(e.motion.x), float(e.motion.y)};
            if (e.type == SDL_MOUSEBUTTONUP && e.button.button == thumb) {
                p = {float(e.button.x), float(e.button.y)};
                thumb = 0;
                release = true;
            }
        }
        double time = now();
        if (demo < 0 && !remaining && !thumb && !release) {
            if (painted && redraw)
                present();
            continue;
        }
        if (time < next) {
            SDL_Delay(std::max(1, int((next - time) * 1000)));
            continue;
        }
        // Simulate at 60 Hz even when presentation skips a frame. Limit catch-up after a stall.
        next = std::max(next, time - 2 * delta);
        do {
            if (demo >= 0) {
                pyro.demo(demo++);
                if (demo == length())
                    demo = -1;
            } else {
                if (thumb || release || orbit)
                    remaining = frames;
                pyro.step(p, thumb || release, release);
                release = false;
                --remaining;
            }
            next += delta;
        } while (time >= next && (demo >= 0 || remaining));
        check(SDL_UpdateTexture(texture.get(), nullptr, pyro.render(), o.width * 4) == 0);
        present();
        painted = true;
        if (o.once && demo < 0)
            return;
    }
}
} // namespace
int main(int argc, char** argv) {
    try {
        if (!__builtin_cpu_supports("x86-64-v3"))
            throw std::runtime_error("requires x86-64-v3 with AVX2 and FMA");
        auto o = parse(argc, argv);
        if (!std::getenv("OMP_NUM_THREADS"))
            omp_set_num_threads(std::min(10, omp_get_max_threads()));
        Pyre pyro(o.grid, o.width, o.seed);
        pyro.select(o.spell, o.seed);
        if (o.render)
            writeFrames(pyro, o);
        else
            play(pyro, o);
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "Pyre: %s\n", e.what());
        return 1;
    }
}
