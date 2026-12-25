"""Pretends to be GitHub with a newer SnapLite, to try an update before there is one.

    python3 tools/try-update.py FILE VERSION

FILE is what a release has for this system, under the name that it has there, such as SnapLite-2.0.1-macos-arm64.dmg, and the program
in it has to say that it is VERSION. It is only offered to this computer. A SnapLite that was built for debugging asks here when it is
started with SNAPLITE_UPDATES=http://127.0.0.1:8765; one that people install never does.
"""
import hashlib
import http.server
import json
import pathlib
import sys

if len(sys.argv) != 3:
    raise SystemExit(__doc__)
file, version = pathlib.Path(sys.argv[1]), sys.argv[2]
content = file.read_bytes()
release = {"tag_name": f"v{version}", "assets": [{"name": file.name, "digest": f"sha256:{hashlib.sha256(content).hexdigest()}"}]}
answers = {"/latest": json.dumps(release).encode(), f"/{file.name}": content}


class GitHub(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        answer = answers.get(self.path)
        self.send_response(200 if answer else 404)
        self.send_header("Content-Length", str(len(answer or b"")))
        self.end_headers()
        self.wfile.write(answer or b"")


print(f"SnapLite {version} is offered at http://127.0.0.1:8765", flush=True)
http.server.HTTPServer(("127.0.0.1", 8765), GitHub).serve_forever()
