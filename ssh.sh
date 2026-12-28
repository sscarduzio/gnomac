#!/bin/bash
[ -e vm/key ] || cd "$(dirname "$0")"; exec ssh -q -i vm/key -p 2244 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=3 t@127.0.0.1 "$@"
