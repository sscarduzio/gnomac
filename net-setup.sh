#!/bin/bash
# net-setup.sh (once): Linux's side of the network
cd "$(dirname "$0")"; ./ssh.sh 'cat > /tmp/net.sh; sudo bash /tmp/net.sh; sync' < net.sh
