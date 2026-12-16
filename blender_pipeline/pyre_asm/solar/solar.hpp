#pragma once
#include <cstdint>
#include <memory>

struct Cell;
struct Source;

// Already acquired and host-waited, full-size R16G16B16A16_SFLOAT image.
// All handles are borrowed until the presenting host drains the queue.
struct Scanout {
    uint64_t image, view, ready;
};

// A desktop client can lend the renderer its Vulkan 1.3 graphics/compute queue.
// All submissions are made by the owning thread. No cross-device image copies.
struct SolarDevice {
    void* physical = nullptr;
    void* logical = nullptr;
    unsigned family = 0;
    void* instance = nullptr;
    // A player-owned instance may request SDL surface extensions.
    const char* const* extensions = nullptr;
    unsigned extensionCount = 0;
};

struct alignas(16) Cue {
    float x, y, vx, vy;           // brush and displacement, in 1280 x 720 reference pixels
    float cx, cy, dx, dy;         // release position and unit direction
    float tick, age, charge, pen; // age < 0 before release
    float grid, mode, angle, seed;
    struct Body {
        float x, y, radius, phase;
    } body[4];
};
static_assert(sizeof(Cue) == 128);

// Supported sizes are whole scanlines of 16 cells. Both paths write the same
// packed RGBA16F and the caller owns the destination until its fence signals.
extern "C" {
void solar_pack8(const Cell*, uint16_t*, unsigned);
void solar_pack16(const Cell*, uint16_t*, unsigned);
// Export opaque linear scRGB without a normalized intermediate. Width must be
// a multiple of 16. The wide shuffle requires AVX-512BW as well as AVX-512F.
void solar_gbr8(const uint16_t*, float*, float*, float*, unsigned);
void solar_gbr16(const uint16_t*, float*, float*, float*, unsigned);
void solar_front8(Cell*, int, float, float, float, float);
void solar_front16(Cell*, int, float, float, float, float);
}

class Solar {
  public:
    Solar(int gridWidth, int outputWidth, SolarDevice shared, const Cell* curl);
    bool deviceGrid() const;
    void push(Source source);
    ~Solar();
    void reset();
    void enableStage();
    SolarDevice handles() const;
    uint64_t preview(float subframe, float peak, float white);
    const uint8_t* scRGB(bool transparent, float peak, float white, float subframe);
    void simulate(const Cell* grid, const Cue& cue);
    const uint8_t* read(bool transparent, uint16_t* hdr, float peak, float white, float subframe);
    // Returns an image ready for transfer on the shared queue. The caller must
    // finish recording its blit before submitting the next frame.
    uint64_t present(float peak, float white, bool hdr = true, float subframe = 0);
    void resolveTo(Scanout target, float peak, float white, float subframe);
    void desktop(uint8_t* dst);
    void finish();
    bool wide() const;

  private:
    struct Impl;
    std::unique_ptr<Impl> gpu;
};
