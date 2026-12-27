# Security policy

The latest published release receives fixes. Upgrade before retesting a problem.

## Report privately

Use [GitHub private vulnerability reporting](https://github.com/KazukiKuriyama/native-computer-use-mcp/security/advisories/new).
Include the version or commit, OS and session type, the smallest safe reproduction,
expected behavior and impact. Use synthetic data. Remove tokens, window titles,
screenshots, private paths and personal information. Please coordinate disclosure
with the maintainer before posting details publicly.

## Trust boundary

Only connect a client you trust. The server accepts requests from its parent over
stdio and has no independent user confirmation step. It can read desktop content
and send input with the permissions of your session. Never run as administrator
or root. Keep client approval prompts enabled, especially for typing and shortcuts.
Screen content can contain malicious instructions. Never use the tools for secrets.
A change in keyboard focus may send input to a different window.

If you see unexpected activity, stop the client and server, remove the MCP entry
and review desktop permissions. Treat information already returned to the client
according to that client's retention and sharing policies.
