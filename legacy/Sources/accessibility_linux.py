"""Linux AT-SPI adapter, usable independently of the display server."""

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib


class Linux:
    def __init__(self):
        Atspi.init()
        if hasattr(Atspi, "set_timeout"):
            Atspi.set_timeout(2000, 5000)

    def status(self):
        return {"api": "AT-SPI", "windows": len(self.windows())}

    def windows(self):
        desktop = Atspi.get_desktop(0)
        if desktop is None:
            raise RuntimeError("AT-SPI desktop unavailable. Check the session accessibility bus.")
        windows = []
        for app in self.children(desktop):
            try:
                pid = app.get_process_id()
                app_windows = self.children(app)
            except GLib.Error:
                continue
            for index, window in enumerate(app_windows):
                try:
                    title = window.get_name() or ""
                except GLib.Error:
                    continue
                windows.append((f"{pid}:{index}:{title}", title, window))
        return windows

    def apps(self):
        return [(app.get_id(), app.get_display_name(), app) for app in Gio.AppInfo.get_all()
                if app.get_id() and app.should_show()]

    def launch(self, app):
        if not app.launch([], None):
            raise RuntimeError("The desktop rejected the application launch.")

    def activate(self, window):
        component = window.get_component_iface()
        if not component or not component.grab_focus():
            raise RuntimeError("The window manager rejected the focus request.")

    def children(self, element):
        try:
            count = min(200, max(0, element.get_child_count()))
        except GLib.Error:
            return []
        found = []
        for i in range(count):
            try:
                child = element.get_child_at_index(i)
            except GLib.Error:
                continue
            if child is not None:
                found.append(child)
        return found

    def describe(self, element):
        action = element.get_action_iface()
        names = [
            name for i in range(action.get_n_actions())
            if (name := action.get_action_name(i))
        ] if action else []
        return (element.get_role_name() or "", element.get_name() or "", names,
                element.get_role() == Atspi.Role.PASSWORD_TEXT)

    def invoke(self, element, name):
        action = element.get_action_iface()
        for i in range(action.get_n_actions() if action else 0):
            if action.get_action_name(i) == name and action.do_action(i):
                return
        raise RuntimeError("The app rejected the AT-SPI action.")

    def set_value(self, element, value):
        if isinstance(value, str):
            editor = element.get_editable_text_iface()
            if editor and editor.set_text_contents(value):
                return
        else:
            number = element.get_value_iface()
            if number and number.set_current_value(float(value)):
                return
        raise RuntimeError("The app rejected the AT-SPI value.")
