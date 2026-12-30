#!/bin/bash
# ssh.sh [COMMAND]: a shell in Linux. Nothing of the user's own ssh settings or keys: they might lend Linux the way to other places. Its host key is checked once vm/known_hosts exists
[ -e vm/key ] || cd "$(dirname "$0")"; H=(-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null); [ -s vm/known_hosts ] && H=(-o StrictHostKeyChecking=yes -o UserKnownHostsFile=vm/known_hosts)
exec ssh -q -F /dev/null -a -o IdentityAgent=none -o IdentitiesOnly=yes -i vm/key -p "$(cat vm/port 2>/dev/null || echo 2244)" "${H[@]}" -o ConnectTimeout=3 t@127.0.0.1 "$@"
