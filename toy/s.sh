#!/bin/bash
exec ssh -q -i /private/tmp/claude-501/s/658069049275/scratchpad/krun/key -p 2244 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=3 t@127.0.0.1 "$@"
