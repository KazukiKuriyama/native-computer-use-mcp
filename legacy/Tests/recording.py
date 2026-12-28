"""Consent and recording lifecycle tests without desktop capture."""
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from unittest.mock import AsyncMock, patch

import anyio

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "Sources"))
from recording import Recorder


class FixtureRecorder(Recorder):
    def input_args(self, fps):
        return ["-i", "test-fixture"]


async def main():
    with TemporaryDirectory() as directory:
        recorder = FixtureRecorder("ffmpeg", Path(directory), {})
        process = AsyncMock()
        process.returncode = None
        process.stdin = AsyncMock()

        async def start(args, **kwargs):
            Path(args[-1]).write_bytes(b"synthetic recording")
            return process

        async def wait():
            process.returncode = 0

        process.wait.side_effect = wait
        with patch("anyio.open_process", side_effect=start) as launcher:
            try:
                await recorder.call("desktop_record_start", {})
            except ValueError:
                assert not launcher.called
            else:
                raise AssertionError("Started without consent")
            for bad_fps in (True, 0, 61, "30"):
                try:
                    await recorder.call("desktop_record_start", {"consent": True, "fps": bad_fps})
                except ValueError:
                    assert not launcher.called
                else:
                    raise AssertionError(f"Started with invalid fps: {bad_fps!r}")
            await recorder.call("desktop_record_start", {"consent": True})
            assert recorder.output.is_file() and recorder.process is process
            await recorder.close()
            process.stdin.send.assert_awaited_once_with(b"q\n")
            assert recorder.process is None


if __name__ == "__main__":
    anyio.run(main)
