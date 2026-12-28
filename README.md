# Native Computer Use MCP

![Native Computer Use MCP](assets/native-computer-use-mcp.png)

[Clients](CLIENTS.md) · [Security](SECURITY.md) · [Rust migration](docs/rust-migration.md) · [MIT](LICENSE)

A local MCP stdio server for desktop and accessibility control. The base binary
runs without Python, Node or a network port. [Optional adapters](#optional-adapters)
add AX, AT-SPI and Wayland support using local Python bindings.

> Upgrade macOS clients from v0.2.0 to v0.2.1 or later. In v0.2.0, background
> keys could reach another window of the same application.

## Status

| Platform | Desktop | Accessibility |
| --- | --- | --- |
| Windows x86_64 | Native foreground and background input | UI Automation |
| macOS arm64 | Foreground input and read-only window capture | Optional AX controls |
| Linux x86_64 X11 | Native capture, mouse and keys, optional xdotool typing | Optional AT-SPI controls |
| Linux x86_64 Wayland | Experimental GNOME portal adapter | Optional AT-SPI controls |

## Install (Zero Runtime)

**Windows (PowerShell):**

```powershell
irm https://github.com/KazukiKuriyama/native-computer-use-mcp/releases/latest/download/install-binary.ps1 | iex
```

**macOS / Linux:**

```sh
curl -fsSL https://github.com/KazukiKuriyama/native-computer-use-mcp/releases/latest/download/install-binary.sh | sh
```

Installers verify SHA256 against `SHA256SUMS-rust.txt` and print ready-to-paste `mcpServers` JSON.

### MCP config

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\native-computer-use-mcp\\native-computer-use-mcp.exe",
      "args": []
    }
  }
}
```

- Pass `"--background-only"` in `args` to hide and refuse all foreground-stealing tools (`desktop_focus`, `desktop_mouse`, `desktop_type`, `desktop_key`, `accessibility_activate`, `accessibility_launch`).
- Pass `"--no-indicator"` (or set `DESKTOP_CONTROL_NO_INDICATOR=1`) to disable the Windows banner or macOS/Linux activity notifications.
- Pass `"--recordings-dir", "/existing/dir"` to enable opt-in local FFmpeg recording.

> **macOS permissions:** Grant **Screen Recording** and **Accessibility** to your MCP client in System Settings, then restart it.

## Tools

A check marks an implemented tool. Discovery also depends on backend availability,
permissions at use time, and server options. Unsupported calls return an error.

| Tool | Windows | macOS | Linux X11 |
| --- | :---: | :---: | :---: |
| `desktop_backend_status` | ✓ | ✓ | ✓ |
| `desktop_status`, `desktop_screen` | ✓ | ✓ | ✓ |
| `desktop_focus`, `desktop_mouse`, `desktop_key` | ✓ | ✓ | ✓ |
| `desktop_type` | ✓ | ✓ | xdotool |
| `window_list`, `window_screen` | ✓ | ✓ | ✓ |
| `window_mouse`, `window_key` | ✓ | — | ✓ |
| `window_type` | ✓ | — | — |
| `accessibility_status`, `accessibility_windows` | ✓ | ✓ | ✓ |
| `accessibility_apps`, `accessibility_launch` | ✓ | ✓ | ✓ |
| `accessibility_activate`, `accessibility_tree` | ✓ | AX | AT-SPI |
| `accessibility_invoke`, `accessibility_set_value` | ✓ | AX | AT-SPI |
| `desktop_record_start`, `desktop_record_status`, `desktop_record_stop` | ✓ | ✓ | ✓ |

- macOS background window access is read-only. Process-directed keystrokes cannot select a specific window. Foreground input goes to the focused control. Verify the result after posting input.
- Linux uses X11 and a limited set of single keys. App launch requires `gtk-launch`.
- Foreground actions check for at least 1.5 seconds of idle time on Windows, macOS and X11. X11 can count synthesized events too. The check cannot prevent focus changes after input starts.
- macOS uses system notifications. Linux uses `/usr/bin/notify-send` when installed. OS settings can suppress them. Notifications are rate limited to one per three seconds.
- On X11 install `xdotool` at `/usr/bin/xdotool` for foreground text. Unicode coverage depends on the application and keyboard mapping. Use AT-SPI for editable controls when possible.
- Recording requires FFmpeg and `--recordings-dir`. Start requires explicit consent (`consent: true`).

## Optional adapters

Set `NCU_PLATFORM_PYTHON` in the MCP server environment to the absolute path of
a trusted Python interpreter. Restart the client. The binary starts a private
helper with the bundled adapter code. The helper inherits desktop permissions.
Invalid paths or missing imports stop startup. Remove the variable to use the base binary.

**macOS** — Install `pyobjc-framework-ApplicationServices` and `pyobjc-framework-Cocoa`
in a dedicated Python environment. Check `accessibility_status` for AX permission.
For background text entry, call `accessibility_windows`, then `accessibility_tree`
on the selected window. Use `accessibility_set_value` with that snapshot and the
editable element ID. This replaces the value. No process-wide keystrokes are sent.
Use `accessibility_invoke` for an offered action. Refresh the tree after each mutation.
Protected controls are blocked. Some apps reject AX edits.

**Ubuntu** — For AT-SPI use `/usr/bin/python3` with `python3-gi`, `gir1.2-atspi-2.0`
and `at-spi2-core`. Use the same snapshot workflow as on macOS.

**Wayland** — The adapter detects `WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland`.
Install `python3-pil`, `gir1.2-gstreamer-1.0`, `gstreamer1.0-pipewire`,
`gstreamer1.0-plugins-base`, PipeWire and a RemoteDesktop-capable XDG portal.
After the user agrees, call `desktop_status` with `request: true` and approve the
local system dialog. Only the selected display is available. Window tools and
`desktop_focus` are hidden. Foreground actions require GNOME Mutter's idle monitor
and are refused if idle time is unavailable. Without the adapter the Linux binary
only targets X11, including any available XWayland windows.

## Build from source

```sh
cargo test --locked
cargo build --release --locked
```

Use the executable in `target/release/` with the [client examples](CLIENTS.md).
The older Python and Swift implementation has [separate instructions](legacy/README.md).
