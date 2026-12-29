#!/bin/bash
# scroll-check.sh [BROWSER]: a page in Linux moves as far as the fingers on the Mac's trackpad: 600 points, in small and big steps (Firefox makes 495 of them, Chrome 600);
# it starts with them and stops with them (not so: the browser's own animation is on, see general.smoothScroll.mouseWheel and --disable-smooth-scrolling); and two fingers sideways go back and forward
cd "$(dirname "$0")" || exit 1; b=${1:-firefox}; pgrep -f '^./win vm/' >/dev/null || { echo "Linux is not running: ./run.sh first"; exit 1; }
./kde.sh 'cat > /tmp/scroll-check.py' <<'P'
import http.server, shutil, subprocess, sys, tempfile, threading
b = sys.argv[1]; prof = tempfile.mkdtemp(prefix='scroll-check-')
page = b"""<!doctype html><body style="margin:0;height:400000px" onclick="location='/2'"><script>
let n=0, points=0, begun, last, first=-1, end=0, y=0, l;
addEventListener('pageshow', () => fetch('/at' + location.pathname))
addEventListener('wheel', e => { if (!e.deltaY) return; if (!n++) begun = e.timeStamp; last = e.timeStamp; if (first < 0) points += Math.abs(e.deltaY) }, {passive: true})
let f = t => { if (scrollY != y) { y = scrollY; end = t; if (first < 0) first = t - begun } requestAnimationFrame(f) }; requestAnimationFrame(f)
setInterval(() => { let r = [y, points, first, end - (last || end)].map(Math.round).join('+'); if (r != l) fetch('/y?' + (l = r)) }, 100)</script>"""
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        s.send_response(200); s.send_header('content-type', 'text/html'); s.end_headers()
        if s.path.startswith('/y?'): open('/tmp/scroll-check.txt', 'w').write(s.path[3:].replace('+', ' '))
        elif s.path.startswith('/at/'): open('/tmp/scroll-check.at', 'w').write(s.path[3:])
        else: s.wfile.write(page)
    def log_message(s, *a): pass
srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H); threading.Thread(target=srv.serve_forever, daemon=True).start()
p = subprocess.Popen([b] + (['--no-remote', '--profile', prof] if 'firefox' in b else ['--no-first-run', '--password-store=basic', '--user-data-dir=' + prof]) + ['--kiosk', 'http://127.0.0.1:%d/' % srv.server_port], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try: p.wait(40)
except subprocess.TimeoutExpired: p.terminate()
shutil.rmtree(prof, ignore_errors=True)
P
./ssh.sh 'rm -f /tmp/scroll-check.txt /tmp/scroll-check.at'; ./kde.sh "python3 -I /tmp/scroll-check.py $b" >/dev/null 2>&1 & j=$!
for i in $(seq 30); do ./ssh.sh '[ -s /tmp/scroll-check.txt ]' && break; sleep 0.5; done; sleep 2; echo 'move 600 400' >vm/ctl; sleep 0.3
swipe() { echo "scroll 0 $1 1" >vm/ctl; for i in $(seq ${2:-39}); do sleep 0.01; echo "scroll 0 $1 2" >vm/ctl; done; echo 'scroll 0 0 4' >vm/ctl; }  # sideways, 800 points
swipe 10 5; sleep 1  # too short to go back; what comes next is a wheel all the same
for i in $(seq 20); do echo 'scroll -10' >vm/ctl; sleep 0.03; done; for i in 1 2 3 4; do echo 'scroll -100' >vm/ctl; sleep 0.05; done; sleep 1.5
read -r y points first late < <(./ssh.sh 'cat /tmp/scroll-check.txt; echo')
at() { for i in 1 2 3 4 5 6 7 8; do [ "$(./ssh.sh cat /tmp/scroll-check.at)" = "$1" ] && return; sleep 0.5; done; return 1; }
echo 'click 600 400' >vm/ctl; swiped="no second page"; if at /2; then sleep 1; swipe 20; swiped="not back"; if at /; then sleep 1; swipe -20; swiped="not forward"; at /2 && swiped=; fi; fi
./ssh.sh "pkill -f '[s]croll-check-'"; wait $j; bad=0
say() { if [ "$2" = 1 ]; then echo "$b: $1: ok"; else echo "$b: $1: WRONG"; bad=1; fi; }
say "600 points of trackpad move it by ${y:-no} pixels" $((${y:-0} >= 400 && ${y:-0} <= 750))
say "it starts after ${points:-?} pixels of them, ${first:-?} ms" $((${points:-99} <= 40 && ${first:-999} <= 60))
say "and stops ${late:-?} ms after them" $((${late:-999} <= 60))
say "two fingers sideways go back and forward${swiped:+ ($swiped)}" $([ -n "$swiped" ] || echo 1)
exit $bad
