"""Windows interactive desktop. Never elevate or switch secure desktops."""
import ctypes as ct
import time
from ctypes import wintypes as wt

import win32api
import win32con as c
import win32gui as gui

from desktop import MssDesktop


class Keyboard(ct.Structure):
    _fields_ = [("vk", wt.WORD), ("scan", wt.WORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("extra", ct.c_size_t)]


class Mouse(ct.Structure):
    _fields_ = [("x", wt.LONG), ("y", wt.LONG), ("data", wt.DWORD),
                ("flags", wt.DWORD), ("time", wt.DWORD), ("extra", ct.c_size_t)]


class Payload(ct.Union):
    _fields_ = [("keyboard", Keyboard), ("mouse", Mouse)]


class Input(ct.Structure):
    _fields_ = [("kind", wt.DWORD), ("payload", Payload)]


def send(events):
    batch = (Input * len(events))(*events)
    if ct.windll.user32.SendInput(len(events), batch, ct.sizeof(Input)) != len(events):
        raise RuntimeError("Windows blocked input. Check desktop and app privilege level.")


def keyboard(code, up=False, unicode=False):
    flags = (4 if unicode else 0) | (2 if up else 0)
    if not unicode and code in (33, 34, 35, 36, 37, 38, 39, 40, 46, 91):
        flags |= 1
    key = Keyboard(0 if unicode else code, code if unicode else 0, flags)
    return Input(1, Payload(keyboard=key))


class Windows(MssDesktop):
    def __init__(self):
        ct.windll.user32.SetThreadDpiAwarenessContext(ct.c_void_p(-4))

    def windows(self):
        result = {}

        def collect(hwnd, _):
            if gui.IsWindowVisible(hwnd):
                title = gui.GetWindowText(hwnd)
                if title:
                    result[hwnd] = title
            return True

        gui.EnumWindows(collect, None)
        return result

    def front(self):
        handle = gui.GetForegroundWindow()
        return gui.GetWindowText(handle) if handle else ""

    def focus(self, title):
        handle = self.find(title)
        if gui.IsIconic(handle):
            gui.ShowWindow(handle, c.SW_RESTORE)
        if gui.GetForegroundWindow() != handle:
            try:
                gui.SetForegroundWindow(handle)
            except Exception as exc:
                raise RuntimeError("Windows denied focus. Activate the window manually.") from exc
        time.sleep(0.1)
        if gui.GetForegroundWindow() != handle:
            raise RuntimeError("Windows denied focus. Activate the window manually.")

    def move(self, x, y):
        win32api.SetCursorPos((x, y))

    def button(self, right, down):
        flags = ((c.MOUSEEVENTF_LEFTUP, c.MOUSEEVENTF_LEFTDOWN),
                 (c.MOUSEEVENTF_RIGHTUP, c.MOUSEEVENTF_RIGHTDOWN))
        send([Input(0, Payload(mouse=Mouse(0, 0, 0, flags[right][down])))])

    def scroll(self, lines):
        send([Input(0, Payload(mouse=Mouse(0, 0, 120 * lines, c.MOUSEEVENTF_WHEEL)))])

    def type_text(self, value):
        target = gui.GetForegroundWindow()
        i = 0
        while i < len(value):
            if not target or target != gui.GetForegroundWindow():
                raise RuntimeError("Focus changed")
            char = value[i]
            if char == "\r" and i + 1 < len(value) and value[i + 1] == "\n":
                i += 1
                char = "\n"
            if char in ("\n", "\r"):
                send([keyboard(13, False), keyboard(13, True)])
            elif char == "\t":
                send([keyboard(9, False), keyboard(9, True)])
            else:
                data = char.encode("utf-16-le")
                units = [int.from_bytes(data[j:j + 2], "little") for j in range(0, len(data), 2)]
                send([keyboard(u, False, True) for u in units] + [keyboard(u, True, True) for u in units])
            i += 1

    def key(self, mods, key):
        codes = {"ctrl": 17, "shift": 16, "alt": 18, "option": 18, "cmd": 91, "super": 91}
        keys = {"enter": 13, "return": 13, "tab": 9, "escape": 27, "space": 32,
                "backspace": 8, "delete": 46, "left": 37, "up": 38, "right": 39,
                "down": 40, "home": 36, "end": 35, "pageup": 33, "pagedown": 34}
        keys.update({k: ord(k.upper()) for k in "abcdefghijklmnopqrstuvwxyz0123456789"})
        if key not in keys:
            raise ValueError("Unsupported key")
        sequence = [codes[m] for m in mods] + [keys[key]]
        send([keyboard(k) for k in sequence] + [keyboard(k, True) for k in reversed(sequence)])
