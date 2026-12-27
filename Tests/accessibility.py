"""Verify accessibility routing and handle lifetime with a synthetic window."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "Sources"))
from accessibility import Accessibility


class NativeFixture:
    def __init__(self):
        self.calls = []

    def windows(self):
        return [("window1", "Test window", "root")]

    def children(self, element):
        return ["button", "protected"] if element == "root" else []

    def describe(self, element):
        return "test", element, ["activate"], element == "protected"

    def invoke(self, element, action):
        self.calls.append((element, action))


native = NativeFixture()
server = Accessibility(native)
window = server.call("accessibility_windows", {})["windows"][0]["id"]
tree = server.call("accessibility_tree", {"window": window})
assert tree["nodes"][2]["name"] == "" and not tree["nodes"][2]["actions"]
try:
    server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 2, "action": "activate"})
except ValueError:
    assert not native.calls
else:
    raise AssertionError("A protected control was actionable")
server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 1, "action": "activate"})
assert native.calls == [("button", "activate")]
try:
    server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 1, "action": "activate"})
except ValueError:
    assert len(native.calls) == 1
else:
    raise AssertionError("An expired handle was accepted")
