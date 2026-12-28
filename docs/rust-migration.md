# Rust Single-Binary Migration Status

Goal: replace the multi-process Python + Swift stack with a single zero-runtime Rust binary
(`native-computer-use-mcp`) on Windows, macOS, and Linux, prioritizing **background window control**
so humans can keep using the computer uninterrupted.

## Status

| Phase | Scope | Status |
| --- | --- | --- |
| Phase 1 | `Cargo.toml`, MCP stdio JSON-RPC 2.0 server, platform-filtered tool schemas, 60s TTL guards, FFmpeg recording manager | Done (verified) |
| Phase 2 | Windows native backend: Win32 `SendInput`/GDI/`EnumWindows`, background `window_*` (`PrintWindow` + `PostMessage`), human-first idle guard + cursor restore, `--background-only` mode, COM `IUIAutomation` + `shell:AppsFolder` app discovery, UTF-16 click-through capture-excluded indicator | Done (612 KB `.exe`, 14/14 unit tests, live stdio verified) |
| Phase 3 | macOS native backend (direct CoreGraphics / CoreFoundation / ApplicationServices FFI, zero extra crates: display & background window capture, foreground `CGEvent` input only, AX status, `.app` search/launch) | Done (verifying in `macos-15` CI) |
| Phase 4 | Linux native backend (pure-Rust `x11rb` X11: display & background window capture, EWMH windows/focus, XTEST/`SendEvent` input, `.desktop` app search/launch) | Done (verifying in `ubuntu-24.04` CI) |
| Phase 5 | Release cutover: publish prebuilt single binaries + `SHA256SUMS-rust.txt` + zero-runtime `install-binary.{sh,ps1}` from `.github/workflows/rust.yml` | Done (ready for next tag) |

## Dependency Footprint (Windows Release)

- Direct crates: `base64`, `image` (JPEG only), `serde`, `serde_json`, `windows` (Win32/COM feature-gated)
- No Python, no Node, no HTTP framework, no OpenSSL, no PowerShell subprocesses
- Background priority enforced via:
  1. `initialize.instructions` directing agents to prefer `window_*` and `accessibility_*`
  2. Human-first idle guard (`GetLastInputInfo`) refusing foreground input while the user is active
  3. Optional `--background-only` flag hiding and refusing all foreground-stealing tools
