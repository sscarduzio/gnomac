#!/bin/bash
# Plays ten seconds from KDE: must take ten seconds, with no gaps, and let go of the Mac's speaker.
cd "$(dirname "$0")"
P=$(pgrep -x win)
open() { pmset -g assertions | grep -c "Created for PID: $P"; }
./ssh.sh 'python3 -c "
import wave,math,struct
w=wave.open(\"/tmp/tone.wav\",\"w\"); w.setparams((2,2,48000,0,\"NONE\",\"\")); w.writeframes(b\"\".join(struct.pack(\"<hh\",*(2*[int(8000*math.sin(2*math.pi*440*i/48000))])) for i in range(480000)))"; chmod 644 /tmp/tone.wav'
echo "speaker open before: $(open)"
./kde.sh 'bash -c "time timeout 20 paplay /tmp/tone.wav"' 2>&1 | grep real & sleep 6
echo "while playing: $(open), CPU $(ps -o pcpu= -p "$P")"
wait
for i in 1 2 3 4 5 6 7 8 9 10; do [ "$(open)" = 0 ] && break; sleep 1; done
echo "open after ${i} s: $(open)"
grep -a "snd: " vm/win.log || echo "no gaps"
