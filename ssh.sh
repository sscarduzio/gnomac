#!/bin/bash
exec ssh -q -i "$(dirname "$0")/vm/key" -p 2244 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=3 t@127.0.0.1 "$@"
