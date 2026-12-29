# How far a page (firefox, google-chrome-stable) or a GTK list (gtk) in Linux has scrolled, in pixels, into /tmp/e2e-scroll.txt, and which page is shown into /tmp/e2e-scroll.at (a click goes to /2); until it is killed, 50 s at most
import http.server, shutil, subprocess, sys, tempfile, threading
what = sys.argv[1]
def at(y): open('/tmp/e2e-scroll.txt', 'w').write(str(y))
if what == 'gtk':
    import gi; gi.require_version('Gtk', '4.0')
    from gi.repository import GLib, Gtk
    def start(app):
        w = Gtk.ApplicationWindow(application=app, fullscreened=True); s = Gtk.ScrolledWindow(); w.set_child(s)
        s.set_child(Gtk.Box(height_request=20000)); s.get_vadjustment().connect('value-changed', lambda a: at(round(a.get_value()))); w.present(); GLib.timeout_add_seconds(2, lambda: at(0))
    app = Gtk.Application(application_id='dev.gnomac.scroll'); app.connect('activate', start); GLib.timeout_add_seconds(40, app.quit); app.run(None); sys.exit()
page = b'<!doctype html><body style="margin:0;height:400000px" onclick="location=\'/2\'"><script>addEventListener("pageshow",()=>fetch("/at"+location.pathname));let l=-1;setInterval(()=>{let y=Math.round(scrollY);if(y!=l)fetch("/y?"+(l=y))},100)</script>'
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        s.send_response(200); s.send_header('content-type', 'text/html'); s.end_headers()
        if s.path.startswith('/y?'): at(s.path[3:])
        elif s.path.startswith('/at/'): open('/tmp/e2e-scroll.at', 'w').write(s.path[3:])
        else: s.wfile.write(page)
    def log_message(s, *a): pass
srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H); threading.Thread(target=srv.serve_forever, daemon=True).start()
prof = tempfile.mkdtemp(prefix='e2e-scroll-')
p = subprocess.Popen([what] + (['--no-remote', '--profile', prof] if 'firefox' in what else ['--no-first-run', '--password-store=basic', '--user-data-dir=' + prof]) + ['--kiosk', 'http://127.0.0.1:%d/' % srv.server_port], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try: p.wait(50)
except subprocess.TimeoutExpired: p.terminate()
shutil.rmtree(prof, ignore_errors=True)
