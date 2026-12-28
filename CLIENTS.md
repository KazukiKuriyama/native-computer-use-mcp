# Connect the Rust binary

[Install the server](README.md#install-zero-runtime) and copy the absolute executable
path printed by the installer. For a local build, use the executable in
`target/release/`. Replace USER in the examples. Keep client approval prompts enabled.

| Platform | Default executable |
| --- | --- |
| macOS | `/Users/USER/.local/bin/native-computer-use-mcp` |
| Linux | `/home/USER/.local/bin/native-computer-use-mcp` |
| Windows | `C:\Users\USER\AppData\Local\native-computer-use-mcp\native-computer-use-mcp.exe` |

## Claude Desktop, Claude Code, Cline and Antigravity

Merge the entry into your existing MCP configuration. Escape backslashes in Windows JSON.

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "/Users/USER/.local/bin/native-computer-use-mcp",
      "args": ["--background-only"]
    }
  }
}
```

## Codex CLI

Add to `~/.codex/config.toml`.

```toml
[mcp_servers.desktop-control]
command = "/Users/USER/.local/bin/native-computer-use-mcp"
args = ["--background-only"]
```

## VS Code

Merge into `.vscode/mcp.json`.

```json
{
  "servers": {
    "desktop-control": {
      "type": "stdio",
      "command": "C:\\Users\\USER\\AppData\\Local\\native-computer-use-mcp\\native-computer-use-mcp.exe",
      "args": ["--background-only"]
    }
  }
}
```

## OpenCode

```json
{
  "mcp": {
    "desktop-control": {
      "type": "local",
      "command": ["/home/USER/.local/bin/native-computer-use-mcp", "--background-only"],
      "enabled": true
    }
  }
}
```

## Verify the connection

Restart the client and call `desktop_backend_status`. Compare discovered tools with
the [platform table](README.md#tools). The examples hide foreground controls.
Remove `--background-only` to enable supported foreground tools. On macOS this
allows real keyboard input to the focused control. Check focus before each action.

For the older Python and Swift implementation see [legacy setup](legacy/README.md).
