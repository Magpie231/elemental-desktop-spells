# kwin_effect/

`elemental_summon`: a KWin 6.7 C++ effect plugin (owner: Fable 5.2). It makes
a newly mapped window burn into existence out of a vertical rift, on request
from `spell-daemon`.

## D-Bus contract

Session bus, service `org.kde.KWin`, object `/Effects/ElementalSummon`,
interface `org.elementalspells.KWinSummon1` (PRODUCTION_BIBLE section 5.2):

| Member | Signature | Behaviour |
| :--- | :--- | :--- |
| `ArmNextWindowSummon` | `ssddddu -> b` | Arms the next normal window whose resource class or name equals `resourceClass` (case-insensitive) and that maps within `ttlSec` (<= 0 means 3.0, capped at 60). A new arm replaces a pending one. Returns `false` for an unknown `effectType`, an empty class, a non-finite origin, or a duration outside (0, 10] s. |
| `SummonWindow` | `ssdddu -> b` | Runs the animation at once on the window with that UUID, without moving it. A second call on the same window restarts it. |
| `CancelSummon` | `s` | Ends the animation on that window now (`SummonCompleted` is still emitted). An empty UUID cancels a pending arm instead. |
| `GetVersion` | `-> u` | `1` |
| `SummonStarted` | `ssdd` | Emitted when the first animated frame of the window is about to be painted. Carries `originX`/`originY` as they were given. |
| `SummonCompleted` | `ss` | Emitted when the window is handed back to normal compositing: at the end, on cancel, or if the window closes mid-summon. |

The only `effectType` is `arcane_rift_v1`.

`originX`/`originY` are **physical pixels from the top-left corner of the
hero output** (`DP-1`, or `$ELEMENTAL_SPELLS_HERO`, or else the output with
the most pixels), the same frame `spell-daemon` uses on its socket. The
effect converts them to KWin's global logical coordinates.

## What happens to an armed window

1. In `windowAdded`, before the window has been painted once, it is moved so
   its frame is centred on the origin, clamped inside the hero output's
   maximise area (panels excluded).
2. It is redirected into an offscreen texture and drawn for `durationSec`
   with:
   - **Vertex displacement** on a 48 x 32 grid: the sheet is pinched onto its
     vertical centre seam and opens from the height of the rift core
     outwards, with a travelling wave across it. Every displacement is
     multiplied by a term that is exactly 0 at the end, so the last frame is
     the undistorted rectangle.
   - **Rift-burn dissolve** (`shaders/rift_burn.frag`): a burn front moves
     from the seam to the left and right edges, shaped by
     `assets/00_konsole_summon/rift_burn_mask.ktx2` (R cracks, G noise,
     B crack edges; the seam distance is computed from the window's own u).
     The leading edge is cyan-white at 8x reference white falling to 4x just
     behind it, added in nits in the render target's colour space, so it is
     real HDR on an HDR output and tone-mapped by KWin on an SDR one. A deep
     violet scorch trails it and fades out.
   - **Specular rim**: a highlight along the frame border that runs away from
     the rift core; its envelope is (1 - u)^2, zero at u = 1.
3. Time is `std::chrono::steady_clock`, restarted on the first painted frame,
   so progress does not depend on the refresh rate.
4. The window is unredirected and `SummonCompleted` is emitted.

The mask is looked up as
`$ELEMENTAL_SPELLS_ASSETS/00_konsole_summon/rift_burn_mask.ktx2`, or
`elemental-spells/assets/00_konsole_summon/rift_burn_mask.ktx2` under the XDG
data directories (`engine/install.sh` creates that link). Without the file,
or without BPTC texture support, a procedural noise pattern is used instead.

## Build

Needs development packages that are **not installed on the target machine**
(Debian forky/sid, `kwin-common 4:6.7.4-3`, `qt6-base-dev 6.11.2`):

```sh
sudo apt install kwin-dev extra-cmake-modules libepoxy-dev \
    libkf6coreaddons-dev libkf6config-dev libkf6windowsystem-dev
```

`kwin-dev` pulls the three KF6 packages and `libepoxy-dev` in as
dependencies (20 packages, about 30 MB installed, with `qt6-tools-dev`).
The Bible's `kf6-kwindowsystem-dev` is called `libkf6windowsystem-dev` on
Debian.

```sh
kwin_effect/install.sh            # cmake build, then install under ~/.local
```

`install.sh` puts `elemental_summon.so` in
`~/.local/lib/qt6/plugins/kwin/effects/plugins/` and adds
`~/.config/plasma-workspace/env/elemental-spells-plugins.sh`, which puts
`~/.local/lib/qt6/plugins` on `QT_PLUGIN_PATH` for the Plasma session. KWin
reads its plugin path at start, so the effect appears after the next login.
It is enabled by default; `kwriteconfig6 --file kwinrc --group Plugins --key
elemental_summonEnabled false` turns it off. For a system-wide install use
`cmake --install` with `-DCMAKE_INSTALL_PREFIX=/usr` instead.

A KWin effect is a compositor plugin built against KWin's private C++ API:
it has to be rebuilt whenever the `kwin` packages are upgraded to a new
version, or KWin will refuse to load it.

## How it was tested

Compiled warning-free with g++ 16 against the `kwin-dev 4:6.7.4-3` headers
(unpacked from the `.deb`s, not installed), then loaded into a nested
`kwin_wayland --virtual` with its own D-Bus session and config directory:

- the interface introspects with the signatures above; `GetVersion` is 1;
  an unknown `effectType` is refused;
- `ArmNextWindowSummon("org.kde.konsole", ..., 0.8, 3.0, 4201)` followed by
  starting `konsole` gave `SummonStarted`, then `SummonCompleted` 0.807 s
  later, for the same window UUID;
- screenshots of an 8 s summon show the slit, the burn front with the real
  mask, the scorch, and an untouched window afterwards;
- an origin in the bottom-right corner of the output places the window
  flush inside that corner;
- `CancelSummon` on the running window gave `SummonCompleted` at once,
  `SummonWindow` on the same, already mapped window ran a second
  started/completed pair, and an unknown UUID returned `false`.

`tools/capture_kwin_summon.sh` repeats that nested run and writes
`qa/00_konsole_summon/kwin_summon_capture.mp4` and the `kwin_u_*.png`
stills (see the header of that script for how the clip is assembled).

Not tested: the real session (the plugin has never been loaded into the
user's running KWin), HDR output, fractional scaling, and clamping against
a panel (the nested compositor has none).
