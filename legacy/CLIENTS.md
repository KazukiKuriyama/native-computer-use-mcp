# Client setup

[Install first](README.md#setup)

Merge only the relevant entry into your existing settings. Replace paths with the
absolute paths from installation. For Python, put the interpreter in the command
and the script in the arguments. In OpenCode use one array for both. For macOS
use only the binary. Restart the client and check tool discovery.

For the [full server](README.md#setup), the simplest configuration on Windows uses
[`uvx`](https://docs.astral.sh/uv/), which manages Python 3.12 automatically without
touching your system Python:

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "uvx",
      "args": ["--from", "git+https://github.com/KazukiKuriyama/native-computer-use-mcp#subdirectory=legacy", "native-computer-use-mcp"]
    }
  }
}
```

Or use the virtual environment’s Python and `Sources/full_server.py` on every OS:

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "/home/USER/native-computer-use-mcp/.venv/bin/python",
      "args": ["/home/USER/native-computer-use-mcp/Sources/full_server.py"]
    }
  }
}
```

The full server exposes the desktop and accessibility tools together. The examples below
show the lightweight connection and each client's configuration layout.

## [OpenCode](https://opencode.ai/docs/mcp-servers/)

`opencode.json` · Ubuntu X11

```json
{
  "mcp": {
    "desktop-control": {
      "type": "local",
      "command": ["/home/USER/native-computer-use-mcp/.venv/bin/python", "/home/USER/native-computer-use-mcp/Sources/desktop.py"],
      "enabled": true
    }
  }
}
```

## [VS Code Copilot Agent](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)

`mcp.json` · Windows

```json
{
  "servers": {
    "desktop-control": {
      "type": "stdio",
      "command": "C:\\Users\\USER\\native-computer-use-mcp\\.venv\\Scripts\\python.exe",
      "args": ["C:\\Users\\USER\\native-computer-use-mcp\\Sources\\desktop.py"]
    }
  }
}
```

## [Cline](https://docs.cline.bot/mcp/mcp-overview) / [Antigravity](https://antigravity.google/docs/mcp/?tab=ide)

`mcpServers` · macOS

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "/Users/USER/.local/bin/desktop-control-mcp",
      "args": []
    }
  }
}
```

Antigravity CLI · macOS

```sh
agy mcp add desktop-control "$HOME/.local/bin/desktop-control-mcp"
```

## Claude Desktop / Claude Code

Claude Code CLI (full server):

```sh
claude mcp add desktop-control -- \
  /path/to/native-computer-use-mcp/.venv/bin/python \
  /path/to/native-computer-use-mcp/Sources/full_server.py
```

`claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "/path/to/native-computer-use-mcp/.venv/bin/python",
      "args": ["/path/to/native-computer-use-mcp/Sources/full_server.py"]
    }
  }
}
```

## OpenAI Codex CLI

`~/.codex/config.toml` (local stdio):

```toml
[mcp_servers.desktop-control]
command = "/path/to/native-computer-use-mcp/.venv/bin/python"
args = ["/path/to/native-computer-use-mcp/Sources/full_server.py"]
```

For any local stdio client, start with `desktop_status` and leave automatic approval disabled.
