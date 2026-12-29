#!/bin/bash
# mic-check.sh: Linux records the made-up tone of run.sh (never the Mac's microphone): one microphone, open only while a program records, right pitch, no gaps, the delay
cd "$(dirname "$0")" || exit 1; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
ps -Eww -o command= -p "$(pgrep -f '^./win vm/')" | grep -q 'KRUN_SND_MIC=tone' || { echo "Linux is not running with the made-up tone (./run.sh does that): stopping, or this would record you"; exit 1; }
pcm() { ./ssh.sh 'cat /proc/asound/card*/pcm*c/sub0/status' | head -1; } # "closed", or its state
[ "$(./kde.sh "pactl list short sources | grep -vc '\.monitor'")" = 1 ]; is "one microphone in Linux" $?
[ "$(pcm)" = closed ]; is "off while nothing records" $?
python3 - <<'P'; is "tone, gaps, delay" $?
import array, math, statistics, subprocess, sys, time
far = subprocess.Popen(['./ssh.sh', '''python3 -uc "
import sys,time
for l in sys.stdin: print(time.time())"'''], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def ask():
    a = time.time(); far.stdin.write('\n'); t = float(far.stdout.readline()); b = time.time(); return b - a, t - (a + b) / 2
trip, ahead = min(ask() for _ in range(30))  # Linux's clock against the Mac's: from the quickest answer
rec = subprocess.Popen(['./kde.sh', '''timeout 10 parec --raw --format=float32le --rate=48000 --channels=1 --latency-msec=10 | python3 -uc "
import sys,time,struct
while d := sys.stdin.buffer.raw.read(65536): sys.stdout.buffer.write(struct.pack('<dI',time.time(),len(d))+d)"'''], stdout=subprocess.PIPE)
all_ = rec.stdout.read(); far.stdin.close(); s = array.array('f'); came = []; i = 0; raw = b''
while i < len(all_):
    t = array.array('d', all_[i:i + 8])[0]; n = int.from_bytes(all_[i + 8:i + 12], 'little'); raw += all_[i + 12:i + 12 + n]; came.append((len(raw) // 4, t - ahead)); i += 12 + n
s.frombytes(raw[:len(raw) // 4 * 4]); lead = next((i for i, v in enumerate(s) if abs(v) > .01), len(s)); s_ = s[lead:]
if len(s_) < 48000: sys.exit('no tone: %d samples, %d of them silent' % (len(s), lead))
up = [i + s_[i] / (s_[i] - s_[i + 1]) for i in range(len(s_) - 1) if s_[i] < 0 <= s_[i + 1]]; hz = 48000 * (len(up) - 1) / (up[-1] - up[0])
# a sine follows from its last two samples; where it does not, something is missing (the loud 50 ms begin and end at zero, and count as steps of their own)
w = 2 * math.cos(2 * math.pi * 440 / 48000); peak = max(s_)
def step(i): a, b = max(map(abs, s_[max(0, i - 115):i])), max(map(abs, s_[i + 2:i + 117]), default=0); return a and b and not .8 < a / b < 1.25
jumps = [i for i in range(120, len(s_) - 120) if abs(s_[i + 1] - w * s_[i] + s_[i - 1]) > .002 * peak]
gaps = [i for i in jumps if not step(i)]
loud = [i for i in jumps if step(i) and max(map(abs, s_[i + 2:i + 117])) > .8 * peak]; delays = []
for i in loud:
    at = next(t for n, t in came if n > i + lead); delays.append((at + .5) % 1 - .5)
print('%.2f s, %.2f Hz (want 440), %d gaps, first sound after %d ms; from the Mac to a Linux program %d ms (%d to %d in %d tries; clocks known to %.1f ms)' % (len(s) / 48000, hz, len(gaps), lead / 48, *(1000 * f(delays) for f in (statistics.median, min, max)), len(delays), 500 * trip))
sys.exit(not (abs(hz - 440) < .1 and not gaps and 9 < len(s) / 48000 < 10.2 and delays))
P
for i in 1 2 3 4 5 6 7 8 9 10; do [ "$(pcm)" = closed ] && break; sleep 1; done; [ "$(pcm)" = closed ]; is "off $i s after the recording" $?
exit $bad
