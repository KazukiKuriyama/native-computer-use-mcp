"""Interactive test only for disposable CI desktops. Never print or save a capture."""
import os
import sys
import time
import tkinter as tk
from pathlib import Path

if os.environ.get("GITHUB_ACTIONS") != "true":
    raise SystemExit("Run only in an isolated CI desktop")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "Sources"))
from desktop import Desktop

root = tk.Tk()
title = "MCP integration test"
root.title(title)
root.geometry("340x150+50+50")
entry = tk.Entry(root)
entry.pack(fill="both", expand=True)
root.update()
root.lift()
entry.focus_force()
root.update()
time.sleep(0.5)
root.update()
server = Desktop()


def call(name, **args):
    result = server.call("desktop_" + name, args)
    time.sleep(0.12)
    root.update()
    return result


assert title in call("status")[0]["text"]
call("focus", app=title)
capture = call("screen")[1]
assert capture["mimeType"] == "image/jpeg" and len(capture["data"]) > 100
_, display, w, h, _ = server.frame
x = (entry.winfo_rootx() + 25 - display["left"]) * w // display["width"]
y = (entry.winfo_rooty() + 25 - display["top"]) * h // display["height"]
clicks = []
entry.bind("<Button-1>", lambda event: clicks.append(1))
call("mouse", action="click", x=x, y=y)
assert clicks, "Click missed the test window"
call("type", text="abc")
assert entry.get() == "abc", "Typing failed"
call("key", key="backspace")
assert entry.get() == "ab", "Backspace failed"
root.destroy()
print("Window discovery, focus, capture, click, typing and key passed")
