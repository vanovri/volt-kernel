"""
Lightweight local HTTP server for VoltKernel Studio.
Serves static files + volt_wasm.wasm with strict application/wasm MIME type
and Cross-Origin-Opener-Policy / Cross-Origin-Embedder-Policy headers.
"""

import argparse
import http.server
import mimetypes
import socketserver
from pathlib import Path

mimetypes.add_type("application/wasm", ".wasm")
mimetypes.add_type("application/javascript", ".js")
mimetypes.add_type("text/css", ".css")


class StudioHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, format, *args):
        pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8780)
    ap.add_argument("--dir", type=str, default=str(Path(__file__).resolve().parent.parent / "studio"))
    args = ap.parse_args()

    handler = lambda *a, **kw: StudioHandler(*a, directory=args.dir, **kw)
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", args.port), handler) as httpd:
        print(f"VoltKernel Studio listening at http://127.0.0.1:{args.port}/ (root={args.dir})", flush=True)
        httpd.serve_forever()


if __name__ == "__main__":
    main()
