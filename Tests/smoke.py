"""Exercise stdio with no captures, prompts or input events."""
import json
import subprocess
import sys

requests = []


def request(method, **params):
    number = len(requests)
    requests.append(dict(jsonrpc="2.0", id=number, method=method, params=params))
    return number


init = request("initialize", protocolVersion="2025-06-18", capabilities={},
               clientInfo={"name": "smoke", "version": "1"})
requests.append(dict(jsonrpc="2.0", method="notifications/initialized"))
ping = request("ping")
listing = request("tools/list")
unknown = request("unknown")
cases = [
    ("desktop_status", {"request": 1}, "Invalid argument"),
    ("desktop_screen", [], "Expected an arguments object"),
    ("desktop_screen", {"display": False}, "Invalid argument"),
    ("desktop_key", {}, "missing argument"),
    ("desktop_type", {"text": 23}, "Invalid argument"),
    ("desktop_focus", {"app": "example", "extra": ""}, "Invalid argument"),
    ("desktop_mouse", {"action": "move", "x": 1, "y": 2}, "desktop_screen first"),
    ("unknown", {}, "Unknown tool"),
]
errors = {request("tools/call", name=name, arguments=args): expected
          for name, args, expected in cases}
result = subprocess.run(sys.argv[1:], text=True, check=True, timeout=15,
                        input="".join(json.dumps(r) + "\n" for r in requests),
                        stdout=subprocess.PIPE)
responses = [json.loads(line) for line in result.stdout.splitlines()]
assert [r["id"] for r in responses] == [r["id"] for r in requests if "id" in r]
by_id = {r["id"]: r for r in responses}
assert by_id[init]["result"]["protocolVersion"] == "2025-06-18"
assert by_id[ping]["result"] == {}
assert by_id[unknown]["error"]["code"] == -32601
tools = by_id[listing]["result"]["tools"]
assert {t["name"] for t in tools} == {c[0] for c in cases[:-1]}
for i, message in errors.items():
    reply = by_id[i]["result"]
    assert reply["isError"] and message in reply["content"][0]["text"], reply
print("Passed MCP handshake, ping, discovery and error handling")
