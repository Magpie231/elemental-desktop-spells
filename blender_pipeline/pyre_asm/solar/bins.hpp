#pragma once
#include <algorithm>
#include <cstdint>
#include <cmath>
#include <cstring>
#include <stdexcept>
#include <vector>

// One square-bounded vortex, in grid-space units. Preserve emission order
// because the velocity interpolation and fuel threshold are not commutative.
struct alignas(16) Source {
    float x, y, radius, spin;
    float vx, vy, heat, soot;
};
static_assert(sizeof(Source) == 32);

// Both assembly scans accept a partial last vector. The final entry is
// the exclusive upper bound of the last tile, including an empty list.
extern "C" uint32_t solar_ends8(uint32_t*, unsigned, uint32_t);
extern "C" uint32_t solar_ends16(uint32_t*, unsigned, uint32_t);

class Bins {
    decltype(&solar_ends8) scan = solar_ends8;
    std::vector<Source> sources;
    std::vector<uint32_t> offsets;
    size_t across{}, rows{};
    static constexpr int tile = 16;
    template <class Visitor>
    void visit(const Source& s, Visitor hit) const {
        int left = std::max(0, int(std::floor((s.x - s.radius) / tile)));
        int top = std::max(0, int(std::floor((s.y - s.radius) / tile)));
        int right = std::min(int(across) - 1, int(std::floor((s.x + s.radius) / tile)));
        int bottom = std::min(int(rows) - 1, int(std::floor((s.y + s.radius) / tile)));
        for (int y = top; y <= bottom; y++)
            for (int x = left; x <= right; x++)
                hit(y * across + x);
    }

  public:
    void init(int w, int h, bool wide) {
        scan = wide ? solar_ends16 : solar_ends8;
        across = (w + tile - 1) / tile;
        rows = (h + tile - 1) / tile;
        offsets.resize(across * rows + 1);
        sources.reserve(512);
    }
    void reset() { sources.clear(); }
    void push(Source s) { sources.push_back(s); }
    template <class Reserve>
    size_t pack(Reserve reserve) {
        // Count hits and form an exclusive end for every tile. Fill backwards
        // so that the cursors become start offsets. No atomics or per-cell sort.
        // Offset arithmetic, including pointers to the Source records, is
        // 32-bit in inject.comp. Reject a list whose worst case cannot fit.
        if (sources.size() > (UINT32_MAX - offsets.size()) / (offsets.size() + 8u))
            throw std::length_error("too many source discs");
        std::fill(offsets.begin(), offsets.end(), 0);
        for (auto& s : sources)
            visit(s, [&](size_t i) { ++offsets[i]; });
        const size_t cursor = scan(offsets.data(), unsigned(offsets.size()), uint32_t(offsets.size()));
        auto base = (cursor + 3) & ~size_t(3);
        auto bytes = 4 * base + sources.size() * sizeof(Source);
        auto* words = static_cast<uint32_t*>(reserve(bytes));
        for (size_t j = sources.size(); j > 0; j--) {
            auto address = uint32_t(base + 8 * (j - 1));
            visit(sources[j - 1], [&](size_t i) { words[--offsets[i]] = address; });
        }
        std::memcpy(words, offsets.data(), offsets.size() * sizeof(uint32_t));
        std::fill(words + cursor, words + base, 0);
        if (!sources.empty())
            std::memcpy(words + base, sources.data(), sources.size() * sizeof(Source));
        reset();
        return bytes;
    }
    size_t pack(void* mapped, size_t capacity) {
        return pack([&](size_t bytes) {
            if (bytes > capacity)
                throw std::runtime_error("source tile list too large");
            return mapped;
        });
    }
};
