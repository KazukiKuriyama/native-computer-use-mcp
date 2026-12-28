# Platform implementation

See the [tool matrix and setup](../README.md#tools) for current support.

The Rust server handles stdio, discovery, argument checks, foreground policy,
recording and per-session state. Windows uses Win32 and UI Automation. macOS
uses CoreGraphics. Linux uses x11rb with XTEST and the Screen Saver extension.
X11 text entry uses xdotool via stdin.

With `NCU_PLATFORM_PYTHON`, a private Python child handles AX or AT-SPI and,
in Wayland sessions, the XDG portal. Its source is embedded at compile time
from shared modules under `legacy/Sources`. Keep those files in source checkouts.
The child owns native element handles, enforces snapshot expiry and rejects
protected controls. The Rust process still filters discovery and direct calls.
No Python installation is needed for the base tool set.

The [legacy server](../legacy/README.md) and installers are distributed separately.
