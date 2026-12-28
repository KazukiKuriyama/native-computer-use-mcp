"""Visual on-screen indicator showing when the AI agent is controlling the desktop."""

import json
import os
from pathlib import Path
import subprocess
import sys

import anyio


CONTROL_TOOLS = {
    "desktop_screen": "Capturing screen",
    "desktop_focus": "Focusing window",
    "desktop_mouse": "Operating mouse",
    "desktop_type": "Typing text",
    "desktop_key": "Sending shortcut",
    "accessibility_activate": "Activating window",
    "accessibility_launch": "Launching app",
    "accessibility_tree": "Inspecting UI tree",
    "accessibility_invoke": "Clicking UI control",
    "accessibility_set_value": "Updating UI value",
}


def describe_action(name: str, arguments: dict | None) -> str | None:
    base = CONTROL_TOOLS.get(name)
    if base is None:
        return None
    args = arguments or {}
    if name == "desktop_mouse":
        action = args.get("action", "mouse")
        x, y = args.get("x"), args.get("y")
        if isinstance(x, int) and isinstance(y, int):
            return f"AI Controlling Desktop · {action} ({x}, {y})"
        return f"AI Controlling Desktop · {action}"
    if name == "desktop_focus" and isinstance(args.get("app"), str):
        return f"AI Controlling Desktop · Focus {args['app'][:32]}"
    if name == "desktop_key" and isinstance(args.get("key"), str):
        return f"AI Controlling Desktop · Key {args['key'][:24]}"
    if name == "accessibility_invoke" and isinstance(args.get("action"), str):
        return f"AI Controlling Desktop · {args['action'][:24]}"
    return f"AI Controlling Desktop · {base}"


class Indicator:
    """Manages an optional, click-through on-screen overlay subprocess."""

    def __init__(self, command: list[str], env: dict[str, str]):
        self.command = command
        self.env = env
        self.process = None

    @property
    def enabled(self) -> bool:
        return self.process is not None and self.process.returncode is None

    async def start(self) -> bool:
        if os.environ.get("DESKTOP_CONTROL_NO_INDICATOR") == "1":
            return False
        if os.environ.get("GITHUB_ACTIONS") == "true":
            return False
        if sys.platform == "linux" and not (self.env.get("DISPLAY") or self.env.get("WAYLAND_DISPLAY")):
            return False
        try:
            self.process = await anyio.open_process(
                self.command,
                env=self.env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            return True
        except Exception:
            self.process = None
            return False

    async def _send(self, payload: dict):
        if not self.enabled or self.process is None or self.process.stdin is None:
            return
        try:
            # ASCII-only JSON avoids mojibake when the child's stdin uses a legacy code page.
            data = (json.dumps(payload, ensure_ascii=True) + "\n").encode("ascii")
            await self.process.stdin.send(data)
        except Exception:
            pass

    async def show(self, label: str):
        await self._send({"active": True, "label": label})

    async def idle(self):
        await self._send({"active": False})

    async def close(self):
        process = self.process
        self.process = None
        if process is None:
            return
        with anyio.CancelScope(shield=True):
            if process.stdin is not None:
                try:
                    await process.stdin.aclose()
                except Exception:
                    pass
            with anyio.move_on_after(2):
                await process.wait()
            if process.returncode is None:
                try:
                    process.kill()
                except (ProcessLookupError, PermissionError):
                    pass
                with anyio.move_on_after(2):
                    await process.wait()
            await process.aclose()


def _run_tk_overlay():
    """Lightweight top-center banner for Windows and Linux desktops."""
    import threading
    import tkinter as tk

    root = tk.Tk()
    root.overrideredirect(True)
    root.attributes("-topmost", True)
    try:
        root.attributes("-alpha", 0.9)
    except tk.TclError:
        pass
    root.configure(bg="#18a8ff")

    inner = tk.Frame(root, bg="#141418", padx=14, pady=6)
    inner.pack(padx=2, pady=2)
    dot = tk.Label(inner, text="●", fg="#3ec4ff", bg="#141418", font=("sans-serif", 11, "bold"))
    dot.pack(side="left", padx=(0, 6))
    label = tk.Label(
        inner, text="AI Controlling Desktop", fg="#ffffff", bg="#141418",
        font=("sans-serif", 11, "bold"),
    )
    label.pack(side="left")

    # Click-through & no-activate on Windows
    if sys.platform == "win32":
        try:
            import ctypes
            root.update_idletasks()
            hwnd = ctypes.windll.user32.GetParent(root.winfo_id())
            ex_style = ctypes.windll.user32.GetWindowLongW(hwnd, -20)
            ctypes.windll.user32.SetWindowLongW(hwnd, -20, ex_style | 0x08000000 | 0x00000020 | 0x00080000)
        except Exception:
            pass

    root.withdraw()
    hide_job = [None]

    def position():
        root.update_idletasks()
        w = root.winfo_reqwidth()
        sw = root.winfo_screenwidth()
        root.geometry(f"+{(sw - w) // 2}+14")

    def on_message(msg):
        if hide_job[0] is not None:
            root.after_cancel(hide_job[0])
            hide_job[0] = None
        if msg.get("active"):
            label.config(text=str(msg.get("label") or "AI Controlling Desktop"))
            position()
            root.deiconify()
            root.lift()
        else:
            hide_job[0] = root.after(1800, root.withdraw)

    def reader():
        for raw in sys.stdin.buffer:
            try:
                msg = json.loads(raw.decode("utf-8", errors="replace"))
            except ValueError:
                continue
            root.after(0, on_message, msg)
        root.after(0, root.destroy)

    threading.Thread(target=reader, daemon=True).start()
    root.mainloop()


if __name__ == "__main__":
    try:
        _run_tk_overlay()
    except Exception:
        sys.exit(0)
