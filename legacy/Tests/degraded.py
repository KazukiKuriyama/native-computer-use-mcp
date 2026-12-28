"""Launch the full server with one deliberately unavailable backend."""

import json
from pathlib import Path
import sys

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = """
import sys
from pathlib import Path
sys.path.insert(0, str(Path.cwd() / "Sources"))
import anyio
from full_server import ROOT, make_server, serve
anyio.run(serve, make_server(ROOT / ".build/desktop-control-mcp", accessibility_script=ROOT / "nonexistent.py"))
"""


async def main():
    async with stdio_client(StdioServerParameters(
        command=sys.executable, args=["-c", FIXTURE], cwd=str(ROOT)
    )) as streams:
        async with ClientSession(*streams) as session:
            await session.initialize()
            names = {t.name for t in (await session.list_tools()).tools}
            assert "desktop_screen" in names and "accessibility_tree" not in names
            response = await session.call_tool("desktop_backend_status", {})
            health = json.loads(response.content[0].text)
            assert health["desktop"]["available"]
            assert not health["accessibility"]["available"]
            assert not health["recording"]["enabled"]
            mouse = await session.call_tool("desktop_mouse", {"x": 1, "y": 1, "action": "move"})
            assert mouse.isError and "desktop_screen first" in mouse.content[0].text


if __name__ == "__main__":
    anyio.run(main)
