#!/usr/bin/env bash
# Linux x86_64. Keep the release compatible with pre-glibc-2.43 systems.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m "${ELEMENTAL_BUILD_DIR:-$PWD/build}")
cargo_out=${CARGO_TARGET_DIR:-"$PWD/engine/target"}
if [[ "$cargo_out" != /* ]]; then cargo_out="$PWD/engine/$cargo_out"; fi
mkdir -p "$out"
fetch() {
    local file=$1 url=$2 sha=$3
    if [[ ! -f "$out/$file" ]]; then curl -fsSL "$url" -o "$out/$file"; fi
    echo "$sha  $out/$file" | sha256sum -c -
}
fetch appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03
fetch runtime-x86_64 https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
chmod +x "$out/appimagetool"
# Hashes from Debian bookworm's signed amd64 Packages index. Only SDL is
# redistributed here. The older libm and ALSA files are link-time inputs.
mkdir -p "$out/deps/deb" "$out/link"
debian=https://deb.debian.org/debian/pool/main
fetch deps/libc.deb "$debian/g/glibc/libc6_2.36-9+deb12u14_amd64.deb" ba4f88f73dbc3ae9055f3c20f4523bfdbaf1ad13ff95e258924f77d20b4fbedf
fetch deps/alsa.deb "$debian/a/alsa-lib/libasound2_1.2.8-1+b1_amd64.deb" 44c77b076a7b11ae99712439022d822245b1994c435da564ebd320bb676faf4c
fetch deps/sdl.deb "$debian/libs/libsdl2/libsdl2-2.0-0_2.26.5+dfsg-1_amd64.deb" 9f97f2ccf78573d5327ba34c9553952520f9d4da5af2b390d919eabdac69c546
for deb in libc alsa sdl; do dpkg-deb -x "$out/deps/$deb.deb" "$out/deps/deb"; done
sys="$out/deps/deb"
ln -sf "$sys/usr/lib/x86_64-linux-gnu/libasound.so.2" "$out/link/libasound.so"
printf 'GROUP ( "%s" AS_NEEDED ( "%s" ) )\n' "$sys/lib/x86_64-linux-gnu/libm.so.6" "$sys/lib/x86_64-linux-gnu/libmvec.so.1" >"$out/link/libm.so"
(
    cd engine
    for crate in spell-daemon spell-overlay; do
        cargo rustc --release --locked -p "$crate" --bin "$crate" -- -L "native=$out/link"
    done
    cargo build --release --locked -p spell-daemon --bin spell-ctl
)
# A distinct link step keeps the standalone development binary intact.
make -C blender_pipeline/pyre_asm package-player PLAYER="$out/elemental-player" LDFLAGS="-L$out/link"
app=$(mktemp -d "$out/AppDir.XXXXXX")
chmod 755 "$app"
rsvg-convert -w 256 -h 256 packaging/elemental-spells.svg -o "$app/elemental-spells.png"
trap 'rm -rf "$app"' EXIT
mkdir -p "$app/usr/"{lib,bin,share/doc}
install packaging/AppRun "$app/"
install -m644 packaging/elemental-spells.{desktop,svg} "$app/"
install -s "$cargo_out"/release/spell-{daemon,ctl,overlay} "$app/usr/bin/"
install -s "$out/elemental-player" "$app/usr/bin/elemental-player"
for dir in assets/0{0,1,2,3}_*/audio; do
    for wav in "$dir"/*.wav; do
        [[ $(head -c4 "$wav") == RIFF ]] || { echo "Missing LFS audio: $wav" >&2; exit 1; }
    done
    dest="$app/usr/share/elemental-spells/$dir"
    mkdir -p "$dest"
    cp "$dir"/*.{wav,json} "$dest/"
done
for lib in libstdc++.so.6 libgcc_s.so.1 libgomp.so.1; do
    path=$(g++ -print-file-name="$lib")
    install -m644 "$path" "$app/usr/lib/$lib"
done
install -m644 "$sys/usr/lib/x86_64-linux-gnu/libSDL2-2.0.so.0" "$app/usr/lib/libSDL2-2.0.so.0"
cp "$sys/usr/share/doc/libsdl2-2.0-0/copyright" "$app/usr/share/doc/libsdl2-2.0-0.copyright"
for pkg in libstdc++6 libgcc-s1 libgomp1; do
    cp "/usr/share/doc/$pkg/copyright" "$app/usr/share/doc/$pkg.copyright"
done
cp README.md "$app/usr/share/doc/"
name=Elemental-Desktop-Spells-x86_64.AppImage
ARCH=x86_64 "$out/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$out/runtime-x86_64" "$app" "$out/$name"
(cd "$out"; sha256sum "$name" >"$name.sha256")
