#!/bin/bash
# Decodes a VP9 clip with hidden frames on the Mac's video chip, one frame at a time, and compares every picture
# with ffmpeg's software decoder (VP9 is exact, so they must be identical).
set -e
cd "$(dirname "$0")"
D=${TMPDIR:-/tmp}/vt-check
mkdir -p "$D"
clang -fobjc-arc -O1 vt.m -Wno-deprecated-declarations -o "$D/vt" -framework Foundation -framework VideoToolbox -framework CoreMedia -framework CoreVideo
if [ ! -f "$D/t.ivf" ]; then
    for pass in 1 2; do
        [ $pass = 1 ] && to="-f null -" || to="$D/t.ivf"
        ffmpeg -v error -y -f lavfi -i testsrc2=s=1280x720:r=30 -vf "rotate=t/9,noise=alls=6:allf=t" -t 5 -pix_fmt yuv420p \
            -c:v libvpx-vp9 -b:v 1500k -auto-alt-ref 1 -lag-in-frames 25 -arnr-maxframes 7 -arnr-strength 4 \
            -deadline good -cpu-used 4 -row-mt 1 -passlogfile "$D/p" -pass $pass $to
    done
fi
ffmpeg -v error -i "$D/t.ivf" -pix_fmt nv12 -f framemd5 - | grep -v '^#' | awk '{print $NF}' > "$D/ref"
echo "ffmpeg: $(wc -l < "$D/ref") pictures"
for mode in "" show; do
    echo "== mode '$mode'"
    "$D/vt" "$D/t.ivf" $mode > "$D/out"
    sed -E 's/ [0-9a-f]{32}$/ picture/' "$D/out" | sort | uniq -c
    grep -E "^(shown|existing)" "$D/out" | awk '{print $2}' > "$D/mine"
    echo "wrong pictures: $(diff "$D/mine" "$D/ref" | grep -c '^<' || true)"
done
