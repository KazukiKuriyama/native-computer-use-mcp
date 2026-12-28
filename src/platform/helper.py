"""Private, session-scoped adapter for the optional system Python bindings."""
import json
import sys
import types


def load(name, source):
    module = sys.modules[name] = types.ModuleType(name)
    exec(compile(source, name, "exec"), module.__dict__)
    return module


def dispatch(name, args):
    if "portal" in sources and name in {
        "desktop_mouse", "desktop_type", "desktop_key", "accessibility_activate", "accessibility_launch"
    }:
        # A portal grant alone does not mean the user has stopped working.
        from gi.repository import Gio, GLib
        try:
            idle, = desktop.backend.bus.call_sync(
                "org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core",
                "org.gnome.Mutter.IdleMonitor", "GetIdletime", None, GLib.VariantType.new("(t)"),
                Gio.DBusCallFlags.NONE, 1500, None).unpack()
        except GLib.Error as exc:
            raise RuntimeError("Cannot verify Wayland idle time. Foreground action refused.") from exc
        if idle < 1500:
            raise RuntimeError("Wait for 1.5 seconds of idle time before foreground input.")
    if name.startswith("accessibility_"):
        return access.call(name, args)
    return desktop.call(name, args)


sources = json.loads(sys.stdin.readline())
core = load("accessibility_core", sources["core"])
adapter = load("accessibility_adapter", sources["access"])
access = core.Accessibility(adapter.Mac() if sys.platform == "darwin" else adapter.Linux())
if "desktop" in sources:
    desktop = load("desktop", sources["desktop"]).Desktop()
    desktop.backend = load("wayland_backend", sources["portal"]).Wayland()
print('{"ready":true}', flush=True)
for line in sys.stdin:
    try:
        name, args = json.loads(line)
        reply = json.dumps({"result": dispatch(name, args)}, allow_nan=False)
    except Exception as exc:
        reply = json.dumps({"error": str(exc)})
    print(reply, flush=True)
