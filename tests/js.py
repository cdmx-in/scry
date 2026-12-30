"""For js.sh: serves a folder on each address, and writes down everything that arrives there.

Usage: python3 -I -u js.py LOG HOSTS FOLDER ADDRESS PORT[=CERTIFICATE]...

Each connection, request and UDP packet is a line in LOG, with the address and port first. A request for
/rebind changes the names in HOSTS, so that they lead further inside. With a CERTIFICATE (a path without the
.pem and .key endings) the port speaks TLS. Connections stay open, and some replies test what becomes of that.
"""

import http.server
import os
import pathlib
import socket
import ssl
import sys
import threading
import time

log = os.open(sys.argv[1], os.O_WRONLY | os.O_APPEND)
hosts, folder = sys.argv[2:4]
# What no request asked for. It must never pass for the reply to the next one.
FORGED = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 6\r\n\r\nforged"


class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    # Of this connection.
    requests = 0
    hangs_up = False

    def __init__(self, *args):
        super().__init__(*args, directory=folder)

    def log_message(self, *args):
        pass

    def end_headers(self):
        self.send_header("Access-Control-Allow-Origin", "*")
        super().end_headers()

    def reply(self, status, body, **headers):
        self.send_response(status)
        for name, value in {"Content_Type": "text/plain", "Content_Length": str(len(body)), **headers}.items():
            self.send_header(name.replace("_", "-"), value)
        self.end_headers()
        self.wfile.write(body)

    def any(self):
        self.server.note(f"{self.command} {self.path}")
        path, _, query = self.path.partition("?")
        self.requests += 1
        if self.hangs_up or path == "/never":
            self.close_connection = True
        elif path == "/connection":
            said = f"{self.headers['Host']}, connection {self.client_address[1]}, request {self.requests}"
            self.reply(200, said.encode())
        elif path == "/close":
            self.reply(200, b"closing")
            self.close_connection = True
        elif path == "/close-next":
            self.reply(200, b"closing later")
            self.hangs_up = True
        elif path == "/extra":
            self.reply(200, b"some" + FORGED, Content_Length="4")
        elif path == "/extra-late":
            self.reply(200, b"some")
            time.sleep(0.1)
            self.wfile.write(FORGED)
        elif path == "/extra-chunked":
            self.send_response(200)
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            self.wfile.write(b"4\r\nsome\r\n0\r\n\r\n" + FORGED)
        elif path == "/chunked":
            self.send_response(200)
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            self.wfile.write(b"4\r\nsome\r\n0\r\n\r\n")
        elif path == "/empty":
            self.send_response(204)
            self.end_headers()
        elif path == "/both":
            # It gives the length in two ways.
            self.wfile.write(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 14\r\n\r\n4\r\nsome\r\n0\r\n\r\n")
        elif path == "/hints":
            self.wfile.write(b"HTTP/1.1 103 Early Hints\r\nLink: </x>; rel=preload\r\n\r\n")
            self.reply(200, b"after the hints")
        elif path == "/pause":
            time.sleep(float(query))
            self.reply(200, f"out.textContent += ' {query}';".encode(), Content_Type="text/javascript")
        elif path == "/large":
            # Eight of these fit in what all replies together may have, and not nine.
            self.reply(200, b"/*" + b"x" * (4 * 1024 - 64) * 1024 + b"*/ got += 1;", Content_Type="text/javascript")
        elif path == "/to":
            self.reply(302, b"", Location=query)
        elif path == "/status":
            self.reply(int(query), b"a failure")
        elif path == "/slow":
            time.sleep(60)
            self.reply(200, b"late")
        elif path == "/rebind":
            names = pathlib.Path(hosts)
            names.write_text(names.read_text().replace("127.0.0.1 home.test", "127.0.0.2 home.test")
                             .replace("93.184.200.1 evil.test", "127.0.0.1 evil.test"))
            self.reply(200, b"done")
        elif self.command == "GET" and os.path.exists(self.translate_path(path)):
            super().do_GET()
        else:
            self.reply(200, b"there")

    do_GET = do_POST = do_PUT = do_DELETE = do_OPTIONS = do_HEAD = any


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    context = None

    def note(self, what):
        os.write(log, f"{self.server_address[0]} {self.server_address[1]} {what}\n".encode())

    def server_bind(self):
        self.socket.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.socket.bind(self.server_address)

    def process_request(self, *args):
        self.note("TCP")
        super().process_request(*args)

    def finish_request(self, request, client_address):
        if not self.context:
            super().finish_request(request, client_address)
            return
        with self.context.wrap_socket(request, server_side=True) as secure:
            super().finish_request(secure, client_address)


def packets(server):
    listener = socket.socket(server.address_family, socket.SOCK_DGRAM)
    listener.bind(server.server_address)
    while True:
        data, sender = listener.recvfrom(2000)
        if server.server_address[1] == 53:
            # A DNS server that knows no name, so that nobody waits for an answer.
            listener.sendto(data[:2] + b"\x81\x83" + data[4:], sender)
        else:
            server.note("UDP")


for address, port in zip(sys.argv[4::2], sys.argv[5::2]):
    port, _, certificate = port.partition("=")
    Server.address_family = socket.AF_INET6 if ":" in address else socket.AF_INET
    server = Server((address, int(port)), Handler)
    if certificate:
        server.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        server.context.load_cert_chain(certificate + ".pem", certificate + ".key")
    threading.Thread(target=server.serve_forever, daemon=True).start()
    threading.Thread(target=packets, args=(server,), daemon=True).start()
print("ready", flush=True)
threading.Event().wait()
