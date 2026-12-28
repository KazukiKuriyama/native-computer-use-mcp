"""Only show synthetic controls on an isolated runner."""
import os
assert os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk

window = Gtk.Window(title="Wayland test")
assert "wayland" in type(Gdk.Display.get_default()).__name__.lower()
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, homogeneous=True)
entry = Gtk.Entry()
button = Gtk.Button(label="Verify")
button.connect("clicked", lambda *_: print("Clicked:" + entry.get_text(), flush=True))
for widget in (entry, button):
    box.pack_start(widget, True, True, 0)
window.add(box)
window.fullscreen()
window.show_all()
button.grab_focus()
Gtk.main()
