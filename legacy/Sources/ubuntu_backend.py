"""Ubuntu X11. Pass user text through stdin, never a shell or process arguments."""
import os
import subprocess
import time

from desktop import MssDesktop


def run(*args, data=None):
    result = subprocess.run(args, input=data or b"", capture_output=True, timeout=20)
    if result.returncode:
        raise RuntimeError(f"{args[0]} failed. Check the X11 session and window manager.")
    return result.stdout.decode("utf-8", "replace").rstrip("\n")


def x(*args, data=None):
    return run("xdotool", *map(str, args), data=data)


class Ubuntu(MssDesktop):
    def __init__(self):
        if os.getenv("XDG_SESSION_TYPE") == "wayland" or os.getenv("WAYLAND_DISPLAY"):
            raise RuntimeError("Use an Xorg login session. XWayland cannot control native Wayland windows.")
        if not os.getenv("DISPLAY"):
            raise RuntimeError("Start inside a logged-in X11 session")

    def windows(self):
        result = {}
        for line in run("wmctrl", "-l").splitlines():
            fields = line.split(None, 3)
            if len(fields) == 4 and fields[0].startswith("0x"):
                result[int(fields[0], 16)] = fields[-1]
        return result

    def front(self):
        try:
            return x("getactivewindow", "getwindowname")
        except RuntimeError:
            return ""

    def focus(self, title):
        handle = self.find(title)
        x("windowactivate", handle)
        time.sleep(0.2)
        if int(x("getactivewindow")) != handle:
            raise RuntimeError("Window manager denied focus")

    def move(self, x_pos, y_pos):
        x("mousemove", x_pos, y_pos)

    def button(self, right, down):
        x("mousedown" if down else "mouseup", 3 if right else 1)

    def scroll(self, lines):
        x("click", "--repeat", abs(lines), "--delay", 20, 4 if lines > 0 else 5)

    def type_text(self, value):
        target = x("getactivewindow")
        lines = value.replace("\r\n", "\n").replace("\r", "\n").split("\n")
        for line_index, line in enumerate(lines):
            for start in range(0, len(line), 24):
                if x("getactivewindow") != target:
                    raise RuntimeError("Focus changed")
                x("type", "--clearmodifiers", "--delay", 10, "--file", "-",
                  data=line[start:start+24].encode())
            if line_index < len(lines) - 1:
                if x("getactivewindow") != target:
                    raise RuntimeError("Focus changed")
                x("key", "--clearmodifiers", "Return")

    def key(self, mods, key):
        aliases = {"cmd": "Super_L", "option": "alt", "super": "Super_L"}
        keys = {"enter": "Return", "return": "Return", "escape": "Escape",
                "backspace": "BackSpace", "pageup": "Prior", "pagedown": "Next", "space": "space"}
        keys.update({k: k.title() for k in "tab left right up down home end delete".split()})
        keys.update({k: k for k in "abcdefghijklmnopqrstuvwxyz0123456789"})
        if key not in keys:
            raise ValueError("Unsupported key")
        x("key", "+".join([aliases.get(m, m) for m in mods] + [keys[key]]))
