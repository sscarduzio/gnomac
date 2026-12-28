#!/bin/bash
# stop.sh: shuts Linux down and waits
cd "$(dirname "$0")"; ./ssh.sh sudo poweroff; for i in $(seq 40); do pgrep -f "^./win vm/" >/dev/null || exit 0; sleep 0.5; done; echo "still running"; exit 1
