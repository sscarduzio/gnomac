#!/usr/bin/python3
# Run in the machine by `Import SSH`: links each entry of the Mac's ~/.ssh (argv[1] = Mac home) into ~/.ssh.
# Prints the number linked.
import os, sys, time
mac = os.path.join(sys.argv[1], ".ssh"); lin = os.path.expanduser("~/.ssh")
os.makedirs(lin, mode=0o700, exist_ok=True)
skip = {"authorized_keys", "agent", "environment", "rc"}
n = 0
for name in sorted(os.listdir(mac)):
    src, dst = os.path.join(mac, name), os.path.join(lin, name)
    if name in skip or ".bak" in name or name.startswith(".") or not (os.path.isfile(src) or os.path.isdir(src)):
        continue
    if os.path.islink(dst):
        os.remove(dst)
    elif os.path.exists(dst):  # a Linux-only file: kept, never over an earlier backup
        bak = dst + ".before-import"
        os.replace(dst, bak if not os.path.exists(bak) else bak + "." + str(int(time.time())))
    os.symlink(src, dst); n += 1
print(n)
