#!/bin/sh
# Build and install the runtime for the current user. Nothing is enabled or
# started: do that with  systemctl --user enable --now spell-daemon spell-overlay
#
#   engine/install.sh            build + install
#   engine/install.sh uninstall  stop, disable and remove
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(dirname "$here")
bin="$HOME/.local/bin"
units="$HOME/.config/systemd/user"
share="$HOME/.local/share/elemental-spells"

if [ "${1:-install}" = uninstall ]; then
    systemctl --user disable --now spell-overlay.service spell-daemon.service 2>/dev/null || true
    rm -f "$bin/spell-daemon" "$bin/spell-ctl" "$bin/spell-overlay" "$units/spell-daemon.service" "$units/spell-overlay.service"
    rm -f "$share/assets"
    rmdir "$share" 2>/dev/null || true
    systemctl --user daemon-reload
    echo "removed"
    exit 0
fi

cargo build --release --manifest-path "$here/Cargo.toml"
mkdir -p "$bin" "$units" "$share"
install -m 755 "$here/target/release/spell-daemon" "$here/target/release/spell-ctl" "$here/target/release/spell-overlay" "$bin/"
install -m 644 "$here/systemd/spell-daemon.service" "$here/systemd/spell-overlay.service" "$units/"
# Assets stay in the checkout so a pull (preview -> hero) needs no reinstall.
ln -sfn "$repo/assets" "$share/assets"
systemctl --user daemon-reload
echo "installed. start with: systemctl --user enable --now spell-daemon spell-overlay"
