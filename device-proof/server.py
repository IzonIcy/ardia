import http.server, ssl, sys
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        page = self.path == "/page"; body = b"<title>trusted</title>ok" if page else b'{"user":{"permissionId":"1234567890"}}'
        self.send_response(200); self.send_header("Content-Type", "text/html" if page else "application/json"); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain(sys.argv[1]); s = http.server.ThreadingHTTPServer(("0.0.0.0", 8443), H); s.socket = c.wrap_socket(s.socket, server_side=True, do_handshake_on_connect=False); s.serve_forever()
