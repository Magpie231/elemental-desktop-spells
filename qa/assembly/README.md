# Assembly release checks · 0.2.1

For the Solar preview use the [new test matrix, results and reel commands](../solar/README.md).
The private KWin harness in this directory also exercises the new renderer.
The measurements and release instructions below describe v0.2.1.

The release combines the shared Pyre renderer, the committed gesture and
audio work from the fire and wind branches, the mastered water audio and
the new assembly treatments. The four audio banks serve five visual casts.
Confluence uses the wind bed and layers the three elemental hits.

## Reproduce

Use an x86-64-v3 Linux machine. The packaging script targets Debian and
expects the build dependencies in [the engine guide](../../engine/README.md),
Git LFS, curl, dpkg-deb, rsvg-convert, SDL2 development files and the
Debian GCC runtime packages. It checks the downloaded tools and compatibility
packages against pinned SHA-256 digests. The Debian 12 math library and ALSA
objects serve as link inputs. The installed system provides those libraries
at runtime. Use a current Linux desktop with glibc 2.39 or later, Wayland,
ALSA and the dependencies of Debian's SDL2, including X11, PulseAudio
and libsamplerate. Vulkan is needed for scRGB. The player can use X11 or Wayland.

```sh
git lfs pull --include='assets/*/audio/*.wav'
make -C blender_pipeline/pyre_asm test
(cd engine && cargo test --release --locked)
(cd engine && cargo test --release --locked -p spell-daemon --lib gesture::tests::calibration -- --ignored)
packaging/build.sh
(cd build && sha256sum -c Elemental-Desktop-Spells-x86_64.AppImage.sha256)
qa/assembly/desktop.sh
SPELL_HDR=off qa/assembly/desktop.sh
SPELL_TEST_KONSOLE=1 qa/assembly/desktop.sh
qa/assembly/reel.sh
```

The desktop harness needs Python 3, dbus-run-session and KWin with its virtual
backend. It creates a temporary session and disables physical input. Its
optional Konsole test runs a marker command in a separate terminal inside
that session and routes audio to ALSA null. The reel uses FFmpeg with x264
and AAC. It writes the five-spell showcase and Confluence short to `build/`.

## Results

* The [wheel preview](spell-wheel.png) shows Water highlighted while
  Confluence is selected. A synthetic middle-button hold wakes the overlay.
  The test checks all four directions, selection only on release, center
  cancellation, zero casts from selection, switching out of a latched orbit
  and pausing with the wheel open. Native tests cover edge placement and
  transparent pixels in SDR and FP16.
* All twelve assembly routines passed numerical checks. Tests exercise replay
  reset, out-of-frame inputs, extended orbit, a single collapse, highlights
  above SDR white and complete alpha decay for each spell.
* 82 Rust tests passed. The separately selected gesture calibration also passed.
* The packaged app replayed all five casts on a virtual 3840×2160 KWin output.
  The default run selected FP16 scRGB. A second run forced SDR. The simulation
  and shading were 1280×720. The tests check advancing frames, thumb release,
  middle and right button behavior, one collapse per press, inhibition,
  resume and socket cleanup. A real Konsole process wrote the marker and
  the four audio banks loaded with active callbacks.
* The AppImage ran through FUSE and extraction. Its exported orbit still
  matched the reference PNG. Both v0.2.0 1080p60 MP4s decoded fully with stereo
  audio. The showcase lasts 26 seconds and the Confluence short lasts eight.

This is a nested compositor and numerical test. Physical HDR calibration,
speaker playback, physical mouse permissions and a native 4K/120 Hz budget
were outside the test. The optional KWin deformation plugin is external.
