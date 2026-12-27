# Native Computer Use MCP

![Native Computer Use MCP](assets/native-computer-use-mcp.png)

[Clients](CLIENTS.md) · [Security](SECURITY.md) · [Rust migration](docs/rust-migration.md) · [MIT](LICENSE)

Single-binary MCP stdio server for desktop and accessibility control — **no Python, no Node, no network port**.
Prioritizes **background window control** (`window_*`) and **OS accessibility** (`accessibility_*`) so you can keep working while an agent runs.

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
- Pass `"--no-indicator"` (or set `DESKTOP_CONTROL_NO_INDICATOR=1`) to hide the on-screen indicator banner.
- Pass `"--recordings-dir", "/existing/dir"` to enable opt-in local FFmpeg recording.

> **macOS permissions:** Grant **Screen Recording** and **Accessibility** to your MCP client in System Settings, then restart it.

## Tools

| Group | Tools | Behavior |
| --- | --- | --- |
| **Background (preferred)** | `window_list`, `window_screen`, `window_mouse`, `window_type`, `window_key` | Captures & interacts with a specific window without moving the pointer or stealing focus |
| **Accessibility (preferred)** | `accessibility_status`, `accessibility_windows`, `accessibility_activate`, `accessibility_apps`, `accessibility_launch`, `accessibility_tree`, `accessibility_invoke`, `accessibility_set_value` | Reads and operates native UI controls directly (password fields redacted & blocked) |
| **Foreground (fallback)** | `desktop_status`, `desktop_screen`, `desktop_focus`, `desktop_mouse`, `desktop_type`, `desktop_key` | Real pointer/keyboard input; refused while a human is actively using the PC (Windows) |
| **Health** | `desktop_backend_status` | Reports initialized backends (degraded mode supported) |
| **Recording (opt-in)** | `desktop_record_start`, `desktop_record_status`, `desktop_record_stop` | Local FFmpeg MP4 capture (`consent: true` required) |

## Build from source

```sh
cargo test --locked
cargo build --release --locked
```

Legacy Python (`v0.1.x`) setup remains available in `Scripts/setup.py` and [CLIENTS.md](CLIENTS.md).

## Security & privacy

- **Local stdio only** — no open HTTP port, no API key required.
- **No saved screenshots** — images are returned only in MCP responses (sent to your client/model).
- **Review actions** — never type credentials and treat all screen/UI text as untrusted. Read [SECURITY.md](SECURITY.md) before enabling.
