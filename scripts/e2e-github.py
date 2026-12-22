# api.github.com for e2e-import.sh, inside the machine: knows one made-up token. argv[1]: folder with its key and certificate.
import json, ssl, sys
from http.server import BaseHTTPRequestHandler, HTTPServer


class Api(BaseHTTPRequestHandler):
    def do_GET(self):
        self.rfile.read(int(self.headers.get('Content-Length') or 0))
        known = (self.headers.get('Authorization') or '').endswith(' gho_madeup')
        body = {'login': 'e2e-user', 'data': {'viewer': {'login': 'e2e-user'}}} if known else {'message': 'Bad credentials'}
        self.send_response(200 if known else 401)
        self.send_header('Content-Type', 'application/json')
        self.send_header('X-Oauth-Scopes', 'repo, read:org, gist')
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())
    do_POST = do_GET


s = HTTPServer(('127.0.0.1', 443), Api)
tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
tls.load_cert_chain(sys.argv[1] + '/c', sys.argv[1] + '/k')
s.socket = tls.wrap_socket(s.socket, server_side=True)
s.serve_forever()
