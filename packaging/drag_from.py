"""A small window to drag a file or a folder out of, the way a file manager
lets you. Older ones are made with GTK 3 and newer ones with GTK 4, and those
don't offer the same words for what they hold.

    python3 packaging/drag_from.py 3 a-file
"""

import sys

import gi

version, path = sys.argv[1], sys.argv[2]
gi.require_version("Gtk", version + ".0")
gi.require_version("Gdk", version + ".0")
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402

NAME = "Drag from here"


def older():
    window = Gtk.Window(title=NAME, default_width=160, default_height=90)
    ground = Gtk.EventBox()
    window.add(ground)
    kinds = [Gtk.TargetEntry.new("text/uri-list", 0, 0)]
    ground.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, kinds, Gdk.DragAction.COPY)
    ground.connect("drag-data-get", lambda _, __, data, *___: data.set_uris([Gio.File.new_for_path(path).get_uri()]))
    ground.connect("drag-begin", lambda *_: print("begins", flush=True))
    ground.connect("drag-failed", lambda *_: print("refused", flush=True))
    ground.connect("drag-end", lambda *_: (print("let go", flush=True), GLib.timeout_add(300, Gtk.main_quit)))
    window.show_all()
    Gtk.main()


def newer():
    loop = GLib.MainLoop()
    Gtk.init()
    window = Gtk.Window(title=NAME, default_width=160, default_height=90)
    source = Gtk.DragSource(actions=Gdk.DragAction.COPY)
    files = Gdk.FileList.new_from_list([Gio.File.new_for_path(path)])
    source.set_content(Gdk.ContentProvider.new_for_value(files))
    source.connect("drag-begin", lambda *_: print("begins", flush=True))
    source.connect("drag-cancel", lambda *_: print("refused", flush=True))
    source.connect("drag-end", lambda *_: (print("let go", flush=True), GLib.timeout_add(300, loop.quit)))
    ground = Gtk.Box(hexpand=True, vexpand=True)
    ground.add_controller(source)
    window.set_child(ground)
    window.present()
    loop.run()


older() if version == "3" else newer()
