"""Exercise the packaged server without sending desktop input."""
import json
import os
import subprocess
import sys
from pathlib import Path


def check(binary, quiet):
    version = "2025-11-25"
    messages = [
        {"id": 1, "method": "initialize", "params": {
            "protocolVersion": version, "capabilities": {},
            "clientInfo": {"name": "ci", "version": "1"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
        {"id": 3, "method": "tools/call", "params": {"name": "desktop_backend_status"}},
    ]
    data = "".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in messages)
    proc = subprocess.run([binary, "--no-indicator"] + (["--background-only"] if quiet else []),
                          input=data, capture_output=True, encoding="utf-8", timeout=20, check=True)
    replies = list(map(json.loads, proc.stdout.splitlines()))
    if [r["id"] for r in replies] != [1, 2, 3] or any(
        r.get("jsonrpc") != "2.0" or "error" in r for r in replies
    ):
        raise ValueError(f"Invalid JSON-RPC replies: {replies}")
    init, listing, status = [r["result"] for r in replies]
    if init["protocolVersion"] != version or not isinstance(init["capabilities"]["tools"], dict):
        raise ValueError("Unexpected handshake")
    tools = listing["tools"]
    names = {t["name"] for t in tools}
    if len(names) != len(tools) or any(t["inputSchema"]["type"] != "object" for t in tools):
        raise ValueError("Duplicate or malformed tools")
    if status.get("isError") is not False:
        raise ValueError(status)
    health = json.loads(status["content"][0]["text"])
    expected = {"desktop_backend_status"}
    if health["desktop"]["available"]:
        expected.update("desktop_status desktop_screen window_list window_screen".split())
        if sys.platform != "darwin":
            expected.update(["window_mouse", "window_key"])
        if sys.platform == "win32":
            expected.add("window_type")
        if not quiet:
            expected.update(["desktop_focus", "desktop_mouse", "desktop_key"])
            if sys.platform != "linux" or Path("/usr/bin/xdotool").is_file():
                expected.add("desktop_type")
    if health["accessibility"]["available"]:
        expected.update(["accessibility_status", "accessibility_windows", "accessibility_apps"])
        if not quiet:
            expected.add("accessibility_launch")
        if sys.platform == "win32" or os.getenv("NCU_PLATFORM_PYTHON"):
            expected.update(["accessibility_tree", "accessibility_invoke", "accessibility_set_value"])
            if not quiet:
                expected.add("accessibility_activate")
    if names != expected:
        raise ValueError(f"Unexpected tool set difference: {names ^ expected}")
    for group in ("desktop", "accessibility"):
        count = sum(n.startswith("accessibility_") == (group == "accessibility")
                    for n in names - {"desktop_backend_status"})
        if count != (health[group].get("tools") or 0):
            raise ValueError(f"Inconsistent count for {group}")
    print(f"background_only={quiet}: validated {len(names)} tools")


if __name__ == "__main__":
    for mode in (False, True):
        check(sys.argv[1], mode)
