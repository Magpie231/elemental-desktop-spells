CXX ?= g++
.DEFAULT_GOAL := build/pyre
CXXFLAGS += -O3 -std=c++20 -Wall -Wextra -ffast-math -fopenmp
SDL := $(shell pkg-config --cflags --libs sdl2)
COMMON := build/pyre.o build/solar.o solar/transport.S solar/source.cpp confluence.cpp confluence.S elements.cpp elements.S flame.S
HEADERS := pyre.hpp solar/solar.hpp solar/bins.hpp
SHADERS := $(wildcard solar/*.comp solar/*.vert solar/*.frag solar/*.glsl)

build/window.o: solar/window.cpp solar/window.hpp $(HEADERS) | build
	$(CXX) $(CXXFLAGS) -Wno-missing-field-initializers $(shell pkg-config --cflags sdl2) -c $< -o $@

build/pyre: main.cpp build/window.o $(HEADERS) $(COMMON)
	$(CXX) $(CXXFLAGS) $(LDFLAGS) main.cpp build/window.o $(COMMON) -o $@ $(SDL) -ldl

.PHONY: package-player
package-player: main.cpp build/window.o $(HEADERS) $(COMMON)
	$(CXX) $(CXXFLAGS) $(LDFLAGS) main.cpp build/window.o $(COMMON) -o "$(PLAYER)" $(SDL) -ldl

build/test: test.cpp $(HEADERS) $(COMMON) wheel.cpp wheel.S
	$(CXX) $(CXXFLAGS) -UNDEBUG test.cpp $(COMMON) wheel.cpp wheel.S -o $@ -ldl

build/benchmark: ../../qa/solar/benchmark.cpp $(HEADERS) $(COMMON)
	$(CXX) $(CXXFLAGS) -I. $< $(COMMON) -o $@ -ldl

build/materials: ../../qa/solar/material_tests.cpp $(HEADERS) $(COMMON)
	$(CXX) $(CXXFLAGS) -UNDEBUG -I. $< $(COMMON) -o $@ -ldl

build/window-test: ../../qa/solar/window_tests.cpp solar/window.hpp build/window.o $(HEADERS) $(COMMON)
	$(CXX) $(CXXFLAGS) -UNDEBUG -I. $< build/window.o $(COMMON) -o $@ $(SDL) -ldl

build/transport: solar/transport_test.cpp solar/transport.S $(HEADERS) | build
	$(CXX) $(CXXFLAGS) -march=x86-64-v3 -UNDEBUG solar/transport_test.cpp solar/transport.S -o $@

.PHONY: test test-gpu preview
test: build/test build/pyre build/transport
	build/transport
	OMP_NUM_THREADS=4 SPELL_RENDERER=cpu build/test
	! build/pyre --width 321 --frame 0
	! build/pyre --frame 270
	! build/pyre --ceremony --frame 390
	! build/pyre --ceremony --spell wind --frame 1
	! build/pyre --stage --transparent --frame 0
	! build/pyre --scrgb --peak-nits 200 --frame 0
	! build/pyre --scrgb --sdr-white-nits 0 --frame 0
	! build/pyre --planar --frame 0
	! build/pyre --scrgb --planar --transparent --frame 0
	! build/pyre --scrgb --renderer cpu --frame 0
	! build/pyre --hz 120 --frame 540
	! build/pyre --hz 120 --spell confluence --frame 960
	! build/pyre --hz 90 --frame 0
	SDL_VIDEODRIVER=dummy SPELL_RENDERER=cpu build/pyre --once --width 320 --grid 320

test-gpu: build/test build/pyre build/transport build/materials
	build/transport
	OMP_NUM_THREADS=4 SPELL_RENDERER=solar build/test
	OMP_NUM_THREADS=4 build/materials
	OMP_NUM_THREADS=4 python3 ../../qa/solar/exports.py build/pyre
	SDL_VIDEODRIVER=dummy SPELL_RENDERER=solar build/pyre --once --width 320 --grid 320

preview: build/pyre
	./render.sh

build:
	mkdir -p build

build/pyre.o: pyre.cpp $(HEADERS) | build
	$(CXX) $(CXXFLAGS) -march=x86-64-v3 -c pyre.cpp -o $@

build/solar_spv.hpp: $(SHADERS) solar/compile.py | build
	python3 solar/compile.py $@

build/solar.o: solar/renderer.cpp $(HEADERS) solar/vk.inc build/solar_spv.hpp
	$(CXX) $(CXXFLAGS) -Wno-missing-field-initializers -Ibuild -c solar/renderer.cpp -o $@
