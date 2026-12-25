"""A stand-in for the private intake of LAW-107, contract 0.1 draft. It keeps everything in memory and is no proof of
what the real intake does. It computes the fingerprint itself, so a client that got it wrong is refused.

Run: python3 server.py [--closed]. It prints its address, and answers GET /state with the number of reports held.
"""

import hashlib
import json
import sys
import threading
from http.server import BaseHTTPRequestHandler
from socketserver import ThreadingTCPServer

RECEIPT = "checkablelaw.finding-receipt/0.1-draft"
TOKENS = {
    "ada-token": ("ada", {"submissions:write", "submissions:read"}),
    "ada-read-token": ("ada", {"submissions:read"}),
    "ben-token": ("ben", {"submissions:write", "submissions:read"}),
}
CLOSED = "--closed" in sys.argv
held = []
lock = threading.Lock()


def canonical(value):
    """RFC 8785 for what the contract allows: ASCII member names and whole numbers."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


def fingerprint(value):
    return "sha256:" + hashlib.sha256(canonical(value)).hexdigest()


class Intake(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def refuse(self, status, error):
        self.answer(status, {"contract": RECEIPT, "outcome": "refused", "error": error, "message": "Refused."})

    def account(self, scope):
        """The account the token belongs to, or None once a refusal is sent."""
        if CLOSED:
            return self.refuse(503, "intake_closed")
        token = self.headers.get("Authorization", "").removeprefix("Bearer ")
        if token not in TOKENS:
            return self.refuse(401, "unauthenticated")
        account, scopes = TOKENS[token]
        return account if scope in scopes else self.refuse(403, "missing_scope")

    def do_GET(self):
        if self.path == "/state":
            return self.answer(200, {"held": len(held)})
        account = self.account("submissions:read")
        if account is None:
            return
        for owner, _, receipt in held:
            if owner == account and self.path == "/v1/submissions/" + receipt["receipt"]:
                return self.answer(200, receipt)
        self.refuse(404, "not_found")

    def do_POST(self):
        data = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/moved/v1/submissions":
            self.send_response(307)
            self.send_header("Location", "/v1/submissions")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        account = self.account("submissions:write")
        if account is None:
            return
        if self.headers.get("Content-Type") != "application/json":
            return self.refuse(415, "unsupported_media_type")
        body = json.loads(data)
        submission = body["submission"]
        if body.get("confirmed") != fingerprint(submission):
            return self.refuse(422, "confirmation_mismatch")
        content = {name: value for name, value in submission.items() if name != "submission_id"}
        with lock:
            mine = [(s, r) for owner, s, r in held if owner == account]
            for earlier, receipt in mine:
                if earlier["submission_id"] == submission["submission_id"] and earlier != submission:
                    return self.refuse(409, "submission_conflict")
            for earlier, receipt in mine:
                if {n: v for n, v in earlier.items() if n != "submission_id"} == content:
                    return self.answer(200, receipt)
            if submission["source"]["release"] != "0.2.0":
                return self.refuse(422, "unknown_release")
            receipt = {
                "contract": RECEIPT,
                "outcome": "received",
                "receipt": f"01test{len(held) + 1:020d}",
                "submission_id": submission["submission_id"],
                "confirmed": body["confirmed"],
                "received_at": "2026-12-22T17:00:00Z",
                "test": True,
                "fictional": True,
                "visibility": "private",
            }
            held.append((account, submission, receipt))
        self.answer(201, receipt)


# ThreadingHTTPServer looks up the host's name when it starts, which can take 35 seconds on a Mac.
server = ThreadingTCPServer(("127.0.0.1", 0), Intake)
server.daemon_threads = True
print(f"http://127.0.0.1:{server.server_address[1]}", flush=True)
server.serve_forever()
