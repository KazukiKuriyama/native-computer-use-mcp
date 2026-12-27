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
         {"consent": {"type": "boolean", "description": "Must be true after explicit user confirmation."},
          "fps": {"type": "integer", "minimum": 1, "maximum": 60}}, ["consent"]),
    tool("desktop_record_status", "Show the state and local path of this connection's recording."),
    tool("desktop_record_stop", "Stop and keep this connection's recording."),
]


def result(data, error=False):
    return types.CallToolResult(
        isError=error, content=[types.TextContent(type="text", text=json.dumps(data))]
    )


SAFE_ENV = {
    "HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER", "TMPDIR",
    "SYSTEMROOT", "WINDIR", "COMSPEC", "TEMP", "TMP", "USERPROFILE",
    "APPDATA", "LOCALAPPDATA", "DESKTOP_CONTROL_SCREEN_DEVICE",
}


class Recorder:
    def __init__(self, ffmpeg: str, directory: Path, env):
        self.ffmpeg = ffmpeg
        self.directory = directory
        base = {k: v for k, v in os.environ.items() if k in SAFE_ENV}
        self.env = base | env
        self.output = None
        self.process = None

    def input_args(self, fps):
        if sys.platform == "win32":
            return ["-f", "gdigrab", "-framerate", str(fps), "-i", "desktop"]
        if sys.platform == "darwin":
            device = self.env.get("DESKTOP_CONTROL_SCREEN_DEVICE")
            if not device or not (device.isascii() and device.isdigit()):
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
            with anyio.move_on_after(10):
                if process.returncode is None and process.stdin is not None:
                    try:
                        await process.stdin.send(b"q\n")
                    except (anyio.BrokenResourceError, anyio.ClosedResourceError, OSError):
                        pass
                await process.wait()
            if process.returncode is None:
                try:
                    process.kill()
                except (ProcessLookupError, PermissionError):
                    pass
                with anyio.move_on_after(5):
                    await process.wait()
            code = process.returncode
            await process.aclose()
            self.process = None
        if code != 0 or self.output is None or not self.output.is_file():
            raise RuntimeError("Recording failed; see ffmpeg.log in the capture folder.")

    async def call(self, name, args):
        args = args or {}
        if name == "desktop_record_status":
            return result({"active": self.process is not None and self.process.returncode is None,
                           "exit_code": self.process.returncode if self.process else None,
                           "path": str(self.output) if self.output else None})
        if name == "desktop_record_stop":
            if self.process is None:
                raise ValueError("There is no active recording.")
            await self.stop()
            return result({"active": False, "path": str(self.output)})
        if name != "desktop_record_start":
            raise ValueError(f"Unknown recording tool: {name}")
        if args.get("consent") is not True:
            raise ValueError("Explicit consent is required before recording.")
        if self.process is not None:
            raise ValueError("Stop the previous recording first.")
        fps = args.get("fps", 30)
        if type(fps) is not int or not 1 <= fps <= 60:
            raise ValueError("fps must be an integer between 1 and 60.")
        input_args = self.input_args(fps)
        folder = Path(tempfile.mkdtemp(prefix="desktop-recording-", dir=self.directory))
        output = folder / "capture.mp4"
        try:
            with (folder / "ffmpeg.log").open("wb") as log:
                self.process = await anyio.open_process([
                    self.ffmpeg, "-hide_banner", "-loglevel", "warning", "-n",
                    *input_args, "-an", "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                    "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
                    str(output)
                ], env=self.env, stdout=subprocess.DEVNULL, stderr=log)
        except Exception:
            for item in folder.iterdir():
                item.unlink(missing_ok=True)
            folder.rmdir()
            raise
        self.output = output
        try:
            await anyio.sleep(0.4)
        except BaseException:
            await self.close()
            raise
        if self.process.returncode is not None:
            await self.close()
            raise RuntimeError("Recorder exited during startup; see ffmpeg.log in the capture folder.")
        return result({"active": True, "path": str(self.output)})

    async def close(self):
        try:
            await self.stop()
        except RuntimeError as exc:
            print(f"Recording cleanup failed: {exc}", file=sys.stderr)
