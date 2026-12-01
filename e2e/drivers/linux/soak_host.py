"""The soak run's text field: one GTK 3 entry, driven over stdin / stdout.

Usage: soak_host.py <title>. Commands, one per line; each is answered by one
JSON line:

  state          {"text": committed text, "preedit": open composition, "focused": bool}
  clear          empties the field
  present        asks the compositor to raise and focus the window
  move <where>   center / bottom / right of the work area (X11 only; Wayland
                 places windows itself, answered {"moved": false})

The preedit comes from GtkEntry's `preedit-changed`, so a composition the
input method never closes stays visible to the driver.
"""

from __future__ import annotations

import json
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

try:
    gi.require_version("GdkX11", "3.0")
    from gi.repository import GdkX11
except (ValueError, ImportError):
    GdkX11 = None

WIDTH, HEIGHT = 900, 60
MARGIN = 24


class Host:
    def __init__(self, title: str) -> None:
        self.window = Gtk.Window(title=title)
        self.window.set_default_size(WIDTH, HEIGHT)
        self.entry = Gtk.Entry()
        self.preedit = ""
        self.entry.connect("preedit-changed", self.on_preedit)
        self.window.add(self.entry)
        self.window.connect("destroy", Gtk.main_quit)
        self.window.show_all()
        GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, self.on_command)

    def on_preedit(self, _entry, preedit: str) -> None:
        self.preedit = preedit

    def move(self, where: str) -> bool:
        if GdkX11 is None or not isinstance(self.window.get_display(), GdkX11.X11Display):
            return False
        monitor = self.window.get_display().get_monitor_at_window(self.window.get_window())
        area = monitor.get_workarea()
        x = {"right": area.x + area.width - WIDTH - MARGIN}.get(where, area.x + (area.width - WIDTH) // 2)
        y = {"bottom": area.y + area.height - HEIGHT - MARGIN}.get(where, area.y + (area.height - HEIGHT) // 2)
        self.window.move(x, y)
        return True

    def on_command(self, _fd, condition) -> bool:
        if condition & GLib.IO_HUP:
            Gtk.main_quit()
            return False
        command, _, argument = sys.stdin.readline().strip().partition(" ")
        if command == "state":
            answer = {"text": self.entry.get_text(), "preedit": self.preedit,
                      "focused": self.window.is_active() and self.entry.has_focus()}
        elif command == "clear":
            self.entry.set_text("")
            answer = {"ok": True}
        elif command == "present":
            self.window.present_with_time(Gdk.CURRENT_TIME)
            self.entry.grab_focus()
            answer = {"ok": True}
        elif command == "move":
            answer = {"moved": self.move(argument)}
        else:
            answer = {"error": f"unknown command {command!r}"}
        print(json.dumps(answer, ensure_ascii=False), flush=True)
        return True


def main() -> int:
    Host(sys.argv[1] if len(sys.argv) > 1 else "soakhost")
    Gtk.main()
    return 0


if __name__ == "__main__":
    sys.exit(main())
