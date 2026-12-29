#!/bin/bash
# keys-check.sh: needs the machine running. Every key of a Cmd shortcut goes down and up again in Linux, twice in a row, and the plain key after it arrives. ⌃⌘ goes to Linux too
cd "$(dirname "$0")" || exit 1; d=$(./ssh.sh 'grep -lE "^E:ID_INPUT_KEYBOARD=1" /run/udev/data/c13:* | head -1 | sed "s/.*://"')
./ssh.sh "sudo python3 -Iuc '
import os, select, struct, time
f = os.open(\"/dev/input/event%d\" % ($d - 64), os.O_RDONLY); print(\"ready\"); end = time.time() + 7
while time.time() < end:
    if select.select([f], [], [], 0.2)[0]:
        for i in range(0, len(b := os.read(f, 2400)), 24):
            t, c, v = struct.unpack(\"16xHHi\", b[i:i + 24])
            if t == 1: print(\"%d%s\" % (c, \"-+\"[v] if v < 2 else \"r\"))
'" > /tmp/gk-keys & sleep 2
cmd=1048576; for l in "chord 40 $cmd" "chord 40 $cmd" "key 40" "chord 17 $((cmd + 262144))" lost; do echo "$l" > vm/ctl; sleep 0.5; done; wait # K, K, plain K, T, and a Cmd whose "up" went elsewhere
got=$(sed 1d /tmp/gk-keys | tr '\n' ' '); want='125+ 37+ 37- 125- 125+ 37+ 37- 125- 37+ 37- 29+ 125+ 20+ 20- 29- 125- 125+ 125- '; rm /tmp/gk-keys
[ "$got" = "$want" ] && echo "shortcuts let go of their keys: ok" || { echo "shortcuts let go of their keys: WRONG"; echo "  got  $got"; echo "  want $want"; exit 1; }
