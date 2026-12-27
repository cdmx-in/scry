"""For js.sh: serves a folder on each address, and writes down everything that arrives there.

Usage: python3 -I -u js.py LOG HOSTS FOLDER ADDRESS PORT...

Each connection, request and UDP packet is a line in LOG, with the address and port first. A request for
/rebind changes the names in HOSTS, so that they lead further inside.
"""

import http.server
import os
import pathlib
import socket
import sys
import threading
import time

log = os.open(sys.argv[1], os.O_WRONLY | os.O_APPEND)
hosts, folder = sys.argv[2:4]


class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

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
        if path == "/to":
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

    def note(self, what):
        os.write(log, f"{self.server_address[0]} {self.server_address[1]} {what}\n".encode())

    def server_bind(self):
        self.socket.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.socket.bind(self.server_address)

    def process_request(self, *args):
        self.note("TCP")
        super().process_request(*args)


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
    Server.address_family = socket.AF_INET6 if ":" in address else socket.AF_INET
    server = Server((address, int(port)), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    threading.Thread(target=packets, args=(server,), daemon=True).start()
print("ready", flush=True)
threading.Event().wait()
