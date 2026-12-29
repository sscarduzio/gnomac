#!/bin/bash
# net-check.sh: servers in Linux open on the Mac's localhost by themselves, whole, only there, and vanish; the Mac's own open in Linux; Linux can do nothing else to the Mac through gvproxy
# Needs a running machine; touches only files it makes itself
cd "$(dirname "$0")" || exit 1; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }; T=$(cd "$(mktemp -d)" && pwd -P); trap 'rm -rf "$T"; kill $m $m6 2>/dev/null' EXIT
get() { curl -s -m 9 -o "$T/f" "http://$1/f" && [ "$(shasum -a 256 < "$T/f")" = "$sum" ]; }
sum=$(./ssh.sh 'mkdir -p /tmp/nc; cd /tmp/nc; head -c 100000000 /dev/urandom > f; sha256sum < f'); [ -n "$sum" ]; is "Linux answers" $?
P=5173; for a in 127.0.0.1 ::1 0.0.0.0 ::; do
    ./ssh.sh "cd /tmp/nc; nohup python3 -m http.server -b $a $P >/dev/null 2>&1 & echo \$! > pid"; for i in $(seq 50); do nc -z localhost $P 2>/dev/null && break; sleep 0.1; done
    get "127.0.0.1:$P" && get "[::1]:$P"; is "server on $a, 100 MB whole, over IPv4 and IPv6" $?
    ! netstat -anp tcp | grep -E "[.]$P .*LISTEN" | grep -qvE "(127\.0\.0\.1|::1)\.$P "; is "  only on the Mac's localhost" $?
    ./ssh.sh 'kill $(cat /tmp/nc/pid)'; sleep 1; ! nc -z localhost $P 2>/dev/null; is "  gone when it stops" $?; P=$((P + 1))
done
echo mine > "$T/f"; python3 -m http.server -d "$T" -b 127.0.0.1 $P >/dev/null 2>&1 & m=$!; python3 -m http.server -d "$T" -b ::1 $((P + 1)) >/dev/null 2>&1 & m6=$!; sleep 1
./ssh.sh "cd /tmp/nc; timeout 4 python3 -m http.server $P >/dev/null 2>&1 &"; sleep 1.5; [ "$(curl -s -m 5 127.0.0.1:$P/f)" = mine ] && grep -q "$P: taken on the Mac" vm/ports.log; is "a port taken on the Mac stays the Mac's" $?
for p in $P $((P + 1)); do [ "$(./ssh.sh "curl -s -m 5 http://host.docker.internal:$p/f")" = mine ]; is "the Mac's localhost is host.docker.internal in Linux, port $p" $?; done
! grep -q "5603:" vm/ports.log; is "the clipboard's port is left out" $?; ./ssh.sh 'rm -r /tmp/nc'
ask() { ./ssh.sh "curl -s -m 4 -d '$1' http://192.168.127.1/services/forwarder/expose" >/dev/null; }
ask "{\"protocol\":\"unix\",\"local\":\"$T/f\",\"remote\":\"tcp://192.168.127.2:22\"}"; ask '{"local":"0.0.0.0:18099","remote":"192.168.127.2:22"}'
[ "$(cat "$T/f" 2>/dev/null)" = mine ]; is "Linux cannot replace a Mac file through gvproxy" $?; ! nc -z 127.0.0.1 18099 2>/dev/null; is "Linux cannot open a port on the Mac by itself" $?; exit $bad
