#pragma once
#include <cstdint>
#include <memory>

struct SDL_Window;
struct SolarDevice;
struct Vec;

// Interactive SDR or FP16 scRGB. The renderer owns the Vulkan device. The surface,
// swapchain and blit commands must go away before the renderer or SDL window.
class SolarWindow {
    struct Impl;
    std::unique_ptr<Impl> view;

  public:
    SolarWindow(SDL_Window* window, SolarDevice device, unsigned width, bool scrgb = false);
    ~SolarWindow();
    Vec pointer(int x, int y) const;
    void blit(uint64_t image);
};
