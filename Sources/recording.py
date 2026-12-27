"""Local, opt-in screen recording via FFmpeg."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import anyio
from mcp import types


def tool(name, description, properties=None, required=None):
    return types.Tool(
        name=name, description=description,
        inputSchema={
            "type": "object", "properties": properties or {},
            "required": required or [], "additionalProperties": False,
        },
    )


TOOLS = [
    tool("desktop_record_start",
         "Start recording the real desktop to a new local file. Ask the user before recording.",
         {"consent": {"type": "boolean", "const": True},
          "fps": {"type": "integer", "minimum": 1, "maximum": 60}}, ["consent"]),
    tool("desktop_record_status", "Show the state and local path of this connection's recording."),
    tool("desktop_record_stop", "Stop and keep this connection's recording."),
]


def result(data, error=False):
    return types.CallToolResult(
        isError=error, content=[types.TextContent(type="text", text=json.dumps(data))]
    )


class Recorder:
    def __init__(self, ffmpeg: str, directory: Path, env):
        self.ffmpeg = ffmpeg
        self.directory = directory
        self.env = os.environ.copy() | env
        self.output = None
        self.process = None

    def input_args(self, fps):
        if sys.platform == "win32":
            return ["-f", "gdigrab", "-framerate", str(fps), "-i", "desktop"]
        if sys.platform == "darwin":
            device = self.env.get("DESKTOP_CONTROL_SCREEN_DEVICE")
            if not device or not device.isdecimal():
                raise RuntimeError("Set DESKTOP_CONTROL_SCREEN_DEVICE to the FFmpeg display device index.")
            return ["-f", "avfoundation", "-framerate", str(fps), "-i", f"{device}:none"]
        display = self.env.get("DISPLAY")
        if not display:
            raise RuntimeError("Recording requires a local X11 DISPLAY.")
        return ["-f", "x11grab", "-framerate", str(fps), "-i", display]

    async def stop(self):
        process = self.process
        if process is None:
            return
        # Keep the process reference until it has exited, including on cancellation.
        with anyio.CancelScope(shield=True):
            if process.returncode is None and process.stdin is not None:
                try:
                    await process.stdin.send(b"q\n")
                except (anyio.BrokenResourceError, anyio.ClosedResourceError):
                    pass
            with anyio.move_on_after(10):
                await process.wait()
            if process.returncode is None:
                process.kill()
                await process.wait()
            code = process.returncode
            await process.aclose()
            self.process = None
        if code != 0 or self.output is None or not self.output.is_file():
            raise RuntimeError("Recording failed; see ffmpeg.log in the capture folder.")

    async def call(self, name, args):
        if name == "desktop_record_status":
            return result({"active": self.process is not None and self.process.returncode is None,
                           "exit_code": self.process.returncode if self.process else None,
                           "path": str(self.output) if self.output else None})
        if name == "desktop_record_stop":
            if self.process is None:
                raise ValueError("There is no active recording.")
            await self.stop()
            return result({"active": False, "path": str(self.output)})
        if args.get("consent") is not True:
            raise ValueError("Explicit consent is required before recording.")
        if self.process is not None:
            raise ValueError("Stop the previous recording first.")
        input_args = self.input_args(args.get("fps", 30))
        folder = Path(tempfile.mkdtemp(prefix="desktop-recording-", dir=self.directory))
        self.output = folder / "capture.mp4"
        with (folder / "ffmpeg.log").open("wb") as log:
            self.process = await anyio.open_process([
                self.ffmpeg, "-hide_banner", "-loglevel", "warning", "-n",
                *input_args, "-an", "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
                str(self.output)
            ], env=self.env, stdout=subprocess.DEVNULL, stderr=log)
        await anyio.sleep(0.4)
        if self.process.returncode is not None:
            await self.stop()
            raise RuntimeError("Recorder exited during startup.")
        return result({"active": True, "path": str(self.output)})

    async def close(self):
        try:
            await self.stop()
        except RuntimeError as exc:
            print(f"Recording cleanup failed: {exc}", file=sys.stderr)
