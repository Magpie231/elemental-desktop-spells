#pragma once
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
extern "C" {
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
};
class Pyre {
    int w, h, W, H, tick = 0;
    float scale, zoom;
    uint32_t seed;
    bool drawing = false;
    Vec previous{};
    std::vector<Cell> a, b, wind;
    std::vector<float> pressure, scratch, divergence, heat, soot, red, green, blue;
    std::vector<Spark> sparks;
    std::vector<Ignition> bursts;
    std::vector<Layer> pyramid;
    std::vector<uint8_t> pixels;
    float random();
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
    Pyre(int gridWidth, int width, uint32_t seed);
    void reset(uint32_t seed);
    void step(Vec pointer, bool held, bool ignite);
    const uint8_t* render(bool transparent = false);
};
