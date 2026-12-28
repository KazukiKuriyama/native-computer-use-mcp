"""Install the full server in this checkout and optionally register it with an MCP client."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import venv

ROOT = Path(__file__).resolve().parents[1]


def require(name):
    executable = shutil.which(name)
    if not executable:
        raise SystemExit(f"Install {name} and add it to PATH, then run setup again.")
    return executable


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--register-agy", action="store_true",
                        help="Add or update the desktop-control MCP entry in Antigravity.")
    parser.add_argument("--register-claude", action="store_true",
                        help="Add or update the desktop-control MCP entry in Claude Code (user scope).")
    parser.add_argument("--register-codex", action="store_true",
                        help="Add or update the desktop-control MCP entry in OpenAI Codex CLI.")
    parser.add_argument("--recordings-dir", type=Path,
                        help="Enable recording tools with this existing local directory.")
    options = parser.parse_args()
    uv = shutil.which("uv") if sys.platform != "linux" else None
    if not uv and sys.version_info < (3, 12):
        parser.error("Install uv (https://docs.astral.sh/uv/) or use Python 3.12 or later.")
    if sys.platform not in {"darwin", "linux", "win32"}:
        parser.error("This platform is unsupported.")
    if options.recordings_dir is not None and not options.recordings_dir.is_dir():
        parser.error("--recordings-dir must point to an existing directory.")
    agy = require("agy") if options.register_agy else None
    claude = require("claude") if options.register_claude else None
    codex = require("codex") if options.register_codex else None
    wayland = sys.platform == "linux" and (
        os.getenv("XDG_SESSION_TYPE") == "wayland" or os.getenv("WAYLAND_DISPLAY")
    )
    directory = ROOT / (".venv-wayland" if wayland else ".venv")
    if sys.platform == "linux":
        try:
            import gi
            gi.require_version("Atspi", "2.0")
            from gi.repository import Atspi
        except (ImportError, ValueError) as exc:
            parser.error(f"Use distro Python with python3-gi and AT-SPI installed: {exc}")
    if wayland:
        try:
            import gi
            gi.require_version("Gst", "1.0")
            from gi.repository import Gst
            Gst.init(None)
            if Gst.ElementFactory.find("pipewiresrc") is None:
                raise RuntimeError("Missing PipeWire GStreamer source")
        except (ImportError, ValueError, RuntimeError) as exc:
            parser.error(f"Run with the distro Python and install the Wayland dependencies in README.md: {exc}")
    if sys.platform == "darwin":
        run(require("make"), "build")
    if sys.platform == "linux" and not wayland:
        require("xdotool")
        require("wmctrl")
    python = directory / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    requirements = ["-r", "requirements-full.txt"]
    if sys.platform != "darwin":
        requirements.extend(["-r", "requirements.txt"])
    if uv:
        run(uv, "venv", "--python", "3.12", str(directory))
        run(uv, "pip", "install", "--python", str(python), *requirements)
    else:
        venv.EnvBuilder(
            with_pip=True, symlinks=os.name != "nt", system_site_packages=sys.platform == "linux"
        ).create(directory)
        run(str(python), "-m", "pip", "install", *requirements)
    args = [str(ROOT / "Sources/full_server.py")]
    if options.recordings_dir:
        args.extend(["--recordings-dir", str(options.recordings_dir.resolve())])
    if agy:
        run(agy, "mcp", "add", "desktop-control", "--", str(python), *args)
    if claude:
        run(claude, "mcp", "add", "-s", "user", "desktop-control", "--", str(python), *args)
    if codex:
        run(codex, "mcp", "add", "desktop-control", "--", str(python), *args)
    print(json.dumps({"mcpServers": {"desktop-control": {
        "command": str(python), "args": args,
    }}}, indent=2))


if __name__ == "__main__":
    main()
