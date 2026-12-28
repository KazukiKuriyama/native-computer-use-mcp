"""Windows UI Automation adapter."""

import json
import os
import subprocess
import time

import win32gui
from pywinauto import Desktop


class Windows:
    def status(self):
        return {"api": "UI Automation", "windows": len(self.windows())}

    def windows(self):
        found = []
        for window in Desktop(backend="uia").windows():
            try:
                handle = window.handle
                if not handle:
                    continue
                found.append((str(handle), window.window_text() or "", window))
            except Exception:
                continue
        return found

    def apps(self):
        command = (
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; "
            "ConvertTo-Json -Compress -InputObject @(Get-StartApps | Select-Object Name, AppID)"
        )
        ps = os.path.join(
            os.environ.get("SystemRoot", r"C:\Windows"),
            "System32", "WindowsPowerShell", "v1.0", "powershell.exe",
        )
        if not os.path.isfile(ps):
            ps = "powershell.exe"
        listing = subprocess.run([ps, "-NoProfile", "-NonInteractive", "-Command", command],
                                 check=True, capture_output=True, timeout=15)
        return [(entry["AppID"], entry["Name"], entry["AppID"])
                for entry in json.loads(listing.stdout.decode("utf-8-sig"))
                if entry.get("AppID") and entry.get("Name")]

    def launch(self, app_id):
        if any(character in app_id for character in ("\r", "\n", '"')):
            raise ValueError("Invalid application identifier.")
        os.startfile('shell:AppsFolder\\' + app_id)

    def activate(self, window):
        handle = window.handle
        if win32gui.IsIconic(handle):
            win32gui.ShowWindow(handle, 9)
        if win32gui.GetForegroundWindow() != handle:
            try:
                win32gui.SetForegroundWindow(handle)
            except Exception as exc:
                raise RuntimeError("Windows declined the focus change.") from exc
        time.sleep(0.15)
        if win32gui.GetForegroundWindow() != handle:
            raise RuntimeError("Windows declined the focus change.")

    def children(self, element):
        return element.children()

    def describe(self, element):
        info = element.element_info
        actions = []
        for pattern, attribute in (("invoke", "iface_invoke"), ("toggle", "iface_toggle"),
                                   ("select", "iface_selection_item")):
            try:
                getattr(element, attribute)
            except Exception:
                continue
            actions.append(pattern)
        return info.control_type or "", info.name or "", actions, bool(info.element.CurrentIsPassword)

    def invoke(self, element, action):
        if action == "invoke":
            element.iface_invoke.Invoke()
        elif action == "toggle":
            element.iface_toggle.Toggle()
        elif action == "select":
            element.iface_selection_item.Select()
        else:
            raise ValueError(f"Unsupported UI Automation action: {action}")

    def set_value(self, element, value):
        if isinstance(value, (int, float)) and not isinstance(value, bool):
            try:
                element.iface_range_value.SetValue(float(value))
                return
            except Exception:
                pass
        element.iface_value.SetValue(str(value))
