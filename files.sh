#!/bin/bash
# Needs a machine started with SHARE. A Mac folder in Linux (start with SHARE=that folder): both sides see each other's files, names, sizes, owners; and how fast.
cd "$(dirname "$0")"; S=${1:?the shared folder}; case $S in /*) ;; *) echo "a full path, please"; exit 1;; esac; mkdir -p "$S"; rm -rf "$S/fs-check"; mkdir "$S/fs-check" && cd "$S/fs-check" || exit 1
printf 'from the Mac\n' > 'già caffè.txt'; printf '#!/bin/sh\necho runs\n' > run.sh; chmod 755 run.sh; ln -s run.sh link
K=$OLDPWD/ssh.sh
$K 'sudo mkdir -p /mnt/mac; mountpoint -q /mnt/mac || sudo mount -t virtiofs -o nosuid,nodev mac /mnt/mac
cat > /tmp/fs.sh <<"X"
cd /mnt/mac/fs-check || exit 1
echo "Linux reads: $(cat "già caffè.txt"), $(./link), owner $(stat -c %U run.sh) (I am $(whoami))"
echo from Linux > linux.txt && echo "Linux writes: owner $(stat -c %U linux.txt)"; mkdir d && mv linux.txt d/ && ln d/linux.txt hard; echo echo more >> run.sh; printf "#!/bin/sh\necho made in Linux, runs on the Mac\n" > lx.sh; chmod 755 lx.sh; [ -w run.sh ] || echo "cannot change a Mac file"
dd if=/dev/zero of=big bs=1M count=2000 conv=fsync 2>&1 | tail -1; echo 3 | sudo tee /proc/sys/vm/drop_caches >/dev/null; dd if=big of=/dev/null bs=1M 2>&1 | tail -1
time (mkdir many; for i in $(seq 2000); do echo $i > many/$i; done); time (cat many/* | md5sum; rm -r many)
X
bash /tmp/fs.sh 2>&1 | head -30'
echo "the Mac sees: $(cat d/linux.txt), $(ls | tr '\n' ' ')"; ls -l@ d/linux.txt lx.sh run.sh; ./lx.sh
