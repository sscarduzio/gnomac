#!/usr/bin/python3
# The machine's part of e2e-camera.sh: Chrome, in the desktop, on a page that opens the camera and the microphone and says twice a second what it gets.
#   e2e-camera.py SECONDS     a line for each: camera=NAME|none picture=red|dark|none sound=HERTZ|speaker-stands-still
# (Chrome hears here only while Linux's speaker plays, and with the lid closed the Mac's seems to stop: that says nothing about the microphone)
import http.server, json, os, shutil, subprocess, sys, tempfile, threading, time

PAGE = b'''<!doctype html><title>camera test</title><video id=v autoplay muted></video><script>
const x = new OffscreenCanvas(16, 9).getContext('2d', {willReadFrequently: true}), open = what => navigator.mediaDevices.getUserMedia(what).catch(e => null);
(async () => {
  const cam = await open({video: true}), mic = await open({audio: {echoCancellation: false, noiseSuppression: false, autoGainControl: false}});
  let c, fft, rate, then = 0; if (cam) v.srcObject = cam
  if (mic) { c = new AudioContext(); await c.resume(); fft = c.createAnalyser(); fft.fftSize = 8192; fft.smoothingTimeConstant = 0; c.createMediaStreamSource(mic).connect(fft); rate = c.sampleRate }
  setInterval(async () => {
    const t = cam && cam.getVideoTracks()[0], on = t && t.readyState == 'live', m = {camera: on ? t.label : 'none', picture: 'none', sound: 0}
    if (on && v.videoWidth) { x.drawImage(v, 0, -9, 16, 18); const p = x.getImageData(8, 4, 1, 1).data; m.picture = p[0] > 200 && p[1] < 60 && p[2] < 60 ? 'red' : 'dark' }
    if (fft) { const f = new Float32Array(fft.frequencyBinCount); fft.getFloatFrequencyData(f); const k = f.indexOf(Math.max(...f)); if (f[k] > -60) m.sound = Math.round(k * rate / 8192); if (c.currentTime == then) m.sound = 'speaker-stands-still'; then = c.currentTime }
    fetch('/', {method: 'POST', body: JSON.stringify(m)})
  }, 500)
})()</script>'''


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.send_header('Content-Type', 'text/html'); self.end_headers()
        self.wfile.write(PAGE)

    def do_POST(self):
        print('camera={camera} picture={picture} sound={sound}'.format(**json.loads(self.rfile.read(int(self.headers['Content-Length'])))), flush=True)
        self.send_response(200); self.end_headers()

    def log_message(self, *a):
        pass


site = http.server.ThreadingHTTPServer(('127.0.0.1', 8766), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
profile = tempfile.mkdtemp()
# the site's own question is answered (fake UI: the question, not the devices)
chrome = subprocess.Popen(['google-chrome-stable', f'--user-data-dir={profile}', '--no-first-run', '--password-store=basic', '--use-fake-ui-for-media-stream',
                           '--autoplay-policy=no-user-gesture-required', 'http://localhost:8766/'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(float(sys.argv[1]))
chrome.terminate(); chrome.wait()
shutil.rmtree(profile, ignore_errors=True)
