# Chrome's DevTools protocol for the e2e scripts, on the Mac and in the machine. The WebSocket client is the T3 import's.
import json, os, re, subprocess, time, urllib.request
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '../guest/t3-import.py')).read()
code = {}
exec('import base64, os, socket, struct, json\n' + re.search(r'^class WS:.*?(?=^\S)', src, re.M | re.S).group(0), code)
WS = code['WS']


class Browser:
    """A running Chrome or Electron app with this debug port."""
    def __init__(self, port, args=None, env=None, wait=40):
        self.base = f'http://127.0.0.1:{port}'
        self.proc = subprocess.Popen([*args, f'--remote-debugging-port={port}'], env=env, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL, start_new_session=True) if args else None
        for _ in range(wait):
            try:
                self.get('/json/version')
                return
            except OSError:
                time.sleep(1)
        raise SystemExit('no answer on the debug port')

    def get(self, path, method='GET'):
        return json.load(urllib.request.urlopen(urllib.request.Request(self.base + path, method=method), timeout=5))

    def page(self, url):
        """A connection to a new page showing url, or to the open one that starts with it."""
        for _ in range(40):
            t = next((t for t in self.get('/json/list') if t['type'] == 'page' and t['url'].startswith(url)), None)
            if t or url.startswith(('about:', 'http', 'chrome:')):
                break
            time.sleep(1)  # an app's own page: it can't be made here, only awaited
        return WS((t or self.get('/json/new?' + url, 'PUT'))['webSocketDebuggerUrl'])

    def close(self):
        try:
            WS(self.get('/json/version')['webSocketDebuggerUrl']).call('Browser.close')
        except Exception:
            pass
        if self.proc:
            self.proc.wait(30)


def js(ws, code, tries=20):
    """The value of an async expression in the page; asked again while the page is still loading."""
    for n in range(tries):
        r = ws.call('Runtime.evaluate', expression=f'(async()=>({code}))()', awaitPromise=True, returnByValue=True)
        if 'exceptionDetails' not in r:
            return r['result'].get('value')
        time.sleep(1)
    raise SystemExit(f"{code[:60]}: {r['exceptionDetails'].get('exception', {}).get('description')}")
