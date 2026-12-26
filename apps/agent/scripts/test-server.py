#!/usr/bin/env python3
"""Stand-in for the real server: checks the token, and saves each recording to
build/recordings.

Usage: test-server.py [port]. The token is "test".
"""

import io
import pathlib
import sys
import time
import wave
from http.server import BaseHTTPRequestHandler, HTTPServer

RECORDINGS = pathlib.Path(__file__).parent.parent / "build" / "recordings"


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.headers["Authorization"] != "Bearer test":
            self.reply(401)
            return
        with wave.open(io.BytesIO(body)) as wav:
            seconds = wav.getnframes() / wav.getframerate()
        path = RECORDINGS / f"{time.strftime('%H%M%S')}.wav"
        path.write_bytes(body)
        print(f"Saved {path} ({seconds:.1f}s)", flush=True)
        self.reply(204)

    def reply(self, status):
        self.send_response(status)
        self.send_header("Content-Length", "0")
        self.end_headers()


RECORDINGS.mkdir(parents=True, exist_ok=True)
port = int(sys.argv[1]) if len(sys.argv) > 1 else 8123
print(f"Listening on http://127.0.0.1:{port}/agent", flush=True)
HTTPServer(("127.0.0.1", port), Handler).serve_forever()
