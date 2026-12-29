#!/bin/bash
# ports.sh PID: what listens in Linux is at the same port of the Mac's localhost until it stops. Runs while PID (gvproxy) does, says what it did in vm/ports.log
# Never on the network, and a port taken on the Mac stays the Mac's. Through ssh, as only that reaches servers on Linux's own localhost too. This cipher is four times as fast as ssh's first choice. No polling: Linux's kernel tells of each change
K=$(cd "$(dirname "$0")" && pwd)/ssh.sh; [ -e vm/key ] || cd "$(dirname "$0")"; S=vm/ports.sock
say() { echo "$(date +%T) $*"; }
mux() { "$K" -n -S $S -O "$1" -L "localhost:$2:localhost:$2" 2>/dev/null; }
# in Linux, as root: a line with all ports now and after each change. Left out: the system's own services, KDE Connect, Gnomac's clipboard (5603)
W='cd /sys/kernel/tracing/instances || exit; rmdir gnomac-* 2>/dev/null; t=$PWD/gnomac-$$; mkdir $t && cd $t/events/sock/inet_sock_set_state && echo "newstate == 10 || oldstate == 10 && newstate == 7" > filter && echo 1 > enable || exit
show() { echo $(ss -Hltnp | grep -vE "\"(sshd|cupsd|rpcbind|systemd|containerd|kdeconnect)" | awk "\$4 ~ /^(0\.0\.0\.0|\*|\[::\]|127\.0\.0\.1|\[::1\]):/ {sub(/.*:/, \"\", \$4); if (\$4 != 5603) print \$4}" | sort -nu); }
show; while dd bs=64k count=1 status=none of=/dev/null < $t/trace_pipe; do sleep 0.1; echo > $t/trace; show; done'
# no message for ports from 32768 up: Linux gives those out by chance, nobody asked for that number
while kill -0 "$1" 2>/dev/null; do
    rm -f $S; "$K" -n -M -S $S -c aes128-gcm@openssh.com "sudo bash -c '$W'" 2>/dev/null | { have=" " no=" "; while read -r now; do now=" $now "
        for p in $have $no; do case $now in *" $p "*) ;; *) case $have in *" $p "*) mux cancel "$p"; say "$p: gone";; esac; have=${have/ $p / } no=${no/ $p / };; esac; done
        for p in $now; do
            case $p in *[!0-9]*) continue;; esac; case $have in *" $p "*) continue;; esac
            if nc -z -w 1 localhost "$p" 2>/dev/null; then r="taken on the Mac"; elif mux forward "$p"; then have="$have$p " no=${no/ $p / }; say "$p: http://localhost:$p"; continue
            elif [ "$p" -lt 1024 ]; then r="the Mac keeps ports under 1024 to itself"; else r="refused by the Mac"; fi
            case $no in *" $p "*) ;; *) no="$no$p "; say "$p: $r"; [ "$p" -ge 32768 ] || "$K" -n -S $S "timeout 5 notify-send -a Gnomac 'Port $p is not on the Mac' '$r'" >/dev/null 2>&1 & ;; esac
        done; done; }
    sleep 1
done
