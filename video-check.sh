#!/bin/bash
# video-check.sh [BROWSER...]: Firefox and Chrome in Linux each play five seconds of a made-up 1080p60 clip, VP9 and H.264: decoded by the Mac's chip, shown, colours right, nothing lost?
cd "$(dirname "$0")" || exit 1; bad=0
pgrep -f '^./win vm/' >/dev/null || { echo "Linux is not running: ./run.sh first"; exit 1; }
./kde.sh 'cat > /tmp/video-check.py' <<'P'
import http.server, json, os, re, shutil, subprocess, sys, tempfile, threading
b, c = sys.argv[1:]; fox = 'firefox' in b; film = '/tmp/video-check.' + {'VP9': 'webm', 'H.264': 'mp4'}[c]; want = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (128, 128, 128), (224, 160, 128)]
if not os.path.exists(film):  # five boxes to read, over a picture that moves
    boxes = ''.join(',drawbox=x=%d:y=160:w=160:h=160:t=fill:color=0x%02x%02x%02x' % (i * 160, *w) for i, w in enumerate(want))
    codec = ['-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', '-row-mt', '1'] if c == 'VP9' else ['-c:v', 'libx264' if 'libx264' in subprocess.run(['ffmpeg', '-v', 'quiet', '-encoders'], capture_output=True, text=True).stdout else 'libopenh264', '-profile:v', 'high']  # Arch has no libopenh264
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=s=1920x1080:r=60', '-t', '6', '-vf', 'format=gbrp' + boxes + ',scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709', *codec, '-b:v', '8M', '-g', '120', '-f', film[-4:].strip('.'), film + '.new'], check=True, stderr=subprocess.DEVNULL)
    os.rename(film + '.new', film)
page = b'''<title>video-check</title><body style="margin:0;background:#000"><video id=v muted style="width:100vw"></video><script>
const say = o => fetch('/', {method: 'POST', body: JSON.stringify(o)}); v.onerror = () => say({error: v.error.message});
setTimeout(() => say({error: `stuck at ${v.currentTime} s, ready ${v.readyState}, ${v.getVideoPlaybackQuality().totalVideoFrames} pictures`}), 14000);
let start; v.ontimeupdate = () => { if (v.currentTime > 1) start ||= v.getVideoPlaybackQuality(); }; // a browser that has just started drops a few
v.onended = () => { const q = v.getVideoPlaybackQuality(), g = new OffscreenCanvas(800, 160).getContext('2d'); g.drawImage(v, 0, 160, 800, 160, 0, 0, 800, 160);
  say({total: q.totalVideoFrames, dropped: q.droppedVideoFrames - start.droppedVideoFrames, colours: [0, 1, 2, 3, 4].map(i => [...g.getImageData(i * 160 + 80, 80, 1, 1).data].slice(0, 3))}); };
v.src = '/film'; v.play(); </script>'''
r = {}; done = threading.Event()
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        d, t = (open(film, 'rb').read(), 'video/' + film[-4:].strip('.')) if self.path == '/film' else (page, 'text/html')
        self.send_response(200); self.send_header('Content-Type', t); self.send_header('Content-Length', str(len(d))); self.end_headers()
        try: self.wfile.write(d)
        except OSError: pass
    def do_POST(self): r.update(json.loads(self.rfile.read(int(self.headers['Content-Length'])))); self.send_response(200); self.end_headers(); done.set()
s = http.server.ThreadingHTTPServer(('127.0.0.1', 8932), H); threading.Thread(target=s.serve_forever, daemon=True).start()
d = tempfile.mkdtemp(); logs = '/tmp/video-check-%s-%s.log' % (b, c); url = 'http://localhost:8932/'
if fox: open(d + '/user.js', 'w').write('user_pref("browser.aboutwelcome.enabled", false);user_pref("datareporting.policy.dataSubmissionEnabled", false);')
with open(logs, 'w') as log: p = subprocess.Popen([b] + (['--no-remote', '--profile', d, '--kiosk', url] if fox else ['--user-data-dir=' + d, '--no-first-run', '--password-store=basic', '--start-fullscreen', '--enable-logging=stderr', '--vmodule=*vaapi_video_decoder*=2', url]),
    stdout=log, stderr=log, env=dict(os.environ, MOZ_LOG='FFmpegVideo:4'))
done.wait(20); t = open(logs, errors='replace').read(); p.terminate(); p.wait(); shutil.rmtree(d, ignore_errors=True)
off = max((abs(x - y) for g, w in zip(r.get('colours', []), want) for x, y in zip(g, w)), default=255)
chip = 'IsHardwareAccelerated=true' in t and 'IsHardwareAccelerated=false' not in t if fox else 'ApplyResolutionChange' in t and 'DecoderStatus' not in t and 'GPU process exited' not in t
wrong = [w for w, x in (('not decoded by the chip', not chip), (r.get('error', 'the page gave no answer'), 'total' not in r), ('colours off by %d of 255: %s' % (off, r.get('colours')), 'total' in r and off > 25),
    ('%s of %s pictures dropped' % (r.get('dropped'), r.get('total')), r.get('dropped', 0) > 15 or r.get('total', 360) < 340)) if x]
print('; '.join(wrong) + '; its log in Linux: ' + logs if wrong else '%d pictures, %d dropped after the first second, colours off by at most %d of 255' % (r['total'], r['dropped'], off)); sys.exit(bool(wrong))
P
[ $# -gt 0 ] || set -- firefox google-chrome
for b; do
    ./ssh.sh "command -v $b" >/dev/null || { echo "$b: not installed, left out"; continue; }
    for c in VP9 H.264; do
        n=$(wc -l < vm/win.log); s=$(./kde.sh "timeout 45 python3 /tmp/video-check.py $b $c" </dev/null 2>&1) && r=ok || r=WRONG
        l=$(tail -n +$((n + 1)) vm/win.log | grep -m1 -E 'resulted in CS error|vn_dispatch_command failed') && r=WRONG s="$s; graphics context lost: $l"
        [ $r = ok ] || bad=1; echo "$c in $b: $r ($s)"
    done
done; exit $bad
