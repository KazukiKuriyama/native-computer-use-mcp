# Native Computer Use MCP

![Native Computer Use MCP](assets/native-computer-use-mcp.png)

[Clients](CLIENTS.md) · [Security](SECURITY.md) · [Rust migration](docs/rust-migration.md) · [MIT](LICENSE)

Single-binary MCP stdio server for desktop and accessibility control — **no Python, no Node, no network port**.
Inspect windows on all three platforms. Windows supports background text input and UI Automation.
See the [tool matrix](#tools) before choosing a platform.

> This table describes the source on this branch. The v0.2.0 binaries predate
> platform filtering. On macOS those binaries can send background keys to the
> wrong window of the same app. Build from source for the corrected behavior.

## Status

| Platform | Status |
| --- | --- |
| **Windows** (`x86_64`) | **Full native backend** — verified (612 KB `.exe`, background `window_*`, UI Automation, human-first guard) |
| **macOS** (`arm64`) | **Single-binary preview** — CI build & stdio verified (full AX tree parity coming next) |
| **Linux** (`x86_64`, X11) | **Single-binary preview** — CI build & stdio verified (`x11rb`; AT-SPI2 tree coming next) |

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
- Pass `"--no-indicator"` (or set `DESKTOP_CONTROL_NO_INDICATOR=1`) to hide the Windows indicator banner.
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
| `desktop_type` | ✓ | ✓ | — |
| `window_list`, `window_screen` | ✓ | ✓ | ✓ |
| `window_mouse`, `window_key` | ✓ | — | ✓ |
| `window_type` | ✓ | — | — |
| `accessibility_status`, `accessibility_windows` | ✓ | ✓ | ✓ |
| `accessibility_apps`, `accessibility_launch` | ✓ | ✓ | ✓ |
| `accessibility_activate`, `accessibility_tree` | ✓ | — | — |
| `accessibility_invoke`, `accessibility_set_value` | ✓ | — | — |
| `desktop_record_start`, `desktop_record_status`, `desktop_record_stop` | ✓ | ✓ | ✓ |

- macOS background window access is read-only. Process-directed keystrokes cannot select a specific window. Foreground input goes to the focused control. Verify the result after posting input.
- Linux uses X11 and a limited set of single keys. App launch requires `gtk-launch`.
- Only Windows has the human activity guard. Some apps ignore background events.
- Recording requires FFmpeg and `--recordings-dir`. Start requires explicit consent (`consent: true`).

## Build from source

```sh
cargo test --locked
cargo build --release --locked
```

Use the executable in `target/release/` with the [client examples](CLIENTS.md).
The older Python and Swift implementation has [separate instructions](legacy/README.md).
