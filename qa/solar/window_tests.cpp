// Run in the private virtual KWin session via SPELL_TEST_PLAYER=resize.
// Repeatedly change aspect ratio while presentation is in flight and verify
// the inverse pointer mapping at both sides of the letterbox.
#include "pyre.hpp"
#include "solar/window.hpp"
#include <SDL.h>
#include <SDL_vulkan.h>
#include <cassert>
#include <cstdio>
#include <memory>

namespace {
void pump() {
    SDL_Event e;
    while (SDL_PollEvent(&e)) {
        assert(e.type != SDL_QUIT);
    }
}
void check(Vec p, int x, int y) {
    assert(std::abs(p.x - x) < .01f && std::abs(p.y - y) < .01f);
}
} // namespace

int main() {
    assert(SDL_Init(SDL_INIT_VIDEO) == 0);
    std::atexit(SDL_Quit);
    std::unique_ptr<SDL_Window, decltype(&SDL_DestroyWindow)> window(
        SDL_CreateWindow("Solar resize QA", 0, 0, 640, 360, SDL_WINDOW_VULKAN | SDL_WINDOW_RESIZABLE),
        SDL_DestroyWindow);
    assert(window);
    auto w = window.get();
    SolarDevice request;
    assert(SDL_Vulkan_GetInstanceExtensions(w, &request.extensionCount, nullptr));
    std::vector<const char*> names(request.extensionCount);
    assert(SDL_Vulkan_GetInstanceExtensions(w, &request.extensionCount, names.data()));
    request.extensions = names.data();
    Pyre p(336, 640, 4301, request);
    assert(p.accelerated());
    SolarWindow view(w, p.handles(), p.width());
    int tick = 0;
    for (int rep = 0; rep < 3; rep++) {
        p.select(rep == 0 ? Spell::Fire : rep == 1 ? Spell::Wind : Spell::Water, 4301);
        tick = 0;
        for (auto [x, y] : {std::pair{640, 360}, {480, 744}, {1520, 360}, {688, 387}, {832, 468}}) {
            SDL_SetWindowSize(w, x, y);
            int width = 0, height = 0;
            for (int attempts = 0; attempts < 80; attempts++) {
                pump();
                SDL_GetWindowSize(w, &width, &height);
                p.demo(tick++);
                view.blit(p.preview(0));
                if (width == x && height == y)
                    break;
                SDL_Delay(3);
            }
            assert(width == x && height == y);
            int boxW = std::min(width, height * 16 / 9);
            int boxH = std::min(height, width * 9 / 16);
            int left = (width - boxW) / 2, top = (height - boxH) / 2;
            check(view.pointer(left, top), 0, 0);
            check(view.pointer(left + boxW, top + boxH), 1280, 720);
            if (!(boxH % 2))
                check(view.pointer(left + boxW / 2, top + boxH / 2), 640, 360);
            for (int i = 0; i < 12; i++) {
                pump();
                p.demo(tick++);
                view.blit(p.preview(0));
                view.blit(p.preview(.5f));
            }
        }
        assert(SDL_SetWindowFullscreen(w, SDL_WINDOW_FULLSCREEN_DESKTOP) == 0);
        for (int i = 0; i < 10; i++) {
            pump();
            p.demo(tick++);
            view.blit(p.preview(0));
        }
        assert(SDL_SetWindowFullscreen(w, 0) == 0);
        pump();
        view.blit(p.preview(0));
    }
    p.finish();
    puts("Vulkan resize, fullscreen, letterboxing and pointer mapping passed.");
}
