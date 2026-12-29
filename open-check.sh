#!/bin/bash
# open-check.sh FOLDER: needs a machine started with SHARE=FOLDER. The Mac replaces or deletes what a Linux program has open: the program keeps the old file (fstat, read), and by name everybody gets the new one, at once
cd "$(dirname "$0")" || exit 1; S=${1:?the shared folder, as a full path}; case $S in /*) ;; *) echo "a full path, please"; exit 1;; esac
./ssh.sh 'sudo mkdir -p /mnt/mac; mountpoint -q /mnt/mac || sudo mount -t virtiofs -o nosuid,nodev mac /mnt/mac' || exit 1
mkdir "$S/open-check" || exit 1; trap 'rm -rf "$S/open-check"' EXIT
python3 -I - "$PWD/ssh.sh" "$S/open-check" <<'P'
import os, shlex, shutil, subprocess, sys, time
os.chdir(sys.argv[2]); bad = 0
# one Linux program for the whole check: evaluates a line, answers with the value or the name of the error
far = subprocess.Popen([sys.argv[1], 'cd /mnt/mac/open-check && python3 -Iuc ' + shlex.quote('''
import errno, os, sys
def name(p, flags=os.O_RDONLY):
    fd = os.open(p, flags)
    try: return os.read(fd, 99)
    finally: os.close(fd)
for l in sys.stdin:
    try: print(repr(eval(l)))
    except OSError as e: print(errno.errorcode[e.errno])''')], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
def ask(q): far.stdin.write(q + '\n'); return far.stdout.readline().strip()
def want(what, q, v):
    global bad; got = ask(q); ok = got == repr(v) or got == v; bad += not ok; print('%s: %s' % (what, 'ok' if ok else 'WRONG, %s instead of %s' % (got or 'nothing', v)))
def write(p, s): open(p, 'w').write(s)
def replace(p, s): write('.new', s); os.rename('.new', p)
for how in 'O_RDONLY', 'O_RDWR':
    R, D = 'replaced-' + how, 'deleted-' + how; write(R, 'old'); write(D, 'old')
    ask('globals().update(r=os.open("%s", os.%s), d=os.open("%s", os.%s))' % (R, how, D, how)); want('open with ' + how, '[os.fstat(r).st_size, os.fstat(d).st_size, name("%s"), name("%s")]' % (R, D), [3, 3, b'old', b'old'])
    replace(R, 'newer'); os.remove(D)
    want('  replaced, opened again by name at once', 'name("%s")' % R, b'newer'); want('  deleted, opened again by name at once', 'name("%s")' % D, 'ENOENT')
    time.sleep(1.3)  # Linux may answer from its own memory for 0.9 s
    for f, p in ('r', 'replaced'), ('d', 'deleted'):
        want('  %s, fstat of the open file' % p, 'os.fstat(%s).st_size' % f, 3); want('  %s, read from the open file' % p, 'os.pread(%s, 99, 0)' % f, b'old')
    want('  replaced, size by name', 'os.stat("%s").st_size' % R, 5); want('  deleted, size by name', 'os.stat("%s").st_size' % D, 'ENOENT'); ask('[os.close(r), os.close(d)]')
write('mode', 'old'); ask('globals().update(m=os.open("mode", 0))'); replace('mode', 'newer'); want('replaced, chmod by name', 'os.chmod("mode", 0o600)', None)
ok = os.stat('mode').st_mode & 0o777 == 0o600; bad += not ok; print('  the Mac sees it on the new file: ' + ('ok' if ok else 'WRONG'))
os.mkdir('dir'); write('dir/f', 'old'); want('a folder held open', '[globals().update(h=os.open("dir", os.O_DIRECTORY)), os.listdir(h), name("dir/f")]', [None, ['f'], b'old'])
shutil.rmtree('dir'); os.mkdir('dir'); write('dir/f', 'newer'); write('dir/g', 'more')
want('  replaced, a file in it by name at once', 'name("dir/f")', b'newer'); want('  replaced, a new file in it', 'name("dir/g")', b'more'); time.sleep(1.3)
want('  replaced, fstat of the open folder', '__import__("stat").S_ISDIR(os.fstat(h).st_mode)', True); want('  replaced, its list by name', 'sorted(os.listdir("dir"))', ['f', 'g'])
far.stdin.close(); far.wait(); sys.exit(bad > 0)
P
