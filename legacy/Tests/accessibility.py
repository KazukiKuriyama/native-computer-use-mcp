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
        return ["button", "protected", "nameless"] if element == "root" else []

    def describe(self, element):
        label = None if element == "nameless" else element
        return "test", label, ["activate"], element == "protected"

    def invoke(self, element, action):
        self.calls.append((element, action))

    def set_value(self, element, value):
        self.calls.append((element, value))


native = NativeFixture()
server = Accessibility(native)
window = server.call("accessibility_windows", {})["windows"][0]["id"]
tree = server.call("accessibility_tree", {"window": window})
assert tree["nodes"][2]["name"] == "" and not tree["nodes"][2]["actions"]
assert tree["nodes"][3]["name"] == ""
try:
    server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 2, "action": "activate"})
except ValueError:
    assert not native.calls
else:
    raise AssertionError("A protected control was actionable")
for bad_value in (True, "x" * 4097, "a\0b", float("nan"), 10**400):
    try:
        server.call("accessibility_set_value", {"snapshot": tree["snapshot"], "element": 1, "value": bad_value})
    except ValueError:
        pass
    else:
        raise AssertionError(f"Invalid value was accepted: {bad_value!r}")
    # Snapshot should still be valid after input validation error? No, snapshot is cleared before set_value validation,
    # so refresh for the next case.
    tree = server.call("accessibility_tree", {"window": window})
server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 1, "action": "activate"})
assert native.calls == [("button", "activate")]
try:
    server.call("accessibility_invoke", {"snapshot": tree["snapshot"], "element": 1, "action": "activate"})
except ValueError:
    assert len(native.calls) == 1
else:
    raise AssertionError("An expired handle was accepted")
