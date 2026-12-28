"""Expose native desktop and accessibility tools over one MCP connection."""

import argparse
from contextlib import AsyncExitStack, asynccontextmanager
from datetime import timedelta
import os
from pathlib import Path
import shutil
import sys

import anyio
from mcp import ClientSession, StdioServerParameters, types
from mcp.client.stdio import stdio_client
from mcp.server.lowlevel import Server
from mcp.server.stdio import stdio_server

from indicator import Indicator, describe_action
from recording import Recorder, TOOLS as RECORDING_TOOLS, result, tool

SOURCES_DIR = Path(__file__).resolve().parent
ROOT = SOURCES_DIR.parent
VERSION = "0.1.2"
DISPLAY_ENV = {
    "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE", "DBUS_SESSION_BUS_ADDRESS", "AT_SPI_BUS_ADDRESS",
    "XDG_DATA_DIRS", "XDG_DATA_HOME", "XDG_CONFIG_DIRS",
    "NO_AT_BRIDGE", "GTK_MODULES", "LANG", "LC_ALL", "LC_CTYPE",
}
ACCESSIBILITY_SCRIPT = SOURCES_DIR / "accessibility.py"


async def connect(stack, command, args, env):
    streams = await stack.enter_async_context(stdio_client(
        StdioServerParameters(command=str(command), args=args, env=env)
    ))
    session = await stack.enter_async_context(ClientSession(
        *streams, read_timeout_seconds=timedelta(seconds=150)
    ))
    return session


async def discover(session):
    items = []
    cursor = None
    seen = set()
    while True:
        params = types.PaginatedRequestParams(cursor=cursor) if cursor else None
        page = await session.list_tools(params=params)
        items.extend(page.tools)
        cursor = page.nextCursor
        if not cursor:
            return items
        if cursor in seen:
            raise RuntimeError("Repeated cursor in MCP tool catalogue")
        seen.add(cursor)


async def load_backend(stack, command, args, env, required=()):
    async with AsyncExitStack() as connection:
        session = await connect(connection, command, args, env)
        with anyio.fail_after(15):
            await session.initialize()
            catalogue = await discover(session)
        missing = set(required) - {entry.name for entry in catalogue}
        if missing:
            raise RuntimeError(f"Missing required tools: {sorted(missing)}")
        if len({entry.name for entry in catalogue}) != len(catalogue):
            raise RuntimeError("Duplicate tool names")
        # Transfer cleanup ownership after successful initialization.
        stack.push_async_callback(connection.pop_all().aclose)
        return session, catalogue


def make_server(desktop_binary, recordings_dir=None, accessibility_script=ACCESSIBILITY_SCRIPT):
    env = {key: value for key, value in os.environ.items() if key in DISPLAY_ENV}

    @asynccontextmanager
    async def lifespan(_):
        async with AsyncExitStack() as stack:
            if sys.platform == "darwin":
                desktop = (desktop_binary, [])
            else:
                desktop = (sys.executable, [str(SOURCES_DIR / "desktop.py")])
            entries = {}
            health = {}
            for label, command, args, child_env, required in (
                ("desktop", *desktop, env, ()),
                ("accessibility", sys.executable, [str(accessibility_script)], env, ("accessibility_status",)),
            ):
                try:
                    backend, catalogue = await load_backend(stack, command, args, child_env, required)
                    overlap = {item.name for item in catalogue} & entries.keys()
                    if overlap:
                        raise RuntimeError(f"Duplicate MCP tools: {sorted(overlap)}")
                except Exception as exc:
                    print(f"{label} backend did not initialize: {exc}", file=sys.stderr)
                    health[label] = {"available": False, "error": "Unable to initialize; see server stderr"}
                    continue
                entries.update({item.name: (item, backend) for item in catalogue})
                health[label] = {"available": True, "tools": len(catalogue)}
            status = tool("desktop_backend_status", "Report which desktop backends are available.")
            entries[status.name] = status, None
            recorder = None
            wayland = sys.platform == "linux" and (
                env.get("XDG_SESSION_TYPE") == "wayland" or env.get("WAYLAND_DISPLAY")
            )
            ffmpeg = shutil.which("ffmpeg") if recordings_dir is not None else None
            if ffmpeg and not wayland:
                recorder = Recorder(ffmpeg, recordings_dir, env)
                stack.push_async_callback(recorder.close)
                entries.update({entry.name: (entry, None) for entry in RECORDING_TOOLS})
            health["recording"] = {"enabled": recorder is not None}
            if recordings_dir is not None and wayland:
                health["recording"]["reason"] = "FFmpeg screen capture on Linux requires X11."
            if recordings_dir is not None and not ffmpeg and not wayland:
                health["recording"]["reason"] = "FFmpeg was not found on PATH."
            if sys.platform == "darwin" and desktop_binary.is_file():
                indicator_cmd = [str(desktop_binary), "--indicator"]
            else:
                indicator_cmd = [sys.executable, str(SOURCES_DIR / "indicator.py")]
            from recording import SAFE_ENV
            indicator_env = {k: v for k, v in os.environ.items() if k in SAFE_ENV} | env
            indicator = Indicator(indicator_cmd, indicator_env)
            await indicator.start()
            stack.push_async_callback(indicator.close)
            health["indicator"] = {"enabled": indicator.enabled}
            yield entries, anyio.Lock(), health, recorder, anyio.Lock(), indicator

    server = Server("desktop-control-mcp", version=VERSION, lifespan=lifespan)

    @server.list_tools()
    async def list_tools():
        entries, _, _, _, _, _ = server.request_context.lifespan_context
        return [tool for tool, _ in entries.values()]

    @server.call_tool()
    async def call_tool(name, arguments):
        entries, lock, health, recorder, recording_lock, indicator = server.request_context.lifespan_context
        arguments = arguments or {}
        if name == "desktop_backend_status":
            return result(health)
        if name not in entries:
            return types.CallToolResult(isError=True, content=[
                types.TextContent(type="text", text=f"Unknown tool: {name}")
            ])
        _, backend = entries[name]
        if recorder is not None and backend is None:
            async with recording_lock:
                return await recorder.call(name, arguments)
        label = describe_action(name, arguments)
        async with lock:
            if label:
                await indicator.show(label)
            try:
                return await backend.call_tool(name, arguments)
            finally:
                if label:
                    await indicator.idle()

    return server


async def serve(server):
    async with stdio_server() as (read, write):
        await server.run(read, write, server.create_initialization_options())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop-binary", type=Path, default=ROOT / ".build/desktop-control-mcp")
    parser.add_argument("--recordings-dir", type=Path,
                        help="Enable recording tools and store recordings in this existing directory.")
    args = parser.parse_args()
    if args.recordings_dir is not None and not args.recordings_dir.is_dir():
        parser.error("--recordings-dir must point to an existing directory.")
    if sys.platform == "darwin" and not args.desktop_binary.is_file():
        print("Run make build or set --desktop-binary to enable native macOS tools.", file=sys.stderr)
    directory = args.recordings_dir.resolve() if args.recordings_dir else None
    anyio.run(serve, make_server(args.desktop_binary.resolve(), directory))


if __name__ == "__main__":
    main()
