# Contributing

For a security issue, follow [SECURITY.md](SECURITY.md). For bugs and feature
requests, open an issue with a minimal example using fictitious data.

1. Fork the repository and branch from the latest main.
2. Follow the setup for your platform in [README.md](README.md).
3. Document platform differences in the README. Keep stdout for protocol output.
4. Run `cargo test --locked` and `cargo build --locked`, then run
   `python3 Scripts/check_stdio.py target/debug/native-computer-use-mcp`
   (use the .exe on Windows). Run legacy checks from `legacy/`.
5. Describe what you tested and any untested platforms in a pull request.
   The GUI tests are reserved for disposable hosted runners.

Keep pull requests focused. Do not include private logs, screen captures, tokens,
or generated binaries. Contributions are licensed under the [MIT license](LICENSE).
Please follow the [code of conduct](CODE_OF_CONDUCT.md).

## Releases for maintainers

After merging to main, update your local main and verify that the version in both
servers matches the intended release. Push a lightweight tag in the form `vMAJOR.MINOR.PATCH`
on the tested commit. CI runs the macOS, Windows and Ubuntu jobs again. Only the
release job has permission to publish, and only for a tag that still points at
the tested commit in main's history. A rerun leaves existing releases unchanged.
If tests fail, inspect the logs and fix the issue before tagging a new version.
