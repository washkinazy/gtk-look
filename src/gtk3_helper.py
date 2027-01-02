import argparse
import os
import sys

parser = argparse.ArgumentParser()
parser.add_argument("mode", choices=["probe", "preview"])
parser.add_argument("--backend", choices=["x11"])
parser.add_argument("--theme")
parser.add_argument("--icon")
parser.add_argument("--cursor")
parser.add_argument("--size", type=int, choices=range(257))
parser.add_argument("--font")
parser.add_argument("--color", choices=["default", "prefer-dark", "prefer-light"])
parser.add_argument("--owner", type=int)
args = parser.parse_args()
if args.backend:
    os.environ["GDK_BACKEND"] = args.backend
if args.mode == "preview" and args.theme is not None:
    os.environ.pop("GTK_THEME", None)

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

initialized, _ = Gtk.init_check([])
if not initialized:
    sys.exit(1)

settings = Gtk.Settings.get_default()
properties = [
    "gtk-theme-name",
    "gtk-icon-theme-name",
    "gtk-cursor-theme-name",
    "gtk-cursor-theme-size",
    "gtk-font-name",
    "gtk-application-prefer-dark-theme",
]
if args.mode == "probe":
    backend = {
        "GdkWaylandDisplay": "Wayland",
        "GdkX11Display": "X11",
        "GdkBroadwayDisplay": "Broadway",
    }.get(Gdk.Display.get_default().__gtype__.name, "Other")
    values = [settings.get_property(key) for key in properties[:5]]
    values = [str(value) if value is not None else "Unset" for value in values]
    values.append("Enabled" if settings.get_property(properties[-1]) else "Disabled")
    print(GLib.Variant("as", [backend] + values).print_(True), flush=True)
    sys.exit(0)

for key, value in zip(properties[:5], [args.theme, args.icon, args.cursor, args.size, args.font]):
    if value is not None:
        settings.set_property(key, value)
if args.color in ("prefer-dark", "prefer-light"):
    settings.set_property(properties[-1], args.color == "prefer-dark")

window = Gtk.Window(title="GTK Look GTK 3 Preview")
window.set_default_size(450, 310)
header = Gtk.HeaderBar(title="GTK 3 Preview", show_close_button=True)
window.set_titlebar(header)
window.connect("destroy", lambda *_: Gtk.main_quit())

content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, border_width=24)
window.add(content)
label = Gtk.Label(label="Theme, icons, cursor, and interface font", xalign=0)
content.pack_start(label, False, False, 0)

icons = Gtk.Box(spacing=18)
for name in ["folder", "document-open", "document-save", "edit-copy", "edit-delete"]:
    icons.pack_start(Gtk.Image.new_from_icon_name(name, Gtk.IconSize.DIALOG), False, False, 0)
content.pack_start(icons, False, False, 0)

entry = Gtk.Entry(text="Sample text")
content.pack_start(entry, False, False, 0)
scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
scale.set_value(40)
content.pack_start(scale, False, False, 0)

actions = Gtk.Box(spacing=10)
actions.pack_start(Gtk.Switch(active=True), False, False, 0)
actions.pack_start(Gtk.CheckButton(label="Sample option", active=True), False, False, 0)
confirm = Gtk.Button(label="Sample action")
confirm.get_style_context().add_class("suggested-action")
actions.pack_end(confirm, False, False, 0)
content.pack_start(actions, False, False, 0)


def close_if_orphaned():
    if args.owner is not None and os.getppid() != args.owner:
        window.destroy()
        return GLib.SOURCE_REMOVE
    return GLib.SOURCE_CONTINUE


window.connect("map", lambda *_: print("ready", flush=True))
GLib.timeout_add_seconds(1, close_if_orphaned)
window.show_all()
Gtk.main()
