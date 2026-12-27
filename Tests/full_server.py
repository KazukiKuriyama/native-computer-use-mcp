"""Check discovery and routing through both real child processes."""

from datetime import timedelta
from pathlib import Path
import sys

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]


async def test():
    command = StdioServerParameters(
        command=sys.executable,
        args=[str(ROOT / "Sources/full_server.py")],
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
            stale = await client.call_tool("desktop_mouse", {"x": 1, "y": 1, "action": "move"})
            assert stale.isError and "desktop_screen first" in stale.content[0].text
            status = await client.call_tool("accessibility_status", {})
            assert not status.isError and status.content
            print(f"Discovered {len(catalogue)} tools and verified both routes")


if __name__ == "__main__":
    anyio.run(test)
