// Single-owner C interface for the Rust compositor client. Never unwind across the ABI.
#include "pyre.hpp"
#include <algorithm>
#include <cstdlib>
#include <cstdio>
#include <exception>
#include <omp.h>
extern "C" {
Pyre* elemental_create(void* physical, void* logical, unsigned family, int width, int grid) noexcept {
    if (!__builtin_cpu_supports("x86-64-v3"))
        return nullptr;
    if (!std::getenv("OMP_NUM_THREADS"))
        omp_set_num_threads(std::min(8, omp_get_max_threads()));
    try {
        return new Pyre(grid, logical ? width : 1280, 4301, SolarDevice{physical, logical, family});
    } catch (const std::exception& error) {
        std::fprintf(stderr, "spell-overlay: %s\n", error.what());
        return nullptr;
    } catch (...) {
        return nullptr;
    }
}
bool elemental_solar(const Pyre* p) noexcept {
    return p->accelerated();
}
bool elemental_faded(const Pyre* p) noexcept {
    return p->faded();
}
uint64_t elemental_image(Pyre* p, float peak, float white, bool hdr, float subframe) noexcept {
    try {
        return p->accelerated() ? p->present(peak, white, hdr, subframe) : 0;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "spell-overlay: %s\n", error.what());
        return 0;
    } catch (...) {
        return 0;
    }
}
bool elemental_resolve_to(Pyre* p, uint64_t image, uint64_t view, uint64_t signal, float peak, float white,
                          float fraction) noexcept {
    if (!p->accelerated() || !image || !view || !signal)
        return false;
    try {
        p->resolveTo({image, view, signal}, peak, white, fraction);
        return true;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "spell-overlay: %s\n", error.what());
        return false;
    } catch (...) {
        return false;
    }
}
void elemental_destroy(Pyre* p) noexcept {
    delete p;
}
void elemental_reset(Pyre* p, unsigned id, unsigned seed) noexcept {
    p->select(static_cast<Spell>(id), seed);
}
bool elemental_step(Pyre* p, float x, float y, bool held, bool ignite) noexcept {
    try {
        p->step({x, y}, held, ignite);
        return true;
    } catch (...) {
        return false;
    }
}
bool elemental_present(Pyre* p, uint8_t* dst) noexcept {
    try {
        if (p->accelerated()) {
            p->desktop(dst);
            return true;
        }
        auto rgba = p->render(true);
// wl_shm ARGB8888 on little-endian Linux is premultiplied BGRA.
#pragma omp parallel for
        for (int i = 0; i < 1280 * 720 * 4; i += 4) {
            unsigned a = rgba[i + 3];
            dst[i] = (rgba[i + 2] * a + 127) / 255;
            dst[i + 1] = (rgba[i + 1] * a + 127) / 255;
            dst[i + 2] = (rgba[i] * a + 127) / 255;
            dst[i + 3] = a;
        }
        return true;
    } catch (...) {
        return false;
    }
}
}
extern "C" bool elemental_hdr(Pyre* p, uint16_t* dst, float peak, float white) noexcept {
    try {
        if (p->width() != 1280)
            return false;
        p->render(true, dst, peak, white);
        return true;
    } catch (...) {
        return false;
    }
}
