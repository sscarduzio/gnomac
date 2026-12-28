#!/bin/bash
# H.264 through the chip (GStreamer's parser: Fedora's ffmpeg has none) against ffmpeg's decoder on the Mac, which must agree exactly
cd "$(dirname "$0")"; D=${TMPDIR:-/tmp}/264; mkdir -p "$D"
make() { [ -f "$D/$1.264" ] || ffmpeg -v error -f lavfi -i testsrc2=s=1280x720:r=30 -vf "rotate=t/9,noise=alls=8:allf=t" -t 3 -pix_fmt yuv420p -c:v libx264 -b:v 2M "${@:2}" "$D/$1.264"; }
make baseline -profile:v baseline -refs 3 -slices 4 &
make main -profile:v main -bf 3 -refs 4 -weightp 2 &
make high -profile:v high -bf 5 -refs 6 -x264-params b-pyramid=normal:8x8dct=1:slices=3 &
make matrix -profile:v high -bf 2 -x264-params cqm=jvt:8x8dct=1 &
make mbaff -profile:v high -flags +ilme+ildct -x264-params tff=1 &
wait
for f in baseline main high matrix mbaff; do ../ssh.sh "cat > /tmp/$f.264" < "$D/$f.264"; done
../ssh.sh 'rpm -q gstreamer1-plugins-bad-free gstreamer1-plugins-base-tools >/dev/null || sudo dnf -yq install gstreamer1-plugins-bad-free gstreamer1-plugins-base-tools gstreamer1-plugin-libav >/dev/null 2>&1
rm -rf ~/.cache/gstreamer-1.0; export GST_VA_ALL_DRIVERS=1  # it takes only drivers it knows otherwise
for f in baseline main high matrix mbaff; do timeout 20 gst-launch-1.0 -q filesrc location=/tmp/$f.264 ! h264parse ! vah264dec ! videoconvert ! video/x-raw,format=I420 ! filesink location=/tmp/o 2>&1 | head -3; echo "$f $(stat -c %s /tmp/o) $(md5sum < /tmp/o | cut -c1-32)"; rm -f /tmp/o; done' > "$D/chip"
grep -v "^[a-z0-9]* [0-9]* [0-9a-f]*$" "$D/chip"
for f in baseline main high matrix; do # not mbaff: interlaced, must only fail without a crash
    ffmpeg -v error -y -i "$D/$f.264" -pix_fmt yuv420p -f rawvideo "$D/o"; want="$f $(stat -f %z "$D/o") $(md5 -q "$D/o")"
    grep -qx "$want" "$D/chip" && echo "$f: identical" || echo "$f: DIFFERENT, want $want, got $(grep "^$f " "$D/chip")"
done
