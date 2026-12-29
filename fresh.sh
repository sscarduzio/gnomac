#!/bin/bash
# fresh.sh FOLDER: needs a machine started with SHARE=FOLDER. A file the Mac saves by replacing it, as editors and git do, is never missing in Linux, and all changes show within a second or so
cd "$(dirname "$0")" || exit 1; S=${1:?the shared folder, as a full path}; case $S in /*) ;; *) echo "a full path, please"; exit 1;; esac
K=$PWD/ssh.sh; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }; mkdir "$S/fresh-check" && cd "$S/fresh-check" || exit 1; trap 'rm -rf "$S/fresh-check"' EXIT
$K 'sudo mkdir -p /mnt/mac; mountpoint -q /mnt/mac || sudo mount -t virtiofs -o nosuid,nodev mac /mnt/mac'
echo 0 > f; mkdir d; echo 0 > d/f; echo x > gone; echo x > mode; git init -q r; for i in 1 2 3 4 5; do echo "$i" > r/$i; done; git -C r add .; git -C r -c user.name=t -c user.email=t@t commit -qm 1
$K 'cd /mnt/mac/fresh-check; n=0 miss=0; e=$((SECONDS+6)); while [ $SECONDS -lt $e ]; do for x in f d/f; do n=$((n+1)); cat $x >/dev/null 2>&1 || miss=$((miss+1)); done; done; echo "$n $miss"' > seen & sleep 1
for i in $(seq 40); do echo "$i" > .new; mv .new f; mkdir e; echo "$i" > e/f; mv d old; mv e d; rm -r old; sleep 0.1; done; wait $!; read -r n miss < seen
# the folder itself is away for a moment between the two mv: that may be seen now and then, not for seconds
echo "  looked $n times, missing $miss"; [ "$n" -gt 500 ] && [ "$miss" -lt $((n / 100 + 1)) ]; is "a replaced file is there" $?
st() { $K 'cd /mnt/mac/fresh-check; git -c safe.directory="*" -C r status --porcelain'; }
o=0 u=0; for i in 1 2 3 4 5 6; do echo "new $i" > r/$i; git -C r add .; st | grep -qE '^(\?\?| ?D)' && u=$((u + 1)); sleep 1; [ "$(st)" = "$(git -C r status --porcelain)" ] || o=$((o + 1)); done
echo "  git missed files at once $u of 6 times, disagreed a second later $o of 6 times"; is "git misses no file" $u; is "git sees what the Mac's git sees" $o
$K 'cd /mnt/mac/fresh-check; cat f gone mode; ls -l' >/dev/null; echo last > .new; mv .new f; rm gone; chmod 600 mode; echo now > made; sleep 1.3
[ "$($K 'cd /mnt/mac/fresh-check; cat f made; [ -e gone ] || echo gone; stat -c %a mode' | tr '\n' ' ')" = "last now gone 600 " ]; is "changes show soon" $?; exit $bad
