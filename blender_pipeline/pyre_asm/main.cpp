#include "pyre.hpp"
#include "solar/window.hpp"
#include <SDL_vulkan.h>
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
constexpr int frames = 270, rate = 60, fireFrames = 390;
struct Options {
    int width = 1280, grid = 1280, frame = -1;
    bool stage = false, render = false, transparent = false, once = false, ceremony = false;
    bool fullscreen = false, explicitWidth = false;
    bool scrgb = false, planar = false, explicitLevels = false;
    int peak = 1000, white = 203;
    int samples = 1;
    uint32_t seed = 4301;
    Spell spell = Spell::Fire;
    int length(Spell mode) const {
        if (mode == Spell::Confluence)
            return 480;
        return ceremony && mode == Spell::Fire ? fireFrames : frames;
    }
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
        auto setting = [&](const char* key, std::initializer_list<std::string_view> values) {
            if (++i >= argc || std::find(values.begin(), values.end(), argv[i]) == values.end())
                throw std::invalid_argument(std::string("invalid ") + key + ", see --help");
            if (setenv(key, argv[i], 1))
                throw std::runtime_error(std::string("could not set ") + key);
        };
        if (arg == "--renderer")
            setting("SPELL_RENDERER", {"auto", "solar", "cpu"});
        else if (arg == "--solver")
            setting("SPELL_SOLVER", {"auto", "gpu", "host"});
        else if (arg == "--volume")
            setting("SPELL_VOLUME", {"auto", "off", "low", "medium", "high", "ultra"});
        else if (arg == "--spirits")
            setting("SPELL_SPIRITS", {"on", "off"});
        else if (arg == "--scrgb")
            o.scrgb = true;
        else if (arg == "--planar")
            o.planar = true;
        else if (arg == "--peak-nits" || arg == "--sdr-white-nits") {
            o.explicitLevels = true;
            number(arg == "--peak-nits" ? o.peak : o.white);
        } else if (arg == "--hz") {
            setting("SPELL_HZ", {"auto", "60", "120"});
            // Preserve raw stream length unless the caller explicitly asks.
            o.samples = std::string_view(argv[i]) == "120" ? 2 : 1;
        } else if (arg == "--fullscreen")
            o.fullscreen = true;
        else if (arg == "--stage")
            o.stage = true;
        else if (arg == "--ceremony")
            o.ceremony = true;
        else if (arg == "--spell" && i + 1 < argc) {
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
        } else if (arg == "--width") {
            o.explicitWidth = true;
            number(o.width);
        } else if (arg == "--grid")
            number(o.grid);
        else if (arg == "--seed")
            number(o.seed);
        else if (arg == "--render")
            o.render = true;
        else if (arg == "--frame") {
            number(o.frame);
            if (o.frame < 0 || o.frame >= 960)
                throw std::invalid_argument("frame out of range");
            o.render = true;
        } else if (arg == "--transparent")
            o.transparent = true;
        else if (arg == "--once")
            o.once = true;
        else if (arg == "--help") {
            std::puts("Elemental Desktop Spells   |   --spell fire|water|wind|konsole|confluence\n"
                      "  Hold either thumb button to draw, release to ignite. Space replays. Esc exits.\n"
                      "  --renderer auto|solar|cpu     automatic Vulkan selection, require it, or use CPU\n"
                      "  --solver auto|gpu|host   Solar pressure grid on GPU or assembly CPU\n"
                      "  --volume auto|low|medium|high|ultra|off   smoke quality (Solar)\n"
                      "  --fullscreen    start the player fullscreen (F11 toggles)\n"
                      "  --hz auto|60|120    Vulkan player rate, explicit 120 doubles export frames\n"
                      "  --stage        reflective shore for opaque Solar playback and export\n"
                      "  --scrgb        require a linear HDR window or export raw RGBA16F scRGB\n"
                      "  --planar       export opaque --scrgb as planar GBR float32 for FFmpeg\n"
                      "  --peak-nits N  HDR shoulder limit (1000), --sdr-white-nits N paper white (203)\n"
                      "  --spirits on|off    apparitions in volumetric smoke (default on)\n"
                      "  --ceremony     longer Fire demo with a sustained charge (390 frames)\n"
                      "  --once         exit the player when the demo ends\n"
                      "  --render       raw RGBA8 on stdout at 60 or 120 fps\n"
                      "  --frame N      stream one output frame (zero-based at selected rate)\n"
                      "  --transparent  omit backdrop, straight SDR or premultiplied scRGB alpha\n"
                      "  --width N      output width 320..3840 (default 1280)\n"
                      "  --grid N       simulation width 320..1920 (default 1280)\n"
                      "  Both widths must be multiples of 16. Aspect ratio is 16:9.\n"
                      "  --seed N       unsigned 32-bit seed (default 4301)");
            std::exit(0);
        } else
            throw std::invalid_argument("unknown argument, see --help");
    }
    if (o.width < 320 || o.width > 3840 || o.grid < 320 || o.grid > 1920 || o.width % 16 || o.grid % 16)
        throw std::invalid_argument("invalid width or grid, see --help");
    if (o.render && o.fullscreen)
        throw std::invalid_argument("--fullscreen is for playback only");
    if (o.explicitLevels && !o.scrgb)
        throw std::invalid_argument("luminance settings require --scrgb");
    if (o.planar && (!o.scrgb || o.transparent || !o.render))
        throw std::invalid_argument("--planar needs an opaque --scrgb export");
    if (o.white <= 0 || o.peak <= o.white || o.peak > 10000)
        throw std::invalid_argument("require 0 < white < peak <= 10000 nits");
    if (o.stage && o.transparent)
        throw std::invalid_argument("--stage is an opaque backdrop");
    if (o.ceremony && o.spell != Spell::Fire)
        throw std::invalid_argument("--ceremony requires Fire");
    if (o.frame >= o.samples * o.length(o.spell))
        throw std::invalid_argument("frame out of range");
    if (o.render && o.once)
        throw std::invalid_argument("--once is for playback only");
    if (!o.render && o.transparent)
        throw std::invalid_argument("--transparent needs --render or --frame");
    return o;
}

// A second recorded gesture with a long dwell gives the smoke time to turn.
// Only the pointer path changes. It drives exactly the same live spell.
void replay(Pyre& pyro, const Options& o, int frame) {
    if (!o.ceremony || pyro.spell() != Spell::Fire) {
        pyro.demo(frame);
        return;
    }
    constexpr int onset = 12, release = 216;
    float t = std::clamp((frame - onset) / float(release - onset), 0.f, 1.f);
    auto damp = [](float x) {
        x = std::clamp(x, 0.f, 1.f);
        return 1 - x * x * (3 - 2 * x);
    };
    float arc = 6.2831853f * t;
    float width = 207 * damp(t * 2.42f);
    float drift = 52 * damp(t);
    Vec pos{640 - width * std::cos(1.48f * arc) - drift * std::sin(2.7f * arc),
            416 + 87 * damp(t * 1.52f) + .39f * width * std::sin(2.5f * arc) -
                drift * .41f * std::cos(1.8f * arc)};
    pyro.step(pos, frame >= onset && frame < release, frame == release);
}

void writeFrames(Pyre& pyro, const Options& o) {
    const int height = o.width * 9 / 16;
    const size_t pixels = size_t(o.width) * height;
    const size_t bytes = pixels * (o.planar ? 12 : o.scrgb ? 8 : 4);
    std::vector<float> planes(o.planar ? 3 * pixels : 0);
    const auto avx2 = std::getenv("SPELL_AVX2");
    auto split = __builtin_cpu_supports("avx512bw") && !(avx2 && std::string_view(avx2) == "1") ? solar_gbr16
                                                                                                : solar_gbr8;
    if (o.samples == 2 && !pyro.accelerated())
        throw std::runtime_error("120 Hz export needs the Solar renderer");
    for (int i = 0; i < o.samples * o.length(o.spell); ++i) {
        if (i % o.samples == 0)
            replay(pyro, o, i / o.samples);
        if (o.frame >= 0 && i != o.frame)
            continue;
        float fraction = i % o.samples ? .5f : 0.f;
        auto* data = o.scrgb ? pyro.scRGB(o.transparent, o.peak / 80.f, o.white / 80.f, fraction)
                             : pyro.render(o.transparent, nullptr, 12.5f, 2.5375f, fraction);
        if (o.planar) {
            // The GPU fence has retired this mapped image. Convert it once,
            // in row strips, without staging another packed host copy.
#pragma omp parallel for schedule(static)
            for (int y = 0; y < height; y++) {
                auto* g = planes.data() + y * o.width;
                split(reinterpret_cast<const uint16_t*>(data) + 4 * y * o.width, g, g + pixels,
                      g + 2 * pixels, o.width);
            }
            data = reinterpret_cast<const uint8_t*>(planes.data());
        }
        if (std::fwrite(data, 1, bytes, stdout) != bytes)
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
void prepare(Pyre& pyro, const Options& o) {
    if (o.scrgb && !pyro.accelerated())
        throw std::runtime_error("--scrgb needs the Solar renderer");
    if (o.stage) {
        if (!pyro.accelerated())
            throw std::runtime_error("--stage needs the Solar renderer");
        pyro.enableStage();
    }
    pyro.select(o.spell, o.seed);
}

void play(Options o) {
    check(SDL_Init(SDL_INIT_VIDEO) == 0);
    std::atexit(SDL_Quit);
    SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "linear");
    auto setting = [](const char* key) -> std::string_view {
        auto v = getenv(key);
        return v ? std::string_view(v) : "auto";
    };
    auto path = setting("SPELL_WINDOW");
    if (path != "auto" && path != "sdl" && path != "vulkan")
        throw std::invalid_argument("SPELL_WINDOW must be auto, vulkan or sdl");
    bool request = setting("SPELL_RENDERER") != "cpu" && path != "sdl";
    if (o.scrgb && !request)
        throw std::invalid_argument("--scrgb playback needs a Solar Vulkan window");
    auto create = [&](bool solar) {
        unsigned flags = SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI;
        if (solar)
            flags |= SDL_WINDOW_VULKAN;
        if (o.fullscreen)
            flags |= SDL_WINDOW_FULLSCREEN_DESKTOP;
        return SDL_CreateWindow(
            "1 Fire    2 Water    3 Wind    4 Konsole    5 Confluence   |   Right click to "
            "fuse    •    Space replay    •    F11 fullscreen    •    Esc exit",
            SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, 1280, 720, flags);
    };
    using Window = std::unique_ptr<SDL_Window, decltype(&SDL_DestroyWindow)>;
    Window window(request ? create(true) : nullptr, SDL_DestroyWindow);
    // Destruction order is surface, device, SDL window. Exporters never
    // initialize this window or its presentation extensions.
    std::unique_ptr<Pyre> scene;
    std::unique_ptr<SolarWindow> vulkan;
    if (window) {
        try {
            SolarDevice requestDevice;
            unsigned n = 0;
            check(SDL_Vulkan_GetInstanceExtensions(window.get(), &n, nullptr) == SDL_TRUE);
            std::vector<const char*> names(n);
            check(SDL_Vulkan_GetInstanceExtensions(window.get(), &n, names.data()) == SDL_TRUE);
            constexpr std::string_view space = "VK_EXT_swapchain_colorspace";
            if (o.scrgb && std::find(names.begin(), names.end(), space) == names.end())
                names.push_back(space.data());
            requestDevice.extensionCount = names.size();
            requestDevice.extensions = names.data();
            int x = 0, y = 0;
            SDL_Vulkan_GetDrawableSize(window.get(), &x, &y);
            int width = o.width;
            if (o.fullscreen && !o.explicitWidth && x > 0 && y > 0)
                width = std::clamp(std::min(x, 16 * y / 9) / 16 * 16, 1280, 3840);
            scene = std::make_unique<Pyre>(o.grid, width, o.seed, requestDevice);
            if (!scene->accelerated())
                throw std::runtime_error("GPU rendering unavailable");
            vulkan = std::make_unique<SolarWindow>(window.get(), scene->handles(), width, o.scrgb);
            o.width = width;
        } catch (const std::exception& error) {
            if (path == "vulkan" || o.scrgb)
                throw;
            std::fprintf(stderr, "Player: %s. Using SDL texture upload.\n", error.what());
            scene.reset();
            window.reset();
        }
    } else if (path == "vulkan" || o.scrgb) {
        throw std::runtime_error(request ? SDL_GetError() : "Vulkan window requires Solar");
    }
    std::unique_ptr<SDL_Renderer, decltype(&SDL_DestroyRenderer)> renderer(nullptr, SDL_DestroyRenderer);
    std::unique_ptr<SDL_Texture, decltype(&SDL_DestroyTexture)> texture(nullptr, SDL_DestroyTexture);
    if (!vulkan) {
        window.reset(create(false));
        check(bool(window));
        renderer.reset(SDL_CreateRenderer(window.get(), -1, 0));
        check(bool(renderer));
        check(SDL_RenderSetLogicalSize(renderer.get(), 1280, 720) == 0);
        texture.reset(SDL_CreateTexture(renderer.get(), SDL_PIXELFORMAT_RGBA32, SDL_TEXTUREACCESS_STREAMING,
                                        o.width, o.width * 9 / 16));
        check(bool(texture));
        scene = std::make_unique<Pyre>(o.grid, o.width, o.seed);
    }
    auto& pyro = *scene;
    prepare(pyro, o);
    auto present = [&](float fraction, bool redraw) {
        if (vulkan) {
            vulkan->blit(pyro.preview(fraction, o.scrgb ? o.peak / 80.f : 0.f, o.white / 80.f));
        } else {
            if (!redraw)
                check(SDL_UpdateTexture(texture.get(), nullptr, pyro.render(), o.width * 4) == 0);
            check(SDL_RenderClear(renderer.get()) == 0);
            check(SDL_RenderCopy(renderer.get(), texture.get(), nullptr, nullptr) == 0);
            SDL_RenderPresent(renderer.get());
        }
    };
    auto mouse = [&](int x, int y) { return vulkan ? vulkan->pointer(x, y) : Vec{float(x), float(y)}; };
    SDL_DisplayMode display{};
    SDL_GetCurrentDisplayMode(SDL_GetWindowDisplayIndex(window.get()), &display);
    auto hz = setting("SPELL_HZ");
    if (hz != "60" && hz != "120" && hz != "auto")
        throw std::invalid_argument("SPELL_HZ must be 60, 120 or auto");
    bool fast = vulkan && (hz == "120" || (hz == "auto" && display.refresh_rate >= 119));
    bool midpoint = false;
    if (setting("SPELL_VERBOSE") == "1")
        std::fprintf(stderr, "Player | %s | %dx%d | %d Hz output | 60 Hz simulation | %s\n",
                     vulkan ? "Vulkan direct" : "SDL upload", o.width, o.width * 9 / 16, fast ? 120 : 60,
                     o.scrgb ? "FP16 scRGB" : "SDR");
    int demo = 0, remaining = 0;
    bool orbit = false;
    auto length = [&] { return o.length(pyro.spell()); };
    int thumb = 0;
    bool release = false, painted = false;
    Vec p{640, 360};
    auto start = [&] {
        midpoint = false;
        orbit = pyro.spell() == Spell::Confluence && !o.once;
        demo = orbit ? -1 : 0;
        remaining = orbit ? frames : 0;
        thumb = 0;
        release = false;
        pyro.reset(o.seed);
    };
    start();
    double delta = 1.0 / (fast ? 2 * rate : rate);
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
            if (e.type == SDL_KEYDOWN && !e.key.repeat && e.key.keysym.sym == SDLK_F11) {
                o.fullscreen = !o.fullscreen;
                check(SDL_SetWindowFullscreen(window.get(),
                                              o.fullscreen ? SDL_WINDOW_FULLSCREEN_DESKTOP : 0) == 0);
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
                    p = mouse(e.motion.x, e.motion.y);
                if (e.type == SDL_MOUSEBUTTONDOWN && e.button.button == SDL_BUTTON_RIGHT && orbit) {
                    p = mouse(e.button.x, e.button.y);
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
                p = mouse(e.button.x, e.button.y);
                release = false;
                remaining = frames;
            }
            if (e.type == SDL_MOUSEMOTION && thumb)
                p = mouse(e.motion.x, e.motion.y);
            if (e.type == SDL_MOUSEBUTTONUP && e.button.button == thumb) {
                p = mouse(e.button.x, e.button.y);
                thumb = 0;
                release = true;
            }
        }
        double time = now();
        if (demo < 0 && !remaining && !thumb && !release) {
            if (painted && redraw)
                present(0, true);
            continue;
        }
        if (time < next) {
            SDL_Delay(std::max(1, int((next - time) * 1000)));
            continue;
        }
        // Simulate at 60 Hz even when presentation skips a frame. Limit catch-up after a stall.
        next = std::max(next, time - 2 * delta);
        float fraction = 0;
        do {
            if (midpoint) {
                midpoint = false;
                fraction = .5f;
                next += delta;
                continue;
            }
            fraction = 0;
            midpoint = fast;
            if (demo >= 0) {
                replay(pyro, o, demo++);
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
        present(fraction, false);
        painted = true;
        if (demo < 0 && !remaining)
            midpoint = false;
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
        if (o.render) {
            Pyre pyro(o.grid, o.width, o.seed);
            prepare(pyro, o);
            writeFrames(pyro, o);
        } else {
            play(o);
        }
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "Pyre: %s\n", e.what());
        return 1;
    }
}
