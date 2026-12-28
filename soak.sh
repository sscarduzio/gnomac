#!/bin/bash
# soak.sh MINUTES PAGE VIDEO: Firefox plays, paints, is resized; the clipboard goes both ways; prints memory and anything that went wrong
cd "$(dirname "$0")"; end=$(($(date +%s) + $1 * 60)); K=./ssh.sh; F=${FX:?folder with foxr.sh and fx.mjs}
$K 'cat > /tmp/v.html' < "$2"; $K 'cat > /tmp/v.vid' < "$3"; $K 'bash -s start ship' < $F/foxr.sh; ./ssh.sh -N -L 9345:127.0.0.1:9345 2>/dev/null & T=$!; trap "kill $T" EXIT; sleep 7
b=$($K cat /proc/sys/kernel/random/boot_id); p=$(pgrep -x win); n=0; mb() { footprint -p $1 2>/dev/null | grep -m1 -oE "Footprint: [0-9.]+ [KMG]B" | cut -d' ' -f2-; }
while [ $(date +%s) -lt $end ]; do n=$((n+1)); e=
    for m in video full; do node $F/fx.mjs "set('$m')" >/dev/null || e="$e page($m)"; sleep 12; [ $m = video ] && { q=$(node $F/fx.mjs "[v.error?1:0,v.currentTime>0?1:0]"); [ "$q" = "[0,1]" ] || e="$e video$q"; }; done
    ./clip.sh >/tmp/soak-c 2>&1 || e="$e clipboard($(grep WRONG /tmp/soak-c | head -2 | tr '\n' ';'))"; ./resize.sh >/tmp/soak-r 2>&1 || e="$e size($(grep wanted /tmp/soak-r | head -2 | tr '\n' ';'))"
    [ "$(pgrep -x win)" = "$p" ] || { echo "$(date +%T) round $n: PROGRAM GONE"; exit 1; }; [ "$($K cat /proc/sys/kernel/random/boot_id)" = "$b" ] || { echo "$(date +%T) round $n: LINUX GONE"; exit 1; }
    echo "$(date +%T) round $n: window $(mb $p), graphics $(for g in $(pgrep virgl_render); do mb $g; done | sort -rn | head -3 | tr '\n' ' '), Linux free $($K "free -m | awk '/Mem/{print \$7}'") MB, errors in log $(grep -cE "create_fence|panic" vm/win.log)${e:+ | WRONG:$e}"
done
