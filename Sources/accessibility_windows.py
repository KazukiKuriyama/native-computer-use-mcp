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
        return [(str(window.handle), window.window_text(), window)
                for window in Desktop(backend="uia").windows() if window.handle]

    def apps(self):
        command = (
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; "
            "ConvertTo-Json -Compress -InputObject @(Get-StartApps | Select-Object Name, AppID)"
        )
        listing = subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command],
                                 check=True, capture_output=True, timeout=15)
        return [(entry["AppID"], entry["Name"], entry["AppID"])
                for entry in json.loads(listing.stdout.decode("utf-8-sig"))]

    def launch(self, app_id):
        if any(character in app_id for character in ("\r", "\n", '"')):
            raise ValueError("Invalid application identifier.")
        os.startfile('shell:AppsFolder\\' + app_id)

    def activate(self, window):
        handle = window.handle
        if win32gui.IsIconic(handle):
            win32gui.ShowWindow(handle, 9)
        win32gui.SetForegroundWindow(handle)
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
        return info.control_type, info.name, actions, bool(info.element.CurrentIsPassword)

    def invoke(self, element, action):
        if action == "invoke":
            element.iface_invoke.Invoke()
        elif action == "toggle":
            element.iface_toggle.Toggle()
        elif action == "select":
            element.iface_selection_item.Select()

    def set_value(self, element, value):
        element.iface_value.SetValue(str(value))
