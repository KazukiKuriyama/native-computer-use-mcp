"""Exercise direct UI actions on a disposable X11 GTK window."""

import os
from pathlib import Path
import subprocess
import sys

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]


async def main():
    if os.getenv("GITHUB_ACTIONS") != "true":
        raise SystemExit("Run only in an isolated CI desktop")
    with subprocess.Popen([sys.executable, str(ROOT / "Tests/gtk_fixture.py")]) as fixture:
        try:
            # The SDK only inherits selected variables by default.
            environ = {
                k: os.environ[k]
                for k in (
                    "DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "AT_SPI_BUS_ADDRESS",
                    "XAUTHORITY", "XDG_RUNTIME_DIR", "LANG", "LC_ALL", "LC_CTYPE",
                )
                if k in os.environ
            }
            async with stdio_client(StdioServerParameters(
                command=sys.executable, args=[str(ROOT / "Sources/full_server.py")], env=environ
            )) as streams:
                async with ClientSession(*streams) as session:
                    await session.initialize()

                    async def call(name, **arguments):
                        import json
                        response = await session.call_tool("accessibility_" + name, arguments)
                        assert not response.isError, response
                        return json.loads(response.content[0].text)

                    with anyio.fail_after(15):
                        while True:
                            windows = (await call("windows"))["windows"]
                            window = next((w for w in windows if w["title"] == "Native Desktop MCP Test Window"), None)
                            if window:
                                break
                            await anyio.sleep(0.25)
                    tree = await call("tree", window=window["id"])
                    entry = next(n for n in tree["nodes"] if n["name"] == "Fixture input")
                    await call("set_value", snapshot=tree["snapshot"], element=entry["id"], value="みかん")
                    tree = await call("tree", window=window["id"])
                    button = next(n for n in tree["nodes"] if n["name"] == "Fixture button")
                    assert button["actions"]
                    await call("invoke", snapshot=tree["snapshot"], element=button["id"],
                               action=button["actions"][0])
                    with anyio.fail_after(5):
                        while True:
                            tree = await call("tree", window=window["id"])
                            if any(n["name"] == "Clicked: みかん" for n in tree["nodes"]):
                                break
                            await anyio.sleep(0.1)
                    print("AT-SPI window enumeration, tree, Japanese value and button action verified")
        finally:
            fixture.terminate()
            try:
                fixture.wait(timeout=5)
            except subprocess.TimeoutExpired:
                fixture.kill()


if __name__ == "__main__":
    anyio.run(main)
