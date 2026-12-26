"""Serves a folder on a free loopback port, plus some replies that a good server would not send.

Usage: python3 -I -u server.py FOLDER    (prints the port)
"""

import functools
import http.server
import sys
import time

BAD = {
    # path: (status, headers, body)
    "/short": (200, {"Content-Length": "1000"}, b"<p>only part of it</p>"),
    "/gzip": (200, {"Content-Encoding": "gzip"}, b"\x1f\x8b\x08\x00"),
    "/image": (200, {"Content-Type": "image/png"}, b"\x89PNG"),
    "/docx": (200, {"Content-Type": "application/vnd.openxmlformats-officedocument.wordprocessingml.document"}, b"PK"),
    "/untyped": (200, {}, b"PK\x03\x04\x00\x00"),
    "/chunked": (200, {"Transfer-Encoding": "chunked"}, b"3\r\nabc\r\n0\r\n\r\n"),
    "/to-https": (302, {"Location": "https://example.com/"}, b""),
    "/to-space": (302, {"Location": "/a b.html"}, b""),
}


class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, headers, body):
        self.send_response(status)
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.startswith("/to?"):
            self.redirect_to_query()
        elif self.path in BAD:
            self.reply(*BAD[self.path])
        elif self.path == "/held":
            # The whole body, then the connection stays open.
            self.reply(200, {"Content-Length": "12"}, b"<p>held</p>\n")
            self.wfile.flush()
            time.sleep(60)
        else:
            super().do_GET()

    def redirect_to_query(self):
        self.reply(302, {"Location": self.path.partition("?")[2]}, b"")


handler = functools.partial(Handler, directory=sys.argv[1])
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
server.daemon_threads = True
print(server.server_port, flush=True)
server.serve_forever()
