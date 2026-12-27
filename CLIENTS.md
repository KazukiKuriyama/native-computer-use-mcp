# Client setup / クライアント別設定

[Install first](README.md#install) · [インストール手順](README.ja.md#インストール)

Merge only the relevant entry into your existing settings. Replace paths with the
absolute paths from installation. For Python, put the interpreter in the command
and the script in the arguments. In OpenCode use one array for both. For macOS
use only the binary. Restart the client and check tool discovery.

For the [full server](README.md#full-server), use the virtual environment’s Python and
`Sources/full_server.py` on every OS. For example, in an MCP client using `mcpServers`:

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "/home/USER/native-desktop-mcp/.venv/bin/python",
      "args": ["/home/USER/native-desktop-mcp/Sources/full_server.py"]
    }
  }
}
```

The full server exposes the desktop and accessibility tools together. The examples below
show the lightweight connection and each client's configuration layout.

既存の設定に対象の項目だけを追加し、パスは手元の絶対パスに置き換えてください。
Python 版は仮想環境の Python とスクリプトの順で指定します。OpenCode は両方を配列に入れます。
macOS 版では実行ファイルだけを指定します。再起動して6つのツールを確認してください。

## [OpenCode](https://opencode.ai/docs/mcp-servers/)

`opencode.json` · Ubuntu X11

```json
{
  "mcp": {
    "desktop-control": {
      "type": "local",
      "command": ["/home/USER/native-desktop-mcp/.venv/bin/python", "/home/USER/native-desktop-mcp/Sources/desktop.py"],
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
      "command": "C:\\Users\\USER\\native-desktop-mcp\\.venv\\Scripts\\python.exe",
      "args": ["C:\\Users\\USER\\native-desktop-mcp\\Sources\\desktop.py"]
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

For any local stdio client, start with `desktop_status` and leave automatic approval disabled.
モデルが画像を受け取れるかも確認してください。自動承認は無効のまま使ってください。
