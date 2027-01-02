#!/usr/bin/env python3
"""Runs a session of the installed Codex CLI with the add-on and without a model. Usage: python3 test.py [TRK]

A server on this computer answers in its place: the agent claims an issue, runs another command and hands the issue over. Codex gets a home,
a project and a tracker of its own in a temporary folder, so that it uses neither your account nor your settings.
"""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

HERE = Path(__file__).resolve().parent
COMMANDS = ["trk next", "true", "trk finish 1 exported"]
requests = []


class Model(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        requests.append(asked)
        turn = len(requests)
        if turn <= len(COMMANDS):
            arguments = json.dumps({"cmd": COMMANDS[turn - 1]})
            item = {"type": "function_call", "id": f"f{turn}", "call_id": f"c{turn}", "name": "exec_command", "arguments": arguments}
        else:
            item = {"type": "message", "role": "assistant", "id": f"m{turn}", "content": [{"type": "output_text", "text": "done", "annotations": []}]}
        # Each request has its own digit, so that the sum says which of them were counted.
        size = 10**turn
        usage = {"input_tokens": 3 * size, "input_tokens_details": {"cached_tokens": 2 * size}, "output_tokens": size, "total_tokens": 4 * size}
        events = [
            {"type": "response.created", "response": {"id": f"r{turn}"}},
            {"type": "response.output_item.done", "output_index": 0, "item": item},
            {"type": "response.completed", "response": {"id": f"r{turn}", "usage": usage}},
        ]
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for event in events:
            self.wfile.write(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode())


def main(trk):
    server = HTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder)
        for name in ["home", "work", "bin"]:
            (place / name).mkdir()
        shutil.copy(trk, place / "bin/trk")
        (place / "home/config.toml").write_text(
            'model = "stand-in"\nmodel_provider = "here"\ncheck_for_update_on_startup = false\n[analytics]\nenabled = false\n'
            f'[model_providers.here]\nname = "here"\nbase_url = "http://127.0.0.1:{server.server_port}/v1"\nwire_api = "responses"\n'
        )
        kept = {name: value for name, value in os.environ.items() if name in ("HOME", "USER", "SHELL", "LANG", "TMPDIR")}
        env = kept | {"CODEX_HOME": str(place / "home"), "XDG_DATA_HOME": str(place / "data"), "XDG_CONFIG_HOME": str(place / "config")}
        env |= {"PATH": f"{place / 'bin'}:{os.environ['PATH']}", "TRK_MEMBER": "anna"}

        def run(*words, **more):
            ran = subprocess.run(words, cwd=place / "work", env=env | more, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
            if ran.returncode:
                sys.exit(f"{' '.join(words)}\n{ran.stdout}{ran.stderr}")
            return ran.stdout + ran.stderr

        run("git", "init", "-q")
        run("trk", "init", "pay", "--key", "PAY", "--backend", "sqlite")
        run("trk", "new", "Export", "--state", "todo")
        run("codex", "plugin", "marketplace", "add", str(HERE))
        run("codex", "plugin", "add", "trk-tokens@trk")
        out = run("codex", "exec", "--dangerously-bypass-hook-trust", "--dangerously-bypass-approvals-and-sandbox", "Work on the next issue")
        issue = json.loads(run("trk", "show", "1", "--json", "state,runs"))
    print(json.dumps(issue, indent=1))
    tokens = issue["runs"][0]["tokens"] or {}
    # The first and the last request belong to it as well, but their end comes together with the command that claims or hands over.
    wrong = [name for name, each in [("input", 1), ("cached", 2), ("output", 1)] if tokens.get(name, 0) // 100 % 10 != each]
    if wrong or issue["state"] != "Review" or "Failed" in out:
        sys.exit(f"not as expected: {wrong}\n{out}")
    print("counted")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else shutil.which("trk"))
