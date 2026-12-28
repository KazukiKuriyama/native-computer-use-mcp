"""Exercise the release executable only on disposable hosted desktops."""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

if os.environ.get("GITHUB_ACTIONS") != "true" or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("Hosted runners only")

binary = sys.argv[1]
sequence = 0


def request(method, **params):
    global sequence
    sequence += 1
    message = dict(jsonrpc="2.0", id=sequence, method=method, params=params)
    server.stdin.write(json.dumps(message) + "\n")
    server.stdin.flush()
    reply = json.loads(server.stdout.readline())
    assert reply["id"] == sequence and "error" not in reply, reply.get("error")
    return reply["result"]


def call(name, **arguments):
    result = request("tools/call", name=name, arguments=arguments)
    assert not result["isError"], result["content"][0].get("text", "unexpected error")
    return result["content"][0]["text"]


def run(mode):
    global server
    env = os.environ.copy()
    if mode in ("atspi", "portal"):
        env["NCU_PLATFORM_PYTHON"] = sys.executable
    if mode == "portal":
        env["XDG_SESSION_TYPE"] = "wayland"
    server = subprocess.Popen([binary, "--no-indicator"], env=env, text=True,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        request("initialize", protocolVersion="2025-11-25")
        tools = {t["name"] for t in request("tools/list")["tools"]}
        if mode == "portal":
            assert "window_list" not in tools and "desktop_focus" not in tools
            assert "approval" in call("desktop_status")
        elif mode == "atspi":
            assert "accessibility_tree" in tools
            check_atspi()
        else:
            check_input()
        print(mode, "passed")
    finally:
        server.stdin.close()
        server.wait(timeout=10)


def check_input():
    import tkinter as tk
    root = tk.Tk()
    root.title("NCU disposable input test")
    entry = tk.Entry(root)
    entry.pack()
    root.update()
    root.lift()
    entry.focus_force()
    for _ in range(30):
        root.update()
        time.sleep(.1)
    assert root.focus_get() == entry
    call("desktop_type", text="MCP42")
    for _ in range(10):
        root.update()
        time.sleep(.05)
    assert entry.get() == "MCP42"
    root.destroy()


def check_atspi():
    def ax(name, **args):
        return json.loads(call("accessibility_" + name, **args))

    fixture = Path(__file__).resolve().parents[1] / "legacy/Tests/gtk_fixture.py"
    with subprocess.Popen([sys.executable, str(fixture)]) as app:
        try:
            for _ in range(60):
                matches = [w for w in ax("windows")["windows"] if w["title"] == "Native Desktop MCP Test Window"]
                if matches:
                    break
                time.sleep(.25)
            window = matches[0]["id"]
            tree = ax("tree", window=window)
            entry = next(n for n in tree["nodes"] if n["name"] == "Fixture input")
            ax("set_value", snapshot=tree["snapshot"], element=entry["id"], value="みかん")
            tree = ax("tree", window=window)
            button = next(n for n in tree["nodes"] if n["name"] == "Fixture button")
            ax("invoke", snapshot=tree["snapshot"], element=button["id"], action=button["actions"][0])
            for _ in range(30):
                if any(n["name"] == "Clicked: みかん" for n in ax("tree", window=window)["nodes"]):
                    return
                time.sleep(.1)
            raise AssertionError("GTK action did not update the fixture")
        finally:
            app.terminate()


for mode in sys.argv[2:]:
    run(mode)
