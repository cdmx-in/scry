"""Serves a folder, plus some replies that a good server would not send.

Usage: python3 -I -u server.py ADDRESS PORT FOLDER [CERTIFICATE...]

Plain HTTP on the first port, TLS on one more port per CERTIFICATE (a path without the .pem and .key
endings), and last a port that takes a connection and never says anything. PORT 0 picks free ports,
otherwise they count up from PORT. Prints the ports on one line, in that order.
"""

import functools
import http.server
import socket
import ssl
import sys
import threading
import time


def chunks(*parts, end=b"0\r\n\r\n"):
    return b"".join(b"%x\r\n%s\r\n" % (len(part), part) for part in parts) + end


CHUNKED = {"Transfer-Encoding": "chunked"}

BAD = {
    # path: (status, headers, body)
    "/short": (200, {"Content-Length": "1000"}, b"<p>only part of it</p>"),
    "/gzip": (200, {"Content-Encoding": "gzip"}, b"\x1f\x8b\x08\x00"),
    "/image": (200, {"Content-Type": "image/png"}, b"\x89PNG"),
    "/docx": (200, {"Content-Type": "application/vnd.openxmlformats-officedocument.wordprocessingml.document"}, b"PK"),
    "/untyped": (200, {}, b"PK\x03\x04\x00\x00"),
    # Two types, of which the last one counts.
    "/two-types": (200, {"Content-Type": "application/octet-stream", "content-type": "text/plain"}, b"all is well\n"),
    "/to-part": (302, {"Location": "/parts.html#third"}, b""),
    "/to-space": (302, {"Location": "/a b.html"}, b""),
    "/to-ftp": (302, {"Location": "ftp://example.com/"}, b""),
    "/no-length": (200, {}, b"<p>ends when the connection does</p>"),
    "/chunked": (200, CHUNKED, chunks(b"<p>in chun", b"ks, put back ", b"together</p>")),
    # Upper case, extensions, a trailer, and a Content-Length that is wrong.
    "/chunked-ext": (200, {"Transfer-Encoding": "Chunked", "Content-Length": "3"},
                     b'1A;name=value;flag\r\n<p>chunks with extensions \r\n0008 ; x="y"\r\nand more\r\n'
                     b"0;last\r\nX-Trailer: t\r\n\r\n"),
    "/chunked-cut": (200, CHUNKED, b"40\r\n<p>only the first half"),
    "/chunked-unfinished": (200, CHUNKED, chunks(b"<p>no last chunk</p>", end=b"")),
    "/chunked-broken": (200, CHUNKED, b"3\r\nabc\r\nzz\r\ndef\r\n0\r\n\r\n"),
    "/chunked-huge": (200, CHUNKED, b"ffffffffffffffff\r\n<p>a size too large</p>"),
    "/coded": (200, {"Transfer-Encoding": "gzip"}, b"\x1f\x8b\x08\x00"),
    "/coded-chunked": (200, {"Transfer-Encoding": "gzip, chunked"}, chunks(b"\x1f\x8b")),
    "/identity": (200, {"Transfer-Encoding": "identity"}, b"<p>as it is</p>"),
}


class Handler(http.server.SimpleHTTPRequestHandler):
    # The queries of the scripts "seen.js" that were asked for, until "/asked.js" tells them.
    asked = []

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
            self.reply(302, {"Location": self.path.partition("?")[2]}, b"")
        elif self.path.startswith("/typed?"):
            self.reply(200, {"Content-Type": self.path.partition("?")[2]}, b"a <b>{#1}</b> {2}\n")
        elif "/seen.js?" in self.path:
            Handler.asked.append(self.path.partition("?")[2])
            self.reply(200, {"Content-Type": "text/javascript"}, b"")
        elif self.path == "/asked.js":
            told = " ".join(sorted(Handler.asked)).encode()
            Handler.asked.clear()
            self.reply(200, {"Content-Type": "text/javascript"},
                       b"document.body.insertAdjacentHTML('beforeend', '<p>asked: %s.</p>')" % told)
        elif self.path in BAD:
            self.reply(*BAD[self.path])
        elif self.path == "/host":
            self.reply(200, {}, b"<p>Host: %s</p>" % self.headers["Host"].encode())
        elif self.path == "/held":
            # The whole body, then the connection stays open.
            self.reply(200, {"Content-Length": "12"}, b"<p>held</p>\n")
            time.sleep(60)
        elif self.path == "/chunked-held":
            self.reply(200, CHUNKED, chunks(b"<p>held</p>"))
            time.sleep(60)
        elif self.path == "/chunked-pause":
            # A chunk that holds what looks like the last one, and arrives in two pieces.
            whole = chunks(b"<p>before\r\n0\r\n\r\nafter</p>")
            middle = whole.index(b"after")
            self.reply(200, CHUNKED, whole[:middle])
            time.sleep(0.5)
            self.wfile.write(whole[middle:])
        elif self.path == "/goodbye":
            # Over TLS, says that this was the end (close_notify) before closing.
            self.reply(200, {}, b"<p>ends properly</p>")
            try:
                self.connection.unwrap()
            except OSError:
                pass
        else:
            super().do_GET()


# "::" takes IPv4 too, on Linux.
FAMILY = socket.AF_INET6 if ":" in sys.argv[1] else socket.AF_INET


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    address_family = FAMILY
    context = None

    def finish_request(self, request, client_address):
        if not self.context:
            super().finish_request(request, client_address)
            return
        # The handshake is in this thread. Closing does not send close_notify.
        with self.context.wrap_socket(request, server_side=True) as secure:
            super().finish_request(secure, client_address)


address, port, folder, *certificates = sys.argv[1:]
port = int(port)
handler = functools.partial(Handler, directory=folder)
ports = []
for certificate in [None, *certificates]:
    server = Server((address, port and port + len(ports)), handler)
    if certificate:
        server.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        server.context.load_cert_chain(certificate + ".pem", certificate + ".key")
    threading.Thread(target=server.serve_forever, daemon=True).start()
    ports.append(server.server_port)
# Nothing is ever accepted here: the kernel takes the connection, and no answer comes.
silent = socket.create_server((address, port and port + len(ports)), family=FAMILY)
ports.append(silent.getsockname()[1])
sys.stdout.reconfigure(newline="\n")  # Bash would take the CR of Windows as part of the last port.
print(*ports, flush=True)
threading.Event().wait()
