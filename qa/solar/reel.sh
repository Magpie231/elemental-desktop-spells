#!/usr/bin/env bash
# Reproducible footage from the shared renderer. Audio is mixed solely for the
# review. No composited art, motion synthesis or captured application windows.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
player=$(realpath "${1:-$root/blender_pipeline/pyre_asm/build/pyre}")
out=$(realpath -m "${2:-$root/build/Solar}")
mode=${3:-sdr}
default_width=3840
if [[ "$mode" == alpha ]]; then default_width=1920; fi
w=${REEL_WIDTH:-$default_width}
[[ "$w" =~ ^[1-9][0-9]{2,3}$ ]] && ((w >= 320 && w <= 3840 && w % 32 == 0)) || {
    echo 'REEL_WIDTH must be a multiple of 32 from 320 to 3840.' >&2; exit 1;
}
h=$((w*9/16))
cd "$root"
mkdir -p "$out"
work=$(mktemp -d "$out/.reel.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
export OMP_NUM_THREADS=${OMP_NUM_THREADS:-8}
unset SPELL_GPU_TIMINGS
flags=(--renderer solar --solver gpu --grid 1280 --width "$w" --seed 4301 --spirits on)
scene=(--stage --volume ultra)
audio=(-c:a aac -b:a 256k -movflags +faststart)
extension=mp4
spells=(fire water wind konsole confluence)
hz=60
frames=1545
pixel=rgba
bytes=4
filters='scale=out_color_matrix=bt709,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited'
codec=(-c:v libx264 -crf 14 -preset veryfast -threads 8 -colorspace bt709 -color_trc bt709 -color_primaries bt709)
case "$mode" in
    sdr) name=Solar-Showcase ;;
    alpha)
        name=Solar-Overlay
        scene=(--transparent --volume auto)
        extension=webm
        # VP9 stores the alpha plane separately. Preserve straight colour
        # until the browser composites it onto the chosen test background.
        filters='scale=out_color_matrix=bt709,format=yuva420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited'
        codec=(-c:v libvpx-vp9 -pix_fmt yuva420p -b:v 0 -crf 16 -quality good -cpu-used 4
            -row-mt 1 -tile-columns 2 -threads 8 -auto-alt-ref 0 -g 60)
        audio=(-c:a libopus -b:a 192k)
        ;;
    hdr)
        name=Solar-HDR
        pixel=gbrpf32le
        bytes=12
        flags+=(--scrgb --planar)
        # RGBA half to normalized RGB would clip every value above 80 nits.
        # The player's planar path passes unclamped linear scRGB to zscale.
        filters='zscale=matrixin=gbr:rangein=full:primariesin=709:transferin=linear:npl=80:primaries=2020:matrix=2020_ncl:transfer=smpte2084:range=limited:dither=error_diffusion,format=yuv420p10le'
        codec=(-c:v libx265 -preset fast -crf 12 -tag:v hvc1 -pix_fmt yuv420p10le
            -colorspace bt2020nc -color_trc smpte2084 -color_primaries bt2020 -color_range tv
            -x265-params 'log-level=error:pools=8:frame-threads=3:keyint=60:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:repeat-headers=1:hdr10-opt=1')
        ;;
    fire120)
        name=Solar-Pyre-120
        spells=(fire)
        frames=780
        hz=120
        ;;
    *) echo 'Expected sdr, alpha, hdr or fire120.' >&2; exit 1 ;;
esac

sound() {
    local spell=$1 at=1600 ticks=270 bed=1.54 channels=5 extra=() mix='[a]' dir
    case "$spell" in
        fire)
            dir=01_fire
            at=3600
            ticks=390
            bed=3.53
            extra=(-i assets/01_fire/audio/onset_02.wav)
            mix='[5:a]volume=.23,adelay=210:all=1[coal];[a][coal]'
            channels=6
            ;;
        water) dir=03_water_refraction ;;
        wind) dir=02_wind_smoke ;;
        konsole) dir=00_konsole_summon ;;
        confluence)
            dir=01_fire
            at=2967
            ticks=345
            bed=2.84
            extra=(-i assets/03_water_refraction/audio/onset_02.wav
                   -i assets/02_wind_smoke/audio/accent_whoosh.wav -i assets/00_konsole_summon/audio/tail_decay.wav)
            mix='[5:a]volume=.42,adelay=450:all=1[blue];[6:a]volume=.43,adelay=900:all=1[green];[7:a]volume=.50,adelay=4010:all=1[pulse];[a][blue][green][pulse]'
            channels=8
            ;;
    esac
    local bank="assets/$dir/audio" samples=$((ticks * 800))
    # Lay out the stereo bed before mixing. Anchor amix to that exact
    # duration even if another stem reaches EOF while the limiter drains.
    ffmpeg -nostdin -loglevel error -stream_loop 1 -i "$bank/loop_bed.wav" \
        -i "$bank/accent_whoosh.wav" -i "$bank/onset_01.wav" -i "$bank/sub_weight.wav" \
        -i "$bank/tail_decay.wav" "${extra[@]}" \
        -filter_complex "
            [0:a]volume=.58,afade=t=in:d=0.08,afade=t=out:st=$bed:d=0.62,
            apad=whole_len=$samples,atrim=end_sample=$samples,asetpts=N/SR/TB[a];
            [1:a]volume=.52,adelay=$((at-196)):all=1[b];
            [2:a]volume=.94,adelay=$at:all=1[c];
            [3:a]volume=.80,adelay=$at:all=1[d];
            [4:a]volume=.74,adelay=$((at+350)):all=1[e];
            ${mix}[b][c][d][e]amix=inputs=$channels:normalize=0:duration=first,
            alimiter=limit=.84:level=false:latency=true,atrim=end_sample=$samples[sound]" \
        -map '[sound]' -ac 2 -ar 48000 -f f32le -
}

for spell in "${spells[@]}"; do
    sound "$spell"
done >"$work/music.pcm"
# The 48 kHz stereo timeline has a whole number of samples per video frame.
if [[ $(stat -c %s "$work/music.pcm") != "$((frames * 48000 / hz * 8))" ]]; then
    echo 'Unexpected audio sample count' >&2
    exit 1
fi
movie() {
    local spell options
    for spell in "${spells[@]}"; do
        echo "Rendering $spell at ${w}x${h} $hz Hz" >&2
        options=("${flags[@]}" "${scene[@]}" --hz "$hz" --spell "$spell" --render)
        if [[ $spell == fire ]]; then options+=(--ceremony); fi
        if [[ $spell == confluence ]]; then
            # Leave 22 ticks of quiet after the last fade. Drain all 480 ticks
            # so a rendering or write failure in the remaining tail is visible.
            "$player" "${options[@]}" | { head -c "$((345 * w * h * bytes))"; cat >/dev/null; }
        else
            "$player" "${options[@]}"
        fi
    done
}
file=$name.$extension
movie | ffmpeg -hide_banner -loglevel error -f rawvideo -pixel_format "$pixel" -video_size "${w}x${h}" \
    -framerate "$hz" -i - -ar 48000 -ac 2 -f f32le -i "$work/music.pcm" -filter_threads 6 \
    -vf "$filters" "${codec[@]}" "${audio[@]}" \
    -metadata title="Elemental Desktop Spells · ${name//-/ }" "$work/$file"
test "$(ffprobe -v error -select_streams v:0 -count_packets -show_entries stream=nb_read_packets -of csv=p=0 "$work/$file")" -eq "$frames"
mv "$work/$file" "$out/$file"
echo "$out/$file"
