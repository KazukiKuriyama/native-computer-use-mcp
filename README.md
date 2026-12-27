# Native Computer Use MCP

![Native Computer Use MCP with accessibility tools for macOS, Windows and Linux](assets/native-computer-use-mcp.png)

[Setup examples](CLIENTS.md) · [Security](SECURITY.md) · [MIT](LICENSE)

Give a local AI agent accessibility and whole-desktop tools over a single MCP stdio connection on macOS, Windows and Linux.
Start with a blank document and ask the agent to inspect the screen, type a sentence and check the result.
No separate network service or API key is required by this server.

## Install

### Run directly with `uvx` (recommended on Windows, no system Python changes)

If you have [`uv`](https://docs.astral.sh/uv/) installed, it automatically downloads Python 3.12 in an isolated environment without changing your system Python:

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "uvx",
      "args": ["--from", "git+https://github.com/KazukiKuriyama/native-computer-use-mcp", "native-computer-use-mcp"]
    }
  }
}
```

### Quick install from GitHub Release (no git required)

Requires [`uv`](https://docs.astral.sh/uv/) (recommended on macOS/Windows so your system Python is untouched) or Python 3.12 or later. On Linux, install the OS desktop packages under [Linux](#linux) first so the distribution's system Python has AT-SPI2 support.

**macOS / Linux:**

```sh
curl -fsSL https://github.com/KazukiKuriyama/native-computer-use-mcp/releases/latest/download/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://github.com/KazukiKuriyama/native-computer-use-mcp/releases/latest/download/install.ps1 | iex
```

The installer downloads the latest GitHub Release archive, verifies its SHA256 checksum against `SHA256SUMS.txt`, extracts it to `~/.local/share/native-computer-use-mcp` (or `%LOCALAPPDATA%\native-computer-use-mcp` on Windows), sets up the environment, and prints ready-to-paste `mcpServers` JSON for any local stdio MCP client.

To automatically register with a supported harness CLI, pass one of the registration flags:

- **Antigravity**: `... | sh -s -- --register-agy`
- **Claude Code**: `... | sh -s -- --register-claude`
- **OpenAI Codex CLI**: `... | sh -s -- --register-codex`

To pin a specific release tag, set `NATIVE_COMPUTER_USE_VERSION=v0.1.1` before running the installer. On macOS, grant **Accessibility** and **Screen Recording** in System Settings, then restart your client.

### Install from source

```sh
git clone https://github.com/KazukiKuriyama/native-computer-use-mcp.git
cd native-computer-use-mcp
python3 Scripts/setup.py
```

Use `py -3.12 Scripts/setup.py` on Windows, and optionally pass `--register-agy`, `--register-claude`, or `--register-codex`.

## Architecture

```mermaid
flowchart LR
    Client["Any Local stdio MCP Client\nClaude / Codex / Antigravity\nVS Code / Cline / OpenCode / etc."]
    Server["full_server.py\nUnified MCP Server\n(local stdio, no HTTP)"]

    Desk["Whole-Desktop (6 tools)\nmacOS: Swift (SCK / CGEvent)\nWindows: Win32 / mss\nLinux: X11 / Wayland"]
    A11y["Accessibility (8 tools)\nmacOS: AXUIElement\nWindows: UI Automation\nLinux: AT-SPI2"]
    Rec["Recording (3 tools, opt-in)\nLocal FFmpeg -> MP4\n(--recordings-dir + consent)"]
    Health["Status (1 tool)\ndesktop_backend_status"]

    Client <-->|"MCP stdio"| Server
    Server <--> Desk
    Server <--> A11y
    Server --> Rec
    Server --> Health
```

If either the whole-desktop backend or the accessibility backend fails to initialize, `Sources/full_server.py` continues serving the healthy backend and reports the status via `desktop_backend_status`.

### Visual control indicator

While the agent is executing desktop or accessibility actions, the server shows a click-through on-screen indicator (on macOS, a glowing cyan screen border and a top-center `AI Controlling Desktop` pill badge excluded from screenshots; on Windows/Linux, a compact top-center status banner) and automatically hides it after actions finish. Set `DESKTOP_CONTROL_NO_INDICATOR=1` to disable it.

## Which harnesses lack built-in desktop control?

Documentation reviewed **2026-12-27**. The following official tool lists describe narrower capabilities.
I could not verify a built-in tool combining OS-wide screenshots, pointer and keyboard control
across native applications in these products. Browser automation alone does not cover that task.
This is a non-exhaustive list. Features vary by version, platform, rollout and extensions.

| Harness | Documented scope | Local MCP configuration |
| --- | --- | --- |
| [Google Antigravity](https://antigravity.google/docs/commands/browser/) | Chrome browser automation | [MCP servers](https://antigravity.google/docs/mcp/?tab=ide) |
| [OpenCode](https://opencode.ai/docs/tools/) | Development tools, shell and files | [Local MCP](https://opencode.ai/docs/mcp-servers/) |
| [VS Code Copilot Agent](https://code.visualstudio.com/docs/agents/run/tools) | Editor, terminal and integrated browser | [mcp.json](https://code.visualstudio.com/docs/agents/reference/mcp-configuration) |
| [Cline](https://docs.cline.bot/cline-overview) | Files, commands and browser | [MCP settings](https://docs.cline.bot/mcp/mcp-overview) |

These are candidates for the server. Only the original macOS version's tool discovery in Antigravity
has been checked with a live client. The client must run local stdio tools on the computer you want
to control and pass MCP image results to a vision-capable model for visual feedback.
An agent running in a remote workspace may see a different desktop or none.

**Privacy** — The server sends screenshots and app or window names to your client, which may forward
them to a model provider. It does not save screenshots. Input goes to the real desktop.
Close sensitive windows, review each action and never type credentials. Treat screen content
as untrusted. Read [SECURITY.md](SECURITY.md) before enabling access.

## Features & Platform Setup

### Accessibility tools

The server calls the platform accessibility APIs directly. Use `accessibility_windows`
to choose a window, then `accessibility_tree` to find its controls. Use that tree's
snapshot ID and node ID with `accessibility_invoke` or `accessibility_set_value`.
The server supports actions and value changes exposed by the control, without
moving the pointer. Refresh the tree after each change. Some apps expose limited
or incomplete accessibility data. `accessibility_status` checks the OS interface.
`desktop_backend_status` shows which backends initialized so you can diagnose
a failed backend while continuing to use the other one.

### Recording

Install FFmpeg with libx264 support, and add `--recordings-dir /existing/folder`
to the installer or server command. On macOS, list FFmpeg's AVFoundation devices
and set `DESKTOP_CONTROL_SCREEN_DEVICE` in the MCP environment to the index of the
desired display. The Windows recorder uses GDI and the Linux recorder requires X11.
Use `desktop_record_start` with explicit consent, check `desktop_record_status`,
and save with `desktop_record_stop`. The server records video without audio,
returns local file paths and attempts to finalize active captures on normal shutdown.

### Platform setup

#### macOS 14+

Install Xcode Command Line Tools with `xcode-select --install` if needed.

```sh
make install
echo "$HOME/.local/bin/desktop-control-mcp"
```

Use the printed path as your command with no arguments. Run `desktop_status` with
`{"request":true}` for the initial permission prompts. Allow Screen Recording for capture
and Accessibility for input in Privacy & Security. Restart the client and check again.
Existing installations registered under the previous name keep working. Avoid registering both.

#### Windows (PowerShell)

Use Python 3.12 and a logged-in, non-elevated desktop. Secure desktops and elevated apps
can block input. Windows may require manual activation of a window.

```powershell
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
Resolve-Path .\.venv\Scripts\python.exe, .\Sources\desktop.py
```

#### Linux

Ubuntu 24.04 is tested in CI. On other distributions use equivalents for Python 3.12,
venv support, AT-SPI2, X11, `xdotool` and `wmctrl`. For example, Fedora installs the
X11 tools and accessibility service with `sudo dnf install xdotool wmctrl at-spi2-core`.
Package names and availability depend on the distribution. Run inside a logged-in desktop
session with the session bus available. Commands below use Ubuntu package names.

```sh
sudo apt install python3-venv python3-gi gir1.2-atspi-2.0 at-spi2-core xdotool wmctrl
python3 -m venv --system-site-packages .venv
.venv/bin/python -m pip install -r requirements.txt
realpath -s .venv/bin/python Sources/desktop.py
```

**X11** supports all six tools. **Wayland is experimental** and requires the following additional
setup using the system Python. Use a new virtual environment with access to distro packages.

```sh
sudo apt install python3-gi gir1.2-gstreamer-1.0 gstreamer1.0-pipewire gstreamer1.0-plugins-base xdg-desktop-portal-gnome
/usr/bin/python3 -m venv --system-site-packages .venv-wayland
.venv-wayland/bin/python -m pip install -r requirements.txt
realpath -s .venv-wayland/bin/python Sources/desktop.py
```

Run `desktop_status` with `{"request":true}` and approve a monitor and input in the
[desktop portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html).
The portal must support RemoteDesktop and ScreenCast. One selected monitor is available.
Wayland does not expose window enumeration or title-based focus here. Click a visible window
or activate it manually. Keyboard input can affect any focused app. Reconnect after display changes.
Live portal capture and input remain unverified.

## Connect and test

Use the [client examples](CLIENTS.md). For Windows and Ubuntu use the first printed path
as the command and the second as its sole argument. Restart your client, list the tools,
then open a blank document on the target desktop and try this prompt.

> Take a screenshot. If an empty document is focused, type “Hello, desktop!”.
> Check the result with another screenshot. Do not save or send anything.

## Tools

### Whole-desktop tools

| Tool | Arguments and behavior |
| --- | --- |
| `desktop_status` | Check session or permissions and list available apps or windows where supported. Optional `request` defaults to false. |
| `desktop_screen` | Capture one JPEG up to 1600 pixels wide. Optional integer `display` uses a macOS display ID or a 1-based index on Windows and Ubuntu. |
| `desktop_focus` | Set `app` to an exact running app name or bundle ID on macOS, or a unique window title on Windows or X11. |
| `desktop_mouse` | `action` is `move`, `click`, `double_click`, `right_click`, `drag` or `scroll`. Supply integer `x`, `y`. Drag needs `endX`, `endY`. Scroll needs `lines` (1–100, use negative for down). |
| `desktop_type` | Unicode `text` up to 4096 UTF-16 units. Input methods, keyboard layouts and apps may change the result. |
| `desktop_key` | `key` such as `ctrl+s`, `cmd+shift+p`, `enter` or `left`. Use platform shortcuts. |
| `desktop_backend_status` | Report initialization state of the desktop, accessibility, and recording backends. |

### Accessibility tools

| Tool | Arguments and behavior |
| --- | --- |
| `accessibility_status` | Check the OS accessibility interface (AX / UI Automation / AT-SPI) and permission. |
| `accessibility_windows` | List accessible windows and return session-scoped IDs. |
| `accessibility_activate` | Bring a listed `window` to the foreground. |
| `accessibility_apps` | Search installed applications by `query`. |
| `accessibility_launch` | Launch an `app` ID returned by `accessibility_apps`. |
| `accessibility_tree` | Read control names, roles, and actions for a `window`, returning a `snapshot` token. |
| `accessibility_invoke` | Invoke an `action` on `element` in the latest `snapshot`. |
| `accessibility_set_value` | Set a string or numeric `value` on `element` in the latest `snapshot` without moving the pointer. |

### Optional recording tools (`--recordings-dir`)

| Tool | Arguments and behavior |
| --- | --- |
| `desktop_record_start` | Start local FFmpeg screen recording (requires `consent: true`, optional `fps` 1–60). |
| `desktop_record_status` | Show recording state, exit code, and local output path. |
| `desktop_record_stop` | Stop and finalize the active local recording. |

Mouse coordinates start at the top left of the last screenshot in this connection.
Capture again after changes. Coordinates expire after 60 seconds.

## Verification status by use case

Every row below distinguishes **verified** checks from **unverified** items. No claim is made of universal superiority across all workflows.

| Use case / capability | macOS | Windows | Linux (Ubuntu 24.04 CI / X11) | Linux (Wayland) |
| --- | --- | --- | --- | --- |
| MCP stdio handshake, 15-tool discovery & routing (`Tests/full_server.py`) | Verified (CI & local) | Verified (CI) | Verified (CI) | Unverified live |
| Partial-backend degraded mode (`Tests/degraded.py`) | Verified (CI & local) | Verified (CI) | Verified (CI) | Unverified live |
| Accessibility status & app search (`accessibility_status`, `accessibility_apps`) | Verified (live Antigravity: AX `authorized: true`, app search verified) | Verified (`accessibility_status` in CI); app launch unverified | Verified (`accessibility_status` in CI); app launch unverified | Unverified live |
| Accessibility tree, control invoke & Japanese `set_value` on blank window | Verified (live macOS Cocoa test window: tree, Japanese `set_value`, `AXPress`) | Unverified live UIA action (unit-tested in `Tests/accessibility.py`) | Verified (`Tests/atspi_gui.py` in CI: tree, `"みかん"`, button invoke) | Unverified live |
| Window discovery, focus, screen capture, click, ASCII typing & key on blank window | Capture & click verified live on macOS; `desktop_type`/`desktop_key` unverified live | Verified (`Tests/gui.py` in CI) | Verified (`Tests/gui.py` in CI) | Unverified live (mocked portal in `Tests/portal.py`) |
| Japanese typing via `desktop_type` & multi-window launch/switching | Unverified (`set_value` Japanese verified; `desktop_type` Japanese unverified) | Unverified | Unverified (`set_value` Japanese verified; `desktop_type` Japanese unverified) | Unverified |
| Screen recording lifecycle (consent, start/stop, cleanup) | Verified live on macOS (FFmpeg `avfoundation` H.264 MP4) & mocked (`Tests/recording.py`) | Mock-verified (`Tests/recording.py`); live FFmpeg unverified | Mock-verified (`Tests/recording.py`); live FFmpeg unverified | Not supported (X11 required) |
| Multi-monitor, background arbitrary key input, post-recording editing, real-world latency/success-rate benchmark | Unverified | Unverified | Unverified | Unverified |

## Development and removal

[CI](https://github.com/KazukiKuriyama/native-computer-use-mcp/actions) checks MCP communication on all
three platforms and exercises capture, clicks, typing, keys, and AT-SPI accessibility actions in isolated Windows and Linux X11 sessions.
See [contributing](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md).
To uninstall, remove the client entry, restart the client, remove the installed binary or virtual
environment and review any OS permissions you granted. This is an independent project.
