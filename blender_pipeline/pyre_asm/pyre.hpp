#pragma once
#include "solar/solar.hpp"
#include <array>
#include <cmath>
#include <cstdint>
#include <vector>

struct Vec {
    float x, y;
    Vec operator+(Vec v) const { return {x + v.x, y + v.y}; }
    Vec operator-(Vec v) const { return {x - v.x, y - v.y}; }
    Vec operator*(float k) const { return {x * k, y * k}; }
    float length() const { return std::sqrt(x * x + y * y); }
};
struct Cell {
    Vec v;
    float heat, soot;
};
struct Coal {
    Vec pos, v;
};
static_assert(sizeof(Cell) == 16 && sizeof(Coal) == 16);
struct RGB {
    float r, g, b;
    RGB operator+(RGB c) const { return {r + c.r, g + c.g, b + c.b}; }
    RGB operator*(float s) const { return {r * s, g * s, b * s}; }
};
struct Composite {
    RGB color;
    float opacity;
};
static_assert(sizeof(Composite) == 16);
enum class Spell { Rift, Fire, Wind, Water, Confluence };
extern "C" {
void wheel_geometry(float*, float*, int, float, float);
bool elemental_wheel(void*, bool, float, float, float, float, int, int, float) noexcept;
void orb_layers(const float*, const float*, float*, float*, float*, int);
void scene_half(const Composite*, uint16_t*, int, float, float);
using Optics = void(const float*, const float*, const float*, float*, float*, float*, int);
Optics tide_surface, gale_scatter, rift_emission;
void pyre_resolve(const Composite*, uint8_t*, int);
void pyre_inject(Cell*, int, const Cell*, float, float, float, float);
void pyre_pressure(const float*, const float*, float*, int);
void pyre_advect(const Cell*, Cell*, const Cell*, int, int, int, float);
void pyre_radiance(const float*, float*, float*, float*, int);
void pyre_cinder(Coal*, const Vec*, float, float);
}
struct Spark {
    Coal body;
    float life, radius, weight, coupling, phase;
    int age;
    std::array<Vec, 6> tail;
    int tint = 0;
};
struct Layer {
    int w, h;
    std::vector<RGB> pixels;
    Layer(int x, int y) : w(x), h(y), pixels(x * y) {}
    RGB at(float x, float y) const;
};
struct Ignition {
    Vec pos;
    int age;
    float spin;
    Vec axis{1, 0};
};
struct Orb {
    Vec p{};
    float radius = 0;
    int history = 0;
    std::array<Vec, 38> wake{};
};
struct Orbit {
    Vec center{}, velocity{};
    int age = 0, collapse = -1;
    bool pending = false;
    float angle = 0;
    std::array<Orb, 4> body{};
};
class Pyre {
    std::unique_ptr<Solar> solar;
    bool hostFlow = true;
    uint32_t frameNumber = 0, takeSeed = 0;
    int sustained = 0, idle = 1000, blast = -1;
    float energy = 0;
    Vec origin{}, axis{1, 0}, apparition{};
    void furnace(Vec p, Vec motion);
    void pressureWave(Vec p, int age);
    void transport(Vec p, Vec motion, bool held);

    Orbit orbit;
    void orbitStep(Vec p, bool collapse);
    void drawOrbit();
    void globe(const Orb&, int tint);
    int w, h, W, H, tick = 0;
    float scale, zoom;
    uint32_t seed;
    Spell mode = Spell::Fire;
    Vec heading{1, 0};
    void channel(Vec p, Vec motion);
    void strike(Ignition s);
    void ornament(Ignition s);
    void mote(const Spark& s);
    bool drawing = false;
    Vec previous{};
    std::vector<Cell> a, b;
    std::vector<float> pressure, scratch, divergence, heat, soot, red, green, blue;
    std::vector<Spark> sparks;
    std::vector<Ignition> bursts;
    std::vector<Layer> pyramid;
    std::vector<uint8_t> pixels;
    float random();
    int hostSparks(int count, unsigned randomsPerSpawn);
    void advance();
    void stamp(Vec center, float size, Vec drift, float heat, float soot, float spin);
    void spark(Vec p, Vec v, float size, float life);
    void emit(Vec p, Vec motion);
    void erupt(Ignition s);
    void streak(Vec from, Vec to, float width, RGB color);
    void sigil(Ignition s);
    void bloom();

  public:
    // Input positions use a 1280 x 720 reference canvas, top left origin.
    Pyre(int gridWidth, int width, uint32_t seed, SolarDevice shared = {});
    bool accelerated() const { return bool(solar); }
    // Mirrors the exact zero-alpha endpoints in solar/common.glsl. This
    // only retires an idle Wayland surface, never a running replay or hold.
    bool faded() const {
        if (!solar)
            return false;
        if (mode == Spell::Confluence)
            return orbit.collapse >= 165;
        return blast >= 0 ? blast >= 157 : idle >= 117;
    }
    uint64_t present(float peak, float white, bool hdr = true, float subframe = 0) {
        return solar->present(peak, white, hdr, subframe);
    }
    void enableStage() { solar->enableStage(); }
    void resolveTo(Scanout target, float peak, float white, float subframe) {
        solar->resolveTo(target, peak, white, subframe);
    }
    SolarDevice handles() const { return solar->handles(); }
    uint64_t preview(float subframe, float peak = 0, float white = 0) {
        return solar->preview(subframe, peak, white);
    }
    const uint8_t* scRGB(bool transparent, float peak, float white, float subframe) {
        return solar->scRGB(transparent, peak, white, subframe);
    }
    void desktop(uint8_t* dst) { solar->desktop(dst); }
    void finish() {
        if (solar)
            solar->finish();
    }
    int width() const { return W; }
    void reset(uint32_t seed);
    Spell spell() const { return mode; }
    void select(Spell value, uint32_t s) {
        mode = value;
        reset(s);
    }
    void demo(int frame);
    void step(Vec pointer, bool held, bool ignite);
    const uint8_t* render(bool transparent = false, uint16_t* hdr = nullptr, float peak = 12.5f,
                          float white = 2.5375f, float subframe = 0);
    int collapseAge() const { return orbit.collapse; }
};
