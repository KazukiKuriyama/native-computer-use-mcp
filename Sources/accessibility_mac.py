"""macOS Accessibility (AX) adapter."""

from AppKit import NSRunningApplication, NSWorkspace
from Foundation import NSBundle
from pathlib import Path
import subprocess
import time
import ApplicationServices as AX


def attr(element, name, default=None):
    error, value = AX.AXUIElementCopyAttributeValue(element, name, None)
    return value if error == 0 and value is not None else default


class Mac:
    def status(self):
        return {"api": "AX", "authorized": bool(AX.AXIsProcessTrusted())}

    def windows(self):
        if not AX.AXIsProcessTrusted():
            raise RuntimeError("Grant Accessibility permission to the MCP host in System Settings.")
        windows = []
        for app in NSWorkspace.sharedWorkspace().runningApplications():
            pid = app.processIdentifier()
            root = AX.AXUIElementCreateApplication(pid)
            AX.AXUIElementSetMessagingTimeout(root, 0.25)
            for index, node in enumerate(attr(root, "AXWindows", [])):
                title = str(attr(node, "AXTitle", app.localizedName() or ""))
                windows.append((f"{pid}:{index}:{title}", title, node))
        return windows

    def apps(self):
        found = {}
        for base in (Path("/Applications"), Path("/System/Applications"), Path.home() / "Applications"):
            for path in sorted(base.glob("*.app")):
                bundle = NSBundle.bundleWithPath_(str(path))
                key = bundle.bundleIdentifier() if bundle else None
                if key:
                    found[key] = key, path.stem, key
        return found.values()

    def launch(self, bundle_id):
        subprocess.run(["/usr/bin/open", "-b", bundle_id], check=True, timeout=15)

    def activate(self, window):
        error, pid = AX.AXUIElementGetPid(window, None)
        app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid) if not error else None
        if app is None or not app.activateWithOptions_(0):
            raise RuntimeError("The app could not be activated.")
        if AX.AXUIElementPerformAction(window, "AXRaise") != 0:
            raise RuntimeError("The app activated but rejected raising this window.")
        time.sleep(0.15)

    def children(self, element):
        return list(attr(element, "AXChildren", []))

    def describe(self, element):
        role = str(attr(element, "AXRole", ""))
        subrole = str(attr(element, "AXSubrole", ""))
        error, actions = AX.AXUIElementCopyActionNames(element, None)
        label = str(attr(element, "AXTitle", attr(element, "AXDescription", "")))
        return role, label, list(actions or []) if error == 0 else [], subrole == "AXSecureTextField"

    def invoke(self, element, action):
        if AX.AXUIElementPerformAction(element, action) != 0:
            raise RuntimeError("The app rejected the AX action.")

    def set_value(self, element, value):
        error, enabled = AX.AXUIElementIsAttributeSettable(element, "AXValue", None)
        if error or not enabled or AX.AXUIElementSetAttributeValue(element, "AXValue", value) != 0:
            raise RuntimeError("The app rejected the AX value.")
