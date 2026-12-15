#!/bin/sh
# Build the Elemental Summon KWin effect and install it for the current user.
#
#   kwin_effect/install.sh             build + install under ~/.local
#   kwin_effect/install.sh uninstall   remove it again
#
# Nothing here needs root and the running compositor is not touched: KWin
# only finds the plugin after the next login (see README.md).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix="$HOME/.local"
plugin="$prefix/lib/qt6/plugins/kwin/effects/plugins/elemental_summon.so"
envfile="$HOME/.config/plasma-workspace/env/elemental-spells-plugins.sh"

if [ "${1:-install}" = uninstall ]; then
    rm -f "$plugin" "$envfile"
    echo "removed. Log out and in again so KWin drops the plugin."
    exit 0
fi

build="${XDG_CACHE_HOME:-$HOME/.cache}/elemental-spells/kwin_effect-build"
cmake -S "$here" -B "$build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$build" --parallel
install -D -m 755 "$build/bin/elemental_summon.so" "$plugin"
# Plasma sources this directory before it starts kwin_wayland.
mkdir -p "$(dirname "$envfile")"
cat > "$envfile" <<'ENV'
# Added by elemental-desktop-spells/kwin_effect/install.sh
export QT_PLUGIN_PATH="$HOME/.local/lib/qt6/plugins${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"
ENV
echo "installed $plugin"
echo "Log out and in again; then: qdbus6 org.kde.KWin /Effects/ElementalSummon GetVersion"
