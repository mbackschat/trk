#!/usr/bin/env python3
"""Runs sessions of the installed OpenCode with the add-on and without a model. Usage: python3 test.py [TRK]

A server on this computer answers in its place. In the first session the agent claims an issue, starts a subagent and hands the issue
over, which shows what is counted. In the second it claims the next one, and the strip has to be on the screen. OpenCode gets a home, a
project and a tracker of its own in a temporary folder, so that it uses neither your account nor your settings.
"""

import fcntl
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time

HERE = Path(__file__).resolve().parent
commands = []
turn = 0
ERRAND = "Count the files"
OF_SUBAGENT = 10**8


class Model(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        global turn
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        size = 1
        delta, why = {"role": "assistant", "content": "done"}, "stop"
        # Without tools it is a request of OpenCode itself, for a title.
        if ERRAND in json.dumps(next(one for one in asked["messages"] if one["role"] == "user")):
            size = OF_SUBAGENT
        elif asked.get("tools"):
            turn += 1
            # Each request has its own digit, so that the sum says which of them were counted.
            size = 10**turn
            if turn <= len(commands):
                tool, given = commands[turn - 1]
                call = {"name": tool, "arguments": json.dumps(given)}
                delta, why = {"role": "assistant", "tool_calls": [{"index": 0, "id": f"c{turn}", "type": "function", "function": call}]}, "tool_calls"
        usage = {"prompt_tokens": 3 * size, "prompt_tokens_details": {"cached_tokens": 2 * size}, "completion_tokens": size, "total_tokens": 4 * size}
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for choice, more in [({"delta": delta, "finish_reason": None}, {}), ({"delta": {}, "finish_reason": why}, {"usage": usage})]:
            part = {"id": "x", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [{"index": 0, **choice}], **more}
            self.wfile.write(f"data: {json.dumps(part)}\n\n".encode())
        self.wfile.write(b"data: [DONE]\n\n")


def screen(words, folder, env, sought):
    """What OpenCode has drawn until it has drawn this, at most for half a minute."""
    child, terminal = pty.fork()
    if child == 0:
        os.chdir(folder)
        os.execvpe(words[0], words, env)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    drawn, end = b"", time.time() + 30
    while time.time() < end and sought not in drawn:
        if select.select([terminal], [], [], 0.2)[0]:
            try:
                drawn += os.read(terminal, 65536)
            except OSError:
                break
    # A terminal that closes ends what runs in it. OpenCode can take longer than that for its own end.
    os.close(terminal)
    os.killpg(child, signal.SIGKILL)
    os.waitpid(child, 0)
    return drawn


def main(trk):
    global commands, turn
    server = ThreadingHTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        for name in ["home", "work", "bin", "config/opencode"]:
            (place / name).mkdir(parents=True)
        shutil.copy(trk, place / "bin/trk")
        provider = {"package": "@opencode/ai/providers/openai-compatible", "settings": {"baseURL": f"http://127.0.0.1:{server.server_port}/v1", "apiKey": "x"}}
        config = {"plugins": [str(HERE)], "model": "here/m", "providers": {"here": {"name": "here", **provider, "models": {"m": {"name": "m"}}}}}
        (place / "config/opencode/opencode.json").write_text(json.dumps(config))
        env = {name: value for name, value in os.environ.items() if name in ("USER", "SHELL", "LANG", "TMPDIR")}
        env |= {f"XDG_{name}_HOME": str(place / name.lower()) for name in ["CONFIG", "DATA", "STATE", "CACHE"]}
        env |= {"HOME": str(place / "home"), "PATH": f"{place / 'bin'}:{os.environ['PATH']}", "TRK_MEMBER": "anna", "TERM": "xterm-256color"}

        def run(*words):
            ran = subprocess.run(words, cwd=place / "work", env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
            if ran.returncode:
                sys.exit(f"{' '.join(words)}\n{ran.stdout}{ran.stderr}")
            return ran.stdout + ran.stderr

        run("git", "init", "-q")
        run("trk", "init", "pay", "--key", "PAY", "--backend", "sqlite")
        for title in ["Export", "Print"]:
            run("trk", "new", title, "--state", "todo")
        shell = lambda words: ("shell", {"command": words})
        helper = ("subagent", {"agent": "general", "description": "Count", "prompt": ERRAND})
        # A subagent runs beside the session, which gives it time here.
        commands = [shell("trk next"), helper, shell("sleep 3"), shell("trk finish 1 exported")]
        out = run("opencode", "run", "--standalone", "--auto", "Work on the next issue")
        issue = json.loads(run("trk", "show", "1", "--json", "state,runs"))
        tokens = issue["runs"][0].get("tokens")
        # The handover ends within the fourth request, and OpenCode says what a request has used after its commands.
        counted = 1110 + OF_SUBAGENT
        wanted = {"input": counted, "cached": 2 * counted, "output": counted}
        if issue["state"] != "Review" or tokens != wanted:
            sys.exit(f"{issue['state']} with {tokens} instead of {wanted}\n{out}")
        commands, turn = [shell("trk next")], 0
        sought = "◼ PAY-2 Print".encode()
        if sought not in (drawn := screen(["opencode", "--standalone", "--auto", "--prompt", "Work on the next issue"], place / "work", env, sought)):
            Path("/dev/stdout").write_bytes(drawn[-4000:])
            sys.exit("\nno strip")
    print("counted and drawn")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else shutil.which("trk"))
