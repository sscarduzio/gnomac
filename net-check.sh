#!/bin/bash
# net-check.sh: what Linux can and cannot reach on the Mac. Needs a running machine; touches only a file it makes itself
cd "$(dirname "$0")" || exit 1; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }; T=$(cd "$(mktemp -d)" && pwd -P); trap 'rm -rf "$T"' EXIT; echo mine > "$T/f"
ask() { ./ssh.sh "curl -s -m 4 -d '$1' http://192.168.127.1/services/forwarder/expose" >/dev/null; }
./ssh.sh true; is "Linux answers" $?; ask "{\"protocol\":\"unix\",\"local\":\"$T/f\",\"remote\":\"tcp://192.168.127.2:22\"}"; ask '{"local":"0.0.0.0:18099","remote":"192.168.127.2:22"}'
[ "$(cat "$T/f" 2>/dev/null)" = mine ]; is "Linux cannot replace a Mac file through gvproxy" $?; ! nc -z 127.0.0.1 18099 2>/dev/null; is "Linux cannot open a port on the Mac by itself" $?; exit $bad
