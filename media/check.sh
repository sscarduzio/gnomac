#!/bin/bash
# Gnomac's camera and microphone bridge over the open base's network, with made-up pictures and a tone.
set -e
cd "$(dirname "$0")"; G=$HOME/src/gnomac-kde; PORT=5611 T=$(mktemp -d)
sed 's/^final class Camera/class Camera/; s/^final class Mic/class Mic/' "$G/src/capture.swift" > "$T/capture.swift"
swiftc -O -parse-as-library -o "$T/fake" "$T/capture.swift" fake.swift 2>&1 | grep error: || true
../ssh.sh 'cat > /tmp/mac-media.c' < "$G/guest/mac-media.c"
../ssh.sh 'rpm -q pipewire-devel glib2-devel pipewire-utils gstreamer1-plugins-good >/dev/null || sudo dnf -yq install pipewire-devel glib2-devel pipewire-utils pipewire-gstreamer gstreamer1-plugins-good
cc -O2 -o /tmp/mac-media /tmp/mac-media.c $(pkg-config --cflags --libs libpipewire-0.3 glib-2.0) -lm; chmod 755 /tmp/mac-media'
TOKEN=$(head -c 24 /dev/urandom | xxd -p | tr -d '\n')
../kde.sh "mkdir -p ~/.config/gnomac; umask 77; echo $TOKEN > ~/.config/gnomac/bridge.token"
"$T/fake" "$TOKEN" $PORT > "$T/log" & F=$!
trap 'kill $F; ../kde.sh "pkill mac-media" || true; cat "$T/log"' EXIT
../kde.sh "for k in camera mic; do setsid /tmp/mac-media \$k 192.168.127.254 $PORT >/tmp/\$k.log 2>&1 </dev/null & done; sleep 3; cat /tmp/camera.log /tmp/mic.log; wpctl status | grep 'Mac '
timeout 4 pw-record --target mac-mic /tmp/mic.wav; python3 - <<'P'
import wave,struct
w=wave.open('/tmp/mic.wav'); n=w.getnframes(); c=w.getnchannels(); d=struct.unpack('<%dh'%(n*c),w.readframes(n))[::c]
loud=[i for i,v in enumerate(d) if abs(v)>50]; d=d[loud[0]:loud[-1]] if loud else []
up=sum(a<0<=b for a,b in zip(d,d[1:])); print('microphone:',round(len(d)/w.getframerate(),2),'s, loudest',max(map(abs,d),default=0),', tone',round(up/(len(d)/w.getframerate())) if d else 0,'Hz (want 440)')
P
time timeout 15 gst-launch-1.0 -q pipewiresrc target-object=mac-camera num-buffers=90 ! videoconvert ! video/x-raw,format=NV12 ! filesink location=/tmp/cam.raw
python3 - <<'P'
d=open('/tmp/cam.raw','rb').read(); n=1280*720
print('camera:',len(d)/(n*3//2),'pictures (want 90), colour',list(d[1000:1001]+d[n+1000:n+1002]),'(want [81, 90, 240])')
P"
