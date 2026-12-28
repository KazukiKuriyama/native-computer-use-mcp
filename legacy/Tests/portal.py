"""Run inside dbus-run-session without access to a real user's desktop."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "Sources"))
from wayland_backend import Wayland, Gst

portal = Wayland()
assert "request=true" in portal.status(False)
assert Gst.ElementFactory.find("pipewiresrc")
try:
    portal.displays()
except RuntimeError:
    pass
else:
    raise AssertionError("A portal session must require consent")
events = []
portal.notify = lambda *args: events.append(args)
portal.key(["ctrl"], "a")
assert [e[-1] for e in events] == [1, 1, 0, 0]
assert events[0][-2] == events[-1][-2]
portal.type_text("日")
assert events[-1][-2] == 0x1000000 + ord("日")

events.clear()
portal.type_text("Aa")
assert [(event[-2], event[-1]) for event in events] == [
    (0xffe1, 1), (ord("a"), 1), (ord("a"), 0), (0xffe1, 0),
    (ord("a"), 1), (ord("a"), 0),
]
