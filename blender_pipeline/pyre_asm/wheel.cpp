// The selector is drawn independently of the fluid simulation. Local
// supersampling keeps the thin engraving and text legible over any desktop.
#include "pyre.hpp"
#include <algorithm>
#include <cstring>
#include <string_view>

namespace {
constexpr int N = 704, half = N / 4;
constexpr float tau = 6.28318530718f;
constexpr RGB pearl{1, .945f, .795f}, gold{.97f, .73f, .36f};
constexpr RGB colors[] = {{}, {1, .34f, .055f}, {.33f, 1, .74f}, {.18f, .68f, 1}, {.81f, .49f, 1}};
constexpr Vec axes[] = {{}, {0, -1}, {0, 1}, {1, 0}, {-1, 0}};
constexpr std::string_view labels[] = {"", "FIRE", "WIND", "WATER", "CONFLUENCE"};
Vec unit(float a) {
    return {cosf(a), sinf(a)};
}
float sat(float x) {
    return std::clamp(x, 0.f, 1.f);
}
float band(float x, float width) {
    return sat(width + .25f - fabsf(x));
}
struct Pixel {
    RGB c;
    float a;
    void paint(RGB tint, float f) {
        c = c * (1 - f) + tint * f;
        a += (1 - a) * f;
    }
};

// A small stroke alphabet for the five labels. Each pair denotes one
// coordinate on a six by eight grid. A space lifts the pen.
std::string_view glyph(char letter) {
    switch (letter) {
    case 'A':
        return "083068 1555";
    case 'C':
        return "6758180701105061";
    case 'D':
        return "00084866624000";
    case 'E':
        return "60000868 0454";
    case 'F':
        return "600008 0454";
    case 'I':
        return "1050 3038 1858";
    case 'L':
        return "000868";
    case 'N':
        return "08006860";
    case 'O':
        return "105061675818070110";
    case 'R':
        return "08005061635404 3468";
    case 'T':
        return "0060 3038";
    case 'U':
        return "000718586760";
    case 'W':
        return "00062834586660";
    default:
        return "";
    }
}

struct Wheel {
    std::vector<Pixel> pixels = std::vector<Pixel>(N * N);
    void line(Vec p, Vec q, float width, RGB color, float opacity = 1) {
        Vec dir = q - p;
        float inv = 1 / std::max(.00001f, dir.x * dir.x + dir.y * dir.y);
        float pad = width * .5f + .3f;
        auto index = [](float u) { return std::clamp(int((u + half) * 2), 0, N - 1); };
        int l = index(std::min(p.x, q.x) - pad), r = index(std::max(p.x, q.x) + pad);
        int top = index(std::min(p.y, q.y) - pad), bottom = index(std::max(p.y, q.y) + pad);
        for (int y = top; y <= bottom; y++)
            for (int x = l; x <= r; x++) {
                Vec v = Vec{(x + .5f) * .5f - half, (y + .5f) * .5f - half} - p;
                float k = sat((v.x * dir.x + v.y * dir.y) * inv);
                float dist = (v - dir * k).length();
                pixels[y * N + x].paint(color, opacity * sat((.25f + .5f * width - dist) * 2));
            }
    }
    void text(std::string_view str, Vec center, float size, RGB color) {
        Vec base = center - Vec{(str.size() * 9.f - 3) * size * .5f, 4 * size};
        for (char c : str) {
            auto strokes = glyph(c);
            Vec a{};
            bool pen = false;
            for (size_t i = 0; i < strokes.size();) {
                if (strokes[i] == ' ') {
                    pen = false;
                    i++;
                    continue;
                }
                Vec b = base + Vec{float(strokes[i] - '0'), float(strokes[i + 1] - '0')} * size;
                if (pen)
                    line(a, b, 1.38f * size, color);
                a = b;
                pen = true;
                i += 2;
            }
            base.x += size * 9;
        }
    }
    template <typename F> void arc(int n, float width, RGB color, F point, float opacity = 1) {
        Vec p = point(0.f);
        for (int j = 1; j <= n; j++) {
            Vec q = point(float(j) / n);
            line(p, q, width, color, opacity);
            p = q;
        }
    }
    void icon(int id, Vec center, float t, bool focus) {
        RGB light = colors[id] * .65f + RGB{1, 1, 1} * .35f;
        auto curve = [&](Vec p, Vec a, Vec b, Vec q) {
            arc(20, 2.3f, light, [&](float u) {
                float v = 1 - u;
                return center + p * (v * v * v) + a * (3 * v * v * u) + b * (3 * v * u * u) +
                       q * (u * u * u);
            });
        };
        if (id == 1) {
            float x = 4 + sinf(t * 3) * 2;
            curve({-3, 16}, {-23, 12}, {-11, -2}, {-10, -8});
            curve({-10, -8}, {-5, 4}, {4, -12}, {-3, -19});
            curve({-3, -19}, {x, -17}, {12, -8}, {9, -2});
            curve({9, -2}, {11, -3}, {13, -5}, {13, -8});
            curve({13, -8}, {18, 3}, {15, 13}, {4, 16});
            curve({-3, 16}, {-9, 10}, {0, 5}, {1, 0});
            curve({1, 0}, {3, 7}, {10, 10}, {4, 16});
        } else if (id == 3) {
            curve({0, -18}, {-4, -10}, {-14, -4}, {-14, 4});
            curve({-14, 4}, {-14, 22}, {14, 22}, {14, 4});
            curve({14, 4}, {14, -4}, {4, -10}, {0, -18});
            curve({-8, 4}, {-8, 8}, {-6, 11}, {-2, 11});
            Vec at = center + Vec{6, -2};
            line(at - Vec{3, 0}, at + Vec{3, 0}, 1.5f, pearl);
            line(at - Vec{0, 4}, at + Vec{0, 4}, 1.5f, pearl);
        } else if (id == 2) {
            curve({-17, -5}, {-12, -4}, {-9, -6}, {1, -6});
            curve({1, -6}, {14, -6}, {5, -22}, {-1, -13});
            curve({-19, 1}, {-10, 5}, {1, 0}, {12, 1});
            curve({12, 1}, {23, 1}, {20, -11}, {14, -7});
            curve({-12, 8}, {-5, 8}, {0, 7}, {4, 7});
            curve({4, 7}, {13, 7}, {8, 20}, {1, 14});
        } else {
            for (int k = 0; k < 3; k++) {
                Vec u = unit(k * tau / 3 + t * .24f);
                Vec v{-u.y, u.x};
                arc(42, 1.65f, colors[k + 1], [&](float f) {
                    return center + u * (19 * cosf(tau * f)) + v * (7 * sinf(tau * f));
                });
            }
            line(center, center, 4, pearl);
        }
        if (focus) {
            for (float sign : {1.f, -1.f}) {
                Vec d = center + Vec{sign * 30, 0};
                line(d - Vec{0, 4}, d + Vec{0, 4}, 1.2f, pearl);
                line(d - Vec{2, 0}, d + Vec{2, 0}, 1.2f, pearl);
            }
        }
    }

    void draw(int current, int hover, float t) {
        float r[N], diag[N];
        for (int y = 0; y < N; y++) {
            float dy = (y + .5f) * .5f - half;
            wheel_geometry(r, diag, N, .25f - half, dy);
            for (int x = 0; x < N; x++) {
                float d = r[x];
                auto& px = pixels[y * N + x];
                px = {};
                if (d > 174)
                    continue;
                float dx = (x + .5f) * .5f - half;
                int id = diag[x] > 0 ? (dx > 0 ? 3 : 4) : (dy > 0 ? 2 : 1);
                RGB hue = colors[id];
                float edge = fabsf(diag[x]);
                bool on = id == hover;
                float fall = sat((174 - d) / 26);
                px.paint({.012f, .017f, .045f}, .80f * fall * fall);
                if (d > 151) {
                    px.paint(hue, (on ? .33f : .1f) * fall * fall);
                    continue;
                }
                px.paint({.036f, .048f, .10f}, .76f);
                if (d > 42 && d < 144) {
                    float radial = sat((d - 45) / 99);
                    float intensity = on ? .28f + .23f * radial : .068f + .058f * radial;
                    float glow = sat(1 - (Vec{dx, dy} - axes[id] * 98).length() / 58);
                    px.paint(hue, intensity + .18f * glow * glow);
                    px.paint(hue, (on ? .41f : .13f) * sat(1 - (144 - d) / 21));
                    px.paint({.014f, .024f, .052f}, sat(2.4f - edge));
                    px.paint(on ? pearl : gold, band(edge - 2.3f, .23f) * (on ? .82f : .34f));
                }
                px.paint(gold, .64f * band(d - 150, .35f));
                px.paint(on ? pearl : hue, band(d - 144, on ? 1.4f : .69f));
                px.paint(gold, .63f * band(d - 42, .7f));
                px.paint(hover ? colors[hover] : gold, band(d - 38, .47f));
                if (d < 37)
                    px.paint({.10f, .105f, .175f}, sat(1 - d / 38));
            }
        }
        for (int i = 0; i < 120; i++) {
            Vec ray = unit(i * tau / 120);
            line(ray * 152, ray * (i % 5 ? 154 : 157), .92f, gold, i % 5 ? .52f : .88f);
        }
        for (int j = 0; j < 8; j++) {
            float a = j * tau / 8 + t * .15f;
            arc(40, 1, gold, [&](float f) { return unit(a + .55f * f) * 161; }, .67f);
            Vec q = unit(a + .6f) * 161;
            line(q, q, 3.4f, pearl);
        }
        for (int k = 1; k <= 4; k++) {
            Vec axis = axes[k], normal{-axis.y, axis.x};
            Vec center = axis * (k == 4 ? 96.f : 95.f);
            icon(k, center - Vec{0, 9}, t, k == hover);
            text(labels[k], center + Vec{0, 22}, k == 4 ? .94f : 1.19f,
                 k == hover ? RGB{1, 1, 1} : pearl);
            if (k == current) {
                Vec tip = axis * 149;
                for (float direction : {-1.f, 1.f}) {
                    Vec mid = tip + normal * direction * 7;
                    line(axis * 136, mid, 2, pearl);
                    line(mid, axis * 162, 2, pearl);
                }
                line(tip, tip, 7, colors[k]);
            }
        }
        if (hover) {
            Vec ray = axes[hover], side{-ray.y, ray.x};
            line(ray * 21 + side * 9, ray * 29, 2.2f, pearl);
            line(ray * 21 - side * 9, ray * 29, 2.2f, pearl);
            line(ray * 11, ray * 29, 2.1f, colors[hover]);
        } else {
            line({-5, -19}, {5, -9}, 1.55f, gold);
            line({5, -19}, {-5, -9}, 1.55f, gold);
            text("CANCEL", {0, 16}, .92f, pearl);
        }
    }
};
} // namespace

// HDR selects linear half-float scRGB. Inputs and the
// selection geometry are in reference pixels regardless of the output scale.
extern "C" bool elemental_wheel(void* dst, bool hdr, float peak, float white, float x, float y,
                                int current, int hover, float seconds) noexcept {
    if (!dst || current < 1 || current > 4 || hover < 0 || hover > 4)
        return false;
    try {
        static thread_local Wheel wheel;
        wheel.draw(current, hover, seconds);
        std::memset(dst, 0, 1280 * 720 * (hdr ? 8 : 4));
        int left = std::clamp(int(x), half, 1280 - half) - half,
            top = std::clamp(int(y), half, 720 - half) - half;
        for (int j = 0; j < N / 2; j++) {
            Composite row[N / 2];
            int start = (top + j) * 1280 + left;
            for (int i = 0; i < N / 2; i++) {
                auto p = &wheel.pixels[2 * (j * N + i)];
                RGB c = (p[0].c + p[1].c + p[N].c + p[N + 1].c) * .25f;
                float a = (p[0].a + p[1].a + p[N].a + p[N + 1].a) * .25f;
                if (hdr) {
                    float inv = a > 0 ? 1 / a : 0;
                    row[i] = {{c.r * c.r * inv, c.g * c.g * inv, c.b * c.b * inv}, a};
                } else {
                    auto out = static_cast<uint8_t*>(dst) + 4 * (start + i);
                    out[0] = sat(c.b) * 255 + .5f;
                    out[1] = sat(c.g) * 255 + .5f;
                    out[2] = sat(c.r) * 255 + .5f;
                    out[3] = sat(a) * 255 + .5f;
                }
            }
            if (hdr)
                scene_half(row, static_cast<uint16_t*>(dst) + 4 * start, N / 2, peak, white);
        }
        return true;
    } catch (...) {
        return false;
    }
}
