"""Private, session-scoped adapter for the optional system Python bindings."""
import json
import sys
import types


def load(name, source):
    module = sys.modules[name] = types.ModuleType(name)
    exec(compile(source, name, "exec"), module.__dict__)
    return module


def dispatch(name, args):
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
