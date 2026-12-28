#!/bin/bash
# ffmpeg in Linux decodes with the Mac's video chip; every picture must equal the software decoder's. Needs /tmp/*.ivf there.
"$(dirname "$0")"/../ssh.sh 'for f in /tmp/t.ivf /tmp/4k.ivf; do
  ffmpeg -v error -i $f -pix_fmt nv12 -f framemd5 - | grep -v "^#" > /tmp/soft
  timeout 60 ffmpeg -v error -hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi -i $f -vf hwdownload,format=nv12 -f framemd5 - | grep -v "^#" > /tmp/chip
  echo "$f: $(wc -l < /tmp/soft) pictures in software, $(wc -l < /tmp/chip) from the chip, $(diff /tmp/soft /tmp/chip | grep -c "^[<>]") different"
  timeout 60 ffmpeg -hide_banner -benchmark -hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi -i $f -f null - 2>&1 | grep -oE "bench: utime.*|fps= *[0-9]+.*speed.*" | tail -2
done'
