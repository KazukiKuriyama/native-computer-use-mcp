"""Check discovery and routing through both real child processes."""

from datetime import timedelta
import json
import os
from pathlib import Path
import sys

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]
INHERIT_ENV = (
    "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE", "DBUS_SESSION_BUS_ADDRESS", "AT_SPI_BUS_ADDRESS",
    "XDG_DATA_DIRS", "XDG_DATA_HOME", "XDG_CONFIG_DIRS",
    "NO_AT_BRIDGE", "GTK_MODULES", "LANG", "LC_ALL", "LC_CTYPE",
)


async def test():
    env = {key: os.environ[key] for key in INHERIT_ENV if key in os.environ}
    command = StdioServerParameters(
        command=sys.executable,
        args=[str(ROOT / "Sources/full_server.py")],
        env=env or None,
    )
    async with stdio_client(command) as streams:
        async with ClientSession(*streams, read_timeout_seconds=timedelta(seconds=30)) as client:
            await client.initialize()
            catalogue = {t.name: t for t in (await client.list_tools()).tools}
            assert {
                "desktop_status", "desktop_screen", "desktop_mouse", "desktop_backend_status",
                "accessibility_status", "accessibility_windows", "accessibility_tree",
                "accessibility_invoke", "accessibility_set_value",
            } <= catalogue.keys(), sorted(catalogue)
            health_res = await client.call_tool("desktop_backend_status", {})
            assert not health_res.isError and health_res.content
            health = json.loads(health_res.content[0].text)
            assert health["desktop"]["available"] and health["accessibility"]["available"], health
            stale = await client.call_tool("desktop_mouse", {"x": 1, "y": 1, "action": "move"})
            assert stale.isError and "desktop_screen first" in stale.content[0].text
            status = await client.call_tool("accessibility_status", {})
            assert not status.isError and status.content, status
            print(f"Discovered {len(catalogue)} tools and verified both routes")


if __name__ == "__main__":
    anyio.run(test)
