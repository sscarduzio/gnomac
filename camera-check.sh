#!/bin/bash
# camera-check.sh [firefox|chromium-browser]: a web page in Linux's browser films the made-up picture of run.sh (never the Mac's camera) for six seconds and reads the number in each
cd "$(dirname "$0")" || exit 1; bad=0; is() { [ "$2" = 0 ] && echo "$1: ok" || { echo "$1: WRONG"; bad=1; }; }
ps -Eww -o command= -p "$(pgrep -f '^./win vm/')" | grep -q 'GNOMAC_CAMERA=fake' || { echo "Linux is not running with the made-up picture (./run.sh does that): stopping, or this would film you"; exit 1; }
last() { grep -a '^camera: o' vm/win.log | tail -1; }; n=$(grep -ac '^camera: on' vm/win.log)
[ "$(last)" != "camera: on" ]; is "off while nothing films" $?
./kde.sh "cat > /tmp/camera-check.py; timeout 60 python3 /tmp/camera-check.py ${1:-firefox}" <<'P' & 
import http.server, json, shutil, subprocess, sys, tempfile, threading
page = b'''<title>camera-check</title><video id=v muted autoplay></video><script>
(async () => { const say = o => fetch('/', {method: 'POST', body: JSON.stringify(o)}); try {
  const s = await navigator.mediaDevices.getUserMedia({video: {width: 1280, height: 720, frameRate: 30}}), t = s.getVideoTracks()[0], seen = [];
  v.srcObject = s; await v.play(); const c = new OffscreenCanvas(1280, 160), g = c.getContext('2d', {willReadFrequently: true}); let begin = 0, colour;
  const one = now => { begin ||= now; g.drawImage(v, 0, 0); const d = g.getImageData(0, 0, 1280, 160).data, bit = (b, y) => d[4 * (y * 1280 + b * 80 + 40) + 1] > 90; let n = 0, ok = true;
    for (let b = 0; b < 16; b++) { n |= bit(b, 40) << b; ok &&= bit(b, 40) != bit(b, 120); } seen.push(ok ? n : -1);
    if (now - begin < 6000) return v.requestVideoFrameCallback(one);
    g.drawImage(v, 0, -400); colour = [...g.getImageData(600, 80, 1, 1).data]; const q = t.getSettings(); t.stop(); say({name: t.label, size: [q.width, q.height], seconds: (now - begin) / 1000, seen, colour}); };
  v.requestVideoFrameCallback(one); } catch (e) { say({error: String(e), devices: (await navigator.mediaDevices.enumerateDevices()).map(d => d.kind + ' ' + d.label)}); } })()</script>'''
done = threading.Event()
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self): self.send_response(200); self.send_header('Content-Type', 'text/html'); self.end_headers(); self.wfile.write(page)
    def do_POST(self): H.r = json.loads(self.rfile.read(int(self.headers['Content-Length']))); self.send_response(200); self.end_headers(); done.set()
s = http.server.ThreadingHTTPServer(('127.0.0.1', 8931), H); threading.Thread(target=s.serve_forever, daemon=True).start()
d = tempfile.mkdtemp(); fox = 'firefox' in sys.argv[1]; url = 'http://localhost:8931/'
if fox: open(d + '/user.js', 'w').write('user_pref("media.navigator.permission.disabled", true);user_pref("browser.aboutwelcome.enabled", false);user_pref("datareporting.policy.dataSubmissionEnabled", false);')
p = subprocess.Popen([sys.argv[1]] + (['--no-remote', '--profile', d, url] if fox else ['--user-data-dir=' + d, '--no-first-run', '--password-store=basic', '--use-fake-ui-for-media-stream', url]), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
ok = done.wait(50)
if ok and 'seen' in H.r:  # the page is still open for 5 s, its camera is not
    import time; time.sleep(5)
p.terminate(); p.wait(); shutil.rmtree(d, ignore_errors=True)
if not ok: sys.exit('the page gave no answer')
r = H.r
if 'error' in r: sys.exit(json.dumps(r))
n = r['seen']; step = [(b - a) % 65536 for a, b in zip(n, n[1:])]; red, green, blue = r['colour'][:3]
print('%s, %dx%d: %d pictures in %.1f s, %.1f a second; numbers %d to %d, %d unreadable, %d skipped, %d out of order; colour %d %d %d (want red)' % (r['name'], *r['size'], len(n), r['seconds'], (len(n) - 1) / r['seconds'], n[0], n[-1], n.count(-1), sum(x - 1 for x in step if 0 < x < 1000), sum(x == 0 or x > 1000 for x in step), red, green, blue))
sys.exit(not (r['size'] == [1280, 720] and (len(n) - 1) / r['seconds'] > 28 and -1 not in n and not any(x == 0 or x > 1000 for x in step) and red > 200 and green < 60 and blue < 60))
P
w=$!; for i in $(seq 40); do [ "$(last)" = "camera: on" ] && [ "$(grep -ac '^camera: on' vm/win.log)" -gt "$n" ] && break; sleep 1; done; sleep 2; echo "while it films: the Mac's side takes $(ps -o %cpu= -p "$(pgrep -f '^./win vm/')")% of a core"
for i in $(seq 20); do [ "$(last)" = "camera: off" ] && break; sleep 0.5; done; kill -0 $w 2>/dev/null; is "off when the page stops, before the browser is closed" $?
wait $w; is "pictures" $?; exit $bad
