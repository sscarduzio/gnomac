#!/bin/bash
# scroll-check.sh [BROWSER]: a page in Linux moves as far as the fingers on the Mac's trackpad: 600 points, in small and big steps (Firefox makes 495 of them, Chrome 600)
cd "$(dirname "$0")" || exit 1; b=${1:-firefox}; pgrep -f '^./win vm/' >/dev/null || { echo "Linux is not running: ./run.sh first"; exit 1; }
./kde.sh 'cat > /tmp/scroll-check.py' <<'P'
import http.server, shutil, subprocess, sys, tempfile, threading
b = sys.argv[1]; prof = tempfile.mkdtemp(prefix='scroll-check-')
page = b'<!doctype html><body style="margin:0;height:400000px"><script>let l=-1;setInterval(()=>{let y=Math.round(scrollY);if(y!=l)fetch("/y?"+(l=y))},100)</script>'
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        s.send_response(200); s.send_header('content-type', 'text/html'); s.end_headers()
        if s.path.startswith('/y?'): open('/tmp/scroll-check.txt', 'w').write(s.path[3:])
        else: s.wfile.write(page)
    def log_message(s, *a): pass
srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H); threading.Thread(target=srv.serve_forever, daemon=True).start()
p = subprocess.Popen([b] + (['--no-remote', '--profile', prof] if 'firefox' in b else ['--no-first-run', '--password-store=basic', '--user-data-dir=' + prof]) + ['--kiosk', 'http://127.0.0.1:%d/' % srv.server_port], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try: p.wait(25)
except subprocess.TimeoutExpired: p.terminate()
shutil.rmtree(prof, ignore_errors=True)
P
./ssh.sh 'rm -f /tmp/scroll-check.txt'; ./kde.sh "python3 -I /tmp/scroll-check.py $b" >/dev/null 2>&1 & j=$!
for i in $(seq 30); do ./ssh.sh '[ -s /tmp/scroll-check.txt ]' && break; sleep 0.5; done; sleep 2; echo 'move 600 400' >vm/ctl; sleep 0.3
for i in $(seq 20); do echo 'scroll -10' >vm/ctl; sleep 0.03; done; for i in 1 2 3 4; do echo 'scroll -100' >vm/ctl; sleep 0.05; done; sleep 1.5
y=$(./ssh.sh cat /tmp/scroll-check.txt); ./ssh.sh "pkill -f '[s]croll-check-'"; wait $j
[ "${y:-0}" -ge 400 ] && [ "$y" -le 750 ] && echo "600 points of trackpad in $b: ok ($y pixels)" || { echo "600 points of trackpad in $b: WRONG (${y:-no} pixels)"; exit 1; }
