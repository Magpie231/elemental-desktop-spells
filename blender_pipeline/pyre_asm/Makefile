CXX ?= g++
CXXFLAGS += -O3 -std=c++20 -Wall -Wextra -ffast-math -fopenmp
SDL := $(shell pkg-config --cflags --libs sdl2)
build/pyre: main.cpp pyre.hpp build/pyre.o confluence.cpp confluence.S elements.cpp elements.S flame.S
	mkdir -p build
	$(CXX) $(CXXFLAGS) main.cpp build/pyre.o confluence.cpp confluence.S elements.cpp elements.S flame.S -o $@ $(SDL)

build/test: test.cpp pyre.hpp build/pyre.o confluence.cpp confluence.S elements.cpp elements.S flame.S wheel.cpp wheel.S
	mkdir -p build
	$(CXX) $(CXXFLAGS) -UNDEBUG test.cpp build/pyre.o confluence.cpp confluence.S elements.cpp elements.S flame.S wheel.cpp wheel.S -o $@

.PHONY: test preview
test: build/test build/pyre
	OMP_NUM_THREADS=4 build/test
	! build/pyre --width 321 --frame 0
	! build/pyre --frame 270
	SDL_VIDEODRIVER=dummy build/pyre --once --width 320 --grid 320

preview: build/pyre
	./render.sh

build/pyre.o: pyre.cpp pyre.hpp
	mkdir -p build
	$(CXX) $(CXXFLAGS) -march=x86-64-v3 -c pyre.cpp -o $@
