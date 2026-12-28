"""Experimental, consent-based Wayland support through XDG Desktop Portal."""
import atexit
import os
import uuid

import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gio, GLib, Gst
from PIL import Image

from desktop import MssDesktop

BUS = "org.freedesktop.portal.Desktop"
ROOT = "/org/freedesktop/portal/desktop"
REMOTE = "org.freedesktop.portal.RemoteDesktop"
CAST = "org.freedesktop.portal.ScreenCast"
V = GLib.Variant


class Wayland(MssDesktop):
    def __init__(self):
        Gst.init(None)
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.session = self.pipeline = self.fd = None
        atexit.register(self.close)

    def close(self):
        if self.pipeline:
            self.pipeline.set_state(Gst.State.NULL)
            self.pipeline = None
        if self.fd is not None:
            fd, self.fd = self.fd, None
            try:
                os.close(fd)
            except OSError:
                pass
        if self.session:
            handle, self.session = self.session, None
            try:
                self.bus.call_sync(BUS, handle, "org.freedesktop.portal.Session",
                                   "Close", None, None, 0, 2000, None)
            except GLib.Error:
                pass

    def request(self, interface, method, signature, *args, **options):
        token = "desktop" + uuid.uuid4().hex
        options["handle_token"] = V("s", token)
        sender = self.bus.get_unique_name()[1:].replace(".", "_")
        path = f"{ROOT}/request/{sender}/{token}"
        loop = GLib.MainLoop()
        results = []

        def response(conn, owner, obj, iface, signal, params):
            results.append(params.unpack())
            loop.quit()

        sub = self.bus.signal_subscribe(BUS, "org.freedesktop.portal.Request", "Response",
                                        path, None, 0, response)
        timer = GLib.timeout_source_new_seconds(90)
        timer.set_callback(lambda *_: loop.quit())
        timer.attach(None)
        try:
            self.bus.call_sync(BUS, ROOT, interface, method,
                               V(signature, (*args, options)), None, 0, 10000, None)
            loop.run()
        finally:
            timer.destroy()
            self.bus.signal_unsubscribe(sub)
        if not results or results[0][0]:
            raise RuntimeError("Portal request canceled, denied or timed out")
        return results[0][1]

    def start(self):
        self.session = self.request(
            REMOTE, "CreateSession", "(a{sv})",
            session_handle_token=V("s", "s" + uuid.uuid4().hex))["session_handle"]
        self.request(REMOTE, "SelectDevices", "(oa{sv})", self.session, types=V("u", 3))
        self.request(CAST, "SelectSources", "(oa{sv})", self.session,
                     types=V("u", 1), multiple=V("b", False))
        result = self.request(REMOTE, "Start", "(osa{sv})", self.session, "")
        if result.get("devices", 0) & 3 != 3:
            raise RuntimeError("Keyboard and pointer access required")
        self.node, props = result["streams"][0]
        self.size = props.get("logical_size") or props.get("size")
        if not self.size:
            raise RuntimeError("Portal did not return the monitor size")
        reply, fds = self.bus.call_with_unix_fd_list_sync(
            BUS, ROOT, CAST, "OpenPipeWireRemote", V("(oa{sv})", (self.session, {})),
            None, 0, 10000, None, None)
        self.fd = fds.get(reply.unpack()[0])
        self.pipeline = Gst.parse_launch(
            "pipewiresrc name=src do-timestamp=true ! videoconvert ! "
            "video/x-raw,format=RGB ! appsink name=sink max-buffers=1 drop=true sync=false enable-last-sample=true")
        src = self.pipeline.get_by_name("src")
        src.set_property("fd", self.fd)
        if "pipewire-serial" in props and src.find_property("target-object"):
            src.set_property("target-object", str(props["pipewire-serial"]))
        else:
            src.set_property("path", str(self.node))
        self.pipeline.set_state(Gst.State.PLAYING)

    def status(self, request):
        if request:
            self.close()
            try:
                self.start()
            except Exception:
                self.close()
                raise
        if self.session:
            return "Wayland portal session requested. Verify capture with desktop_screen."
        return "Wayland requires explicit desktop_status request=true and local approval."

    def displays(self):
        if not self.session:
            raise RuntimeError(self.status(False))
        return [dict(left=0, top=0, width=self.size[0], height=self.size[1])]

    def capture(self, display):
        sink = self.pipeline.get_by_name("sink")
        sample = sink.emit("try-pull-sample", 5 * Gst.SECOND)
        if not sample:
            sample = sink.get_property("last-sample")
        if not sample:
            self.close()
            raise RuntimeError("No PipeWire frame. Request a new portal session.")
        caps = sample.get_caps().get_structure(0)
        w, h = caps.get_value("width"), caps.get_value("height")
        buf = sample.get_buffer()
        return Image.frombytes("RGB", (w, h), buf.extract_dup(0, buf.get_size()),
                               "raw", "RGB", (w * 3 + 3) & ~3, 1)

    def front(self):
        return "Window names unavailable on Wayland"

    def focus(self, title):
        raise RuntimeError("Wayland requires manual window selection or a visible click")

    def notify(self, method, signature, *args):
        if not self.session:
            raise RuntimeError(self.status(False))
        self.bus.call_sync(BUS, ROOT, REMOTE, "Notify" + method,
                           V("(oa{sv}" + signature + ")", (self.session, {}, *args)),
                           None, 0, 3000, None)

    def move(self, x, y):
        self.notify("PointerMotionAbsolute", "udd", self.node, float(x), float(y))

    def button(self, right, down):
        self.notify("PointerButton", "iu", 273 if right else 272, int(down))

    def scroll(self, lines):
        self.notify("PointerAxisDiscrete", "ui", 0, -lines)

    def press(self, symbols):
        held = []
        try:
            for symbol in symbols:
                self.notify("KeyboardKeysym", "iu", symbol, 1)
                held.append(symbol)
        finally:
            for symbol in reversed(held):
                try:
                    self.notify("KeyboardKeysym", "iu", symbol, 0)
                except Exception:
                    pass

    def type_text(self, value):
        for char in value:
            # Mutter maps the keysym to a physical key without applying Shift.
            if "A" <= char <= "Z":
                self.press([0xffe1, ord(char.lower())])
                continue
            sym = ord(char)
            self.press([{10: 0xff0d, 13: 0xff0d, 9: 0xff09}.get(sym, sym if sym < 256 else 0x1000000 + sym)])

    def key(self, mods, key):
        aliases = dict(ctrl=0xffe3, shift=0xffe1, alt=0xffe9, option=0xffe9,
                       cmd=0xffeb, super=0xffeb)
        keys = {"enter": 0xff0d, "return": 0xff0d, "escape": 0xff1b, "tab": 0xff09,
                "space": 32, "backspace": 0xff08, "delete": 0xffff, "home": 0xff50,
                "left": 0xff51, "up": 0xff52, "right": 0xff53, "down": 0xff54,
                "pageup": 0xff55, "pagedown": 0xff56, "end": 0xff57}
        keys.update({k: ord(k) for k in "abcdefghijklmnopqrstuvwxyz0123456789"})
        if key not in keys:
            raise ValueError("Unsupported key")
        self.press([aliases[m] for m in mods] + [keys[key]])
