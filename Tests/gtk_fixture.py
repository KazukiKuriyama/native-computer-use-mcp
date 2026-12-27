"""A disposable GTK window for the AT-SPI integration test."""

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

window = Gtk.Window(title="Native Desktop MCP Test Window")
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
entry = Gtk.Entry()
entry.get_accessible().set_name("Fixture input")
status = Gtk.Label(label="Ready")
button = Gtk.Button(label="Fixture button")
button.connect("clicked", lambda _: status.set_text("Clicked: " + entry.get_text()))
box.pack_start(entry, True, True, 0)
box.pack_start(button, True, True, 0)
box.pack_start(status, True, True, 0)
window.add(box)
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
