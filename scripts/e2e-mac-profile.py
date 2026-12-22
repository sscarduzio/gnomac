#!/usr/bin/python3
# Made-up Mac data for e2e-import.sh, in the home folder argv[1] (never a real one): a Chrome profile written by the
# Mac's own Chrome (hidden, its key "mock_password" instead of the Keychain's), with the T3 web app's saved settings; ~/.ssh; gh's settings.
import atexit, hashlib, os, shutil, sqlite3, ssl, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import Browser, js
home = os.path.abspath(sys.argv[1])
assert 'e2e' in home, 'a folder of the tests only'
data = os.path.join(home, 'Library/Application Support/Google/Chrome')
os.makedirs(data)
# Every address leads to this empty page: nothing is asked of the internet
class Site(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.send_header('Content-Type', 'text/html'); self.end_headers()
        self.wfile.write(b'<title>Gnomac e2e visited</title>')
    def log_message(self, *a): pass
pem = os.path.join(home, 'site.pem')
subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', pem, '-out', pem + '.crt', '-days', '2', '-subj', '/CN=e2e'], check=True, capture_output=True)
tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); tls.load_cert_chain(pem + '.crt', pem)
site = ThreadingHTTPServer(('127.0.0.1', 0), Site); site.socket = tls.wrap_socket(site.socket, server_side=True)
threading.Thread(target=site.serve_forever, daemon=True).start()
b = Browser(10000 + os.getpid() % 40000, ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '--headless=new', '--use-mock-keychain',
                   '--no-first-run', '--no-default-browser-check', '--disable-sync', '--disable-background-networking', '--ignore-certificate-errors',
                   f'--host-resolver-rules=MAP * 127.0.0.1:{site.server_port}', f'--user-data-dir={data}', 'about:blank'])
atexit.register(lambda: b.proc.poll() is None and b.proc.kill())
p = b.page('about:blank')
p.call('Page.enable'); p.call('Page.navigate', url='https://visited.e2e.example/'); time.sleep(3)
year = time.time() + 300 * 86400
# (site, name, value); the last one is a Google sign-in, which must not leave the Mac
COOKIES = ('.e2e.example', 'session', 'made-up-cookie'), ('.e2e.example', 'other', 'ünïcode'), ('.google.com', 'SID', 'google-on-the-mac')
for d, n, v in COOKIES:
    p.call('Network.setCookie', name=n, value=v, domain=d, path='/', secure=True, httpOnly=True, expires=year)
p.call('Page.navigate', url='chrome://bookmarks/')
js(p, "chrome.bookmarks.create({parentId: '1', title: 'Gnomac e2e bookmark', url: 'https://bookmark.e2e.example/'})")
p.call('Page.navigate', url='chrome://password-manager/passwords')
for u in 'own', 'both':
    js(p, f"chrome.passwordsPrivate.addPassword({{url: 'https://{u}.e2e.example/', username: 'me', password: 'pw-{u}', note: '', useAccountStore: false}}).then(() => 1)")
p.call('Page.navigate', url='https://app.t3.codes/'); time.sleep(2)
js(p, r"""[['t3code:client-settings:v1', '{"labsWarningAccepted":true,"voiceMicrophone":"mac-only"}'], ['t3code:theme', 'dark'],
          ['t3code:prompt-stash:v2', '["ünïcode \u{1F9D9}"]'], ['t3code:cloud-auth', 'never leaves']].forEach(([k, v]) => localStorage.setItem(k, v))""")
time.sleep(6)  # Chrome writes its storage a few seconds later
b.close()
# In a folder of its own Chrome writes secrets of another kind ("v11", its key bound to the app): put them as in its usual one
prof = os.path.join(data, 'Default')
aes = lambda text, key, *a: subprocess.run(['openssl', 'enc', '-aes-128-cbc', '-K', key.hex(), '-iv', '20' * 16, *a], input=text, capture_output=True, check=True).stdout
key = hashlib.pbkdf2_hmac('sha1', b'mock_password', b'saltysalt', 1003, 16)
c = sqlite3.connect(os.path.join(prof, 'Cookies'))
for d, n, v in COOKIES:  # Chrome puts the site's hash before the value
    assert c.execute('UPDATE cookies SET encrypted_value=? WHERE name=?', (b'v10' + aes(hashlib.sha256(d.encode()).digest() + v.encode(), key), n)).rowcount == 1
c.commit(); c.close()
c = sqlite3.connect(os.path.join(prof, 'Login Data'))
for u in 'own', 'both':
    assert c.execute('UPDATE logins SET password_value=? WHERE origin_url LIKE ?', (b'v10' + aes(b'pw-' + u.encode(), key), f'%{u}.%')).rowcount == 1
c.commit(); c.close()
# Passwords saved to a Google Account: the same database under another name. One new login, one that is in both.
shutil.copy(os.path.join(prof, 'Login Data'), os.path.join(prof, 'Login Data For Account'))
c = sqlite3.connect(os.path.join(prof, 'Login Data For Account'))
c.execute("UPDATE logins SET origin_url=replace(origin_url,'own.','account.'), signon_realm=replace(signon_realm,'own.','account.')")
c.commit(); c.close()
# and its bookmarks, the same way
with open(os.path.join(prof, 'Bookmarks')) as f:
    marks = f.read()
with open(os.path.join(prof, 'AccountBookmarks'), 'w') as f:
    f.write(marks.replace('bookmark.e2e', 'account-bookmark.e2e'))
# ~/.ssh as a Mac has it: a key without a passphrase, and Apple's own word in the config
ssh = os.path.join(home, '.ssh'); os.makedirs(ssh, mode=0o700)
subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', 'e2e', '-f', os.path.join(ssh, 'id_e2e')], check=True)
with open(os.path.join(ssh, 'config'), 'w') as f:
    f.write('Host e2e-host\n  HostName 127.0.0.1\n  User e2e-user\n  UseKeychain yes\n  AddKeysToAgent yes\n  IdentityFile ~/.ssh/id_e2e\n')
os.makedirs(os.path.join(home, '.config/gh'))
with open(os.path.join(home, '.config/gh/config.yml'), 'w') as f:
    f.write('version: "1"\ngit_protocol: ssh\naliases:\n    e2e: pr list\n')
# For the machine, which has no openssl: Linux Chrome's own Google cookie, and a certificate for the stand-in GitHub
with open(os.path.join(home, 'linux-cookie'), 'wb') as f:
    f.write(b'v10' + aes(hashlib.sha256(b'.google.com').digest() + b'google-in-linux', hashlib.pbkdf2_hmac('sha1', b'peanuts', b'saltysalt', 1, 16)))
subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', os.path.join(home, 'k'), '-out', os.path.join(home, 'c'), '-days', '2',
                '-subj', '/CN=e2e-github', '-addext', 'subjectAltName=DNS:api.github.com'], check=True, capture_output=True)
os.symlink(os.path.expanduser('~/.orbstack'), os.path.join(home, '.orbstack'))
for t in 'Login Data', 'Login Data For Account':
    c = sqlite3.connect(os.path.join(prof, t)); print(t, c.execute('SELECT signon_realm, username_value, length(password_value) FROM logins').fetchall()); c.close()
