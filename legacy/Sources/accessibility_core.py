import math
import time
import uuid


class Accessibility:
    def __init__(self, backend):
        self.backend = backend
        self.snapshot = None
        self.windows = {}
        self.apps = {}

    def call(self, name, args):
        if not isinstance(args, dict):
            raise ValueError("Expected an arguments object.")
        api = self.backend
        if name == "accessibility_status":
            return api.status()
        if name == "accessibility_apps":
            raw_query = args.get("query")
            if not isinstance(raw_query, str) or len(raw_query) > 150:
                raise ValueError("query must be a string up to 150 characters.")
            query = raw_query.casefold()
            matches = [(key, str(title), app) for key, title, app in api.apps()
                       if title and query in str(title).casefold()][:100]
            self.apps = {key: app for key, _, app in matches}
            return {"apps": [{"id": key, "name": title} for key, title, _ in matches]}
        if name == "accessibility_launch":
            app_id = args.get("app")
            if not isinstance(app_id, str):
                raise ValueError("app must be a string.")
            app = self.apps.get(app_id)
            if app is None:
                raise ValueError("Search for the application before launching it.")
            self.snapshot = None
            api.launch(app)
            return {"launched": True}
        if name == "accessibility_windows":
            listed = [(uuid.uuid4().hex, title, window) for _, title, window in api.windows()]
            self.windows = {key: window for key, _, window in listed}
            return {"windows": [{"id": key, "title": title} for key, title, _ in listed]}
        if name in {"accessibility_tree", "accessibility_activate"}:
            self.snapshot = None
            window_id = args.get("window")
            if not isinstance(window_id, str):
                raise ValueError("window must be a string.")
            window = self.windows.get(window_id)
            if window is None:
                raise ValueError("Window unavailable. List windows again.")
            if name == "accessibility_activate":
                api.activate(window)
                return {"activated": True}
            nodes, refs = [], []
            pending = [(window, None, 0)]
            while pending and len(nodes) < 200:
                element, parent, depth = pending.pop()
                try:
                    role, label, actions, protected = api.describe(element)
                except Exception:
                    if parent is None:
                        raise
                    continue
                role_text = str(role or "")
                label_text = str(label or "")
                action_list = [str(a) for a in (actions or []) if a]
                index = len(nodes)
                nodes.append({"id": index, "parent": parent, "role": role_text,
                              "name": "" if protected else label_text[:240],
                              "actions": [] if protected else action_list})
                refs.append((element, protected, action_list))
                if depth < 12 and not protected:
                    try:
                        children = api.children(element)
                    except Exception:
                        continue
                    pending.extend((child, index, depth + 1) for child in reversed(children[:200]))
            token = uuid.uuid4().hex
            self.snapshot = token, time.monotonic(), refs
            return {"snapshot": token, "nodes": nodes, "node_limit": 200, "depth_limit": 12}

        if self.snapshot is None:
            raise ValueError("Read a fresh accessibility tree first.")
        token, timestamp, refs = self.snapshot
        if not isinstance(args.get("snapshot"), str) or args["snapshot"] != token or time.monotonic() - timestamp > 60:
            raise ValueError("Stale accessibility snapshot.")
        index = args.get("element")
        if type(index) is not int or not 0 <= index < len(refs):
            raise ValueError("Unknown element ID.")
        element, protected, actions = refs[index]
        if protected or api.describe(element)[3]:
            raise ValueError("Protected controls cannot be modified.")
        self.snapshot = None
        if name == "accessibility_invoke":
            action = args.get("action")
            if not isinstance(action, str) or action not in actions:
                raise ValueError("Action was not offered by the control.")
            api.invoke(element, action)
        else:
            value = args.get("value")
            if isinstance(value, bool) or not isinstance(value, (str, int, float)):
                raise ValueError("Value must be a string or finite number.")
            if isinstance(value, str):
                if "\0" in value or len(value) > 4096:
                    raise ValueError("Value must be at most 4096 characters without NUL.")
            else:
                try:
                    finite = math.isfinite(value)
                except OverflowError:
                    finite = False
                if not finite:
                    raise ValueError("Value must be finite.")
            api.set_value(element, value)
        return {"applied": True, "refresh_required": True}
